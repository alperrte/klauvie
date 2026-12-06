use std::time::{Duration, Instant, SystemTime};

use klauvie_storage::{
    ActivityClear, BackupOutcome, CLEANUP_CHUNK, Checkpoint, CleanupStep, DAILY_INTERVAL,
    HistoryFilter, NotificationCursor, NotificationHistoryFilter, RetentionDays, SessionCursor,
    Storage, StorageSize, VACUUM_PAGES, VacuumStep,
};
use tokio::sync::oneshot;

use super::{NORMAL_FLUSH, PipelineError, Priority, Shared};
use crate::runtime::snapshot::{DataSnapshot, read_data};

const RETRY_IDLE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaintenanceAction {
    Retention(SystemTime),
    SetRetention(RetentionDays),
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
    MarkRead {
        receipt: i64,
        at: SystemTime,
    },
    Dismiss {
        receipt: i64,
        at: SystemTime,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MaintenanceResult {
    Retention(CleanupStep),
    RetentionSet,
    ActivityCleared {
        run: ActivityClear,
        step: CleanupStep,
    },
    Backup(BackupOutcome),
    Checkpoint(Checkpoint),
    Vacuum(VacuumStep),
    Size(StorageSize),
    Snapshot(DataSnapshot),
    NotificationChanged(bool),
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
            | MaintenanceAction::ClearActivity(_)
            | MaintenanceAction::MarkRead { .. }
            | MaintenanceAction::Dismiss { .. }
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
        Err(error) if data_operation => state.record_storage_error(error),
        Ok(_) if writes_data => state.status.storage_health = super::StorageHealth::Healthy,
        _ => {}
    }
    let deleted = match &result {
        Ok(
            MaintenanceResult::Retention(step) | MaintenanceResult::ActivityCleared { step, .. },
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
            let sessions = storage.session_history(&HistoryFilter::default(), sessions, None)?;
            let notifications =
                storage.notification_history(&notification_filter, notifications, None)?;
            let state = shared.lock();
            MaintenanceResult::Snapshot(read_data(
                sessions,
                notifications,
                *shared.revision.borrow(),
                |key| {
                    state
                        .registry
                        .get(key)
                        .is_some_and(|entry| entry.verified_this_run)
                },
            )?)
        }
        MaintenanceAction::MarkRead { receipt, at } => MaintenanceResult::NotificationChanged(
            storage.transaction(|tx| tx.mark_notification_read(receipt, at))?,
        ),
        MaintenanceAction::Dismiss { receipt, at } => MaintenanceResult::NotificationChanged(
            storage.transaction(|tx| tx.dismiss_notification(receipt, at))?,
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
