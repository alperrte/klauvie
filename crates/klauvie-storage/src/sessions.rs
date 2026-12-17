use klauvie_domain::{
    Activity, ActivityObservation, AgentId, AgentName, AgentState, ConfigurationId,
    MAX_RUNNING_AGENTS, RunningAgent, Session, SessionId, SessionKey, SessionLifecycle,
    SessionMetadata, WorkspaceId,
};
use rusqlite::{Connection, Row, params};

use crate::{Result, Storage, StorageError, WriteTransaction, values::*};

pub(crate) const COLUMNS: &str =
    "id, provider, provider_session_id, configuration_id, workspace_id, state, attention,
     lifecycle, last_seen_utc, state_changed_utc, last_activity_category, last_activity_utc";
pub(crate) const COLUMN_COUNT: usize = 12;

/// Previously persisted state. This value alone says nothing about current liveness.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LastKnownSession {
    pub id: i64,
    pub session: Session,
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
            saved.session.agents = agents(&self.connection, &saved.session.key)?;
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
    saved.session.agents = agents(connection, key)?;
    Ok(Some(saved))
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

impl WriteTransaction<'_> {
    /// Saves an authoritative core snapshot. An older last-seen timestamp cannot replace it.
    pub fn save_session(&self, session: &Session) -> Result<()> {
        let (state, detail) = match session.state {
            AgentState::Unknown => (0, None),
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
        // An older snapshot did not replace the row, so it must not replace its agents either.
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
        Ok(())
    }
}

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
        },
    })
}
