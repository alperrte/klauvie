//! Notification centre (KL-011): the whole notification history, newest first, with filters,
//! a bounded window, true totals and bulk changes.
//!
//! Three states stay independent: a notification can be read, dismissed or deleted.
//! - read and dismissed only set a timestamp;
//! - deleting removes the row, and `ON DELETE CASCADE` removes its content (migration 006).
//!   Routine backups are purged with it, so the deleted text does not outlive it there.
//!
//! Nothing here touches sessions, events, attention turns, panel trust or any setting.
//! Every filter value is bound; the SQL text comes only from fixed clauses of this module.

use std::{collections::BTreeSet, time::SystemTime};

use klauvie_domain::WorkspaceId;
use rusqlite::{Connection, Row, types::Value};

use super::{DismissalFilter, NotificationHistoryFilter, Query, ReadFilter, max};
use crate::{
    Result, Storage, StorageError, StoredNotification, WriteTransaction, backups,
    notification_content, notifications,
    values::{optional_id, to_utc},
};

/// Largest number of notifications one centre read returns.
pub const MAX_CENTER_WINDOW: u32 = 500;
/// Most notifications one bulk change touches in one transaction.
pub const BULK_CHUNK: u32 = 500;
/// Most receipts a bulk change can name.
pub const MAX_BULK_RECEIPTS: usize = 500;
/// Longest search text, in characters.
pub const MAX_SEARCH_CHARS: usize = 64;
/// Most workspaces one project filter or project search can name, and most projects listed.
pub const MAX_CENTER_PROJECTS: usize = 200;

/// Search over the stored question and permission content and over project names.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CenterSearch {
    /// Matched case-insensitively (ASCII letters) anywhere in the stored content text.
    pub text: String,
    /// Workspaces whose project name matched the text. The caller derives names; storage
    /// only knows workspace ids.
    pub projects: Vec<WorkspaceId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CenterFilter {
    /// Provider, date range, kind, priority and the read and dismissal states.
    pub filter: NotificationHistoryFilter,
    /// Only notifications of sessions in one of these workspaces. `Some(vec![])` matches nothing.
    pub workspaces: Option<Vec<WorkspaceId>>,
    pub search: Option<CenterSearch>,
    /// Highest receipt considered. A read fills it in; a bulk change on a filter requires it.
    pub through: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CenterRecord {
    pub notification: StoredNotification,
    /// Workspace of the notification's session, as the session snapshot stores it.
    pub workspace: Option<WorkspaceId>,
}

/// Counts by state. A dismissed notification counts as dismissed whether or not it was read.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct StatusCounts {
    pub unread: u64,
    pub read: u64,
    pub dismissed: u64,
}

