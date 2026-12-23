use std::time::{Duration, Instant, SystemTime};

use klauvie_domain::{
    ConfigurationId, InvalidOnboardingAction, Onboarding, OnboardingAction, Provider, SessionKey,
    SessionName,
};
use klauvie_storage::{
    ActivityClear, BackupOutcome, BulkAction, BulkOutcome, BulkTarget, CLEANUP_CHUNK, CenterFilter,
    Checkpoint, CleanupStep, DAILY_INTERVAL, ForgetScope, NotificationCursor,
    NotificationHistoryFilter, OverviewRequest, PanelTrustRecord, ProjectCount, RetentionDays,
    Sections, SessionCursor, Storage, StorageError, StorageSize, UsageRecord, VACUUM_PAGES,
    VacuumStep, WaitingNotification,
};
use tokio::sync::oneshot;

use super::{NORMAL_FLUSH, PipelineError, Priority, Shared};
use crate::runtime::snapshot::{
    CenterSnapshot, DataSnapshot, OverviewSnapshot, SessionNotificationsSnapshot, read_center,
    read_data, read_overview, read_session_notifications,
};

const RETRY_IDLE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaintenanceAction {
    Retention(SystemTime),
    SetRetention(RetentionDays),
    /// Read-only: how many days finished history is kept.
    ReadRetention,
    /// None starts a clear. Reuse the returned cursor while the returned step has more work.
    ClearActivity(Option<ActivityClear>),
    Backup(SystemTime),
    Checkpoint,
    Vacuum,
    Measure,
    Snapshot {
        sessions: Option<SessionCursor>,
        notifications: Option<NotificationCursor>,
        notification_filter: NotificationHistoryFilter,
    },
    /// Read-only, like `Snapshot`. Each window is 1..=`MAX_OVERVIEW_WINDOW`.
    DashboardOverview {
        provider: Option<Provider>,
        windows: Sections<u32>,
        notification_filter: NotificationHistoryFilter,
    },
    /// Read-only. Both windows are 1..=`MAX_SESSION_NOTIFICATIONS`.
    SessionNotifications {
        session: SessionKey,
        active: u32,
        dismissed: u32,
    },
    /// Read-only. `window` is 1..=`MAX_CENTER_WINDOW`.
    NotificationCenter {
        filter: CenterFilter,
        window: u32,
    },
    /// Read-only: workspaces that have notifications, for the project filter.
    NotificationProjects,
    /// Read-only: which of these receipts (at most `MAX_WAITING_LOOKUP`) are still stored,
    /// unread and not dismissed, for the popup queue.
    WaitingNotifications(Vec<i64>),
    /// Read-only: the last known limits of every account.
    ReadUsage,
    /// Whether new limit notices are raised. The limits themselves are kept either way.
    SetUsageNotices(bool),
    /// Whether the user's Claude account may be asked for its limits.
    SetClaudeLimits(bool),
    /// Read-only: how far the first setup came.
    ReadOnboarding,
    /// One step of the first setup. An action that does not fit the stored progress changes
    /// nothing; the answer says so, because nothing is wrong with the database then.
    ChangeOnboarding {
        action: OnboardingAction,
        at: SystemTime,
    },
    /// One bounded, atomic step of a bulk change. Matching targets need `through` and are
    /// repeated until the outcome has no more work. Only notifications change: sessions,
    /// events, agent states, trust records and hook settings stay as they are.
    ChangeNotifications {
        action: BulkAction,
        target: BulkTarget,
    },
    MarkRead {
        receipt: i64,
        at: SystemTime,
    },
    Dismiss {
        receipt: i64,
        at: SystemTime,
    },
    /// Give a stored session the user's own name, or remove it with `None`. Provider
    /// snapshots never overwrite it; the session number stays as it is.
    RenameSession {
        session: SessionKey,
        name: Option<SessionName>,
    },
    /// Hide a stored session from the dashboard until it is seen again. Nothing is deleted.
    HideSession {
        session: SessionKey,
    },
    /// Delete finished history: one session, or (`None` starts it) the whole history list in
    /// bounded chunks. Reuse the returned scope while the returned step has more work. A
    /// session verified during this run is never deleted.
    Forget(Option<ForgetScope>),
    /// Persist or remove one approval. Only `RuntimeHost::approve_panel_trust` and
    /// `RuntimeHost::revoke_panel_trust` can build the change; they also check consent,
    /// health and the capability contract and update the live trust list.
    PanelTrust(PanelTrustChange),
}

