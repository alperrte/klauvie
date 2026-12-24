use std::time::SystemTime;

use klauvie_core::{NotificationKind, NotificationPriority};
use klauvie_domain::{EventKind, Provider, WorkspaceId};
use rusqlite::{Connection, Row, params_from_iter, types::Value};

use crate::{
    LastKnownSession, Result, Storage, StorageError, StoredEvent, StoredNotification, events,
    notifications, sessions,
    values::{provider, to_utc},
};

pub const DEFAULT_HISTORY_PAGE: u32 = 50;
pub const MAX_HISTORY_PAGE: u32 = 200;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HistoryFilter {
    pub provider: Option<Provider>,
    /// Workspace of the current session snapshot.
    pub workspace: Option<WorkspaceId>,
    /// Inclusive UTC lower bound.
    pub since: Option<SystemTime>,
    /// Exclusive UTC upper bound.
    pub until: Option<SystemTime>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventHistoryFilter {
    pub history: HistoryFilter,
    pub kind: Option<EventKind>,
}

/// SQL for `ReadFilter::ReadOrDismissed`.
pub(crate) const READ_OR_DISMISSED: &str =
    "(read_at_utc IS NOT NULL OR dismissed_at_utc IS NOT NULL)";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ReadFilter {
    #[default]
    All,
    Read,
    Unread,
    /// Read, or dismissed whether read or not: everything the user has dealt with. Combine it
    /// with `DismissalFilter::All`; it already covers both states.
    ReadOrDismissed,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DismissalFilter {
    #[default]
    All,
    Active,
    Dismissed,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NotificationHistoryFilter {
    pub history: HistoryFilter,
    pub kind: Option<NotificationKind>,
    pub priority: Option<NotificationPriority>,
    pub read: ReadFilter,
    pub dismissal: DismissalFilter,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventCursor {
    through: i64,
    before: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationCursor {
    through: i64,
    priority: NotificationPriority,
    before: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionCursor {
    through: i64,
    before_utc: i64,
    before_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryPage<T, C> {
    pub records: Vec<T>,
    pub next: Option<C>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistorySnapshot {
    pub sessions: HistoryPage<LastKnownSession, SessionCursor>,
    pub notifications: HistoryPage<StoredNotification, NotificationCursor>,
}

impl Storage {
    /// Both pages come from one read transaction even if another SQLite handle commits.
    pub fn history_snapshot(
        &self,
        sessions: Option<SessionCursor>,
        notifications: Option<NotificationCursor>,
        notification_filter: &NotificationHistoryFilter,
    ) -> Result<HistorySnapshot> {
        self.read_consistent(|storage| {
            Ok(HistorySnapshot {
                sessions: storage.session_history(&HistoryFilter::default(), sessions, None)?,
                notifications: storage.notification_history(
                    notification_filter,
                    notifications,
                    None,
                )?,
            })
        })
    }

    fn read_consistent<T>(&self, query: impl FnOnce(&Self) -> Result<T>) -> Result<T> {
        let read = self.connection.unchecked_transaction()?;
        let results = query(self)?;
        read.commit()?;
        Ok(results)
    }

    pub fn event_history(
        &self,
        filter: &EventHistoryFilter,
        cursor: Option<EventCursor>,
        limit: Option<u32>,
    ) -> Result<HistoryPage<StoredEvent, EventCursor>> {
        let through = match cursor {
            Some(cursor) => cursor.through,
            None => max(
                &self.connection,
                "SELECT coalesce(max(receipt_order), 0) FROM session_events",
            )?,
        };
        let mut query = Query::new(events::COLUMNS, "session_events");
        query.common(&filter.history, "received_utc", false)?;
        query.and("receipt_order <= ?", [through.into()]);
        if let Some(cursor) = cursor {
            query.and("receipt_order < ?", [cursor.before.into()]);
        }
        if let Some(kind) = filter.kind {
            let (kind, attention, category) = events::encode_kind(kind);
            query.and("kind = ?", [kind.into()]);
            if let Some(attention) = attention {
                query.and("attention = ?", [attention.into()]);
            }
            if let Some(category) = category {
                query.and("activity_category = ?", [category.into()]);
            }
        }
        let (records, more) = query.read(
            &self.connection,
            "receipt_order DESC",
            limit,
            events::decode,
        )?;
        let next = records.last().filter(|_| more).map(|last| EventCursor {
            through,
            before: last.receipt_order,
        });
        Ok(HistoryPage { records, next })
    }

    pub fn notification_history(
        &self,
        filter: &NotificationHistoryFilter,
        cursor: Option<NotificationCursor>,
        limit: Option<u32>,
    ) -> Result<HistoryPage<StoredNotification, NotificationCursor>> {
        let through = match cursor {
            Some(cursor) => cursor.through,
            None => max(
                &self.connection,
                "SELECT coalesce(max(receipt_order), 0) FROM notifications",
            )?,
        };
        let mut query = Query::new(notifications::COLUMNS, "notifications");
        query.common(&filter.history, "created_utc", false)?;
        query.and("receipt_order <= ?", [through.into()]);
        if let Some(cursor) = cursor {
            let priority = notifications::encode_priority(cursor.priority);
            query.and(
                "(priority > ? OR (priority = ? AND receipt_order < ?))",
                [priority.into(), priority.into(), cursor.before.into()],
            );
        }
        if let Some(kind) = filter.kind {
            query.and("kind = ?", [notifications::encode_kind(kind).into()]);
        }
        if let Some(priority) = filter.priority {
            query.and(
                "priority = ?",
                [notifications::encode_priority(priority).into()],
            );
        }
        match filter.read {
            ReadFilter::All => {}
            ReadFilter::Read => query.and("read_at_utc IS NOT NULL", []),
            ReadFilter::Unread => query.and("read_at_utc IS NULL", []),
            ReadFilter::ReadOrDismissed => query.and(READ_OR_DISMISSED, []),
        }
        match filter.dismissal {
            DismissalFilter::All => {}
            DismissalFilter::Active => query.and("dismissed_at_utc IS NULL", []),
            DismissalFilter::Dismissed => query.and("dismissed_at_utc IS NOT NULL", []),
        }
        let (mut records, more) = query.read(
            &self.connection,
            "priority ASC, receipt_order DESC",
            limit,
            notifications::decode,
        )?;
        crate::notification_content::attach(&self.connection, &mut records)?;
        let next = records
            .last()
            .filter(|_| more)
            .map(|last| NotificationCursor {
                through,
                priority: last.priority,
                before: last.receipt_order,
            });
        Ok(HistoryPage { records, next })
    }

    pub fn session_history(
        &self,
        filter: &HistoryFilter,
        cursor: Option<SessionCursor>,
        limit: Option<u32>,
    ) -> Result<HistoryPage<LastKnownSession, SessionCursor>> {
        let through = match cursor {
            Some(cursor) => cursor.through,
            None => max(
                &self.connection,
                "SELECT coalesce(max(id), 0) FROM sessions",
            )?,
        };
        let mut query = Query::new(sessions::COLUMNS, "sessions");
        query.common(filter, "last_seen_utc", true)?;
        query.and("id <= ?", [through.into()]);
        if let Some(cursor) = cursor {
            query.and(
                "(last_seen_utc, id) < (?, ?)",
                [cursor.before_utc.into(), cursor.before_id.into()],
            );
        }
        let (mut records, more) = query.read(
            &self.connection,
            "last_seen_utc DESC, id DESC",
            limit,
            sessions::decode,
        )?;
        for saved in &mut records {
            sessions::attach(&self.connection, saved)?;
        }
        let next = if let Some(last) = records.last().filter(|_| more) {
            Some(SessionCursor {
                through,
                before_utc: to_utc(last.session.last_seen_at)?,
                before_id: last.id,
            })
        } else {
            None
        };
        Ok(HistoryPage { records, next })
    }
}

mod center;
mod overview;
pub(crate) use overview::live_ids;
#[cfg(test)]
mod overview_tests;
#[cfg(test)]
mod snapshot_tests;

pub use center::{
    BULK_CHUNK, BulkAction, BulkOutcome, BulkTarget, CenterFilter, CenterPage, CenterRecord,
    CenterSearch, MAX_BULK_RECEIPTS, MAX_CENTER_PROJECTS, MAX_CENTER_WINDOW, MAX_SEARCH_CHARS,
    ProjectCount, StatusCounts,
};
pub use overview::{
    DESK_WINDOW, DashboardOverview, DashboardSection, DeskNotifications, MAX_LIVE_SESSIONS,
    MAX_OVERVIEW_WINDOW, MAX_SESSION_NOTIFICATIONS, NotificationCount, OverviewRequest,
    OverviewSection, OverviewSession, Sections, SessionCount, SessionNotifications,
};

fn max(connection: &Connection, sql: &str) -> Result<i64> {
    Ok(connection.query_row(sql, [], |row| row.get(0))?)
}

struct Query {
    sql: String,
    values: Vec<Value>,
}

impl Query {
    fn new(columns: &str, table: &str) -> Self {
        Self {
            sql: format!("SELECT {columns} FROM {table} AS row WHERE 1 = 1"),
            values: Vec::new(),
        }
    }

    // Clauses come from fixed SQL in this module. Every filter value is bound.
    fn and(&mut self, clause: &str, values: impl IntoIterator<Item = Value>) {
        self.sql.push_str(" AND ");
        self.sql.push_str(clause);
        self.values.extend(values);
    }

    fn common(&mut self, filter: &HistoryFilter, date_column: &str, session: bool) -> Result<()> {
        if filter
            .since
            .zip(filter.until)
            .is_some_and(|(since, until)| since > until)
        {
            return Err(StorageError::InvalidInput("history date range"));
        }
        if let Some(value) = filter.provider {
            self.and("provider = ?", [provider(value).into()]);
        }
        if let Some(workspace) = &filter.workspace {
            let clause = if session {
                "workspace_id = ?"
            } else {
                "EXISTS (SELECT 1 FROM sessions s WHERE s.provider = row.provider
                 AND s.provider_session_id = row.provider_session_id AND s.workspace_id = ?)"
            };
            self.and(clause, [workspace.as_str().to_owned().into()]);
        }
        if let Some(since) = filter.since {
            self.and(&format!("{date_column} >= ?"), [to_utc(since)?.into()]);
        }
        if let Some(until) = filter.until {
            self.and(&format!("{date_column} < ?"), [to_utc(until)?.into()]);
        }
        Ok(())
    }

    fn read<T>(
        self,
        connection: &Connection,
        order: &str,
        limit: Option<u32>,
        decode: impl Fn(&Row<'_>) -> Result<T>,
    ) -> Result<(Vec<T>, bool)> {
        self.read_up_to(connection, order, limit, MAX_HISTORY_PAGE, decode)
    }

    /// Reads `limit` rows (default page when unset), at most `max`, and says whether more match.
    fn read_up_to<T>(
        self,
        connection: &Connection,
        order: &str,
        limit: Option<u32>,
        max: u32,
        decode: impl Fn(&Row<'_>) -> Result<T>,
    ) -> Result<(Vec<T>, bool)> {
        let limit = limit.unwrap_or(DEFAULT_HISTORY_PAGE);
        if !(1..=max).contains(&limit) {
            return Err(StorageError::InvalidInput("history page limit"));
        }
        let mut query = connection.prepare(&format!(
            "{} ORDER BY {order} LIMIT {}",
            self.sql,
            limit + 1
        ))?;
        let mut rows = query.query(params_from_iter(self.values))?;
        let mut page = Vec::new();
        while let Some(row) = rows.next()? {
            page.push(decode(row)?);
        }
        let more = page.len() > limit as usize;
        if more {
            page.pop();
        }
        Ok((page, more))
    }
}

impl Query {
    /// The one row of an aggregate query.
    fn one<T>(self, connection: &Connection, decode: impl Fn(&Row<'_>) -> Result<T>) -> Result<T> {
        let mut query = connection.prepare(&self.sql)?;
        let mut rows = query.query(params_from_iter(self.values))?;
        match rows.next()? {
            Some(row) => decode(row),
            None => Err(StorageError::InvalidSchema),
        }
    }
}
