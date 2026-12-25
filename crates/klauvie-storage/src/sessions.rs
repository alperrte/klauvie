use klauvie_domain::{
    Activity, ActivityObservation, AgentId, AgentName, AgentState, ConfigurationId,
    MAX_BACKGROUND_TASKS, MAX_RUNNING_AGENTS, RunningAgent, RunningTask, Session, SessionId,
    SessionKey, SessionLabel, SessionLifecycle, SessionMetadata, SessionName, SessionTitle,
    WorkspaceId, project_key,
};
use rusqlite::{Connection, Row, params};

use crate::{Result, Storage, StorageError, WriteTransaction, values::*};

pub(crate) const COLUMNS: &str =
    "id, provider, provider_session_id, configuration_id, workspace_id, state, attention,
     lifecycle, last_seen_utc, state_changed_utc, last_activity_category, last_activity_utc";
pub(crate) const COLUMN_COUNT: usize = 12;
/// The most a Stop can report: its agents are listed here too (see `RunningTask`).
const MAX_TASKS: usize = MAX_RUNNING_AGENTS + MAX_BACKGROUND_TASKS;

/// Previously persisted state. This value alone says nothing about current liveness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastKnownSession {
    pub id: i64,
    pub session: Session,
    /// The user's label: never part of a provider snapshot.
    pub label: SessionLabel,
}

impl Storage {
    pub fn last_known_session(&self, key: &SessionKey) -> Result<Option<LastKnownSession>> {
        last_known(&self.connection, key)
    }

    /// Page by the stable storage row ID, ascending.
    pub fn last_known_sessions(
        &self,
        after: Option<i64>,
        limit: u32,
    ) -> Result<Vec<LastKnownSession>> {
        let mut query = self.connection.prepare(&format!(
            "SELECT {COLUMNS} FROM sessions WHERE id > ?1 ORDER BY id LIMIT ?2"
        ))?;
        let mut rows = query.query(params![cursor(after)?, page_size(limit)?])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            result.push(decode(row)?);
        }
        for saved in &mut result {
            attach(&self.connection, saved)?;
        }
        Ok(result)
    }
}

pub(crate) fn last_known(
    connection: &Connection,
    key: &SessionKey,
) -> Result<Option<LastKnownSession>> {
    let mut query = connection.prepare(&format!(
        "SELECT {COLUMNS} FROM sessions WHERE provider = ?1 AND provider_session_id = ?2"
    ))?;
    let mut rows = query.query(params![provider(key.provider), key.session_id.as_str()])?;
    let Some(mut saved) = rows.next()?.map(decode).transpose()? else {
        return Ok(None);
    };
    attach(connection, &mut saved)?;
    Ok(Some(saved))
}

/// Adds what is stored beside the session row: a stopped turn, what still runs under it and its label.
pub(crate) fn attach(connection: &Connection, saved: &mut LastKnownSession) -> Result<()> {
    if saved.session.state == AgentState::Unknown && stopped(connection, &saved.session.key)? {
        saved.session.state = AgentState::Stopped;
    }
    saved.session.agents = agents(connection, &saved.session.key)?;
    saved.session.tasks = tasks(connection, &saved.session.key)?;
    saved.label = label(connection, &saved.session.key)?;
    Ok(())
}

fn stopped(connection: &Connection, key: &SessionKey) -> Result<bool> {
    let mut query = connection.prepare_cached(
        "SELECT 1 FROM session_stops WHERE provider = ?1 AND provider_session_id = ?2",
    )?;
    Ok(query.exists(params![provider(key.provider), key.session_id.as_str()])?)
}

