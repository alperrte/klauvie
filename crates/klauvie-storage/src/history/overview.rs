//! Dashboard overview: one bounded, ordered window per dashboard section with the true total
//! of each section, all from one read transaction. Every overview replaces the previous one;
//! a larger window, never a cursor, reaches more sessions, so commits cannot cause gaps.

use std::convert::Infallible;

use klauvie_core::{NotificationKind, NotificationPriority};
use klauvie_domain::{AgentState, Provider, SessionKey, SessionLifecycle};
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter, types::Value};

use crate::{
    LastKnownSession, Result, Storage, StorageError, StoredNotification, notifications, sessions,
    values::{decode_attention, decode_provider, provider},
};

/// Most live session keys one overview accepts. Matches the runtime's verified-session bound.
pub const MAX_LIVE_SESSIONS: usize = 4096;
/// Largest window of one dashboard section.
pub const MAX_OVERVIEW_WINDOW: u32 = 1000;
/// Largest window of one list of a session's notifications.
pub const MAX_SESSION_NOTIFICATIONS: u32 = 1000;
/// Most notifications one overview offers to Vie's desk, which shows only the first few.
pub const DESK_WINDOW: u32 = 50;

/// The dashboard's sections. Every stored session belongs to exactly one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DashboardSection {
    /// Live, unfinished NeedsAttention; the longest waiting first.
    Waiting,
    /// Live, unfinished ReadyToReview; the latest state change first.
    Review,
    /// Live, unfinished ActivityObserved; the latest seen first.
    Activity,
    /// Unfinished with a known state but not verified this run; NeedsAttention first, then
    /// the latest seen first.
    LastKnown,
    /// Ended, Unknown or Stopped; the latest seen first.
    Other,
}

impl DashboardSection {
    pub const ALL: [Self; 5] = [
        Self::Waiting,
        Self::Review,
        Self::Activity,
        Self::LastKnown,
        Self::Other,
    ];

    /// The rules apply in this order: Ended, Unknown or Stopped, not live, then the state.
    pub fn of(state: AgentState, lifecycle: SessionLifecycle, live: bool) -> Self {
        match (lifecycle, state, live) {
            (SessionLifecycle::Ended, ..) | (_, AgentState::Unknown | AgentState::Stopped, _) => {
                Self::Other
            }
            (_, _, false) => Self::LastKnown,
            (_, AgentState::NeedsAttention(_), true) => Self::Waiting,
            (_, AgentState::ReadyToReview, true) => Self::Review,
            (_, AgentState::ActivityObserved, true) => Self::Activity,
        }
    }

    /// The SQL form of `of`; `live` is the session's membership in `live_ids`.
    fn filter(self) -> &'static str {
        match self {
            Self::Waiting => "lifecycle = 0 AND state = 2 AND id IN (SELECT id FROM live_ids)",
            Self::Review => "lifecycle = 0 AND state = 3 AND id IN (SELECT id FROM live_ids)",
            Self::Activity => "lifecycle = 0 AND state = 1 AND id IN (SELECT id FROM live_ids)",
            Self::LastKnown => {
                "lifecycle = 0 AND state IN (1, 2, 3) AND id NOT IN (SELECT id FROM live_ids)"
            }
            Self::Other => "(lifecycle = 1 OR state = 0)",
        }
    }

    /// Every order ends with the row ID, so equal keys still sort the same way every time.
    fn order(self) -> &'static str {
        match self {
            Self::Waiting => "coalesce(state_changed_utc, last_seen_utc) ASC, id ASC",
            Self::Review => "coalesce(state_changed_utc, last_seen_utc) DESC, id DESC",
            Self::LastKnown => "(state = 2) DESC, last_seen_utc DESC, id DESC",
            Self::Activity | Self::Other => "last_seen_utc DESC, id DESC",
        }
    }
}

/// One value for each dashboard section.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Sections<T> {
    pub waiting: T,
    pub review: T,
    pub activity: T,
    pub last_known: T,
    pub other: T,
}

impl<T> Sections<T> {
    pub fn get(&self, section: DashboardSection) -> &T {
        match section {
            DashboardSection::Waiting => &self.waiting,
            DashboardSection::Review => &self.review,
            DashboardSection::Activity => &self.activity,
            DashboardSection::LastKnown => &self.last_known,
            DashboardSection::Other => &self.other,
        }
    }

