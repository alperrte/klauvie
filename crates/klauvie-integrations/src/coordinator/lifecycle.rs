use std::time::{Duration, Instant, SystemTime};

use klauvie_storage::{
    ActivityClear, BackupOutcome, CLEANUP_CHUNK, Checkpoint, CleanupStep, DAILY_INTERVAL,
    RetentionDays, Storage, StorageSize, VACUUM_PAGES, VacuumStep,
};
use tokio::sync::oneshot;

use super::{NORMAL_FLUSH, PipelineError, Priority, Shared};

const RETRY_IDLE: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MaintenanceAction {
    Retention(SystemTime),
    SetRetention(RetentionDays),
    /// None starts a clear. Reuse the returned cursor while the returned step has more work.
    ClearActivity(Option<ActivityClear>),
    Backup(SystemTime),
    Checkpoint,
    Vacuum,
    Measure,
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
}

pub type MaintenanceWait = oneshot::Receiver<Result<MaintenanceResult, PipelineError>>;

pub(super) struct MaintenanceRequest {
    pub action: MaintenanceAction,
    pub completion: oneshot::Sender<Result<MaintenanceResult, PipelineError>>,
}

#[derive(Clone, Copy)]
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
        self.due = Instant::now();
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
                let mut state = shared.lock();
                state.status.maintenance_cycles = state.status.maintenance_cycles.saturating_add(1);
            }
            Err(_) => self.due += RETRY_IDLE,
            _ => unreachable!("automatic maintenance returned an unrelated result"),
        }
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
    let result = perform(shared, storage, action);
    let mut state = shared.lock();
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
                state.closed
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
    })
}
