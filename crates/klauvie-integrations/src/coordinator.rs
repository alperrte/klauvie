use std::{
    collections::{BTreeSet, VecDeque},
    io,
    sync::{Arc, Condvar, Mutex, MutexGuard},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

use klauvie_core::{
    NotificationEvent, NotificationKind, PersistedChange, RegistryLimits, SessionRegistry,
    SignalEvidence,
};
use klauvie_domain::{
    AttentionContent, ConfigurationId, EventKind, NormalizedEvent, Provider, Session, SessionKey,
    SessionTitle, UsageReport,
};
use klauvie_ipc::Ack;
use klauvie_storage::{EventInsert, RaisedUsageNotice, Storage, StorageError};
use tokio::sync::{oneshot, watch};

use crate::{PanelCapability, receiver::event_capability};

mod lifecycle;
mod reports;
pub(crate) use lifecycle::TrustChange;
use lifecycle::{Daily, MaintenanceRequest};
pub use lifecycle::{
    MaintenanceAction, MaintenanceResult, MaintenanceWait, PanelTrustChange, UsageOverview,
};
use reports::Reports;

pub const QUEUE_CAPACITY: usize = 128;
pub const NORMAL_QUEUE_CAPACITY: usize = 96;
pub const NORMAL_BATCH_SIZE: usize = 16;
pub const NORMAL_FLUSH: Duration = Duration::from_secs(1);
pub const SHUTDOWN_BUDGET: Duration = Duration::from_secs(2);
const FAIRNESS_LIMIT: usize = 8;
const NOTIFICATION_CAPACITY: usize = 128;
const SQLITE_CONTENDED_WAIT: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PipelineError {
    Capacity,
    Stopped,
    Storage(StorageError),
    ShutdownPending,
}

impl PipelineError {
    pub fn ack(&self) -> Ack {
        match self {
            Self::Storage(StorageError::InvalidInput(_)) => Ack::Rejected,
            _ => Ack::Busy,
        }
    }
}

/// What a provider said about a session or an account outside its event stream. It changes no
/// session state, and only the latest one matters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderReport {
    /// The provider's own titles of sessions, stored together so that one reading takes one
    /// place in the queue. Ignored for a session that is not stored.
    pub titles: Vec<(SessionKey, SessionTitle)>,
    pub usage: Option<UsageReport>,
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
    pub storage_health: StorageHealth,
    pub maintenance_error: Option<StorageError>,
    pub abandoned_normal_events: u64,
    pub pending_normal_events: usize,
    pub pending_important_events: usize,
    pub durable_important_events: u64,
    pub failed_important_events: u64,
    /// A writer panic may occur after SQLite committed. These results require reconciliation.
    pub unconfirmed_important_events: u64,
    pub unconfirmed_normal_events: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum StorageHealth {
    #[default]
    Healthy,
    Busy(StorageError),
    ManualRetryRequired(StorageError),
}

pub struct EventCoordinator {
    shared: Arc<Shared>,
    writer: Mutex<Option<JoinHandle<()>>>,
}

impl EventCoordinator {
    /// Takes exclusive ownership of the storage connection for this pipeline.
    pub fn start(storage: Storage, limits: RegistryLimits) -> io::Result<Self> {
        Self::start_inner(storage, limits, false, None)
    }

    /// Schedule one idle maintenance cycle on startup and approximately every 24 hours.
    pub fn start_with_lifecycle(storage: Storage, limits: RegistryLimits) -> io::Result<Self> {
        Self::start_inner(storage, limits, true, None)
    }

    pub(crate) fn start_runtime(
        storage: Storage,
        limits: RegistryLimits,
        lease: Arc<klauvie_storage::RuntimeLease>,
        revision: watch::Sender<u64>,
    ) -> io::Result<Self> {
        Self::start_inner(storage, limits, true, Some((lease, revision)))
    }

    fn start_inner(
        mut storage: Storage,
        limits: RegistryLimits,
        automatic: bool,
        runtime: Option<(Arc<klauvie_storage::RuntimeLease>, watch::Sender<u64>)>,
    ) -> io::Result<Self> {
        storage
            .set_busy_timeout(SQLITE_CONTENDED_WAIT)
            .map_err(io::Error::other)?;
        let registry = SessionRegistry::new(limits).map_err(io::Error::other)?;
        let (lease, revision) = match runtime {
            Some((lease, revision)) => (Some(lease), revision),
            None => (None, watch::channel(0).0),
        };
        let shared = Arc::new(Shared::new(registry, revision));
        let worker = Arc::clone(&shared);
        let writer = thread::Builder::new()
            .name("klauvie-event-writer".into())
            .spawn(move || {
                let _exit = WriterExit(&worker);
                run(&worker, &mut storage, automatic.then(Daily::new));
                drop(storage);
                drop(lease);
            })?;
        Ok(Self {
            shared,
            writer: Mutex::new(Some(writer)),
        })
    }

    pub fn submit(
        &self,
        event: NormalizedEvent,
        evidence: SignalEvidence,
    ) -> Result<Submission, PipelineError> {
        self.submit_with_content(event, evidence, None)
    }

    /// Like [`Self::submit`], with the question or permission content for the notification the
    /// event may raise. Content is stored only with a matching attention notification.
    pub fn submit_with_content(
        &self,
        event: NormalizedEvent,
        evidence: SignalEvidence,
        content: Option<AttentionContent>,
    ) -> Result<Submission, PipelineError> {
        let session = event.session_key();
        let priority = match (&session, evidence, event.kind) {
            (Some(_), SignalEvidence::LiveVerified, EventKind::Attention(_)) => Priority::P1,
            // An answer notifies nobody, but until it is stored the question still waits, and its
            // popup and Vie's line with it.
            (
                Some(_),
                SignalEvidence::LiveVerified,
                EventKind::Stop | EventKind::QuestionAnswered,
            ) => Priority::P2,
            _ => Priority::P3,
        };
        let mut state = self.shared.lock();
        state.ensure_writable()?;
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
            content,
            evidence,
            session,
            priority,
            queued_at: Instant::now(),
            completion,
        });
        if priority == Priority::P3 {
            state.status.pending_normal_events += 1;
        } else {
            state.status.pending_important_events += 1;
        }
        self.shared.changed.notify_one();
        Ok(submission)
    }

    /// Limit live verification to these trusted capabilities. Queued events outside them commit
    /// as observed only, and sessions verified by configurations no longer listed become last
    /// known. Coordinators without a gate keep the caller's evidence unchanged.
    pub(crate) fn set_trust_gate(&self, gate: TrustGate) {
        let mut state = self.shared.lock();
        let forgotten = state
            .registry
            .forget_verified_unless(|provider, configuration| {
                configuration.is_some_and(|configuration| {
                    gate.iter()
                        .any(|(known, id, _)| *known == provider && id == configuration)
                })
            });
        state.trust_gate = Some(gate);
        if forgotten != 0 {
            self.shared.publish_revision();
        }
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
        state.ensure_writable()?;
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

    /// The provider's sessions, the most recently seen first, with the time of their last event.
    pub fn recent_sessions(
        &self,
        provider: Provider,
        limit: usize,
    ) -> Vec<(SessionKey, SystemTime)> {
        let mut sessions: Vec<_> = self
            .shared
            .lock()
            .registry
            .sessions()
            .filter(|snapshot| snapshot.session.key.provider == provider)
            .map(|snapshot| {
                let session = snapshot.session;
                (session.key.clone(), session.last_seen_at)
            })
            .collect();
        sessions.sort_unstable_by_key(|(_, seen)| std::cmp::Reverse(*seen));
        sessions.truncate(limit);
        sessions
    }

    pub fn next_notification(&self) -> Option<NotificationEvent> {
        self.shared.lock().notices.pop_front()
    }

    /// Queues a report behind ready event work. A waiting report about the same sessions and
    /// account is replaced, so frequent reports cannot pile up.
    pub fn submit_report(&self, report: ProviderReport) -> Result<(), PipelineError> {
        let mut state = self.shared.lock();
        state.ensure_writable()?;
        if !state.reports.push(report) {
            return Err(PipelineError::Capacity);
        }
        self.shared.changed.notify_one();
        Ok(())
    }

    /// The oldest stored limit notice nobody has shown yet.
    pub fn next_usage_notice(&self) -> Option<RaisedUsageNotice> {
        self.shared.lock().reports.next_notice()
    }

    /// Close admission, drain priority work and flush normal work within the shutdown budget.
    pub fn shutdown(self) -> Result<PipelineStatus, PipelineError> {
        let deadline = self.begin_shutdown();
        loop {
            if let Some(status) = self.poll_shutdown()? {
                return Ok(status);
            }
            if Instant::now() >= deadline {
                return Err(PipelineError::ShutdownPending);
            }
            thread::sleep(Duration::from_millis(2));
        }
    }

    pub fn begin_shutdown(&self) -> Instant {
        let mut state = self.shared.lock();
        let deadline = *state
            .shutdown_at
            .get_or_insert_with(|| Instant::now() + SHUTDOWN_BUDGET);
        state.maintenance.take();
        self.shared.changed.notify_one();
        deadline
    }

    /// Join only a completed thread. Pending work keeps the database and lease owned.
    pub fn poll_shutdown(&self) -> Result<Option<PipelineStatus>, PipelineError> {
        let mut handle = self
            .writer
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        if let Some(writer) = handle.as_ref() {
            if !writer.is_finished() {
                return Ok(None);
            }
            let writer = handle.take().expect("finished writer exists");
            // WriterExit records a panic as a critical failure before the thread completes.
            let _ = writer.join();
        }
        Ok(Some(self.status()))
    }
}