/// A stored trust change. Its contents are private to this crate, so code outside it cannot
/// queue one through `EventCoordinator::request_maintenance`.
///
/// ```compile_fail
/// # use klauvie_integrations::{MaintenanceAction, PanelTrustChange};
/// let _ = MaintenanceAction::PanelTrust(PanelTrustChange(todo!()));
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PanelTrustChange(pub(crate) TrustChange);

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum TrustChange {
    Approve(PanelTrustRecord),
    Revoke {
        provider: Provider,
        configuration: ConfigurationId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaintenanceResult {
    Retention(CleanupStep),
    RetentionSet,
    RetentionDays(RetentionDays),
    ActivityCleared {
        run: ActivityClear,
        step: CleanupStep,
    },
    Backup(BackupOutcome),
    Checkpoint(Checkpoint),
    Vacuum(VacuumStep),
    Size(StorageSize),
    Snapshot(DataSnapshot),
    DashboardOverview(OverviewSnapshot),
    SessionNotifications(SessionNotificationsSnapshot),
    NotificationChanged(bool),
    NotificationCenter(CenterSnapshot),
    NotificationProjects(Vec<ProjectCount>),
    WaitingNotifications(Vec<WaitingNotification>),
    Usage(UsageOverview),
    UsageNoticesSet,
    ClaudeLimitsSet,
    Onboarding(Onboarding),
    OnboardingChanged(Result<Onboarding, InvalidOnboardingAction>),
    NotificationsChanged(BulkOutcome),
    /// False when the session is not stored.
    SessionRenamed(bool),
    /// False when the session is not stored.
    SessionHidden(bool),
    Forgotten {
        scope: ForgetScope,
        step: CleanupStep,
    },
    /// False when a revoked approval was not stored.
    PanelTrustChanged(bool),
}

/// Stored limits and whether the user wants notices about them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsageOverview {
    pub revision: u64,
    /// The most recently read account of each provider comes first.
    pub accounts: Vec<UsageRecord>,
    pub notices: bool,
}

pub type MaintenanceWait = oneshot::Receiver<Result<MaintenanceResult, PipelineError>>;

pub(super) struct MaintenanceRequest {
    pub action: MaintenanceAction,
    pub completion: oneshot::Sender<Result<MaintenanceResult, PipelineError>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum MaintenanceKind {
    Retention,
    Backup,
    Checkpoint,
    Vacuum,
    Measure,
    Clear,
    Settings,
}

impl MaintenanceAction {
    fn kind(&self) -> Option<MaintenanceKind> {
        Some(match self {
            Self::Retention(_) => MaintenanceKind::Retention,
            Self::Backup(_) => MaintenanceKind::Backup,
            Self::Checkpoint => MaintenanceKind::Checkpoint,
            Self::Vacuum => MaintenanceKind::Vacuum,
            Self::Measure => MaintenanceKind::Measure,
            Self::ClearActivity(_) => MaintenanceKind::Clear,
            Self::SetRetention(_) => MaintenanceKind::Settings,
            _ => return None,
        })
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Retention,
    Backup,
    Checkpoint,
    Vacuum,
}

pub(super) struct Daily {
    due: Instant,
    phase: Phase,
}

impl Daily {
    pub fn new() -> Self {
        Self {
            due: Instant::now(),
            phase: Phase::Retention,
        }
    }

    pub fn due(&self) -> Instant {
        self.due
    }

    pub fn step(&mut self, shared: &Shared, storage: &mut Storage) {
        let now = SystemTime::now();
        let action = match self.phase {
            Phase::Retention => MaintenanceAction::Retention(now),
            Phase::Backup => MaintenanceAction::Backup(now),
            Phase::Checkpoint => MaintenanceAction::Checkpoint,
            Phase::Vacuum => MaintenanceAction::Vacuum,
        };
        let result = execute(shared, storage, action);
        if self.advance(&result, Instant::now()) {
            let mut state = shared.lock();
            state.status.maintenance_cycles = state.status.maintenance_cycles.saturating_add(1);
        }
    }

    fn advance(&mut self, result: &Result<MaintenanceResult, PipelineError>, now: Instant) -> bool {
        self.due = now;
        match result {
            Ok(MaintenanceResult::Retention(step)) if step.more => {}
            Ok(MaintenanceResult::Retention(_)) => self.phase = Phase::Backup,
            Ok(MaintenanceResult::Backup(BackupOutcome::Deferred)) => {
                self.phase = Phase::Retention;
                self.due += RETRY_IDLE;
            }
            Ok(MaintenanceResult::Backup(_)) => self.phase = Phase::Checkpoint,
            Ok(MaintenanceResult::Checkpoint(_)) => self.phase = Phase::Vacuum,
            Ok(MaintenanceResult::Vacuum(_)) => {
                self.phase = Phase::Retention;
                self.due += DAILY_INTERVAL;
                return true;
            }
            Err(_) => self.due += RETRY_IDLE,
            _ => unreachable!("automatic maintenance returned an unrelated result"),
        }
        false
    }
}

pub(super) fn run_request(
    shared: &Shared,
    storage: &mut Storage,
    daily: &mut Option<Daily>,
    request: MaintenanceRequest,
) {
    let result = execute(shared, storage, request.action);
    if matches!(result, Ok(MaintenanceResult::RetentionSet)) && daily.is_some() {
        *daily = Some(Daily::new());
    }
    let _ = request.completion.send(result);
}

fn execute(
    shared: &Shared,
    storage: &mut Storage,
    action: MaintenanceAction,
) -> Result<MaintenanceResult, PipelineError> {
    let data_operation = !matches!(
        &action,
        MaintenanceAction::Backup(_) | MaintenanceAction::Measure
    );
    let writes_data = matches!(
        &action,
        MaintenanceAction::Retention(_)
            | MaintenanceAction::SetRetention(_)
            | MaintenanceAction::SetUsageNotices(_)
            | MaintenanceAction::SetClaudeLimits(_)
            | MaintenanceAction::ChangeOnboarding { .. }
            | MaintenanceAction::ClearActivity(_)
            | MaintenanceAction::MarkRead { .. }
            | MaintenanceAction::Dismiss { .. }
            | MaintenanceAction::ChangeNotifications { .. }
            | MaintenanceAction::RenameSession { .. }
            | MaintenanceAction::HideSession { .. }
            | MaintenanceAction::Forget(_)
            | MaintenanceAction::PanelTrust(_)
    );
    let kind = action.kind();
    let result = perform(shared, storage, action);
    let mut state = shared.lock();
    if let Some(kind) = kind {
        if let Err(error) = &result {
            state.maintenance_failure = Some(kind);
            state.status.maintenance_error = Some(error.clone());
        } else if state.maintenance_failure == Some(kind) {
            state.maintenance_failure = None;
            state.status.maintenance_error = None;
        }
    }
    match &result {
        // A rejected read request says nothing about the database.
        Err(StorageError::InvalidInput(_)) if !writes_data => {}
        Err(error) if data_operation => state.record_storage_error(error),
        Ok(_) if writes_data => state.status.storage_health = super::StorageHealth::Healthy,
        _ => {}
    }
    let deleted = match &result {
        Ok(
            MaintenanceResult::Retention(step)
            | MaintenanceResult::ActivityCleared { step, .. }
            | MaintenanceResult::Forgotten { step, .. },
        ) => Some(step),
        Err(error) => {
            state.status.last_maintenance_error = Some(error.clone());
            None
        }
        _ => None,
    };
    if let Some(step) = deleted {
        let receipts: Vec<_> = step
            .removed_events
            .iter()
            .filter_map(|id| u64::try_from(*id).ok())
            .collect();
        state
            .registry
            .forget_persisted_history(&receipts, &step.removed_sessions);
        state
            .notices
            .retain(|notice| !receipts.contains(&notice.receipt_order));
    }
    if let Ok(MaintenanceResult::NotificationsChanged(outcome)) = &result {
        // A deleted notification must not pop up from the live queue afterwards. Registry,
        // sessions and events stay as they are.
        let removed: Vec<u64> = outcome
            .removed
            .iter()
            .filter_map(|id| u64::try_from(*id).ok())
            .collect();
        state
            .notices
            .retain(|notice| !removed.contains(&notice.receipt_order));
    }
    if result.is_ok() && writes_data {
        shared.publish_revision();
    }
    result.map_err(PipelineError::Storage)
}

fn perform(
    shared: &Shared,
    storage: &mut Storage,
    action: MaintenanceAction,
) -> klauvie_storage::Result<MaintenanceResult> {
    Ok(match action {
        MaintenanceAction::Retention(now) => {
            MaintenanceResult::Retention(storage.retention_step(now, CLEANUP_CHUNK)?)
        }
        MaintenanceAction::SetRetention(retention) => {
            storage.transaction(|tx| tx.set_retention_days(retention))?;
            MaintenanceResult::RetentionSet
        }
        MaintenanceAction::ReadRetention => {
            MaintenanceResult::RetentionDays(storage.retention_days()?)
        }
        MaintenanceAction::ClearActivity(run) => {
            let run = match run {
                Some(run) => run,
                None => storage.begin_clear_activity()?,
            };
            let step = storage.clear_activity_step(run, CLEANUP_CHUNK)?;
            MaintenanceResult::ActivityCleared { run, step }
        }
        MaintenanceAction::Backup(now) => {
            MaintenanceResult::Backup(storage.backup_if_due(now, || {
                let state = shared.lock();
                state.shutdown_at.is_some()
                    || state
                        .queue
                        .jobs
                        .iter()
                        .any(|job| job.priority != Priority::P3)
                    || state
                        .queue
                        .earliest_normal_age(Instant::now())
                        .is_some_and(|age| age >= NORMAL_FLUSH)
            })?)
        }
        MaintenanceAction::Checkpoint => MaintenanceResult::Checkpoint(storage.checkpoint()?),
        MaintenanceAction::Vacuum => {
            MaintenanceResult::Vacuum(storage.incremental_vacuum(VACUUM_PAGES)?)
        }
        MaintenanceAction::Measure => MaintenanceResult::Size(storage.storage_size()?),
        MaintenanceAction::Snapshot {
            sessions,
            notifications,
            notification_filter,
        } => {
            let data = storage.history_snapshot(sessions, notifications, &notification_filter)?;
            let state = shared.lock();
            MaintenanceResult::Snapshot(read_data(
                data.sessions,
                data.notifications,
                *shared.revision.borrow(),
                |key| state.registry.is_verified(key),
            )?)
        }
        MaintenanceAction::DashboardOverview {
            provider,
            windows,
            notification_filter,
        } => {
            // Commits and registry changes happen only on this writer thread, so the live set
            // and revision taken here still match the data read below.
            let (live, revision) = {
                let state = shared.lock();
                let live: Vec<_> = state.registry.verified_sessions().cloned().collect();
                (live, *shared.revision.borrow())
            };
            let data = storage.dashboard_overview(&OverviewRequest {
                live: &live,
                provider,
                windows,
                notifications: &notification_filter,
            })?;
            MaintenanceResult::DashboardOverview(read_overview(data, revision, provider)?)
        }
        MaintenanceAction::SessionNotifications {
            session,
            active,
            dismissed,
        } => {
            let data = storage.session_notifications(&session, active, dismissed)?;
            let (live, revision) = {
                let state = shared.lock();
                (
                    state.registry.is_verified(&session),
                    *shared.revision.borrow(),
                )
            };
            MaintenanceResult::SessionNotifications(read_session_notifications(
                data, revision, live,
            )?)
        }
        MaintenanceAction::NotificationCenter { filter, window } => {
            let page = storage.notification_center(&filter, window)?;
            let revision = *shared.revision.borrow();
            MaintenanceResult::NotificationCenter(read_center(page, revision)?)
        }
        MaintenanceAction::NotificationProjects => {
            MaintenanceResult::NotificationProjects(storage.notification_projects()?)
        }
        MaintenanceAction::WaitingNotifications(receipts) => {
            MaintenanceResult::WaitingNotifications(storage.waiting_notifications(&receipts)?)
        }
        MaintenanceAction::ReadUsage => MaintenanceResult::Usage(UsageOverview {
            accounts: storage.usage()?,
            notices: storage.usage_notices_enabled()?,
            revision: *shared.revision.borrow(),
        }),
        MaintenanceAction::SetUsageNotices(enabled) => {
            storage.transaction(|tx| tx.set_usage_notices(enabled))?;
            MaintenanceResult::UsageNoticesSet
        }
        MaintenanceAction::SetClaudeLimits(enabled) => {
            storage.transaction(|tx| tx.set_reads_claude_account(enabled))?;
            MaintenanceResult::ClaudeLimitsSet
        }
        MaintenanceAction::ReadOnboarding => MaintenanceResult::Onboarding(storage.onboarding()?),
        MaintenanceAction::ChangeOnboarding { action, at } => MaintenanceResult::OnboardingChanged(
            storage.transaction(|tx| tx.change_onboarding(action, at))?,
        ),
        MaintenanceAction::ChangeNotifications { action, target } => {
            MaintenanceResult::NotificationsChanged(storage.transaction(|tx| {
                tx.change_notifications(action, &target, klauvie_storage::BULK_CHUNK)
            })?)
        }
        MaintenanceAction::MarkRead { receipt, at } => MaintenanceResult::NotificationChanged(
            storage.transaction(|tx| tx.mark_notification_read(receipt, at))?,
        ),
        MaintenanceAction::Dismiss { receipt, at } => MaintenanceResult::NotificationChanged(
            storage.transaction(|tx| tx.dismiss_notification(receipt, at))?,
        ),
        MaintenanceAction::RenameSession { session, name } => MaintenanceResult::SessionRenamed(
            storage.transaction(|tx| tx.rename_session(&session, name.as_ref()))?,
        ),
        MaintenanceAction::HideSession { session } => {
            MaintenanceResult::SessionHidden(storage.transaction(|tx| tx.hide_session(&session))?)
        }
        MaintenanceAction::Forget(scope) => {
            let scope = match scope {
                Some(scope) => scope,
                None => storage.begin_forget_history()?,
            };
            // Only this writer thread changes the registry, so the live set stays valid.
            let live: Vec<_> = shared
                .lock()
                .registry
                .verified_sessions()
                .cloned()
                .collect();
            let step = storage.forget_step(&scope, &live, CLEANUP_CHUNK)?;
            MaintenanceResult::Forgotten { scope, step }
        }
        MaintenanceAction::PanelTrust(PanelTrustChange(TrustChange::Approve(record))) => {
            storage.transaction(|tx| tx.upsert_panel_trust(&record))?;
            MaintenanceResult::PanelTrustChanged(true)
        }
        MaintenanceAction::PanelTrust(PanelTrustChange(TrustChange::Revoke {
            provider,
            configuration,
        })) => MaintenanceResult::PanelTrustChanged(
            storage.transaction(|tx| tx.delete_panel_trust(provider, &configuration))?,
        ),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_cycle_delays_deferred_backup_then_advances_by_24_hours() {
        let mut daily = Daily::new();
        let start = daily.due();
        let cleaned = Ok(MaintenanceResult::Retention(CleanupStep::default()));
        assert!(!daily.advance(&cleaned, start));
        assert!(daily.phase == Phase::Backup);
        assert!(!daily.advance(
            &Ok(MaintenanceResult::Backup(BackupOutcome::Deferred)),
            start
        ));
        let resume = start + RETRY_IDLE;
        assert_eq!(daily.due(), resume);
        assert!(daily.phase == Phase::Retention);
        assert!(!daily.advance(&cleaned, resume));
        assert!(!daily.advance(
            &Ok(MaintenanceResult::Backup(BackupOutcome::NotDue)),
            resume
        ));
        let (_tmp, mut storage) = {
            let temp = tempfile::tempdir().unwrap();
            let storage = Storage::open(temp.path().join("data")).unwrap();
            (temp, storage)
        };
        assert!(!daily.advance(
            &Ok(MaintenanceResult::Checkpoint(storage.checkpoint().unwrap())),
            resume
        ));
        assert!(daily.advance(
            &Ok(MaintenanceResult::Vacuum(
                storage.incremental_vacuum(1).unwrap()
            )),
            resume
        ));
        assert_eq!(daily.due(), resume + DAILY_INTERVAL);
        assert!(daily.phase == Phase::Retention);
    }
}
