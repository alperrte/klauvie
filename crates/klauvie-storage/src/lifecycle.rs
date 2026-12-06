use std::time::{Duration, SystemTime};

use klauvie_domain::{SessionId, SessionKey};
use rusqlite::{Connection, params};

use crate::{
    Result, Storage, StorageError, backups, settings,
    values::{decode_provider, required_id, to_utc},
};

pub const CLEANUP_CHUNK: u32 = 64;
const SECONDS_PER_DAY: u64 = 24 * 60 * 60;
const EXPIRABLE_EVENT: &str =
    "e.received_utc <= ?1 AND NOT EXISTS (
        SELECT 1 FROM notifications n WHERE n.receipt_order = e.receipt_order AND n.dismissed_at_utc IS NULL
    )";
const EXPIRABLE_SESSION: &str = "s.last_seen_utc <= ?1
     AND NOT EXISTS (SELECT 1 FROM session_events e
         WHERE e.provider = s.provider AND e.provider_session_id = s.provider_session_id)
     AND NOT EXISTS (SELECT 1 FROM notifications n
         WHERE n.provider = s.provider AND n.provider_session_id = s.provider_session_id)";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivityClear {
    through: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CleanupStep {
    pub removed_events: Vec<i64>,
    pub removed_sessions: Vec<SessionKey>,
    /// A full chunk may have left another chunk ready.
    pub more: bool,
}

impl Storage {
    /// Ages rows by local UTC receipt time. Events at the cutoff have expired.
    pub fn retention_step(&mut self, now: SystemTime, limit: u32) -> Result<CleanupStep> {
        validate_chunk(limit)?;
        self.transaction(|tx| {
            let cutoff = cutoff(tx.connection, now)?;
            let events = delete_events(
                tx.connection,
                EXPIRABLE_EVENT,
                "e.received_utc, e.receipt_order",
                cutoff,
                limit,
            )?;
            let available = limit - events.len() as u32;
            let mut sessions = Vec::new();
            if available > 0 {
                let sql = format!(
                    "DELETE FROM sessions WHERE id IN (
                        SELECT s.id FROM sessions s WHERE {EXPIRABLE_SESSION}
                        ORDER BY s.last_seen_utc, s.id LIMIT ?2
                     ) RETURNING provider, provider_session_id"
                );
                let mut statement = tx.connection.prepare(&sql)?;
                let mut rows = statement.query(params![cutoff, available])?;
                while let Some(row) = rows.next()? {
                    sessions.push(SessionKey {
                        provider: decode_provider(row.get(0)?)?,
                        session_id: required_id(row, 1, SessionId::new)?,
                    });
                }
            }
            if !events.is_empty() || !sessions.is_empty() {
                tx.lock_lifecycle()?;
                backups::purge_routine(tx.directory)?;
            }
            let more = events.len() + sessions.len() == limit as usize;
            Ok(CleanupStep {
                removed_events: events,
                removed_sessions: sessions,
                more,
            })
        })
    }

    pub fn begin_clear_activity(&self) -> Result<ActivityClear> {
        let through = self.connection.query_row(
            "SELECT coalesce(max(receipt_order), 0) FROM session_events",
            [],
            |row| row.get(0),
        )?;
        Ok(ActivityClear { through })
    }

    /// Clears activity up to the captured boundary. Keeps every notification and session summary.
    pub fn clear_activity_step(&mut self, clear: ActivityClear, limit: u32) -> Result<CleanupStep> {
        validate_chunk(limit)?;
        self.transaction(|tx| {
            tx.lock_lifecycle()?;
            backups::purge_routine(tx.directory)?;
            let removed_events = delete_events(
                tx.connection,
                "e.receipt_order <= ?1 AND NOT EXISTS (
                    SELECT 1 FROM notifications n WHERE n.receipt_order = e.receipt_order
                )",
                "e.receipt_order",
                clear.through,
                limit,
            )?;
            let more = removed_events.len() == limit as usize;
            Ok(CleanupStep {
                removed_events,
                removed_sessions: Vec::new(),
                more,
            })
        })
    }
}

const fn validate_chunk(limit: u32) -> Result<()> {
    if limit == 0 || limit > CLEANUP_CHUNK {
        return Err(StorageError::InvalidInput("cleanup chunk"));
    }
    Ok(())
}

fn cutoff(connection: &Connection, now: SystemTime) -> Result<i64> {
    let seconds = u64::from(settings::read(connection)?.days()) * SECONDS_PER_DAY;
    let cutoff = now
        .checked_sub(Duration::from_secs(seconds))
        .ok_or(StorageError::InvalidInput("retention timestamp"))?;
    to_utc(cutoff)
}

pub(crate) fn has_expired_data(connection: &Connection, now: SystemTime) -> Result<bool> {
    let cutoff = cutoff(connection, now)?;
    let sql = format!(
        "SELECT EXISTS (SELECT 1 FROM session_events e WHERE {EXPIRABLE_EVENT})
            OR EXISTS (SELECT 1 FROM sessions s WHERE {EXPIRABLE_SESSION})"
    );
    Ok(connection.query_row(&sql, [cutoff], |row| row.get(0))?)
}

fn delete_events(
    connection: &Connection,
    predicate: &str,
    order: &str,
    bound: i64,
    limit: u32,
) -> Result<Vec<i64>> {
    let sql = format!(
        "DELETE FROM session_events WHERE receipt_order IN (
            SELECT e.receipt_order FROM session_events e WHERE {predicate}
            ORDER BY {order} LIMIT ?2
         ) RETURNING receipt_order"
    );
    let mut statement = connection.prepare(&sql)?;
    Ok(statement
        .query_map(params![bound, limit], |row| row.get(0))?
        .collect::<rusqlite::Result<_>>()?)
}