impl Drop for EventCoordinator {
    fn drop(&mut self) {
        self.begin_shutdown();
    }
}

impl std::fmt::Display for PipelineError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Capacity => f.write_str("event queue is full"),
            Self::Stopped => f.write_str("event writer stopped"),
            Self::Storage(error) => error.fmt(f),
            Self::ShutdownPending => f.write_str("event writer still draining"),
        }
    }
}

impl std::error::Error for PipelineError {}

struct Shared {
    state: Mutex<State>,
    changed: Condvar,
    revision: watch::Sender<u64>,
}

struct WriterExit<'a>(&'a Shared);

impl Drop for WriterExit<'_> {
    fn drop(&mut self) {
        if thread::panicking() {
            let mut state = self.0.lock();
            state.status.storage_health =
                StorageHealth::ManualRetryRequired(StorageError::Io(io::ErrorKind::Other));
            let queued_normal = state
                .queue
                .jobs
                .iter()
                .filter(|job| job.priority == Priority::P3)
                .count();
            let queued_important = state.queue.jobs.len() - queued_normal;
            state.status.failed_normal_events += queued_normal as u64;
            state.status.failed_important_events += queued_important as u64;
            state.status.unconfirmed_normal_events +=
                (state.status.pending_normal_events - queued_normal) as u64;
            state.status.unconfirmed_important_events +=
                (state.status.pending_important_events - queued_important) as u64;
            state.status.pending_normal_events = 0;
            state.status.pending_important_events = 0;
            state.queue.jobs.clear();
            state.maintenance.take();
        }
    }
}