    pub fn get_mut(&mut self, section: DashboardSection) -> &mut T {
        match section {
            DashboardSection::Waiting => &mut self.waiting,
            DashboardSection::Review => &mut self.review,
            DashboardSection::Activity => &mut self.activity,
            DashboardSection::LastKnown => &mut self.last_known,
            DashboardSection::Other => &mut self.other,
        }
    }

    /// Converts the sections in `DashboardSection::ALL` order, stopping at the first error.
    pub fn try_map<U, E>(
        self,
        mut convert: impl FnMut(DashboardSection, T) -> std::result::Result<U, E>,
    ) -> std::result::Result<Sections<U>, E> {
        Ok(Sections {
            waiting: convert(DashboardSection::Waiting, self.waiting)?,
            review: convert(DashboardSection::Review, self.review)?,
            activity: convert(DashboardSection::Activity, self.activity)?,
            last_known: convert(DashboardSection::LastKnown, self.last_known)?,
            other: convert(DashboardSection::Other, self.other)?,
        })
    }

    pub fn map<U>(self, mut convert: impl FnMut(DashboardSection, T) -> U) -> Sections<U> {
        let Ok(sections) =
            self.try_map(|section, value| Ok::<_, Infallible>(convert(section, value)));
        sections
    }
}

#[derive(Debug, Clone, Copy)]
pub struct OverviewRequest<'a> {
    /// Sessions verified during this run. Every other session is last-known.
    pub live: &'a [SessionKey],
    /// Limits the section lists, their totals and the desk. Counts always cover every provider.
    pub provider: Option<Provider>,
    /// Sessions to return per section, each 1..=`MAX_OVERVIEW_WINDOW`.
    pub windows: Sections<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewSession {
    pub record: LastKnownSession,
    /// The key was in the request's live set.
    pub live: bool,
    /// Notifications of this session that are neither read nor dismissed.
    pub unread: u32,
    /// Notifications of this session that are not dismissed.
    pub active: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OverviewSection {
    /// The first sessions of the section in its order, at most the requested window.
    pub sessions: Vec<OverviewSession>,
    /// Every session of the section for the provider filter, including those past the window.
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionCount {
    pub provider: Provider,
    pub state: AgentState,
    pub lifecycle: SessionLifecycle,
    pub live: bool,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationCount {
    pub provider: Provider,
    pub kind: NotificationKind,
    pub priority: NotificationPriority,
    pub read: bool,
    pub dismissed: bool,
    pub count: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DashboardOverview {
    pub sections: Sections<OverviewSection>,
    /// Every stored session grouped by provider, state, lifecycle and liveness.
    pub sessions: Vec<SessionCount>,
    /// Every stored notification grouped by provider, kind, read and dismissed.
    pub notification_counts: Vec<NotificationCount>,
    pub desk: DeskNotifications,
}

/// Notifications that can still be a note on Vie's desk: an unread one, unless its session has
/// moved on (a question or permission request that no longer waits, or a finished turn of a live
/// session that works again), and a read question or permission request whose live session still
/// waits. Everything else is history. At most the newest of each
/// session, priority and read state, so neither one busy session nor old notifications can keep
/// a new one off the desk.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DeskNotifications {
    /// Current questions and permission requests, then current reviews, then notifications of
    /// sessions not verified this run; the newest first in each group.
    pub records: Vec<StoredNotification>,
    /// More exist than `DESK_WINDOW`.
    pub more: bool,
}

/// The notifications of one session, split as the session drawer shows them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionNotifications {
    /// `None` when the session is not stored (for example removed by retention).
    pub session: Option<LastKnownSession>,
    /// Not dismissed; P1 first, then the newest first.
    pub active: Vec<StoredNotification>,
    pub active_total: u64,
    /// Not dismissed and not read.
    pub unread_total: u64,
    /// Dismissed; the newest first. They can still be marked read.
    pub dismissed: Vec<StoredNotification>,
    pub dismissed_total: u64,
}

impl Storage {
    pub fn dashboard_overview(&self, request: &OverviewRequest<'_>) -> Result<DashboardOverview> {
        if request.live.len() > MAX_LIVE_SESSIONS {
            return Err(StorageError::InvalidInput("live session count"));
        }
        if DashboardSection::ALL
            .iter()
            .any(|section| !(1..=MAX_OVERVIEW_WINDOW).contains(request.windows.get(*section)))
        {
            return Err(StorageError::InvalidInput("overview window"));
        }
        self.read_consistent(|storage| {
            let connection = &storage.connection;
            let live = live_ids(connection, request.live)?;
            let sessions = session_counts(connection, &live)?;
            let mut totals = Sections::<u64>::default();
            for count in sessions
                .iter()
                .filter(|count| request.provider.is_none_or(|only| only == count.provider))
            {
                *totals.get_mut(DashboardSection::of(
                    count.state,
                    count.lifecycle,
                    count.live,
                )) += count.count;
            }
            let sections = totals.try_map(|section, total| {
                Ok::<_, StorageError>(OverviewSection {
                    sessions: section_page(
                        connection,
                        &live,
                        section,
                        request.provider,
                        *request.windows.get(section),
                    )?,
                    total,
                })
            })?;
            Ok(DashboardOverview {
                sections,
                sessions,
                notification_counts: notification_counts(connection)?,
                desk: desk(connection, &live, request.provider)?,
            })
        })
    }

    /// Both lists of one session's notifications with their totals, from one read transaction.
    pub fn session_notifications(
        &self,
        key: &SessionKey,
        active: u32,
        dismissed: u32,
    ) -> Result<SessionNotifications> {
        let window = 1..=MAX_SESSION_NOTIFICATIONS;
        if !window.contains(&active) || !window.contains(&dismissed) {
            return Err(StorageError::InvalidInput("session notification window"));
        }
        self.read_consistent(|storage| {
            let connection = &storage.connection;
            let (active_total, unread_total, dismissed_total) = connection
                .prepare_cached(SESSION_NOTIFICATION_TOTALS_SQL)?
                .query_row(
                    params![provider(key.provider), key.session_id.as_str()],
                    |row| {
                        Ok((
                            row.get::<_, i64>(0)?,
                            row.get::<_, i64>(1)?,
                            row.get::<_, i64>(2)?,
                        ))
                    },
                )?;
            let total = |value: i64| u64::try_from(value).map_err(|_| StorageError::InvalidSchema);
            Ok(SessionNotifications {
                session: sessions::last_known(connection, key)?,
                active: session_list(connection, key, &session_notifications_sql(false), active)?,
                active_total: total(active_total)?,
                unread_total: total(unread_total)?,
                dismissed: session_list(
                    connection,
                    key,
                    &session_notifications_sql(true),
                    dismissed,
                )?,
                dismissed_total: total(dismissed_total)?,
            })
        })
    }
}

/// Resolves the live keys to session row IDs, bound as one JSON array of integers. The SQL
/// text then stays the same for every live set, so its prepared statements are reused.
pub(crate) fn live_ids(connection: &Connection, keys: &[SessionKey]) -> Result<Value> {
    let mut lookup = connection.prepare_cached(
        "SELECT id FROM sessions WHERE provider = ?1 AND provider_session_id = ?2",
    )?;
    let mut ids = Vec::with_capacity(keys.len());
    for key in keys {
        let id = lookup
            .query_row(
                params![provider(key.provider), key.session_id.as_str()],
                |row| row.get::<_, i64>(0),
            )
            .optional()?;
        ids.extend(id);
    }
    ids.sort_unstable();
    ids.dedup();
    let list: Vec<_> = ids.iter().map(i64::to_string).collect();
    Ok(Value::Text(format!("[{}]", list.join(","))))
}

/// `live_ids` holds the row IDs of the live sessions. Its one parameter comes first.
const WITH_LIVE: &str = "WITH live_ids(id) AS (SELECT value FROM json_each(?))";

/// A session the user hid stays out of the dashboard until it is seen again after the hide.
pub(crate) const VISIBLE: &str = "NOT EXISTS (SELECT 1 FROM session_labels AS l
    WHERE l.provider = sessions.provider AND l.provider_session_id = sessions.provider_session_id
      AND l.hidden_utc IS NOT NULL AND sessions.last_seen_utc <= l.hidden_utc)";

/// The window of one section. Notification counts run only for the rows of the window.
pub(super) fn section_sql(section: DashboardSection, provider: bool) -> String {
    let columns = sessions::COLUMNS;
    let filter = section.filter();
    let order = section.order();
    let provider = if provider { " AND provider = ?" } else { "" };
    format!(
        "{WITH_LIVE} SELECT page.*,
            (SELECT count(*) FROM notifications AS n
             WHERE n.provider = page.provider AND n.provider_session_id = page.provider_session_id
               AND n.dismissed_at_utc IS NULL AND n.read_at_utc IS NULL),
            (SELECT count(*) FROM notifications AS n
             WHERE n.provider = page.provider AND n.provider_session_id = page.provider_session_id
               AND n.dismissed_at_utc IS NULL)
         FROM (
            SELECT {columns}, id IN (SELECT id FROM live_ids) AS live FROM sessions
            WHERE ({filter}) AND {VISIBLE}{provider} ORDER BY {order} LIMIT ?
         ) AS page ORDER BY {order}"
    )
}

fn section_page(
    connection: &Connection,
    live: &Value,
    section: DashboardSection,
    provider_filter: Option<Provider>,
    window: u32,
) -> Result<Vec<OverviewSession>> {
    let mut values = vec![live.clone()];
    values.extend(provider_filter.map(|only| provider(only).into()));
    values.push(i64::from(window).into());
    let mut statement =
        connection.prepare_cached(&section_sql(section, provider_filter.is_some()))?;
    let mut rows = statement.query(params_from_iter(values))?;
    let mut records = Vec::new();
    while let Some(row) = rows.next()? {
        // Columns: the session, then live, unread, active.
        let width = sessions::COLUMN_COUNT;
        let mut record = sessions::decode(row)?;
        sessions::attach(connection, &mut record)?;
        records.push(OverviewSession {
            record,
            live: row.get(width)?,
            unread: row.get(width + 1)?,
            active: row.get(width + 2)?,
        });
    }
    Ok(records)
}

pub(super) fn session_counts_sql() -> String {
    format!(
        "{WITH_LIVE} SELECT provider, state, attention, lifecycle,
            id IN (SELECT id FROM live_ids) AS live, count(*)
         FROM sessions WHERE {VISIBLE} GROUP BY 1, 2, 3, 4, 5 ORDER BY 1, 2, 3, 4, 5"
    )
}

fn session_counts(connection: &Connection, live: &Value) -> Result<Vec<SessionCount>> {
    let mut statement = connection.prepare_cached(&session_counts_sql())?;
    let mut rows = statement.query([live])?;
    let mut counts = Vec::new();
    while let Some(row) = rows.next()? {
        counts.push(SessionCount {
            provider: decode_provider(row.get(0)?)?,
            state: sessions::decode_state(row.get(1)?, row.get(2)?)?,
            lifecycle: sessions::decode_lifecycle(row.get(3)?)?,
            live: row.get(4)?,
            count: count(row, 5)?,
        });
    }
    Ok(counts)
}

/// `DeskNotifications` in SQL. Every notification has a stored session (a foreign key).
pub(super) fn desk_sql(provider: bool) -> String {
    let columns = notifications::COLUMNS;
    let provider = if provider { " AND n.provider = ?" } else { "" };
    format!(
        "{WITH_LIVE}, candidates AS (
            SELECT n.receipt_order AS receipt,
                CASE WHEN s.id NOT IN (SELECT id FROM live_ids) THEN 2
                     WHEN n.priority = 1 THEN 0 ELSE 1 END AS desk_group,
                row_number() OVER (
                    PARTITION BY n.provider, n.provider_session_id, n.priority,
                        n.read_at_utc IS NULL
                    ORDER BY n.receipt_order DESC) AS place
            FROM notifications AS n
            JOIN sessions AS s
                ON s.provider = n.provider AND s.provider_session_id = n.provider_session_id
            WHERE n.dismissed_at_utc IS NULL
              AND CASE WHEN n.read_at_utc IS NULL
                       THEN CASE WHEN n.kind <> 0 THEN s.state = 2
                                 ELSE s.state = 3 OR s.id NOT IN (SELECT id FROM live_ids) END
                       ELSE n.kind <> 0 AND s.state = 2 AND s.id IN (SELECT id FROM live_ids)
                  END{provider}
         )
         SELECT {columns} FROM candidates JOIN notifications ON receipt_order = receipt
         WHERE place = 1 ORDER BY desk_group, receipt_order DESC LIMIT ?"
    )
}

