use std::time::{SystemTime, UNIX_EPOCH};

use klauvie_core::{NotificationKind, NotificationPriority};
use klauvie_domain::{Activity, AgentState, SessionKey, SessionLifecycle, SessionMetadata};
use klauvie_storage::{
    HistoryPage, LastKnownSession, NotificationCursor, SessionCursor, StorageError,
    StoredNotification,
};

/// Signed milliseconds since 1970-01-01T00:00:00Z. Storage keeps microsecond precision.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UnixMillis(pub i64);

impl TryFrom<SystemTime> for UnixMillis {
    type Error = StorageError;

    fn try_from(time: SystemTime) -> Result<Self, Self::Error> {
        let nanos = match time.duration_since(UNIX_EPOCH) {
            Ok(duration) => duration.as_nanos() as i128,
            Err(error) => -(error.duration().as_nanos() as i128),
        };
        i64::try_from(nanos.div_euclid(1_000_000))
            .map(Self)
            .map_err(|_| StorageError::InvalidSchema)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionFreshness {
    LastKnown,
    LiveVerified,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionSummary {
    pub key: SessionKey,
    pub metadata: SessionMetadata,
    pub state: AgentState,
    pub lifecycle: SessionLifecycle,
    pub last_seen_at: UnixMillis,
    pub state_changed_at: Option<UnixMillis>,
    pub last_activity: Option<(Activity, UnixMillis)>,
    pub freshness: SessionFreshness,
}

/// A durable history entry. Only the separate live queue is eligible for popup or audio.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationSummary {
    pub receipt_order: i64,
    pub session: SessionKey,
    pub kind: NotificationKind,
    pub priority: NotificationPriority,
    pub created_at: UnixMillis,
    pub read_at: Option<UnixMillis>,
    pub dismissed_at: Option<UnixMillis>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSnapshot {
    pub revision: u64,
    pub sessions: HistoryPage<SessionSummary, SessionCursor>,
    pub notifications: HistoryPage<NotificationSummary, NotificationCursor>,
}

pub(crate) fn read_data(
    sessions: HistoryPage<LastKnownSession, SessionCursor>,
    notifications: HistoryPage<StoredNotification, NotificationCursor>,
    revision: u64,
    verified: impl Fn(&SessionKey) -> bool,
) -> klauvie_storage::Result<DataSnapshot> {
    let session_records = sessions
        .records
        .into_iter()
        .map(|saved| {
            let session = saved.session;
            let freshness = if verified(&session.key) {
                SessionFreshness::LiveVerified
            } else {
                SessionFreshness::LastKnown
            };
            Ok(SessionSummary {
                key: session.key,
                metadata: session.metadata,
                state: session.state,
                lifecycle: session.lifecycle,
                last_seen_at: session.last_seen_at.try_into()?,
                state_changed_at: millis(session.state_changed_at)?,
                last_activity: session
                    .last_activity
                    .map(|last| {
                        Ok::<_, StorageError>((last.activity, last.received_at.try_into()?))
                    })
                    .transpose()?,
                freshness,
            })
        })
        .collect::<klauvie_storage::Result<_>>()?;
    let notice_records = notifications
        .records
        .into_iter()
        .map(|notice| {
            Ok(NotificationSummary {
                receipt_order: notice.receipt_order,
                session: notice.session,
                kind: notice.kind,
                priority: notice.priority,
                created_at: notice.created_at.try_into()?,
                read_at: millis(notice.read_at)?,
                dismissed_at: millis(notice.dismissed_at)?,
            })
        })
        .collect::<klauvie_storage::Result<_>>()?;
    Ok(DataSnapshot {
        revision,
        sessions: HistoryPage {
            records: session_records,
            next: sessions.next,
        },
        notifications: HistoryPage {
            records: notice_records,
            next: notifications.next,
        },
    })
}

fn millis(time: Option<SystemTime>) -> klauvie_storage::Result<Option<UnixMillis>> {
    time.map(UnixMillis::try_from).transpose()
}
