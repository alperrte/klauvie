//! RuntimeService: one actor thread owns the `RuntimeHost`. Callers send requests through a
//! bounded queue and await a one-shot reply, so the host's single maintenance slot is never
//! raced by concurrent UI commands.

use std::{
    collections::{HashSet, VecDeque},
    future::{Future, pending},
    io,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicBool, Ordering},
        mpsc as std_mpsc,
    },
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

use klauvie_integrations::{
    Launch, MaintenanceAction, MaintenanceResult, PipelineError, RuntimeError, RuntimeHost,
    ShutdownOutcome, SilentPendingSummary,
};
use tokio::sync::{mpsc, oneshot, watch};

use crate::{
    AppError,
    dto::{DashboardView, HealthView, MutationOutcome, Receipt, Revision},
    mapping,
};

/// Requests beyond this many queued ones are refused with `AppError::Busy`.
pub const QUEUE_CAPACITY: usize = 32;
/// Pause between attempts while the runtime's single maintenance slot is occupied.
const SLOT_RETRY: Duration = Duration::from_millis(10);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceConfig {
    /// Deadline for dashboard and health reads, counted from enqueueing.
    pub read_timeout: Duration,
    /// Deadline for mark-read, dismiss and retry, counted from enqueueing.
    pub maintenance_timeout: Duration,
    /// Revision changes within this window produce one change event.
    pub revision_debounce: Duration,
}

