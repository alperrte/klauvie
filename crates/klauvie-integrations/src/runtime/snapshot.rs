use std::time::{SystemTime, UNIX_EPOCH};

use klauvie_core::{NotificationKind, NotificationPriority};
use klauvie_domain::{
    Activity, AgentState, AttentionContent, Provider, RunningAgent, SessionKey, SessionLabel,
    SessionLifecycle, SessionMetadata, WorkspaceId,
};
use klauvie_storage::{
    CenterPage, DashboardOverview, HistoryPage, LastKnownSession, NotificationCount,
    NotificationCursor, OverviewSection, Sections, SessionCount, SessionCursor,
    SessionNotifications, StatusCounts, StorageError, StoredNotification,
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
    /// Subagents and other background agents the provider still reports in flight.
    pub agents: Vec<RunningAgent>,
    /// Other background work, such as a build, ran at the last Stop and may still be waited for.
    pub awaits_tasks: bool,
    /// The stable per-project number and the user's own name, never a provider title.
    pub label: SessionLabel,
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
    /// What the question or permission request asked, when the provider sent it.
    pub content: Option<AttentionContent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataSnapshot {
    pub revision: u64,
    pub sessions: HistoryPage<SessionSummary, SessionCursor>,
    pub notifications: HistoryPage<NotificationSummary, NotificationCursor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewEntry {
    pub session: SessionSummary,
    /// Notifications of this session that are neither read nor dismissed.
    pub unread_notifications: u32,
    /// Notifications of this session that are not dismissed.
    pub active_notifications: u32,
}

/// The first sessions of one dashboard section and how many the section holds in all.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OverviewGroup {
    pub entries: Vec<OverviewEntry>,
    pub total: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionTally {
    pub provider: Provider,
    pub state: AgentState,
    pub lifecycle: SessionLifecycle,
    pub freshness: SessionFreshness,
    pub count: u64,
}

/// Everything the dashboard needs, read in one transaction at one revision. Each overview
/// replaces the previous one: callers never merge two overviews. A larger window reads more of
/// a section from its start, so no session is skipped while data changes between reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OverviewSnapshot {
    pub revision: u64,
    pub provider: Option<Provider>,
    /// Sessions of the requested provider, split by `DashboardSection::of`.
    pub sections: Sections<OverviewGroup>,
    /// Every stored session, whatever the provider filter.
    pub session_counts: Vec<SessionTally>,
    /// Every stored notification, whatever the notification filter.
    pub notification_counts: Vec<NotificationCount>,
    /// Notifications of the requested provider that can be a note on Vie's desk, in its order.
    pub desk: Vec<NotificationSummary>,
    /// More of them exist than `desk` holds.
    pub more_desk: bool,
}

/// The notifications of one session, read in one transaction at one revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionNotificationsSnapshot {
    pub revision: u64,
    /// None when the session is no longer stored.
    pub session: Option<SessionSummary>,
    /// Not dismissed: P1 first, then newest first.
    pub active: Vec<NotificationSummary>,
    pub active_total: u64,
    /// Not dismissed and not read.
    pub unread_total: u64,
    /// Dismissed: newest first.
    pub dismissed: Vec<NotificationSummary>,
    pub dismissed_total: u64,
}

/// One notification of the centre with the workspace of its session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CenterEntry {
    pub notification: NotificationSummary,
    pub workspace: Option<WorkspaceId>,
}

/// A window of the notification centre, newest first, read in one transaction at one revision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CenterSnapshot {
    pub revision: u64,
    pub entries: Vec<CenterEntry>,
    /// Notifications that match every filter, loaded or not.
    pub total: u64,
    pub more: bool,
    /// The highest receipt this read considered. Bulk changes on a filter stop here.
    pub through: i64,
    /// States under every filter except the read and dismissal ones.
    pub counts: StatusCounts,
    /// States of the whole history.
    pub totals: StatusCounts,
}

pub(crate) fn read_center(
    page: CenterPage,
    revision: u64,
) -> klauvie_storage::Result<CenterSnapshot> {
    let entries = page
        .records
        .into_iter()
        .map(|record| {
            Ok(CenterEntry {
                notification: notice(record.notification)?,
                workspace: record.workspace,
            })
        })
        .collect::<klauvie_storage::Result<_>>()?;
    Ok(CenterSnapshot {
        revision,
        entries,
        total: page.total,
        more: page.more,
        through: page.through,
        counts: page.counts,
        totals: page.totals,
    })
}

