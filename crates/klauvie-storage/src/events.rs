use std::time::SystemTime;

use klauvie_core::SignalEvidence;
use klauvie_domain::{
    Activity, ActivityCategory, EventIdentity, EventKind, NormalizedEvent, Provider,
    ProviderEventId, SessionId, SessionKey,
};
use rusqlite::{OptionalExtension, Row, params};

use crate::{Result, Storage, StorageError, WriteTransaction, values::*};

pub(crate) const COLUMNS: &str =
    "receipt_order, provider, provider_session_id, kind, attention, activity_category, evidence,
     received_utc, trusted_occurred_utc, trusted_provider_event_id, trusted_sequence";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventInsert {
    Inserted(i64),
    Duplicate(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredEvent {
    pub receipt_order: i64,
    pub provider: Provider,
    pub session_id: Option<SessionId>,
    pub kind: EventKind,
    pub evidence: SignalEvidence,
    pub received_at: SystemTime,
    pub trusted_occurred_at: Option<SystemTime>,
    pub trusted_provider_event_id: Option<ProviderEventId>,
    pub trusted_sequence: Option<u64>,
}

impl Storage {
    pub fn event(&self, receipt_order: i64) -> Result<Option<StoredEvent>> {
        let mut query = self.connection.prepare(&format!(
            "SELECT {COLUMNS} FROM session_events WHERE receipt_order = ?1"
        ))?;
        let mut rows = query.query([cursor(Some(receipt_order))?])?;
        rows.next()?.map(decode).transpose()
    }

    pub fn events_after(
        &self,
        session: Option<&SessionKey>,
        after: Option<i64>,
        limit: u32,
    ) -> Result<Vec<StoredEvent>> {
        let order = cursor(after)?;
        let limit = page_size(limit)?;
        let mut query = self.connection.prepare(&match session {
            Some(_) => format!(
                "SELECT {COLUMNS} FROM session_events
                 WHERE receipt_order > ?1 AND provider = ?3 AND provider_session_id = ?4
                 ORDER BY receipt_order LIMIT ?2"
            ),
            None => format!(
                "SELECT {COLUMNS} FROM session_events WHERE receipt_order > ?1
                 ORDER BY receipt_order LIMIT ?2"
            ),
        })?;
        let mut rows = match session {
            Some(key) => query.query(params![
                order,
                limit,
                provider(key.provider),
                key.session_id.as_str()
            ])?,
            None => query.query(params![order, limit])?,
        };
        let mut result = Vec::new();
        while let Some(row) = rows.next()? {
            result.push(decode(row)?);
        }
        Ok(result)
    }
}

impl WriteTransaction<'_> {
    /// Associated events may be inserted before their session summary in this transaction.
    /// On Duplicate, callers can skip updating the summary and creating a notification.
    pub fn insert_event(
        &self,
        event: &NormalizedEvent,
        evidence: SignalEvidence,
    ) -> Result<EventInsert> {
        let session = event.session_id.as_ref().map(SessionId::as_str);
        let trusted_id = match &event.identity {
            EventIdentity::TrustedProvider(id) => Some(id.as_str()),
            EventIdentity::Missing | EventIdentity::Local(_) => None,
        };
        let sequence = event
            .trusted_sequence
            .map(i64::try_from)
            .transpose()
            .map_err(|_| StorageError::InvalidInput("provider sequence"))?;
        if sequence.is_some() && session.is_none() {
            return Err(StorageError::InvalidInput(
                "provider sequence without session",
            ));
        }
        let provider = provider(event.provider);
        if let Some(trusted_id) = trusted_id
            && let Some(existing) = self
                .connection
                .query_row(
                    "SELECT receipt_order FROM session_events WHERE provider = ?1
                 AND provider_session_id IS ?2 AND trusted_provider_event_id = ?3",
                    params![provider, session, trusted_id],
                    |row| row.get(0),
                )
                .optional()?
        {
            return Ok(EventInsert::Duplicate(existing));
        }

        let (kind, detail, activity) = encode_kind(event.kind);
        let order = self.connection.query_row(
            "INSERT INTO session_events (provider, provider_session_id, kind, attention,
                activity_category, evidence, received_utc, trusted_occurred_utc,
                trusted_provider_event_id, trusted_sequence)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10) RETURNING receipt_order",
            params![
                provider,
                session,
                kind,
                detail,
                activity,
                i64::from(evidence == SignalEvidence::LiveVerified),
                to_utc(event.received_at)?,
                event.trusted_occurred_at.map(to_utc).transpose()?,
                trusted_id,
                sequence,
            ],
            |row| row.get(0),
        )?;
        Ok(EventInsert::Inserted(order))
    }
}

pub(crate) fn encode_kind(kind: EventKind) -> (i64, Option<i64>, Option<i64>) {
    match kind {
        // The audit log has no code of its own for an interrupt: its CHECK predates it, and
        // rebuilding the table would also rebuild every notification that references it.
        // Events are never replayed, so the row reads back as unclassified; the session's own
        // state already holds the interrupt's effect.
        EventKind::Unknown | EventKind::Interrupted => (0, None, None),
        EventKind::Stop => (1, None, None),
        EventKind::Activity(item) => (2, None, Some(category(item.category))),
        // The log's CHECK has no code for an answer either. It is the completed question tool, so
        // it reads back as that tool activity.
        EventKind::QuestionAnswered => (2, None, Some(category(ActivityCategory::ToolActivity))),
        EventKind::Attention(kind) => (3, Some(attention(kind)), None),
        EventKind::SessionStart => (4, None, None),
        EventKind::SessionEnd => (5, None, None),
        EventKind::SessionResume => (6, None, None),
        EventKind::PermissionRequest => (7, None, None),
        EventKind::UserInputRequested => (8, None, None),
        EventKind::RateLimited => (9, None, None),
    }
}

pub(crate) fn decode(row: &Row<'_>) -> Result<StoredEvent> {
    let kind = match row.get::<_, i64>(3)? {
        0 => EventKind::Unknown,
        1 => EventKind::Stop,
        2 => EventKind::Activity(Activity {
            category: decode_category(row.get(5)?)?,
            tool_name: None,
        }),
        3 => EventKind::Attention(decode_attention(row.get(4)?)?),
        4 => EventKind::SessionStart,
        5 => EventKind::SessionEnd,
        6 => EventKind::SessionResume,
        7 => EventKind::PermissionRequest,
        8 => EventKind::UserInputRequested,
        9 => EventKind::RateLimited,
        _ => return Err(StorageError::InvalidSchema),
    };
    let evidence = match row.get::<_, i64>(6)? {
        0 => SignalEvidence::ObservedOnly,
        1 => SignalEvidence::LiveVerified,
        _ => return Err(StorageError::InvalidSchema),
    };
    Ok(StoredEvent {
        receipt_order: row.get(0)?,
        provider: decode_provider(row.get(1)?)?,
        session_id: optional_id(row, 2, SessionId::new)?,
        kind,
        evidence,
        received_at: from_utc(row.get(7)?)?,
        trusted_occurred_at: row.get::<_, Option<i64>>(8)?.map(from_utc).transpose()?,
        trusted_provider_event_id: optional_id(row, 9, ProviderEventId::new)?,
        trusted_sequence: row
            .get::<_, Option<i64>>(10)?
            .map(u64::try_from)
            .transpose()
            .map_err(|_| StorageError::InvalidSchema)?,
    })
}