impl Default for ServiceConfig {
    fn default() -> Self {
        Self {
            read_timeout: Duration::from_secs(5),
            maintenance_timeout: Duration::from_secs(10),
            revision_debounce: Duration::from_millis(16),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownReport {
    /// The runtime released its resources, or never owned any.
    Stopped,
    /// Work is still draining in the background. The instance lease stays held until it ends.
    Draining,
    /// The runtime reported an error while stopping.
    Failed,
    /// The actor did not answer within the wait budget.
    TimedOut,
}

/// Commands the desktop shell exposes. A fake implementation backs UI command tests.
///
/// Every method queues its request before returning, so the returned future borrows nothing.
pub trait DashboardBackend: Send + Sync + 'static {
    fn dashboard(&self) -> impl Future<Output = Result<DashboardView, AppError>> + Send + 'static;
    fn health(&self) -> impl Future<Output = Result<HealthView, AppError>> + Send + 'static;
    fn mark_read(
        &self,
        receipt: Receipt,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static;
    fn dismiss(
        &self,
        receipt: Receipt,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static;
    fn acknowledge_pending_summary(
        &self,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static;
    fn retry_runtime(&self) -> impl Future<Output = Result<(), AppError>> + Send + 'static;
}

type Reply<T> = oneshot::Sender<Result<T, AppError>>;

enum Request {
    Dashboard(Reply<DashboardView>),
    Health(Reply<HealthView>),
    MarkRead(Receipt, Reply<MutationOutcome>),
    Dismiss(Receipt, Reply<MutationOutcome>),
    AcknowledgePendingSummary(Reply<()>),
    Retry(Reply<()>),
}

struct Envelope {
    request: Request,
    deadline: Instant,
}

impl Envelope {
    fn reject(self, error: AppError) {
        fn answer<T>(reply: Reply<T>, error: AppError) {
            // The caller may have stopped waiting; nothing else needs the answer.
            let _ = reply.send(Err(error));
        }
        match self.request {
            Request::Dashboard(reply) => answer(reply, error),
            Request::Health(reply) => answer(reply, error),
            Request::MarkRead(_, reply) | Request::Dismiss(_, reply) => answer(reply, error),
            Request::AcknowledgePendingSummary(reply) | Request::Retry(reply) => {
                answer(reply, error);
            }
        }
    }
}

struct Report {
    receiver: std_mpsc::Receiver<ShutdownReport>,
    outcome: Option<ShutdownReport>,
}

pub struct RuntimeService {
    requests: mpsc::Sender<Envelope>,
    accepting: AtomicBool,
    stop: watch::Sender<bool>,
    config: ServiceConfig,
    report: Mutex<Report>,
    actor: Mutex<Option<JoinHandle<()>>>,
}

impl RuntimeService {
    /// Starts the actor thread. `launch` runs on that thread now and again on a manual retry
    /// while no host is running. `on_change` receives coalesced data revisions.
    pub fn spawn<L, C>(launch: L, config: ServiceConfig, on_change: C) -> io::Result<Self>
    where
        L: FnMut() -> Result<Launch, RuntimeError> + Send + 'static,
        C: Fn(Revision) + Send + 'static,
    {
        let (requests, queue) = mpsc::channel(QUEUE_CAPACITY);
        let (stop, stop_signal) = watch::channel(false);
        let (report_sender, receiver) = std_mpsc::channel();
        let actor = thread::Builder::new()
            .name("klauvie-runtime-service".into())
            .spawn(move || {
                let report = match tokio::runtime::Builder::new_current_thread()
                    .enable_time()
                    .build()
                {
                    Ok(runtime) => runtime.block_on(
                        Actor::new(Box::new(launch), config, Box::new(on_change))
                            .run(queue, stop_signal),
                    ),
                    Err(_) => ShutdownReport::Failed,
                };
                let _ = report_sender.send(report);
            })?;
        Ok(Self {
            requests,
            accepting: AtomicBool::new(true),
            stop,
            config,
            report: Mutex::new(Report {
                receiver,
                outcome: None,
            }),
            actor: Mutex::new(Some(actor)),
        })
    }

    /// Stops accepting requests, answers queued ones with `ShuttingDown`, then shuts the host
    /// down on the actor thread. Waits at most `wait`. Safe to call more than once.
    pub fn shutdown(&self, wait: Duration) -> ShutdownReport {
        self.accepting.store(false, Ordering::Release);
        self.stop.send_replace(true);
        let mut report = self.report.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(outcome) = report.outcome {
            return outcome;
        }
        let outcome = match report.receiver.recv_timeout(wait) {
            Ok(outcome) => outcome,
            Err(std_mpsc::RecvTimeoutError::Timeout) => return ShutdownReport::TimedOut,
            Err(std_mpsc::RecvTimeoutError::Disconnected) => ShutdownReport::Failed,
        };
        report.outcome = Some(outcome);
        // The actor sends its report as its last step, so joining does not block for long.
        if let Some(actor) = self
            .actor
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
        {
            let _ = actor.join();
        }
        outcome
    }

    fn send<T: Send + 'static>(
        &self,
        timeout: Duration,
        request: impl FnOnce(Reply<T>) -> Request,
    ) -> impl Future<Output = Result<T, AppError>> + Send + 'static {
        let (reply, response) = oneshot::channel();
        let queued = if self.accepting.load(Ordering::Acquire) {
            self.requests
                .try_send(Envelope {
                    request: request(reply),
                    deadline: Instant::now() + timeout,
                })
                .map_err(|error| match error {
                    mpsc::error::TrySendError::Full(_) => AppError::Busy,
                    mpsc::error::TrySendError::Closed(_) => AppError::ShuttingDown,
                })
        } else {
            Err(AppError::ShuttingDown)
        };
        async move {
            queued?;
            // A dropped reply means the actor stopped before answering.
            response.await.unwrap_or(Err(AppError::ShuttingDown))
        }
    }
}

impl DashboardBackend for RuntimeService {
    fn dashboard(&self) -> impl Future<Output = Result<DashboardView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::Dashboard)
    }

    fn health(&self) -> impl Future<Output = Result<HealthView, AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::Health)
    }

    fn mark_read(
        &self,
        receipt: Receipt,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::MarkRead(receipt, reply)
        })
    }

    fn dismiss(
        &self,
        receipt: Receipt,
    ) -> impl Future<Output = Result<MutationOutcome, AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, move |reply| {
            Request::Dismiss(receipt, reply)
        })
    }

    fn acknowledge_pending_summary(
        &self,
    ) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.read_timeout, Request::AcknowledgePendingSummary)
    }

    fn retry_runtime(&self) -> impl Future<Output = Result<(), AppError>> + Send + 'static {
        self.send(self.config.maintenance_timeout, Request::Retry)
    }
}

impl Drop for RuntimeService {
    /// Requests shutdown without waiting. The host's own drop does not block either.
    fn drop(&mut self) {
        self.accepting.store(false, Ordering::Release);
        self.stop.send_replace(true);
    }
}

type LaunchFn = Box<dyn FnMut() -> Result<Launch, RuntimeError> + Send>;
type ChangeFn = Box<dyn Fn(Revision) + Send>;

enum Event {
    Stop,
    Request(Envelope),
    RevisionChanged(bool),
    Flush,
}

