use std::{
    collections::VecDeque,
    io,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

use klauvie_core::{
    NotificationEvent, PersistedChange, RegistryLimits, SessionRegistry, SignalEvidence,
};
use klauvie_domain::{EventKind, NormalizedEvent, Session, SessionKey};
use klauvie_ipc::Ack;
use klauvie_storage::{EventInsert, Storage, StorageError};
use tokio::sync::oneshot;

mod lifecycle;
use lifecycle::{Daily, MaintenanceRequest};
pub use lifecycle::{MaintenanceAction, MaintenanceResult, MaintenanceWait};

pub const QUEUE_CAPACITY: usize = 128;
pub const NORMAL_QUEUE_CAPACITY: usize = 96;
pub const NORMAL_BATCH_SIZE: usize = 16;
pub const NORMAL_FLUSH: Duration = Duration::from_secs(1);
const FAIRNESS_LIMIT: usize = 8;
const NOTIFICATION_CAPACITY: usize = 128;
const SQLITE_CONTENDED_WAIT: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    Capacity,
    Stopped,
    Storage(StorageError),
}

impl PipelineError {
    pub fn ack(&self) -> Ack {
        match self {
            Self::Storage(StorageError::InvalidInput(_)) => Ack::Rejected,
            _ => Ack::Busy,
        }
    }
}

pub enum Submission {
    Queued,
    Pending(oneshot::Receiver<Result<Ack, PipelineError>>),
}