fn desk(
    connection: &Connection,
    live: &Value,
    provider_filter: Option<Provider>,
) -> Result<DeskNotifications> {
    let window = DESK_WINDOW as usize;
    let mut values = vec![live.clone()];
    values.extend(provider_filter.map(|only| provider(only).into()));
    // One more than the window tells whether anything is left out.
    values.push(i64::from(DESK_WINDOW + 1).into());
    let mut statement = connection.prepare_cached(&desk_sql(provider_filter.is_some()))?;
    let mut rows = statement.query(params_from_iter(values))?;
    let mut records = Vec::new();
    while let Some(row) = rows.next()? {
        records.push(notifications::decode(row)?);
    }
    let more = records.len() > window;
    records.truncate(window);
    crate::notification_content::attach(connection, &mut records)?;
    Ok(DeskNotifications { records, more })
}

pub(super) const NOTIFICATION_COUNTS_SQL: &str = "SELECT provider, kind, priority,
        read_at_utc IS NOT NULL, dismissed_at_utc IS NOT NULL, count(*)
     FROM notifications GROUP BY 1, 2, 3, 4, 5 ORDER BY 1, 2, 3, 4, 5";

fn notification_counts(connection: &Connection) -> Result<Vec<NotificationCount>> {
    let mut statement = connection.prepare_cached(NOTIFICATION_COUNTS_SQL)?;
    let mut rows = statement.query([])?;
    let mut counts = Vec::new();
    while let Some(row) = rows.next()? {
        let kind = match row.get::<_, i64>(1)? {
            0 => NotificationKind::ReadyToReview,
            kind => NotificationKind::NeedsAttention(decode_attention(kind)?),
        };
        let priority = match (row.get::<_, i64>(2)?, kind.priority()) {
            (1, NotificationPriority::P1) => NotificationPriority::P1,
            (2, NotificationPriority::P2) => NotificationPriority::P2,
            _ => return Err(StorageError::InvalidSchema),
        };
        counts.push(NotificationCount {
            provider: decode_provider(row.get(0)?)?,
            kind,
            priority,
            read: row.get(3)?,
            dismissed: row.get(4)?,
            count: count(row, 5)?,
        });
    }
    Ok(counts)
}