fn label(connection: &Connection, key: &SessionKey) -> Result<SessionLabel> {
    let mut query = connection.prepare_cached(
        "SELECT l.ordinal, l.name, t.title FROM session_labels l
         LEFT JOIN session_titles t USING (provider, provider_session_id)
         WHERE l.provider = ?1 AND l.provider_session_id = ?2",
    )?;
    let mut rows = query.query(params![provider(key.provider), key.session_id.as_str()])?;
    let Some(row) = rows.next()? else {
        return Ok(SessionLabel::default());
    };
    Ok(SessionLabel {
        ordinal: Some(
            u32::try_from(row.get::<_, i64>(0)?).map_err(|_| StorageError::InvalidSchema)?,
        ),
        name: row
            .get::<_, Option<String>>(1)?
            .map(|name| SessionName::new(&name).ok_or(StorageError::InvalidSchema))
            .transpose()?,
        // Cleaned again on every read, so a rule added later also covers stored titles.
        title: row
            .get::<_, Option<String>>(2)?
            .and_then(|title| SessionTitle::new(&title)),
    })
}

/// The running agents saved with a session, in the order the provider reported them.
pub(crate) fn agents(connection: &Connection, key: &SessionKey) -> Result<Vec<RunningAgent>> {
    let mut query = connection.prepare_cached(
        "SELECT agent_id, kind, name FROM session_agents
         WHERE provider = ?1 AND provider_session_id = ?2 ORDER BY position",
    )?;
    let mut rows = query.query(params![provider(key.provider), key.session_id.as_str()])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        result.push(RunningAgent {
            id: AgentId::new(
                row.get_ref(0)?
                    .as_str()
                    .map_err(|_| StorageError::InvalidSchema)?,
            )
            .ok_or(StorageError::InvalidSchema)?,
            kind: decode_agent_kind(row.get(1)?)?,
            name: row
                .get::<_, Option<String>>(2)?
                .map(|name| AgentName::new(&name).ok_or(StorageError::InvalidSchema))
                .transpose()?,
        });
    }
    Ok(result)
}

fn tasks(connection: &Connection, key: &SessionKey) -> Result<Vec<RunningTask>> {
    let mut query = connection.prepare_cached(
        "SELECT task_id, kind, since_utc, independent FROM session_tasks
         WHERE provider = ?1 AND provider_session_id = ?2 ORDER BY position",
    )?;
    let mut rows = query.query(params![provider(key.provider), key.session_id.as_str()])?;
    let mut result = Vec::new();
    while let Some(row) = rows.next()? {
        result.push(RunningTask {
            id: AgentId::new(&row.get::<_, String>(0)?).ok_or(StorageError::InvalidSchema)?,
            kind: decode_task_kind(row.get(1)?)?,
            since: from_utc(row.get(2)?)?,
            independent: row.get(3)?,
        });
    }
    Ok(result)
}

