//! RuntimeService against a real portable runtime host. Seeded data is written through the
//! event pipeline before launch, so the service sees it as last-known state.

use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, SystemTime},
};

use klauvie_app::{
    AppError, DashboardBackend, QUEUE_CAPACITY, RuntimeService, ServiceConfig, ShutdownReport,
    dto::{
        AgentStateView, AttentionView, DashboardView, FreshnessView, NotificationKindView,
        PriorityView, ProviderView, Receipt, Revision,
    },
};
use klauvie_core::{RegistryLimits, SignalEvidence};
use klauvie_domain::{
    AttentionKind, EventIdentity, EventKind, NormalizedEvent, Provider, SessionId, SessionMetadata,
    WorkspaceId,
};
use klauvie_integrations::{EventCoordinator, Launch, RuntimeHost, Submission};
use klauvie_storage::Storage;

const WAIT: Duration = Duration::from_secs(5);

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let temp = tempfile::tempdir().unwrap();
    let directory = temp.path().join("data");
    (temp, directory)
}

fn block_on<F: Future>(future: F) -> F::Output {
    tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap()
        .block_on(future)
}

fn event(id: &str, workspace: &str, kind: EventKind, sequence: u64) -> NormalizedEvent {
    NormalizedEvent {
        provider: Provider::Claude,
        session_id: Some(SessionId::new(id).unwrap()),
        metadata: SessionMetadata {
            configuration: None,
            workspace: Some(WorkspaceId::new(workspace).unwrap()),
        },
        kind,
        identity: EventIdentity::Missing,
        received_at: SystemTime::now(),
        trusted_occurred_at: None,
        trusted_sequence: Some(sequence),
    }
}

/// One session waits for an answer (P1), another is ready to review (P2).
fn seed(path: &Path) {
    let pipeline =
        EventCoordinator::start(Storage::open(path).unwrap(), RegistryLimits::default()).unwrap();
    for event in [
        event(
            "session-question",
            r"C:\work\demo-repo",
            EventKind::Attention(AttentionKind::Question),
            1,
        ),
        event("session-ready", "/home/dev/other-repo/", EventKind::Stop, 1),
    ] {
        match pipeline
            .submit(event, SignalEvidence::LiveVerified)
            .unwrap()
        {
            Submission::Queued => {}
            Submission::Pending(result) => {
                result.blocking_recv().unwrap().unwrap();
            }
        }
    }
    pipeline.shutdown().unwrap();
}

fn launcher(
    path: &Path,
) -> impl FnMut() -> Result<Launch, klauvie_integrations::RuntimeError> + Send + use<> {
    let path = path.to_owned();
    move || RuntimeHost::launch_portable(&path, vec![])
}

/// Launch waits for `release`, so requests can be queued while the actor is busy.
fn gated_launcher(
    path: &Path,
) -> (
    impl FnMut() -> Result<Launch, klauvie_integrations::RuntimeError> + Send + use<>,
    mpsc::Sender<()>,
) {
    let (release, gate) = mpsc::channel::<()>();
    let path = path.to_owned();
    let launch = move || {
        let _ = gate.recv_timeout(WAIT);
        RuntimeHost::launch_portable(&path, vec![])
    };
    (launch, release)
}

fn service(path: &Path) -> (RuntimeService, mpsc::Receiver<Revision>) {
    let (changes, revisions) = mpsc::channel();
    let service = RuntimeService::spawn(launcher(path), ServiceConfig::default(), move |rev| {
        let _ = changes.send(rev);
    })
    .unwrap();
    (service, revisions)
}

fn dashboard(service: &RuntimeService) -> DashboardView {
    block_on(service.dashboard()).unwrap()
}