pub(super) const SESSION_NOTIFICATION_TOTALS_SQL: &str = "SELECT
        coalesce(sum(dismissed_at_utc IS NULL), 0),
        coalesce(sum(dismissed_at_utc IS NULL AND read_at_utc IS NULL), 0),
        coalesce(sum(dismissed_at_utc IS NOT NULL), 0)
     FROM notifications WHERE provider = ?1 AND provider_session_id = ?2";

pub(super) fn session_notifications_sql(dismissed: bool) -> String {
    let columns = notifications::COLUMNS;
    let (filter, order) = if dismissed {
        ("IS NOT NULL", "receipt_order DESC")
    } else {
        ("IS NULL", "priority ASC, receipt_order DESC")
    };
    format!(
        "SELECT {columns} FROM notifications
         WHERE provider = ?1 AND provider_session_id = ?2 AND dismissed_at_utc {filter}
         ORDER BY {order} LIMIT ?3"
    )
}

fn session_list(
    connection: &Connection,
    key: &SessionKey,
    sql: &str,
    limit: u32,
) -> Result<Vec<StoredNotification>> {
    let mut statement = connection.prepare_cached(sql)?;
    let mut rows = statement.query(params![
        provider(key.provider),
        key.session_id.as_str(),
        i64::from(limit)
    ])?;
    let mut records = Vec::new();
    while let Some(row) = rows.next()? {
        records.push(notifications::decode(row)?);
    }
    crate::notification_content::attach(connection, &mut records)?;
    Ok(records)
}

fn count(row: &Row<'_>, index: usize) -> Result<u64> {
    u64::try_from(row.get::<_, i64>(index)?).map_err(|_| StorageError::InvalidSchema)
}
