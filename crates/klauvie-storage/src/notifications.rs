use std::time::SystemTime;

use klauvie_core::{NotificationKind, NotificationPriority};
use klauvie_domain::{AttentionContent, SessionId, SessionKey, WorkspaceId};
use rusqlite::{Row, params};

use crate::{
    Result, Storage, StorageError, WriteTransaction, notification_content,
    values::{optional_id, *},
};

pub(crate) const COLUMNS: &str = "receipt_order, provider, provider_session_id, kind, priority, created_utc, read_at_utc, dismissed_at_utc";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationView {
    History,
    Active,
}

/// Most receipts one `waiting_notifications` lookup can name.
pub const MAX_WAITING_LOOKUP: usize = 64;

/// A notification that is still stored, unread and not dismissed, with the workspace of its
/// session (null when the session has none). Used by the popup queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingNotification {
    pub receipt_order: i64,
    pub workspace: Option<WorkspaceId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredNotification {
    pub receipt_order: i64,
    pub session: SessionKey,
    pub kind: NotificationKind,
    pub priority: NotificationPriority,
    pub created_at: SystemTime,
    pub read_at: Option<SystemTime>,
    pub dismissed_at: Option<SystemTime>,
    /// The question or permission content, when the provider sent a supported one.
    pub content: Option<AttentionContent>,
}

impl Storage {
    pub fn pending_notification_count(&self) -> Result<u64> {
        let count: i64 = self.connection.query_row(
            "SELECT count(*) FROM notifications WHERE dismissed_at_utc IS NULL",
            [],
            |row| row.get(0),
        )?;
        u64::try_from(count).map_err(|_| StorageError::InvalidSchema)
    }

    /// Of `receipts`, those that are still stored, unread and not dismissed. A deleted, read
    /// or dismissed notification is left out, so a popup queue can drop it. Read-only; the
    /// receipts are bound as one JSON array so the SQL text never changes.
    pub fn waiting_notifications(&self, receipts: &[i64]) -> Result<Vec<WaitingNotification>> {
        if receipts.len() > MAX_WAITING_LOOKUP {
            return Err(StorageError::InvalidInput("waiting lookup size"));
        }
        let list: Vec<_> = receipts
            .iter()
            .filter(|receipt| **receipt > 0)
            .map(i64::to_string)
            .collect();
        let mut query = self.connection.prepare_cached(
            "SELECT n.receipt_order, s.workspace_id FROM notifications n
             LEFT JOIN sessions s
                ON s.provider = n.provider AND s.provider_session_id = n.provider_session_id
             WHERE n.receipt_order IN (SELECT value FROM json_each(?1))
               AND n.read_at_utc IS NULL AND n.dismissed_at_utc IS NULL
             ORDER BY n.receipt_order",
        )?;
        let mut rows = query.query([format!("[{}]", list.join(","))])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            result.push(WaitingNotification {
                receipt_order: row.get(0)?,
                workspace: optional_id(row, 1, WorkspaceId::new)?,
            });
        }
        Ok(result)
    }

    pub fn notification(&self, receipt_order: i64) -> Result<Option<StoredNotification>> {
        let mut query = self.connection.prepare(&format!(
            "SELECT {COLUMNS} FROM notifications WHERE receipt_order = ?1"
        ))?;
        let mut rows = query.query([cursor(Some(receipt_order))?])?;
        let mut record: Vec<_> = rows.next()?.map(decode).transpose()?.into_iter().collect();
        notification_content::attach(&self.connection, &mut record)?;
        Ok(record.pop())
    }

    /// Page by receipt order. Active includes read notifications until they are dismissed.
    pub fn notifications_after(
        &self,
        view: NotificationView,
        after: Option<i64>,
        limit: u32,
    ) -> Result<Vec<StoredNotification>> {
        let filter = match view {
            NotificationView::History => "",
            NotificationView::Active => "AND dismissed_at_utc IS NULL",
        };
        let mut query = self.connection.prepare(&format!(
            "SELECT {COLUMNS} FROM notifications WHERE receipt_order > ?1 {filter}
             ORDER BY receipt_order LIMIT ?2"
        ))?;
        let mut rows = query.query(params![cursor(after)?, page_size(limit)?])?;
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            result.push(decode(row)?);
        }
        notification_content::attach(&self.connection, &mut result)?;
        Ok(result)
    }
}