struct Actor {
    launch: LaunchFn,
    on_change: ChangeFn,
    config: ServiceConfig,
    host: Option<Box<RuntimeHost>>,
    /// Why no host is running: `AlreadyRunning` or `RuntimeUnavailable`.
    unavailable: AppError,
    revisions: Option<watch::Receiver<u64>>,
    /// Added to host revisions so the UI's revision keeps rising across a relaunch.
    revision_offset: u64,
    last_revision: u64,
    last_emitted: u64,
    /// Held until the UI acknowledges it, so a reload or race cannot lose it.
    pending: Option<SilentPendingSummary>,
    /// Receipts in the most recent view. Mutations accept only these.
    known_receipts: HashSet<i64>,
}

impl Actor {
    fn new(launch: LaunchFn, config: ServiceConfig, on_change: ChangeFn) -> Self {
        Self {
            launch,
            on_change,
            config,
            host: None,
            unavailable: AppError::RuntimeUnavailable,
            revisions: None,
            revision_offset: 0,
            last_revision: 0,
            last_emitted: 0,
            pending: None,
            known_receipts: HashSet::new(),
        }
    }

    async fn run(
        mut self,
        mut queue: mpsc::Receiver<Envelope>,
        mut stop: watch::Receiver<bool>,
    ) -> ShutdownReport {
        self.launch_host();
        let mut backlog = VecDeque::new();
        let mut flush_at: Option<tokio::time::Instant> = None;
        loop {
            if *stop.borrow() {
                break;
            }
            let event = match backlog.pop_front() {
                Some(envelope) => Event::Request(envelope),
                None => {
                    tokio::select! {
                        biased;
                        _ = stop.changed() => Event::Stop,
                        () = sleep_until(flush_at) => Event::Flush,
                        changed = revision_changed(self.revisions.as_mut()) => {
                            Event::RevisionChanged(changed)
                        }
                        envelope = queue.recv() => envelope.map_or(Event::Stop, Event::Request),
                    }
                }
            };
            match event {
                Event::Stop => break,
                Event::Flush => {
                    flush_at = None;
                    self.emit_revision();
                }
                Event::RevisionChanged(true) => {
                    flush_at.get_or_insert_with(|| {
                        tokio::time::Instant::now() + self.config.revision_debounce
                    });
                }
                // The host dropped its sender; stop polling a closed channel.
                Event::RevisionChanged(false) => self.revisions = None,
                Event::Request(envelope) => {
                    if Instant::now() >= envelope.deadline {
                        envelope.reject(AppError::Timeout);
                        continue;
                    }
                    let handled =
                        interruptible(&mut stop, self.handle(envelope, &mut backlog, &mut queue))
                            .await;
                    if handled.is_none() {
                        break;
                    }
                }
            }
        }
        self.stop(queue, backlog)
    }

    async fn handle(
        &mut self,
        envelope: Envelope,
        backlog: &mut VecDeque<Envelope>,
        queue: &mut mpsc::Receiver<Envelope>,
    ) {
        let deadline = envelope.deadline;
        match envelope.request {
            Request::Dashboard(reply) => {
                let waiters = coalesce_dashboard((deadline, reply), backlog, queue);
                let latest = waiters.iter().map(|(at, _)| *at).max().unwrap_or(deadline);
                answer_by_deadline(waiters, self.dashboard(latest)).await;
            }
            Request::Health(reply) => {
                let result = self
                    .host
                    .as_ref()
                    .map(|host| mapping::health_view(&host.health()))
                    .ok_or(self.unavailable);
                let _ = reply.send(result);
            }
            Request::MarkRead(receipt, reply) => {
                let _ = reply.send(self.mutate(receipt, false, deadline).await);
            }
            Request::Dismiss(receipt, reply) => {
                let _ = reply.send(self.mutate(receipt, true, deadline).await);
            }
            Request::AcknowledgePendingSummary(reply) => {
                self.pending = None;
                let _ = reply.send(Ok(()));
            }
            Request::Retry(reply) => {
                let _ = reply.send(self.retry());
            }
        }
    }

    fn launch_host(&mut self) {
        match (self.launch)() {
            Ok(Launch::Host(mut host)) => {
                self.revision_offset = self.last_revision.max(self.last_emitted);
                if let Some(summary) = host.take_silent_pending_summary() {
                    self.pending = Some(summary);
                }
                self.revisions = Some(host.subscribe());
                self.host = Some(host);
            }
            Ok(Launch::FocusExistingInstance) => self.unavailable = AppError::AlreadyRunning,
            Err(_) => self.unavailable = AppError::RuntimeUnavailable,
        }
    }