impl StatusCounts {
    pub fn all(self) -> u64 {
        self.unread + self.read + self.dismissed
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CenterPage {
    pub records: Vec<CenterRecord>,
    /// Notifications matching every filter, loaded or not.
    pub total: u64,
    pub more: bool,
    /// The highest receipt this page considered.
    pub through: i64,
    /// States under every filter except the read and dismissal ones.
    pub counts: StatusCounts,
    /// States of the whole history up to `through`, whatever the filters.
    pub totals: StatusCounts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectCount {
    pub workspace: WorkspaceId,
    pub notifications: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BulkAction {
    /// Sets the first read time. Already read notifications stay as they are.
    MarkRead(SystemTime),
    MarkUnread,
    /// Sets the first dismissal time. Read state is not touched.
    Dismiss(SystemTime),
    /// Removes the notification and its content. Cannot be undone.
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BulkTarget {
    /// Exactly these receipts. Unknown ones are skipped.
    Receipts(Vec<i64>),
    /// Everything that matches, up to `filter.through`.
    Matching(CenterFilter),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BulkOutcome {
    /// Notifications this call changed.
    pub affected: u64,
    /// A filter matched more than one chunk: call again with the same target.
    pub more: bool,
    /// Receipts this call deleted.
    pub removed: Vec<i64>,
}

const PAGE_COLUMNS: &str = "receipt_order, provider, provider_session_id, kind, priority, created_utc, read_at_utc, dismissed_at_utc,
    (SELECT s.workspace_id FROM sessions s
      WHERE s.provider = row.provider AND s.provider_session_id = row.provider_session_id)";

const COUNT_COLUMNS: &str = "count(*),
    coalesce(sum(dismissed_at_utc IS NULL AND read_at_utc IS NULL), 0),
    coalesce(sum(dismissed_at_utc IS NULL AND read_at_utc IS NOT NULL), 0),
    coalesce(sum(dismissed_at_utc IS NOT NULL), 0)";

const SESSION_IN_WORKSPACES: &str = "EXISTS (SELECT 1 FROM sessions s
    WHERE s.provider = row.provider AND s.provider_session_id = row.provider_session_id
    AND s.workspace_id IN";

impl Storage {
    /// One consistent read of a window of the centre, its totals and its counts.
    pub fn notification_center(&self, filter: &CenterFilter, window: u32) -> Result<CenterPage> {
        if !(1..=MAX_CENTER_WINDOW).contains(&window) {
            return Err(StorageError::InvalidInput("centre window"));
        }
        self.read_consistent(|storage| storage.center_page(filter, window))
    }

    fn center_page(&self, filter: &CenterFilter, window: u32) -> Result<CenterPage> {
        let through = match filter.through {
            Some(through) => through,
            None => max(
                &self.connection,
                "SELECT coalesce(max(receipt_order), 0) FROM notifications",
            )?,
        };
        let bounded = CenterFilter {
            through: Some(through),
            ..filter.clone()
        };
        let mut query = Query::new(PAGE_COLUMNS, "notifications");
        apply(&mut query, &bounded, true)?;
        let (mut records, more) = query.read_up_to(
            &self.connection,
            "receipt_order DESC",
            Some(window),
            MAX_CENTER_WINDOW,
            decode,
        )?;
        let mut stored: Vec<_> = records
            .iter()
            .map(|record| record.notification.clone())
            .collect();
        notification_content::attach(&self.connection, &mut stored)?;
        for (record, with_content) in records.iter_mut().zip(stored) {
            record.notification = with_content;
        }
        let total = counts(&self.connection, &bounded, true)?.all();
        Ok(CenterPage {
            records,
            total,
            more,
            through,
            counts: counts(&self.connection, &bounded, false)?,
            totals: counts(
                &self.connection,
                &CenterFilter {
                    through: Some(through),
                    ..CenterFilter::default()
                },
                false,
            )?,
        })
    }

    /// Workspaces of sessions that have notifications, most recently active first.
    pub fn notification_projects(&self) -> Result<Vec<ProjectCount>> {
        let mut query = self.connection.prepare(&format!(
            "SELECT s.workspace_id, count(*) FROM notifications n
             JOIN sessions s ON s.provider = n.provider AND s.provider_session_id = n.provider_session_id
             WHERE s.workspace_id IS NOT NULL
             GROUP BY s.workspace_id ORDER BY max(n.receipt_order) DESC LIMIT {MAX_CENTER_PROJECTS}"
        ))?;
        let mut rows = query.query([])?;
        let mut projects = Vec::new();
        while let Some(row) = rows.next()? {
            let Some(workspace) = optional_id(row, 0, WorkspaceId::new)? else {
                continue;
            };
            let count: i64 = row.get(1)?;
            projects.push(ProjectCount {
                workspace,
                notifications: u64::try_from(count).map_err(|_| StorageError::InvalidSchema)?,
            });
        }
        Ok(projects)
    }
}

impl WriteTransaction<'_> {
    /// Applies one action to at most `limit` notifications in this transaction. Unknown and
    /// already changed notifications are skipped, so a repeated or stale request changes
    /// nothing twice.
    ///
    /// Only the `notifications` table changes, plus the content rows its cascade removes.
    pub fn change_notifications(
        &self,
        action: BulkAction,
        target: &BulkTarget,
        limit: u32,
    ) -> Result<BulkOutcome> {
        if !(1..=BULK_CHUNK).contains(&limit) {
            return Err(StorageError::InvalidInput("bulk limit"));
        }
        let (receipts, more) = match target {
            BulkTarget::Receipts(receipts) => (validated_receipts(receipts)?, false),
            BulkTarget::Matching(filter) => self.matching_receipts(action, filter, limit)?,
        };
        let sql = match action {
            BulkAction::MarkRead(_) => {
                "UPDATE notifications SET read_at_utc = ?2
                 WHERE receipt_order = ?1 AND read_at_utc IS NULL"
            }
            BulkAction::MarkUnread => {
                "UPDATE notifications SET read_at_utc = NULL
                 WHERE receipt_order = ?1 AND read_at_utc IS NOT NULL"
            }
            BulkAction::Dismiss(_) => {
                "UPDATE notifications SET dismissed_at_utc = ?2
                 WHERE receipt_order = ?1 AND dismissed_at_utc IS NULL"
            }
            BulkAction::Delete => "DELETE FROM notifications WHERE receipt_order = ?1",
        };
        let at = match action {
            BulkAction::MarkRead(at) | BulkAction::Dismiss(at) => Some(to_utc(at)?),
            BulkAction::MarkUnread | BulkAction::Delete => None,
        };
        let mut statement = self.connection.prepare_cached(sql)?;
        let mut outcome = BulkOutcome {
            more,
            ..BulkOutcome::default()
        };
        for receipt in receipts {
            let changed = match at {
                Some(at) => statement.execute(rusqlite::params![receipt, at])?,
                None => statement.execute([receipt])?,
            };
            if changed == 1 {
                outcome.affected += 1;
                if action == BulkAction::Delete {
                    outcome.removed.push(receipt);
                }
            }
        }
        if !outcome.removed.is_empty() {
            self.lock_lifecycle()?;
            backups::purge_routine(self.directory)?;
        }
        Ok(outcome)
    }

    /// The oldest matching notifications that the action would still change.
    fn matching_receipts(
        &self,
        action: BulkAction,
        filter: &CenterFilter,
        limit: u32,
    ) -> Result<(Vec<i64>, bool)> {
        if filter.through.is_none() {
            // Without a bound, notifications that arrive after the user looked would be hit too.
            return Err(StorageError::InvalidInput("bulk upper bound"));
        }
        let mut query = Query::new("receipt_order", "notifications");
        apply(&mut query, filter, true)?;
        match action {
            BulkAction::MarkRead(_) => query.and("read_at_utc IS NULL", []),
            BulkAction::MarkUnread => query.and("read_at_utc IS NOT NULL", []),
            BulkAction::Dismiss(_) => query.and("dismissed_at_utc IS NULL", []),
            BulkAction::Delete => {}
        }
        query.read_up_to(
            self.connection,
            "receipt_order ASC",
            Some(limit),
            BULK_CHUNK,
            |row| Ok(row.get::<_, i64>(0)?),
        )
    }
}

fn validated_receipts(receipts: &[i64]) -> Result<Vec<i64>> {
    if receipts.len() > MAX_BULK_RECEIPTS || receipts.iter().any(|receipt| *receipt <= 0) {
        return Err(StorageError::InvalidInput("bulk receipts"));
    }
    Ok(receipts
        .iter()
        .copied()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect())
}

fn decode(row: &Row<'_>) -> Result<CenterRecord> {
    Ok(CenterRecord {
        notification: notifications::decode(row)?,
        workspace: optional_id(row, 8, WorkspaceId::new)?,
    })
}

/// States of the matching notifications. `with_status` adds the read and dismissal filters.
fn counts(
    connection: &Connection,
    filter: &CenterFilter,
    with_status: bool,
) -> Result<StatusCounts> {
    let mut query = Query::new(COUNT_COLUMNS, "notifications");
    apply(&mut query, filter, with_status)?;
    let [unread, read, dismissed] = query.one(connection, |row| {
        Ok([row.get::<_, i64>(1)?, row.get(2)?, row.get(3)?])
    })?;
    let convert = |value: i64| u64::try_from(value).map_err(|_| StorageError::InvalidSchema);
    Ok(StatusCounts {
        unread: convert(unread)?,
        read: convert(read)?,
        dismissed: convert(dismissed)?,
    })
}

/// Adds every clause of `filter`. The read and dismissal clauses only when `with_status`.
fn apply(query: &mut Query, filter: &CenterFilter, with_status: bool) -> Result<()> {
    let base = &filter.filter;
    query.common(&base.history, "created_utc", false)?;
    if let Some(through) = filter.through {
        query.and("receipt_order <= ?", [through.into()]);
    }
    if let Some(kind) = base.kind {
        query.and("kind = ?", [notifications::encode_kind(kind).into()]);
    }
    if let Some(priority) = base.priority {
        query.and(
            "priority = ?",
            [notifications::encode_priority(priority).into()],
        );
    }
    if let Some(workspaces) = &filter.workspaces {
        let (sql, values) = workspace_sql(workspaces)?;
        query.and(&sql, values);
    }
    if let Some(search) = &filter.search {
        search_clause(query, search)?;
    }
    if with_status {
        match base.read {
            ReadFilter::All => {}
            ReadFilter::Read => query.and("read_at_utc IS NOT NULL", []),
            ReadFilter::Unread => query.and("read_at_utc IS NULL", []),
            ReadFilter::ReadOrDismissed => query.and(super::READ_OR_DISMISSED, []),
        }
        match base.dismissal {
            DismissalFilter::All => {}
            DismissalFilter::Active => query.and("dismissed_at_utc IS NULL", []),
            DismissalFilter::Dismissed => query.and("dismissed_at_utc IS NOT NULL", []),
        }
    }
    Ok(())
}

fn workspace_sql(workspaces: &[WorkspaceId]) -> Result<(String, Vec<Value>)> {
    if workspaces.len() > MAX_CENTER_PROJECTS {
        return Err(StorageError::InvalidInput("project filter"));
    }
    if workspaces.is_empty() {
        return Ok(("0 = 1".to_owned(), Vec::new()));
    }
    let marks = vec!["?"; workspaces.len()].join(", ");
    Ok((
        format!("{SESSION_IN_WORKSPACES} ({marks})) "),
        workspaces
            .iter()
            .map(|workspace| workspace.as_str().to_owned().into())
            .collect(),
    ))
}

fn search_clause(query: &mut Query, search: &CenterSearch) -> Result<()> {
    let text = search.text.trim();
    if text.is_empty() || text.chars().count() > MAX_SEARCH_CHARS {
        return Err(StorageError::InvalidInput("search text"));
    }
    let pattern: Value = format!("%{}%", escape_like(text)).into();
    // One LIKE per stored text column: every one carries the same bound pattern.
    let like = |column: &str| format!("{column} LIKE ? ESCAPE '\\'");
    let content = ["c.tool", "c.target", "c.program", "c.detail"]
        .map(like)
        .join(" OR ");
    let questions = ["q.header", "q.text"].map(like).join(" OR ");
    let options = ["o.label", "o.description"].map(like).join(" OR ");
    let mut clauses = vec![
        format!(
            "EXISTS (SELECT 1 FROM notification_content c
              WHERE c.receipt_order = row.receipt_order AND ({content}))"
        ),
        format!(
            "EXISTS (SELECT 1 FROM notification_questions q
              WHERE q.receipt_order = row.receipt_order AND ({questions}))"
        ),
        format!(
            "EXISTS (SELECT 1 FROM notification_question_options o
              WHERE o.receipt_order = row.receipt_order AND ({options}))"
        ),
    ];
    let mut values: Vec<Value> = std::iter::repeat_n(pattern, 8).collect();
    if !search.projects.is_empty() {
        let (sql, project_values) = workspace_sql(&search.projects)?;
        clauses.push(sql);
        values.extend(project_values);
    }
    query.and(&format!("({})", clauses.join(" OR ")), values);
    Ok(())
}

/// Makes `%`, `_` and the escape character itself match literally.
fn escape_like(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for character in text.chars() {
        if matches!(character, '\\' | '%' | '_') {
            escaped.push('\\');
        }
        escaped.push(character);
    }
    escaped
}