impl WriteTransaction<'_> {
    /// Saves an authoritative core snapshot. An older last-seen timestamp cannot replace it.
    pub fn save_session(&self, session: &Session) -> Result<()> {
        let (state, detail) = match session.state {
            // A stopped turn is a mark beside the row: see migration 012.
            AgentState::Unknown | AgentState::Stopped => (0, None),
            AgentState::ActivityObserved => (1, None),
            AgentState::NeedsAttention(kind) => (2, Some(attention(kind))),
            AgentState::ReadyToReview => (3, None),
        };
        let lifecycle = match session.lifecycle {
            SessionLifecycle::Observed => 0,
            SessionLifecycle::Ended => 1,
        };
        let last_seen = to_utc(session.last_seen_at)?;
        let changed = session.state_changed_at.map(to_utc).transpose()?;
        let activity_time = session
            .last_activity
            .map(|item| to_utc(item.received_at))
            .transpose()?;
        if [changed, activity_time]
            .into_iter()
            .flatten()
            .any(|time| time > last_seen)
        {
            return Err(StorageError::InvalidInput("session timestamp order"));
        }
        if session.agents.len() > MAX_RUNNING_AGENTS {
            return Err(StorageError::InvalidInput("running agents"));
        }
        if session.tasks.len() > MAX_TASKS {
            return Err(StorageError::InvalidInput("background tasks"));
        }
        let saved = self.connection.execute(
            "INSERT INTO sessions (provider, provider_session_id, configuration_id, workspace_id,
                 state, attention, lifecycle, last_seen_utc, state_changed_utc,
                 last_activity_category, last_activity_utc)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
             ON CONFLICT (provider, provider_session_id) DO UPDATE SET
                 configuration_id = excluded.configuration_id, workspace_id = excluded.workspace_id,
                 state = excluded.state, attention = excluded.attention, lifecycle = excluded.lifecycle,
                 last_seen_utc = excluded.last_seen_utc, state_changed_utc = excluded.state_changed_utc,
                 last_activity_category = excluded.last_activity_category, last_activity_utc = excluded.last_activity_utc
             WHERE excluded.last_seen_utc >= sessions.last_seen_utc",
            params![
                provider(session.key.provider),
                session.key.session_id.as_str(),
                session.metadata.configuration.as_ref().map(ConfigurationId::as_str),
                session.metadata.workspace.as_ref().map(WorkspaceId::as_str),
                state, detail, lifecycle, last_seen, changed,
                session.last_activity.map(|item| category(item.activity.category)),
                activity_time,
            ],
        )?;
        // An older snapshot did not replace the row, so it must not replace what runs under it either.
        if saved == 0 {
            return Ok(());
        }
        let key = params![
            provider(session.key.provider),
            session.key.session_id.as_str()
        ];
        self.connection.execute(
            "DELETE FROM session_agents WHERE provider = ?1 AND provider_session_id = ?2",
            key,
        )?;
        self.connection.execute(
            "DELETE FROM session_tasks WHERE provider = ?1 AND provider_session_id = ?2",
            key,
        )?;
        self.connection.execute(
            "DELETE FROM session_stops WHERE provider = ?1 AND provider_session_id = ?2",
            key,
        )?;
        if session.state == AgentState::Stopped {
            self.connection
                .execute("INSERT INTO session_stops VALUES (?1, ?2)", key)?;
        }
        // The session's number within its project is given once, in first-seen order. It moves
        // only if the project itself was not known yet when the number was given.
        self.connection.execute(
            "INSERT INTO session_labels (provider, provider_session_id, project_key, ordinal)
             SELECT ?1, ?2, ?3, coalesce(max(ordinal), 0) + 1 FROM session_labels
             WHERE project_key IS ?3
             ON CONFLICT (provider, provider_session_id) DO UPDATE SET
                 project_key = excluded.project_key, ordinal = excluded.ordinal
             WHERE session_labels.project_key IS NOT excluded.project_key",
            params![
                provider(session.key.provider),
                session.key.session_id.as_str(),
                session.metadata.workspace.as_ref().map(project_key),
            ],
        )?;
        let mut insert = self
            .connection
            .prepare_cached("INSERT INTO session_agents VALUES (?1, ?2, ?3, ?4, ?5, ?6)")?;
        for (position, agent) in session.agents.iter().enumerate() {
            insert.execute(params![
                provider(session.key.provider),
                session.key.session_id.as_str(),
                position as i64,
                agent.id.as_str(),
                agent_kind(agent.kind),
                agent.name.as_ref().map(AgentName::as_str),
            ])?;
        }
        let mut insert = self
            .connection
            .prepare_cached("INSERT INTO session_tasks VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)")?;
        for (position, task) in session.tasks.iter().enumerate() {
            insert.execute(params![
                provider(session.key.provider),
                session.key.session_id.as_str(),
                position as i64,
                task.id.as_str(),
                task_kind(task.kind),
                to_utc(task.since)?,
                task.independent,
            ])?;
        }
        Ok(())
    }

    /// Sets or clears the user's name for a session. Provider events never change it. False
    /// when the session is not stored.
    pub fn rename_session(&self, key: &SessionKey, name: Option<&SessionName>) -> Result<bool> {
        let changed = self.connection.execute(
            "UPDATE session_labels SET name = ?3 WHERE provider = ?1 AND provider_session_id = ?2",
            params![
                provider(key.provider),
                key.session_id.as_str(),
                name.map(SessionName::as_str),
            ],
        )?;
        Ok(changed == 1)
    }

    /// Stores the title the provider shows for a session, or removes it. The user's own name
    /// and the number stay. False when nothing changed or the session is not stored.
    pub fn set_session_title(
        &self,
        key: &SessionKey,
        title: Option<&SessionTitle>,
    ) -> Result<bool> {
        let (owner, id) = (provider(key.provider), key.session_id.as_str());
        let changed = match title {
            Some(title) => self.connection.execute(
                "INSERT INTO session_titles
                 SELECT provider, provider_session_id, ?3 FROM sessions
                 WHERE provider = ?1 AND provider_session_id = ?2
                 ON CONFLICT (provider, provider_session_id) DO UPDATE SET title = excluded.title
                 WHERE session_titles.title <> excluded.title",
                params![owner, id, title.as_str()],
            )?,
            None => self.connection.execute(
                "DELETE FROM session_titles WHERE provider = ?1 AND provider_session_id = ?2",
                params![owner, id],
            )?,
        };
        Ok(changed == 1)
    }

    /// Hides a session from the dashboard as it was last seen. It is not deleted: any later
    /// event shows it again. False when the session is not stored.
    pub fn hide_session(&self, key: &SessionKey) -> Result<bool> {
        let changed = self.connection.execute(
            "UPDATE session_labels SET hidden_utc = (
                 SELECT last_seen_utc FROM sessions
                 WHERE provider = ?1 AND provider_session_id = ?2)
             WHERE provider = ?1 AND provider_session_id = ?2",
            params![provider(key.provider), key.session_id.as_str()],
        )?;
        Ok(changed == 1)
    }
}