    fn retry(&mut self) -> Result<(), AppError> {
        let Some(host) = self.host.as_mut() else {
            self.launch_host();
            return if self.host.is_some() {
                Ok(())
            } else {
                Err(self.unavailable)
            };
        };
        let result = host.retry().map_err(AppError::from);
        if let Some(summary) = host.take_silent_pending_summary() {
            self.pending = Some(summary);
        }
        result
    }

    fn revision(&mut self, host_revision: u64) -> Revision {
        let revision = self.revision_offset.saturating_add(host_revision);
        self.last_revision = self.last_revision.max(revision);
        Revision(revision)
    }

    fn emit_revision(&mut self) {
        let Some(host_revision) = self.revisions.as_mut().map(|rx| *rx.borrow_and_update()) else {
            return;
        };
        let Revision(revision) = self.revision(host_revision);
        if revision > self.last_emitted {
            self.last_emitted = revision;
            (self.on_change)(Revision(revision));
        }
    }

    async fn dashboard(&mut self, deadline: Instant) -> Result<DashboardView, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        let snapshot = until_deadline(deadline, || host.snapshot(None, None, None)).await?;
        let health = host.health();
        let revision = self.revision(snapshot.revision);
        let view = mapping::dashboard_view(revision, snapshot, &health, self.pending)?;
        self.known_receipts = view
            .notifications
            .iter()
            .map(|item| item.receipt.get())
            .collect();
        Ok(view)
    }

    async fn mutate(
        &mut self,
        receipt: Receipt,
        dismiss: bool,
        deadline: Instant,
    ) -> Result<MutationOutcome, AppError> {
        let host = self.host.as_deref().ok_or(self.unavailable)?;
        if !self.known_receipts.contains(&receipt.get()) {
            return Err(AppError::NotFound);
        }
        // The time comes from this process, never from the UI.
        let at = SystemTime::now();
        let receipt = receipt.get();
        let result = until_deadline(deadline, || {
            host.maintenance(if dismiss {
                MaintenanceAction::Dismiss { receipt, at }
            } else {
                MaintenanceAction::MarkRead { receipt, at }
            })
        })
        .await?;
        match result {
            MaintenanceResult::NotificationChanged(changed) => Ok(MutationOutcome { changed }),
            _ => Err(AppError::Internal),
        }
    }

    fn stop(
        mut self,
        mut queue: mpsc::Receiver<Envelope>,
        backlog: VecDeque<Envelope>,
    ) -> ShutdownReport {
        queue.close();
        for envelope in backlog {
            envelope.reject(AppError::ShuttingDown);
        }
        while let Ok(envelope) = queue.try_recv() {
            envelope.reject(AppError::ShuttingDown);
        }
        let Some(mut host) = self.host.take() else {
            return ShutdownReport::Stopped;
        };
        match host.shutdown() {
            Ok(ShutdownOutcome::Stopped(_)) => ShutdownReport::Stopped,
            Ok(ShutdownOutcome::Draining(_)) => ShutdownReport::Draining,
            Err(_) => ShutdownReport::Failed,
        }
    }
}

type Waiter<T> = (Instant, Reply<T>);

/// Collects every dashboard request already waiting so one snapshot answers all of them.
/// Each keeps its own deadline.
fn coalesce_dashboard(
    first: Waiter<DashboardView>,
    backlog: &mut VecDeque<Envelope>,
    queue: &mut mpsc::Receiver<Envelope>,
) -> Vec<Waiter<DashboardView>> {
    let mut waiters = vec![first];
    let mut rest = VecDeque::with_capacity(backlog.len());
    let mut take = |envelope: Envelope, rest: &mut VecDeque<Envelope>| match envelope.request {
        Request::Dashboard(reply) => waiters.push((envelope.deadline, reply)),
        request => rest.push_back(Envelope {
            request,
            deadline: envelope.deadline,
        }),
    };
    for envelope in backlog.drain(..) {
        take(envelope, &mut rest);
    }
    // Bounded so the local backlog never grows past the queue's own capacity.
    while rest.len() < QUEUE_CAPACITY {
        match queue.try_recv() {
            Ok(envelope) => take(envelope, &mut rest),
            Err(_) => break,
        }
    }
    *backlog = rest;
    waiters
}