impl Shared {
    fn new(registry: SessionRegistry, revision: watch::Sender<u64>) -> Self {
        Self {
            state: Mutex::new(State {
                queue: Schedule::default(),
                registry,
                trust_gate: None,
                notices: VecDeque::new(),
                reports: Reports::default(),
                status: PipelineStatus::default(),
                maintenance: None,
                maintenance_failure: None,
                shutdown_at: None,
            }),
            changed: Condvar::new(),
            revision,
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    fn next_work(&self, daily: Option<Instant>) -> Option<Work> {
        let mut state = self.lock();
        loop {
            let now = Instant::now();
            if matches!(
                state.status.storage_health,
                StorageHealth::ManualRetryRequired(_)
            ) {
                while let Some(job) = state.queue.jobs.pop_front() {
                    if let Some(send) = job.completion {
                        state.status.pending_important_events -= 1;
                        state.status.failed_important_events += 1;
                        let _ = send.send(state.ensure_writable().map(|()| Ack::Busy));
                    } else {
                        state.status.pending_normal_events -= 1;
                        state.status.failed_normal_events += 1;
                    }
                }
                state.maintenance.take();
                state.reports.clear();
                return None;
            }
            if state.shutdown_at.is_some_and(|deadline| now >= deadline) {
                let before = state.queue.jobs.len();
                state.queue.jobs.retain(|job| job.priority != Priority::P3);
                let lost = before - state.queue.jobs.len();
                state.status.pending_normal_events -= lost;
                state.status.abandoned_normal_events += lost as u64;
            }
            let closing = state.shutdown_at.is_some();
            if let Some(mut batch) = state.queue.take(now, closing) {
                for job in &mut batch {
                    let capability = match job.evidence {
                        SignalEvidence::ObservedOnly => continue,
                        SignalEvidence::ApprovedSource => Some(PanelCapability::Stop),
                        SignalEvidence::LiveVerified => event_capability(&job.event),
                    };
                    let configuration = job.event.metadata.configuration.as_ref();
                    if !trusted(
                        &state.trust_gate,
                        job.event.provider,
                        configuration,
                        capability,
                    ) {
                        job.evidence = SignalEvidence::ObservedOnly;
                    }
                }
                return Some(Work::Events(batch));
            }
            if state.shutdown_at.is_some() {
                return None;
            }
            if let Some(request) = state.maintenance.take() {
                return Some(Work::Requested(request));
            }
            if let Some(report) = state.reports.take() {
                return Some(Work::Report(report));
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

    fn publish_revision(&self) {
        self.revision
            .send_modify(|revision| *revision = revision.saturating_add(1));
    }
}

struct State {
    queue: Schedule,
    registry: SessionRegistry,
    /// Trusted capabilities; None when the caller decides evidence alone.
    trust_gate: Option<TrustGate>,
    notices: VecDeque<NotificationEvent>,
    reports: Reports,
    status: PipelineStatus,
    maintenance: Option<MaintenanceRequest>,
    maintenance_failure: Option<lifecycle::MaintenanceKind>,
    shutdown_at: Option<Instant>,
}

impl State {
    fn ensure_writable(&self) -> Result<(), PipelineError> {
        if self.shutdown_at.is_some() {
            return Err(PipelineError::Stopped);
        }
        if let StorageHealth::ManualRetryRequired(error) = &self.status.storage_health {
            return Err(PipelineError::Storage(error.clone()));
        }
        Ok(())
    }

    fn record_storage_error(&mut self, error: &StorageError) {
        match error {
            StorageError::Busy => self.status.storage_health = StorageHealth::Busy(error.clone()),
            _ if error.is_write_rejection() => {}
            _ => self.status.storage_health = StorageHealth::ManualRetryRequired(error.clone()),
        }
    }
}

struct Job {
    event: NormalizedEvent,
    content: Option<AttentionContent>,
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
    Report(ProviderReport),
    Daily,
}

fn run(shared: &Shared, storage: &mut Storage, mut daily: Option<Daily>) {
    while let Some(work) = shared.next_work(daily.as_ref().map(Daily::due)) {
        match work {
            Work::Events(batch) => run_batch(shared, storage, batch),
            Work::Requested(request) => {
                lifecycle::run_request(shared, storage, &mut daily, request)
            }
            Work::Report(report) => reports::store(shared, storage, report),
            Work::Daily => {
                if let Some(daily) = &mut daily {
                    daily.step(shared, storage);
                }
            }
        }
    }
}

/// The end of a session Klauvie does not know. Claude's editor extension opens and closes
/// sessions nobody ever typed in, and a session the user deleted from the history still ends
/// later: neither may appear as a session. An end with a provider sequence is kept, because it
/// is the watermark that holds back older events.
fn says_nothing_alone(event: &NormalizedEvent) -> bool {
    event.kind == EventKind::SessionEnd && event.trusted_sequence.is_none()
}

fn run_batch(shared: &Shared, storage: &mut Storage, batch: Vec<Job>) {
    let result = storage.transaction(|tx| {
        batch
            .iter()
            .map(|job| {
                let previous = job
                    .session
                    .as_ref()
                    .map(|key| tx.session_checkpoint(key))
                    .transpose()?
                    .flatten();
                if previous.is_none() && says_nothing_alone(&job.event) {
                    return Ok(None);
                }
                let receipt = match tx.insert_event(&job.event, job.evidence)? {
                    EventInsert::Duplicate(_) => return Ok(None),
                    EventInsert::Inserted(receipt) => receipt,
                };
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
                    if let (NotificationKind::NeedsAttention(kind), Some(content)) =
                        (notice.kind, &job.content)
                        && content.describes(kind)
                    {
                        tx.insert_notification_content(receipt, content)?;
                    }
                }
                Ok(Some(change))
            })
            .collect::<klauvie_storage::Result<Vec<Option<PersistedChange>>>>()
    });
    finish_batch(shared, batch, result);
}

/// Trusted `(provider, configuration, capability)` triples.
pub(crate) type TrustGate = BTreeSet<(Provider, ConfigurationId, PanelCapability)>;

fn trusted(
    gate: &Option<TrustGate>,
    provider: Provider,
    configuration: Option<&ConfigurationId>,
    capability: Option<PanelCapability>,
) -> bool {
    gate.as_ref().is_none_or(|gate| {
        configuration
            .zip(capability)
            .is_some_and(|(configuration, capability)| {
                gate.contains(&(provider, configuration.clone(), capability))
            })
    })
}

fn finish_batch(
    shared: &Shared,
    batch: Vec<Job>,
    result: klauvie_storage::Result<Vec<Option<PersistedChange>>>,
) {
    let mut state = shared.lock();
    match result {
        Ok(changes) => {
            state.status.storage_health = StorageHealth::Healthy;
            state.status.committed_batches = state.status.committed_batches.saturating_add(1);
            let mut completed = Vec::with_capacity(batch.len());
            for (job, change) in batch.into_iter().zip(changes) {
                let ack = if let Some(mut change) = change {
                    // Trust was revoked or narrowed while this batch was being written.
                    if !trusted(
                        &state.trust_gate,
                        job.event.provider,
                        change.configuration(),
                        event_capability(&job.event),
                    ) {
                        change.withdraw_verification();
                    }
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
                    state.status.pending_important_events -= 1;
                    state.status.durable_important_events += 1;
                    completed.push((completion, ack));
                } else {
                    state.status.pending_normal_events -= 1;
                }
            }
            shared.publish_revision();
            for (completion, ack) in completed {
                let _ = completion.send(Ok(ack));
            }
        }
        Err(error) => {
            state.record_storage_error(&error);
            let error = PipelineError::Storage(error);
            state.status.last_error = Some(error.clone());
            for job in batch {
                if let Some(completion) = job.completion {
                    state.status.pending_important_events -= 1;
                    state.status.failed_important_events += 1;
                    let _ = completion.send(Err(error.clone()));
                } else {
                    state.status.pending_normal_events -= 1;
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
            turn: None,
            agents: Default::default(),
            asks_in_text: false,
        };
        Job {
            session: event.session_key(),
            event,
            content: None,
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

    #[test]
    fn expired_shutdown_drops_only_waiting_p3_and_cancels_maintenance() {
        let shared = Shared::new(
            SessionRegistry::new(RegistryLimits::default()).unwrap(),
            watch::channel(0).0,
        );
        let (complete, cancelled) = oneshot::channel();
        let coordinator = EventCoordinator {
            shared: Arc::new(shared),
            writer: Mutex::new(None),
        };
        {
            let mut state = coordinator.shared.lock();
            let now = Instant::now();
            state.queue.jobs.extend([
                job("normal", Priority::P3, now),
                job("review", Priority::P2, now),
                job("attention", Priority::P1, now),
            ]);
            state.status.pending_normal_events = 1;
            state.status.pending_important_events = 2;
            state.maintenance = Some(MaintenanceRequest {
                action: MaintenanceAction::Measure,
                completion: complete,
            });
        }
        coordinator.begin_shutdown();
        coordinator.shared.lock().shutdown_at = Some(Instant::now());
        let shared = &coordinator.shared;
        for expected in ["attention", "review"] {
            let Some(Work::Events(batch)) = shared.next_work(Some(Instant::now())) else {
                panic!("important work must drain");
            };
            assert_eq!(ids(batch), [expected]);
        }
        assert!(cancelled.blocking_recv().is_err());
        assert!(shared.next_work(Some(Instant::now())).is_none());
        assert_eq!(coordinator.status().abandoned_normal_events, 1);
    }

    #[test]
    fn shutdown_timeout_keeps_transaction_and_instance_lease_owned_until_completion() {
        let temp = tempfile::tempdir().unwrap();
        let directory = temp.path().join("data");
        let lease = Arc::new(
            klauvie_storage::RuntimeLease::acquire(&directory)
                .unwrap()
                .unwrap(),
        );
        let mut storage = Storage::open(&directory).unwrap();
        let (started, wait_for_transaction) = std::sync::mpsc::channel();
        let (unblock, wait_for_release) = std::sync::mpsc::channel();
        let (closed, wait_for_storage_close) = std::sync::mpsc::channel();
        let (finish, wait_for_shutdown) = std::sync::mpsc::channel();
        let worker_lease = lease.clone();
        let writer = thread::spawn(move || {
            let result = storage.transaction(|_| {
                started.send(()).unwrap();
                wait_for_release.recv().unwrap();
                Ok(())
            });
            drop(storage);
            closed.send(()).unwrap();
            wait_for_shutdown.recv().unwrap();
            drop(worker_lease);
            result.unwrap();
        });
        let coordinator = EventCoordinator {
            shared: Arc::new(Shared::new(
                SessionRegistry::new(RegistryLimits::default()).unwrap(),
                watch::channel(0).0,
            )),
            writer: Mutex::new(Some(writer)),
        };
        wait_for_transaction.recv().unwrap();
        drop(lease);
        let started = Instant::now();
        assert_eq!(coordinator.shutdown(), Err(PipelineError::ShutdownPending));
        assert!(started.elapsed() >= SHUTDOWN_BUDGET);
        assert!(started.elapsed() < SHUTDOWN_BUDGET + Duration::from_secs(6));
        assert!(
            klauvie_storage::RuntimeLease::acquire(&directory)
                .unwrap()
                .is_none()
        );
        assert_eq!(
            Storage::delete_all_local_data(&directory, klauvie_storage::DeleteConsent::Confirmed),
            Err(StorageError::Busy)
        );
        unblock.send(()).unwrap();
        wait_for_storage_close
            .recv_timeout(Duration::from_secs(3))
            .unwrap();
        assert_eq!(
            Storage::delete_all_local_data(&directory, klauvie_storage::DeleteConsent::Confirmed),
            Err(StorageError::Busy)
        );
        finish.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if klauvie_storage::RuntimeLease::acquire(&directory)
                .unwrap()
                .is_some()
            {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "transaction and lease did not release"
            );
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn parallel_sessions_exhaust_only_their_priority_budget_and_p2_keeps_its_predecessor() {
        let coordinator = EventCoordinator {
            shared: Arc::new(Shared::new(
                SessionRegistry::new(RegistryLimits::default()).unwrap(),
                watch::channel(0).0,
            )),
            writer: Mutex::new(None),
        };
        thread::scope(|scope| {
            for thread_id in 0..8 {
                let pipeline = &coordinator;
                scope.spawn(move || {
                    for index in 0..12 {
                        let name = format!("fixture-{thread_id}-{index}");
                        let event = job(&name, Priority::P3, Instant::now()).event;
                        assert!(matches!(
                            pipeline.submit(event, SignalEvidence::ObservedOnly),
                            Ok(Submission::Queued)
                        ));
                    }
                });
            }
        });
        assert_eq!(coordinator.status().queued, NORMAL_QUEUE_CAPACITY);
        let extra = job("overflow", Priority::P3, Instant::now()).event;
        assert!(matches!(
            coordinator.submit(extra, SignalEvidence::ObservedOnly),
            Err(PipelineError::Capacity)
        ));
        let mut review = job("fixture-0-0", Priority::P2, Instant::now()).event;
        review.kind = EventKind::Stop;
        assert!(matches!(
            coordinator.submit(review, SignalEvidence::LiveVerified),
            Ok(Submission::Pending(_))
        ));
        for index in 0..(QUEUE_CAPACITY - NORMAL_QUEUE_CAPACITY - 1) {
            let mut event = job(&format!("p1-{index}"), Priority::P1, Instant::now()).event;
            event.kind = EventKind::Attention(klauvie_domain::AttentionKind::Permission);
            assert!(matches!(
                coordinator.submit(event, SignalEvidence::LiveVerified),
                Ok(Submission::Pending(_))
            ));
        }
        let mut rejected = job("p1-overflow", Priority::P1, Instant::now()).event;
        rejected.kind = EventKind::Attention(klauvie_domain::AttentionKind::Permission);
        assert!(matches!(
            coordinator.submit(rejected, SignalEvidence::LiveVerified),
            Err(PipelineError::Capacity)
        ));
        let mut state = coordinator.shared.lock();
        let ready = Instant::now() + NORMAL_FLUSH;
        for _ in 0..FAIRNESS_LIMIT {
            assert!(state.queue.take(ready, false).unwrap()[0].priority == Priority::P1);
        }
        let normal = state.queue.take(ready, false).unwrap();
        assert_eq!(normal.len(), NORMAL_BATCH_SIZE);
        assert!(normal.iter().all(|job| job.priority == Priority::P3));
        let review = state.queue.take(ready, false).unwrap();
        // The scheduler can flush the predecessor earlier as P3, otherwise it travels with P2.
        let has_predecessor = normal
            .iter()
            .any(|job| job.session.as_ref().unwrap().session_id.as_str() == "fixture-0-0");
        assert_eq!(review.len(), if has_predecessor { 1 } else { 2 });
        assert!(review.last().unwrap().priority == Priority::P2);
        if !has_predecessor {
            assert!(review[0].priority == Priority::P3);
        }
    }

    #[test]
    fn writer_panic_marks_inflight_ack_unconfirmed_and_queued_jobs_failed() {
        let shared = Arc::new(Shared::new(
            SessionRegistry::new(RegistryLimits::default()).unwrap(),
            watch::channel(0).0,
        ));
        let coordinator = EventCoordinator {
            shared: shared.clone(),
            writer: Mutex::new(None),
        };
        let mut critical = job("inflight", Priority::P2, Instant::now()).event;
        critical.kind = EventKind::Stop;
        let Submission::Pending(inflight) = coordinator
            .submit(critical, SignalEvidence::LiveVerified)
            .unwrap()
        else {
            panic!("expected durable wait");
        };
        let normal = job("pending", Priority::P3, Instant::now()).event;
        assert!(matches!(
            coordinator.submit(normal, SignalEvidence::ObservedOnly),
            Ok(Submission::Queued)
        ));
        let worker = thread::spawn(move || {
            let _exit = WriterExit(&shared);
            let Some(Work::Events(batch)) = shared.next_work(None) else {
                panic!("expected submitted work");
            };
            assert_eq!(batch.len(), 1);
            panic!("synthetic writer termination");
        });
        assert!(worker.join().is_err());
        assert!(inflight.blocking_recv().is_err());
        let status = coordinator.shutdown().unwrap();
        assert_eq!(status.unconfirmed_important_events, 1);
        assert_eq!(status.durable_important_events, 0);
        assert_eq!(status.failed_important_events, 0);
        assert_eq!(status.failed_normal_events, 1);
        assert!(matches!(
            status.storage_health,
            StorageHealth::ManualRetryRequired(_)
        ));
    }

    #[test]
    fn injected_ioerr_and_full_never_ack_or_publish_failed_commit() {
        for code in [
            rusqlite::ffi::SQLITE_IOERR_WRITE,
            rusqlite::ffi::SQLITE_FULL,
        ] {
            let shared = Arc::new(Shared::new(
                SessionRegistry::new(RegistryLimits::default()).unwrap(),
                watch::channel(0).0,
            ));
            let coordinator = EventCoordinator {
                shared: shared.clone(),
                writer: Mutex::new(None),
            };
            let mut fixture = job("storage-fault", Priority::P2, Instant::now()).event;
            fixture.kind = EventKind::Stop;
            let session = fixture.session_key().unwrap();
            let Submission::Pending(wait) = coordinator
                .submit(fixture.clone(), SignalEvidence::LiveVerified)
                .unwrap()
            else {
                panic!("durable response expected");
            };
            let Some(Work::Events(batch)) = shared.next_work(None) else {
                panic!("queued fixture expected");
            };
            let fault = StorageError::from(rusqlite::Error::SqliteFailure(
                rusqlite::ffi::Error::new(code),
                None,
            ));
            finish_batch(&shared, batch, Err(fault.clone()));
            let error = wait.blocking_recv().unwrap().unwrap_err();
            assert_eq!(error.ack(), Ack::Busy);
            assert_eq!(error, PipelineError::Storage(fault.clone()));
            assert!(coordinator.session(&session).is_none());
            assert!(coordinator.next_notification().is_none());
            assert_eq!(*shared.revision.borrow(), 0);
            assert_eq!(
                coordinator.status().storage_health,
                StorageHealth::ManualRetryRequired(fault)
            );
            assert!(
                coordinator
                    .submit(fixture, SignalEvidence::LiveVerified)
                    .is_err()
            );
        }
    }

    #[test]
    fn trust_revoked_while_a_batch_is_written_never_counts_as_verified() {
        let configuration = ConfigurationId::new(&"a".repeat(64)).unwrap();
        let trust = BTreeSet::from([(
            Provider::Claude,
            configuration.clone(),
            PanelCapability::Stop,
        )]);
        for (gate_after_commit, verified) in [(trust.clone(), true), (BTreeSet::new(), false)] {
            let shared = Arc::new(Shared::new(
                SessionRegistry::new(RegistryLimits::default()).unwrap(),
                watch::channel(0).0,
            ));
            let coordinator = EventCoordinator {
                shared: shared.clone(),
                writer: Mutex::new(None),
            };
            coordinator.set_trust_gate(trust.clone());
            let mut fixture = job("revoked", Priority::P2, Instant::now()).event;
            fixture.kind = EventKind::Stop;
            fixture.metadata.configuration = Some(configuration.clone());
            let session = fixture.session_key().unwrap();
            let Submission::Pending(wait) = coordinator
                .submit(fixture, SignalEvidence::LiveVerified)
                .unwrap()
            else {
                panic!("durable response expected");
            };
            let Some(Work::Events(batch)) = shared.next_work(None) else {
                panic!("queued fixture expected");
            };
            // The gate still allowed the event when the writer took it.
            assert_eq!(batch[0].evidence, SignalEvidence::LiveVerified);
            let change =
                SessionRegistry::plan_persisted(batch[0].event.clone(), batch[0].evidence, 1, None)
                    .unwrap();

            coordinator.set_trust_gate(gate_after_commit);
            finish_batch(&shared, batch, Ok(vec![Some(change)]));

            // What happened is kept and shown either way; only the verification differs.
            assert_eq!(wait.blocking_recv().unwrap().unwrap(), Ack::Durable);
            assert!(coordinator.session(&session).is_some());
            assert!(coordinator.next_notification().is_some());
            assert_eq!(shared.lock().registry.is_verified(&session), verified);
        }
    }
}