pub(crate) fn read_overview(
    data: DashboardOverview,
    revision: u64,
    provider: Option<Provider>,
) -> klauvie_storage::Result<OverviewSnapshot> {
    let group = |_, section: OverviewSection| {
        let entries = section
            .sessions
            .into_iter()
            .map(|entry| {
                Ok(OverviewEntry {
                    session: summary(entry.record, entry.live)?,
                    unread_notifications: entry.unread,
                    active_notifications: entry.active,
                })
            })
            .collect::<klauvie_storage::Result<_>>()?;
        Ok::<_, StorageError>(OverviewGroup {
            entries,
            total: section.total,
        })
    };
    Ok(OverviewSnapshot {
        revision,
        provider,
        sections: data.sections.try_map(group)?,
        session_counts: data.sessions.into_iter().map(tally).collect(),
        notification_counts: data.notification_counts,
        desk: data
            .desk
            .records
            .into_iter()
            .map(notice)
            .collect::<klauvie_storage::Result<_>>()?,
        more_desk: data.desk.more,
    })
}

pub(crate) fn read_session_notifications(
    data: SessionNotifications,
    revision: u64,
    live: bool,
) -> klauvie_storage::Result<SessionNotificationsSnapshot> {
    let list = |records: Vec<StoredNotification>| {
        records
            .into_iter()
            .map(notice)
            .collect::<klauvie_storage::Result<Vec<_>>>()
    };
    Ok(SessionNotificationsSnapshot {
        revision,
        session: data.session.map(|saved| summary(saved, live)).transpose()?,
        active: list(data.active)?,
        active_total: data.active_total,
        unread_total: data.unread_total,
        dismissed: list(data.dismissed)?,
        dismissed_total: data.dismissed_total,
    })
}

fn tally(count: SessionCount) -> SessionTally {
    SessionTally {
        provider: count.provider,
        state: count.state,
        lifecycle: count.lifecycle,
        freshness: freshness(count.live),
        count: count.count,
    }
}

fn freshness(live: bool) -> SessionFreshness {
    if live {
        SessionFreshness::LiveVerified
    } else {
        SessionFreshness::LastKnown
    }
}

fn summary(saved: LastKnownSession, live: bool) -> klauvie_storage::Result<SessionSummary> {
    let session = saved.session;
    let awaits_tasks = session.awaits_tasks();
    Ok(SessionSummary {
        key: session.key,
        metadata: session.metadata,
        state: session.state,
        lifecycle: session.lifecycle,
        last_seen_at: session.last_seen_at.try_into()?,
        state_changed_at: millis(session.state_changed_at)?,
        last_activity: session
            .last_activity
            .map(|last| Ok::<_, StorageError>((last.activity, last.received_at.try_into()?)))
            .transpose()?,
        freshness: freshness(live),
        awaits_tasks,
        agents: session.agents,
        label: saved.label,
    })
}

fn notices(
    page: HistoryPage<StoredNotification, NotificationCursor>,
) -> klauvie_storage::Result<HistoryPage<NotificationSummary, NotificationCursor>> {
    let records = page
        .records
        .into_iter()
        .map(notice)
        .collect::<klauvie_storage::Result<_>>()?;
    Ok(HistoryPage {
        records,
        next: page.next,
    })
}

fn notice(notice: StoredNotification) -> klauvie_storage::Result<NotificationSummary> {
    Ok(NotificationSummary {
        receipt_order: notice.receipt_order,
        session: notice.session,
        kind: notice.kind,
        priority: notice.priority,
        created_at: notice.created_at.try_into()?,
        read_at: millis(notice.read_at)?,
        dismissed_at: millis(notice.dismissed_at)?,
        content: notice.content,
    })
}

pub(crate) fn read_data(
    sessions: HistoryPage<LastKnownSession, SessionCursor>,
    notifications: HistoryPage<StoredNotification, NotificationCursor>,
    revision: u64,
    verified: impl Fn(&SessionKey) -> bool,
) -> klauvie_storage::Result<DataSnapshot> {
    let records = sessions
        .records
        .into_iter()
        .map(|saved| {
            let live = verified(&saved.session.key);
            summary(saved, live)
        })
        .collect::<klauvie_storage::Result<_>>()?;
    Ok(DataSnapshot {
        revision,
        sessions: HistoryPage {
            records,
            next: sessions.next,
        },
        notifications: notices(notifications)?,
    })
}

fn millis(time: Option<SystemTime>) -> klauvie_storage::Result<Option<UnixMillis>> {
    time.map(UnixMillis::try_from).transpose()
}