#[test]
fn seeded_sessions_are_last_known_and_notifications_map_to_their_session() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, _) = service(&path);
    let view = dashboard(&service);

    assert_eq!(view.sessions.len(), 2);
    assert!(
        view.sessions
            .iter()
            .all(|session| session.freshness == FreshnessView::LastKnown)
    );
    let question = view
        .sessions
        .iter()
        .find(|session| session.session_id == "session-question")
        .unwrap();
    assert_eq!(question.provider, ProviderView::Claude);
    assert_eq!(question.project_name.as_deref(), Some("demo-repo"));
    assert_eq!(
        question.state,
        AgentStateView::NeedsAttention {
            attention: AttentionView::Question
        }
    );
    let ready = view
        .sessions
        .iter()
        .find(|session| session.session_id == "session-ready")
        .unwrap();
    assert_eq!(ready.project_name.as_deref(), Some("other-repo"));
    assert_eq!(ready.state, AgentStateView::ReadyToReview);

    // P1 comes first; every notification points at a session in the same view.
    assert_eq!(view.notifications.len(), 2);
    assert_eq!(view.notifications[0].priority, PriorityView::P1);
    assert_eq!(
        view.notifications[0].kind,
        NotificationKindView::NeedsAttention {
            attention: AttentionView::Question
        }
    );
    assert_eq!(view.notifications[1].priority, PriorityView::P2);
    assert_eq!(
        view.notifications[1].kind,
        NotificationKindView::ReadyToReview
    );
    for item in &view.notifications {
        assert!(view.sessions.iter().any(|session| {
            session.provider == item.provider && session.session_id == item.session_id
        }));
    }
    assert!(!view.more_sessions && !view.more_notifications);
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn concurrent_dashboard_requests_never_report_capacity() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, _) = service(&path);
    // Every call queues its request now; the answers are awaited afterwards.
    let requests: Vec<_> = (0..10).map(|_| service.dashboard()).collect();
    let health = service.health();
    block_on(async {
        for request in requests {
            assert_eq!(request.await.unwrap().sessions.len(), 2);
        }
        health.await.unwrap();
    });
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn pending_summary_stays_until_acknowledged() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, _) = service(&path);
    let first = dashboard(&service).pending_summary;
    assert!(first.is_some_and(|summary| summary.count > 0));
    assert_eq!(dashboard(&service).pending_summary, first);
    block_on(service.acknowledge_pending_summary()).unwrap();
    assert_eq!(dashboard(&service).pending_summary, None);
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn mark_read_and_dismiss_accept_only_receipts_from_the_latest_view() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, revisions) = service(&path);
    // No view has been read yet, so nothing is known.
    assert_eq!(
        block_on(service.mark_read(Receipt::new(1).unwrap())),
        Err(AppError::NotFound)
    );
    let view = dashboard(&service);
    let receipt = view.notifications[0].receipt;
    let unknown = Receipt::new(i64::MAX).unwrap();
    assert_eq!(block_on(service.dismiss(unknown)), Err(AppError::NotFound));

    assert!(block_on(service.mark_read(receipt)).unwrap().changed);
    assert!(!block_on(service.mark_read(receipt)).unwrap().changed);
    let changed = revisions.recv_timeout(WAIT).unwrap();
    assert!(changed > view.revision);

    let after = dashboard(&service);
    assert!(after.revision > view.revision);
    let item = after
        .notifications
        .iter()
        .find(|item| item.receipt == receipt)
        .unwrap();
    assert!(item.read_at.is_some() && item.dismissed_at.is_none());

    // Read and dismiss are independent; dismissing does not change the agent state.
    assert!(block_on(service.dismiss(receipt)).unwrap().changed);
    let state_before = view.sessions.iter().map(|s| s.state).collect::<Vec<_>>();
    let dismissed = dashboard(&service);
    assert!(
        dismissed
            .notifications
            .iter()
            .all(|item| item.receipt != receipt)
    );
    let state_after = dismissed
        .sessions
        .iter()
        .map(|s| s.state)
        .collect::<Vec<_>>();
    assert_eq!(state_before, state_after);
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn full_queue_reports_busy_and_shutdown_answers_queued_requests() {
    let (_temp, path) = fixture();
    let (launch, release) = gated_launcher(&path);
    let service = RuntimeService::spawn(launch, ServiceConfig::default(), |_| {}).unwrap();
    let queued: Vec<_> = (0..QUEUE_CAPACITY).map(|_| service.health()).collect();
    assert_eq!(block_on(service.dashboard()), Err(AppError::Busy));

    // The actor is still inside launch, so it cannot answer yet.
    assert_eq!(service.shutdown(Duration::ZERO), ShutdownReport::TimedOut);
    assert_eq!(block_on(service.dashboard()), Err(AppError::ShuttingDown));
    release.send(()).unwrap();
    block_on(async {
        for request in queued {
            assert_eq!(request.await, Err(AppError::ShuttingDown));
        }
    });
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
    // A second call returns the recorded outcome.
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn expired_requests_report_timeout() {
    let (_temp, path) = fixture();
    let (launch, release) = gated_launcher(&path);
    let config = ServiceConfig {
        read_timeout: Duration::from_millis(20),
        ..ServiceConfig::default()
    };
    let service = RuntimeService::spawn(launch, config, |_| {}).unwrap();
    let request = service.dashboard();
    std::thread::sleep(Duration::from_millis(60));
    release.send(()).unwrap();
    assert_eq!(block_on(request), Err(AppError::Timeout));
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn second_instance_reports_already_running_until_retry_succeeds() {
    let (_temp, path) = fixture();
    let Launch::Host(mut first) = RuntimeHost::launch_portable(&path, vec![]).unwrap() else {
        panic!("expected instance ownership");
    };
    let (service, _) = service(&path);
    assert_eq!(block_on(service.dashboard()), Err(AppError::AlreadyRunning));
    assert_eq!(block_on(service.health()), Err(AppError::AlreadyRunning));
    assert_eq!(
        block_on(service.retry_runtime()),
        Err(AppError::AlreadyRunning)
    );

    first.shutdown().unwrap();
    drop(first);
    block_on(service.retry_runtime()).unwrap();
    let view = dashboard(&service);
    assert!(view.sessions.is_empty());
    assert!(view.revision > Revision(0));
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn dropping_the_service_releases_the_instance() {
    let (_temp, path) = fixture();
    let (service, _) = service(&path);
    dashboard(&service);
    drop(service);
    // The actor shuts the host down in the background; ownership returns shortly after.
    let deadline = std::time::Instant::now() + WAIT;
    loop {
        if let Launch::Host(mut host) = RuntimeHost::launch_portable(&path, vec![]).unwrap() {
            host.shutdown().unwrap();
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "instance was not released"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn stale_receipts_from_an_older_view_report_not_found() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, _) = service(&path);
    let opened = dashboard(&service);
    let receipt = opened.notifications[0].receipt;
    // Another action dismisses the notification and a newer view no longer lists it.
    assert!(block_on(service.dismiss(receipt)).unwrap().changed);
    let refreshed = dashboard(&service);
    assert!(
        refreshed
            .notifications
            .iter()
            .all(|item| item.receipt != receipt)
    );
    // The drawer still holds the old receipt: the error is typed and nothing changes.
    assert_eq!(
        block_on(service.mark_read(receipt)),
        Err(AppError::NotFound)
    );
    assert_eq!(block_on(service.dismiss(receipt)), Err(AppError::NotFound));
    let again = dashboard(&service);
    assert_eq!(again.notifications, refreshed.notifications);
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn explicit_shutdown_releases_the_instance_before_returning() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, _) = service(&path);
    dashboard(&service);
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
    // No polling: a `Stopped` report means the lease is already free.
    let Launch::Host(mut next) = RuntimeHost::launch_portable(&path, vec![]).unwrap() else {
        panic!("the instance lease was still held after Stopped");
    };
    next.shutdown().unwrap();
}

#[test]
fn shutdown_during_queued_and_running_work_answers_every_caller() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, _) = service(&path);
    let receipt = dashboard(&service).notifications[0].receipt;
    let mut reads = Vec::new();
    let mut mutations = Vec::new();
    for index in 0..QUEUE_CAPACITY {
        if index % 2 == 0 {
            reads.push(service.dashboard());
        } else {
            mutations.push(service.mark_read(receipt));
        }
    }
    // The actor is already draining the queue, so some requests are running or done.
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
    assert_eq!(block_on(service.dashboard()), Err(AppError::ShuttingDown));

    // Each caller gets an answer: a result if its request ran first, otherwise ShuttingDown.
    block_on(async {
        for request in reads {
            let answer = tokio::time::timeout(WAIT, request).await.unwrap();
            assert!(matches!(answer, Ok(_) | Err(AppError::ShuttingDown)));
        }
        for request in mutations {
            let answer = tokio::time::timeout(WAIT, request).await.unwrap();
            assert!(matches!(answer, Ok(_) | Err(AppError::ShuttingDown)));
        }
    });
    let Launch::Host(mut next) = RuntimeHost::launch_portable(&path, vec![]).unwrap() else {
        panic!("the instance lease was still held after Stopped");
    };
    next.shutdown().unwrap();
}