impl WriteTransaction<'_> {
    pub fn insert_notification(
        &self,
        receipt_order: i64,
        session: &SessionKey,
        kind: NotificationKind,
        created_at: SystemTime,
    ) -> Result<()> {
        let (kind, priority) = (encode_kind(kind), encode_priority(kind.priority()));
        // A `Stop` is a finish, or a question that its closing message asks.
        let inserted = self.connection.execute(
            "INSERT INTO notifications (receipt_order, provider, provider_session_id, kind, priority, created_utc)
             SELECT receipt_order, provider, provider_session_id, ?4, ?5, ?6 FROM session_events
             WHERE receipt_order = ?1 AND provider = ?2 AND provider_session_id = ?3 AND evidence = 1
                AND ((kind = 1 AND ?4 IN (0, 1)) OR (kind = 3 AND attention = ?4))",
            params![cursor(Some(receipt_order))?, provider(session.provider), session.session_id.as_str(),
                kind, priority, to_utc(created_at)?],
        )?;
        if inserted != 1 {
            return Err(StorageError::InvalidInput("notification event association"));
        }
        Ok(())
    }

    /// Records the first read time. Repeated updates are idempotent.
    pub fn mark_notification_read(&self, receipt_order: i64, at: SystemTime) -> Result<bool> {
        Ok(self.connection.execute(
            "UPDATE notifications SET read_at_utc = ?2 WHERE receipt_order = ?1 AND read_at_utc IS NULL",
            params![cursor(Some(receipt_order))?, to_utc(at)?],
        )? == 1)
    }

    /// Records the first dismissal independently of read status.
    pub fn dismiss_notification(&self, receipt_order: i64, at: SystemTime) -> Result<bool> {
        Ok(self.connection.execute(
            "UPDATE notifications SET dismissed_at_utc = ?2
             WHERE receipt_order = ?1 AND dismissed_at_utc IS NULL",
            params![cursor(Some(receipt_order))?, to_utc(at)?],
        )? == 1)
    }
}

pub(crate) fn encode_kind(kind: NotificationKind) -> i64 {
    match kind {
        NotificationKind::ReadyToReview => 0,
        NotificationKind::NeedsAttention(detail) => attention(detail),
    }
}

pub(crate) fn encode_priority(priority: NotificationPriority) -> i64 {
    match priority {
        NotificationPriority::P1 => 1,
        NotificationPriority::P2 => 2,
    }
}

/// Decodes the notification row only; callers load content with `notification_content::attach`.
pub(crate) fn decode(row: &Row<'_>) -> Result<StoredNotification> {
    let kind = match row.get::<_, i64>(3)? {
        0 => NotificationKind::ReadyToReview,
        kind => NotificationKind::NeedsAttention(decode_attention(kind)?),
    };
    let priority = match (row.get::<_, i64>(4)?, kind.priority()) {
        (1, NotificationPriority::P1) => NotificationPriority::P1,
        (2, NotificationPriority::P2) => NotificationPriority::P2,
        _ => return Err(StorageError::InvalidSchema),
    };
    Ok(StoredNotification {
        receipt_order: row.get(0)?,
        session: SessionKey {
            provider: decode_provider(row.get(1)?)?,
            session_id: required_id(row, 2, SessionId::new)?,
        },
        kind,
        priority,
        created_at: from_utc(row.get(5)?)?,
        read_at: row.get::<_, Option<i64>>(6)?.map(from_utc).transpose()?,
        dismissed_at: row.get::<_, Option<i64>>(7)?.map(from_utc).transpose()?,
        content: None,
    })
}