/// Shares one result among waiters without stretching any waiter's deadline: a waiter whose
/// deadline passes first gets `Timeout`. When every waiter has given up, the work is dropped;
/// as with any timeout, work already handed to the writer still finishes there.
async fn answer_by_deadline<T: Clone>(
    mut waiters: Vec<Waiter<T>>,
    work: impl Future<Output = Result<T, AppError>>,
) {
    let mut work = std::pin::pin!(work);
    let result = loop {
        let now = Instant::now();
        let (expired, live): (Vec<_>, Vec<_>) = waiters
            .into_iter()
            .partition(|(deadline, _)| *deadline <= now);
        for (_, reply) in expired {
            let _ = reply.send(Err(AppError::Timeout));
        }
        waiters = live;
        let Some(next) = waiters.iter().map(|(deadline, _)| *deadline).min() else {
            return;
        };
        tokio::select! {
            biased;
            result = &mut work => break result,
            () = tokio::time::sleep_until(next.into()) => {}
        }
    };
    let now = Instant::now();
    for (deadline, reply) in waiters {
        let _ = reply.send(if deadline <= now {
            Err(AppError::Timeout)
        } else {
            result.clone()
        });
    }
}

/// Runs a host request until it succeeds or the deadline passes. While the maintenance slot
/// is occupied the request is retried. A timed-out request is not cancelled in the writer;
/// its result is discarded.
async fn until_deadline<T, F, Fut>(deadline: Instant, mut request: F) -> Result<T, AppError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, RuntimeError>>,
{
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(AppError::Timeout);
        }
        match tokio::time::timeout(remaining, request()).await {
            Err(_) => return Err(AppError::Timeout),
            Ok(Err(RuntimeError::Pipeline(PipelineError::Capacity))) => {
                tokio::time::sleep(SLOT_RETRY.min(remaining)).await;
            }
            Ok(result) => return result.map_err(AppError::from),
        }
    }
}

/// Returns `None` when a stop signal arrives first. The unfinished future is dropped.
async fn interruptible<F: Future>(stop: &mut watch::Receiver<bool>, work: F) -> Option<F::Output> {
    tokio::select! {
        biased;
        _ = stop.changed() => None,
        output = work => Some(output),
    }
}

async fn sleep_until(at: Option<tokio::time::Instant>) {
    match at {
        Some(at) => tokio::time::sleep_until(at).await,
        None => pending().await,
    }
}

async fn revision_changed(revisions: Option<&mut watch::Receiver<u64>>) -> bool {
    match revisions {
        Some(revisions) => revisions.changed().await.is_ok(),
        None => pending().await,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block_on<F: Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_time()
            .build()
            .unwrap()
            .block_on(future)
    }

    fn waiter(after: Duration) -> (Waiter<u8>, oneshot::Receiver<Result<u8, AppError>>) {
        let (reply, response) = oneshot::channel();
        ((Instant::now() + after, reply), response)
    }

    #[test]
    fn a_shared_result_never_extends_a_waiters_deadline() {
        let (early, early_answer) = waiter(Duration::from_millis(20));
        let (late, late_answer) = waiter(Duration::from_secs(5));
        let started = Instant::now();
        block_on(answer_by_deadline(vec![late, early], async {
            tokio::time::sleep(Duration::from_millis(150)).await;
            Ok(7)
        }));
        assert!(started.elapsed() >= Duration::from_millis(150));
        assert_eq!(
            early_answer.blocking_recv().unwrap(),
            Err(AppError::Timeout)
        );
        assert_eq!(late_answer.blocking_recv().unwrap(), Ok(7));
    }

    #[test]
    fn the_early_waiter_is_answered_at_its_own_deadline() {
        let (early, mut early_answer) = waiter(Duration::from_millis(20));
        let (late, _late_answer) = waiter(Duration::from_secs(5));
        block_on(async {
            let shared = answer_by_deadline(vec![early, late], async {
                tokio::time::sleep(Duration::from_millis(400)).await;
                Ok(7)
            });
            let early_seen = async {
                loop {
                    if let Ok(answer) = early_answer.try_recv() {
                        return answer;
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                }
            };
            let started = Instant::now();
            tokio::select! {
                () = shared => panic!("the shared work finished first"),
                answer = early_seen => {
                    assert_eq!(answer, Err(AppError::Timeout));
                    assert!(started.elapsed() < Duration::from_millis(300));
                }
            }
        });
    }

    #[test]
    fn work_stops_when_every_waiter_has_timed_out() {
        let (only, answer) = waiter(Duration::from_millis(20));
        let started = Instant::now();
        block_on(answer_by_deadline(vec![only], async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(7)
        }));
        assert!(started.elapsed() < Duration::from_secs(2));
        assert_eq!(answer.blocking_recv().unwrap(), Err(AppError::Timeout));
    }
}