/// The state in the session row itself. A stopped turn reads as `Unknown` until [`attach`].
pub(crate) fn decode_state(state: i64, attention: Option<i64>) -> Result<AgentState> {
    Ok(match (state, attention) {
        (0, None) => AgentState::Unknown,
        (1, None) => AgentState::ActivityObserved,
        (2, Some(kind)) => AgentState::NeedsAttention(decode_attention(kind)?),
        (3, None) => AgentState::ReadyToReview,
        _ => return Err(StorageError::InvalidSchema),
    })
}

pub(crate) fn decode_lifecycle(lifecycle: i64) -> Result<SessionLifecycle> {
    match lifecycle {
        0 => Ok(SessionLifecycle::Observed),
        1 => Ok(SessionLifecycle::Ended),
        _ => Err(StorageError::InvalidSchema),
    }
}

pub(crate) fn decode(row: &Row<'_>) -> Result<LastKnownSession> {
    let state = decode_state(row.get(5)?, row.get(6)?)?;
    let lifecycle = decode_lifecycle(row.get(7)?)?;
    let last_activity = match (
        row.get::<_, Option<i64>>(10)?,
        row.get::<_, Option<i64>>(11)?,
    ) {
        (None, None) => None,
        (Some(kind), Some(at)) => Some(ActivityObservation {
            activity: Activity {
                category: decode_category(kind)?,
                tool_name: None,
            },
            received_at: from_utc(at)?,
        }),
        _ => return Err(StorageError::InvalidSchema),
    };
    Ok(LastKnownSession {
        id: row.get(0)?,
        session: Session {
            key: SessionKey {
                provider: decode_provider(row.get(1)?)?,
                session_id: required_id(row, 2, SessionId::new)?,
            },
            metadata: SessionMetadata {
                configuration: optional_id(row, 3, ConfigurationId::new)?,
                workspace: optional_id(row, 4, WorkspaceId::new)?,
            },
            state,
            lifecycle,
            last_activity,
            last_seen_at: from_utc(row.get(8)?)?,
            state_changed_at: row.get::<_, Option<i64>>(9)?.map(from_utc).transpose()?,
            agents: Vec::new(),
            tasks: Vec::new(),
        },
        label: SessionLabel::default(),
    })
}