impl Submission {
    /// Cancelling this wait does not cancel a transaction owned by the writer.
    pub async fn result(self) -> Result<Ack, PipelineError> {
        match self {
            Self::Queued => Ok(Ack::Queued),
            Self::Pending(completion) => completion.await.map_err(|_| PipelineError::Stopped)?,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PipelineStatus {
    pub queued: usize,
    pub committed_batches: u64,
    pub last_committed_receipt: Option<u64>,
    pub last_error: Option<PipelineError>,
    pub failed_normal_events: u64,
    /// The durable notifications remain available by receipt in SQLite.
    pub notification_overflow: u64,
    pub last_maintenance_error: Option<StorageError>,
    pub maintenance_cycles: u64,
}

pub struct EventCoordinator {
    shared: Arc<Shared>,
    writer: Option<JoinHandle<()>>,
}

impl EventCoordinator {
    /// Takes exclusive ownership of the storage connection for this pipeline.
    pub fn start(storage: Storage, limits: RegistryLimits) -> io::Result<Self> {
        Self::start_inner(storage, limits, false)
    }

    /// Schedule one idle maintenance cycle on startup and approximately every 24 hours.
    pub fn start_with_lifecycle(storage: Storage, limits: RegistryLimits) -> io::Result<Self> {
        Self::start_inner(storage, limits, true)
    }

    fn start_inner(
        mut storage: Storage,
        limits: RegistryLimits,
        automatic: bool,
    ) -> io::Result<Self> {
        storage
            .set_busy_timeout(SQLITE_CONTENDED_WAIT)
            .map_err(io::Error::other)?;
        let registry = SessionRegistry::new(limits).map_err(io::Error::other)?;
        let shared = Arc::new(Shared {
            state: Mutex::new(State {
                queue: Schedule::default(),
                registry,
                notices: VecDeque::new(),
                status: PipelineStatus::default(),
                maintenance: None,
                closed: false,
            }),
            changed: Condvar::new(),
        });
        let worker = Arc::clone(&shared);
        let writer = thread::Builder::new()
            .name("klauvie-event-writer".into())
            .spawn(move || run(&worker, &mut storage, automatic.then(Daily::new)))?;
        Ok(Self {
            shared,
            writer: Some(writer),
        })
    }

    pub fn submit(
        &self,
        event: NormalizedEvent,
        evidence: SignalEvidence,
    ) -> Result<Submission, PipelineError> {
        let session = event.session_key();
        let priority = match (&session, evidence, event.kind) {
            (Some(_), SignalEvidence::LiveVerified, EventKind::Attention(_)) => Priority::P1,
            (Some(_), SignalEvidence::LiveVerified, EventKind::Stop) => Priority::P2,
            _ => Priority::P3,
        };
        let mut state = self.shared.lock();
        if state.closed {
            return Err(PipelineError::Stopped);
        }
        if state.queue.full(priority) {
            return Err(PipelineError::Capacity);
        }
        let (completion, submission) = if priority == Priority::P3 {
            (None, Submission::Queued)
        } else {
            let (send, receive) = oneshot::channel();
            (Some(send), Submission::Pending(receive))
        };
        state.queue.jobs.push_back(Job {
            event,
            evidence,
            session,
            priority,
            queued_at: Instant::now(),
            completion,
        });
        self.shared.changed.notify_one();
        Ok(submission)
    }

    pub fn status(&self) -> PipelineStatus {
        let state = self.shared.lock();
        PipelineStatus {
            queued: state.queue.jobs.len(),
            ..state.status.clone()
        }
    }

    /// The single maintenance slot runs behind ready event work.
    pub fn request_maintenance(
        &self,
        action: MaintenanceAction,
    ) -> Result<MaintenanceWait, PipelineError> {
        let mut state = self.shared.lock();
        if state.closed {
            return Err(PipelineError::Stopped);
        }
        if state.maintenance.is_some() {
            return Err(PipelineError::Capacity);
        }
        let (completion, receiver) = oneshot::channel();
        state.maintenance = Some(MaintenanceRequest { action, completion });
        self.shared.changed.notify_one();
        Ok(receiver)
    }

    pub fn session(&self, key: &SessionKey) -> Option<Session> {
        self.shared
            .lock()
            .registry
            .get(key)
            .map(|snapshot| snapshot.session.clone())
    }

    pub fn next_notification(&self) -> Option<NotificationEvent> {
        self.shared.lock().notices.pop_front()
    }

    /// Call outside the pipe runtime. The worker drains accepted jobs before returning.
    pub fn shutdown(mut self) -> Result<PipelineStatus, PipelineError> {
        self.close();
        if let Some(writer) = self.writer.take() {
            writer.join().map_err(|_| PipelineError::Stopped)?;
        }
        Ok(self.status())
    }

    fn close(&self) {
        self.shared.lock().closed = true;
        self.shared.changed.notify_one();
    }
}

impl Drop for EventCoordinator {
    fn drop(&mut self) {
        self.close();
    }
}

impl std::fmt::Display for PipelineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Capacity => f.write_str("event queue is full"),
            Self::Stopped => f.write_str("event writer stopped"),
            Self::Storage(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for PipelineError {}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn next_work(&self, daily: Option<Instant>) -> Option<Work> {
        let mut state = self.lock();
        loop {
            let closed = state.closed;
            let now = Instant::now();
            if let Some(batch) = state.queue.take(now, closed) {
                return Some(Work::Events(batch));
            }
            if let Some(request) = state.maintenance.take() {
                return Some(Work::Requested(request));
            }
            if closed {
                return None;
            }
            if daily.is_some_and(|due| due <= now) {
                return Some(Work::Daily);
            }
            let normal = state
                .queue
                .earliest_normal_age(now)
                .map(|age| NORMAL_FLUSH.saturating_sub(age));
            let wait = normal
                .into_iter()
                .chain(daily.map(|due| due.saturating_duration_since(now)))
                .min();
            state = if let Some(wait) = wait {
                self.changed
                    .wait_timeout(state, wait)
                    .unwrap_or_else(|error| error.into_inner())
                    .0
            } else {
                self.changed
                    .wait(state)
                    .unwrap_or_else(|error| error.into_inner())
            };
        }
    }
}

struct State {
    queue: Schedule,
    registry: SessionRegistry,
    notices: VecDeque<NotificationEvent>,
    status: PipelineStatus,
    maintenance: Option<MaintenanceRequest>,
    closed: bool,
}

struct Job {
    event: NormalizedEvent,
    evidence: SignalEvidence,
    session: Option<SessionKey>,
    priority: Priority,
    queued_at: Instant,
    completion: Option<oneshot::Sender<Result<Ack, PipelineError>>>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Priority {
    P1,
    P2,
    P3,
}

#[derive(Default)]
struct Schedule {
    jobs: VecDeque<Job>,
    p1_streak: usize,
    critical_streak: usize,
}

impl Schedule {
    fn full(&self, priority: Priority) -> bool {
        self.jobs.len() == QUEUE_CAPACITY
            || (priority == Priority::P3
                && self
                    .jobs
                    .iter()
                    .filter(|job| job.priority == Priority::P3)
                    .count()
                    == NORMAL_QUEUE_CAPACITY)
    }

    fn earliest_normal_age(&self, now: Instant) -> Option<Duration> {
        self.jobs
            .iter()
            .find(|job| job.priority == Priority::P3)
            .map(|job| now.saturating_duration_since(job.queued_at))
    }

    fn take(&mut self, now: Instant, closed: bool) -> Option<Vec<Job>> {
        let eligible = |index: usize| {
            let job = &self.jobs[index];
            job.session.as_ref().is_none_or(|session| {
                !self.jobs.iter().take(index).any(|earlier| {
                    earlier.priority != Priority::P3 && earlier.session.as_ref() == Some(session)
                })
            })
        };
        let first = |priority| {
            (0..self.jobs.len()).find(|&i| self.jobs[i].priority == priority && eligible(i))
        };
        let (p1, p2) = (first(Priority::P1), first(Priority::P2));
        let critical = if self.p1_streak >= FAIRNESS_LIMIT {
            p2.or(p1)
        } else {
            p1.or(p2)
        };
        let normal_ready = first(Priority::P3).is_some_and(|index| {
            closed || now.saturating_duration_since(self.jobs[index].queued_at) >= NORMAL_FLUSH
        });
        let indexes: Vec<_> =
            if normal_ready && (critical.is_none() || self.critical_streak >= FAIRNESS_LIMIT) {
                self.critical_streak = 0;
                (0..self.jobs.len())
                    .filter(|&i| self.jobs[i].priority == Priority::P3 && eligible(i))
                    .take(NORMAL_BATCH_SIZE)
                    .collect()
            } else {
                let index = critical?;
                self.critical_streak = self.critical_streak.saturating_add(1);
                if self.jobs[index].priority == Priority::P1 {
                    self.p1_streak = self.p1_streak.saturating_add(1);
                } else {
                    self.p1_streak = 0;
                }
                let session = &self.jobs[index].session;
                // All earlier jobs of this session are normal predecessors of the chosen event.
                (0..=index)
                    .filter(|&i| &self.jobs[i].session == session)
                    .collect()
            };
        let mut chronological: Vec<_> = indexes
            .into_iter()
            .rev()
            .filter_map(|i| self.jobs.remove(i))
            .collect();
        chronological.reverse();
        Some(chronological)
    }
}

enum Work {
    Events(Vec<Job>),
    Requested(MaintenanceRequest),
    Daily,
}

fn run(shared: &Shared, storage: &mut Storage, mut daily: Option<Daily>) {
    while let Some(work) = shared.next_work(daily.as_ref().map(Daily::due)) {
        match work {
            Work::Events(batch) => run_batch(shared, storage, batch),
            Work::Requested(request) => {
                lifecycle::run_request(shared, storage, &mut daily, request)
            }
            Work::Daily => {
                if let Some(daily) = &mut daily {
                    daily.step(shared, storage);
                }
            }
        }
    }
}

fn run_batch(shared: &Shared, storage: &mut Storage, batch: Vec<Job>) {
    let result = storage.transaction(|tx| {
        batch
            .iter()
            .map(|job| {
                let receipt = match tx.insert_event(&job.event, job.evidence)? {
                    EventInsert::Duplicate(_) => return Ok(None),
                    EventInsert::Inserted(receipt) => receipt,
                };
                let previous = job
                    .session
                    .as_ref()
                    .map(|key| tx.session_checkpoint(key))
                    .transpose()?
                    .flatten();
                let order = u64::try_from(receipt).map_err(|_| StorageError::InvalidSchema)?;
                let change = SessionRegistry::plan_persisted(
                    job.event.clone(),
                    job.evidence,
                    order,
                    previous,
                )
                .map_err(|_| StorageError::InvalidInput("session checkpoint"))?;
                if let Some(machine) = change.machine() {
                    tx.save_checkpoint(machine)?;
                }
                if let Some(notice) = change.notification() {
                    tx.insert_notification(
                        receipt,
                        &notice.session,
                        notice.kind,
                        job.event.received_at,
                    )?;
                }
                Ok(Some(change))
            })
            .collect::<klauvie_storage::Result<Vec<Option<PersistedChange>>>>()
    });
    let mut state = shared.lock();
    match result {
        Ok(changes) => {
            state.status.committed_batches = state.status.committed_batches.saturating_add(1);
            for (job, change) in batch.into_iter().zip(changes) {
                let ack = if let Some(change) = change {
                    let receipt = change.receipt_order();
                    let notice = state.registry.apply_persisted(change);
                    state.status.last_committed_receipt = Some(receipt);
                    if let Some(notice) = notice {
                        if state.notices.len() == NOTIFICATION_CAPACITY {
                            state.status.notification_overflow =
                                state.status.notification_overflow.saturating_add(1);
                        } else {
                            state.notices.push_back(notice);
                        }
                    }
                    Ack::Durable
                } else {
                    Ack::DurableDuplicate
                };
                if let Some(completion) = job.completion {
                    let _ = completion.send(Ok(ack));
                }
            }
        }
        Err(error) => {
            let error = PipelineError::Storage(error);
            state.status.last_error = Some(error.clone());
            for job in batch {
                if let Some(completion) = job.completion {
                    let _ = completion.send(Err(error.clone()));
                } else {
                    state.status.failed_normal_events =
                        state.status.failed_normal_events.saturating_add(1);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use klauvie_domain::{EventIdentity, Provider, SessionId};

    fn job(id: &str, priority: Priority, now: Instant) -> Job {
        let event = NormalizedEvent {
            provider: Provider::Claude,
            session_id: Some(SessionId::new(id).unwrap()),
            metadata: Default::default(),
            kind: EventKind::Unknown,
            identity: EventIdentity::Missing,
            received_at: std::time::UNIX_EPOCH,
            trusted_occurred_at: None,
            trusted_sequence: None,
        };
        Job {
            session: event.session_key(),
            event,
            evidence: SignalEvidence::ObservedOnly,
            priority,
            queued_at: now,
            completion: None,
        }
    }

    fn ids(batch: Vec<Job>) -> Vec<String> {
        batch
            .into_iter()
            .map(|job| job.session.unwrap().session_id.as_str().to_owned())
            .collect()
    }

    #[test]
    fn p1_passes_other_sessions_but_keeps_predecessors_in_order() {
        let mut queue = Schedule::default();
        let now = Instant::now();
        queue.jobs.extend([
            job("other", Priority::P3, now),
            job("target", Priority::P3, now),
            job("p2", Priority::P2, now),
            job("target", Priority::P1, now),
            job("p2", Priority::P1, now),
        ]);
        let batch = queue.take(now, false).unwrap();
        assert!(batch[0].priority == Priority::P3 && batch[1].priority == Priority::P1);
        assert_eq!(ids(batch), ["target", "target"]);
        assert_eq!(ids(queue.take(now, false).unwrap()), ["p2"]);
        assert_eq!(ids(queue.take(now, false).unwrap()), ["p2"]);
        assert!(queue.take(now, false).is_none());
        assert_eq!(
            ids(queue.take(now + NORMAL_FLUSH, false).unwrap()),
            ["other"]
        );
    }

    #[test]
    fn finite_prioritization_admits_due_p3_and_waiting_p2_under_p1_load() {
        let mut queue = Schedule::default();
        let now = Instant::now();
        queue.jobs.push_back(job("normal", Priority::P3, now));
        queue.jobs.push_back(job("review", Priority::P2, now));
        queue
            .jobs
            .extend((0..FAIRNESS_LIMIT + 2).map(|_| job("attention", Priority::P1, now)));
        for _ in 0..FAIRNESS_LIMIT {
            assert_eq!(ids(queue.take(now, false).unwrap()), ["attention"]);
        }
        assert_eq!(
            ids(queue.take(now + NORMAL_FLUSH, false).unwrap()),
            ["normal"]
        );
        assert_eq!(
            ids(queue.take(now + NORMAL_FLUSH, false).unwrap()),
            ["review"]
        );
    }

    #[test]
    fn normal_entries_keep_reserved_space_and_batches_remain_bounded() {
        let mut queue = Schedule::default();
        let now = Instant::now();
        for _ in 0..NORMAL_QUEUE_CAPACITY {
            assert!(!queue.full(Priority::P3));
            queue.jobs.push_back(job("normal", Priority::P3, now));
        }
        assert!(queue.full(Priority::P3));
        for _ in NORMAL_QUEUE_CAPACITY..QUEUE_CAPACITY {
            assert!(!queue.full(Priority::P1));
            queue.jobs.push_back(job("attention", Priority::P1, now));
        }
        assert!(queue.full(Priority::P1));
        queue.critical_streak = FAIRNESS_LIMIT;
        assert_eq!(
            queue.take(now + NORMAL_FLUSH, false).unwrap().len(),
            NORMAL_BATCH_SIZE
        );
    }
}
