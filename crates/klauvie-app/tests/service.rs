//! RuntimeService against a real portable runtime host. Seeded data is written through the
//! event pipeline before launch, so the service sees it as last-known state.

use std::{
    future::Future,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, SystemTime},
};

use klauvie_app::{
    AppError, DRAWER_WINDOW, DashboardBackend, FOLDER_INTERVAL, FolderProblem, InputField,
    OTHER_SECTION_WINDOW, PRIORITY_SECTION_WINDOW, QUEUE_CAPACITY, RuntimeService, ServiceConfig,
    ShutdownReport, TrustProblem,
    dto::{
        AccountLimitsView, AgentStateView, AttentionView, CapabilityView, CenterFilterInput,
        CenterKind, CenterQuery, CenterStatus, CenterView, ChangeAction, ChangeOutcome,
        ChangeTarget, ConfigurationRef, ConnectionHealthView, ConnectionStatusView, DashboardView,
        ForgetTarget, FreshnessView, NotificationChange, NotificationKindView, NotificationList,
        OnboardingChange, OnboardingStatusView, OnboardingStepView, OnboardingView, PopupEvent,
        PopupId, PriorityView, ProviderFilter, ProviderView, Receipt, Retention, Revision,
        ScopeView, SectionKind, SectionView, SessionRef, SessionView, SetupKind, SurfaceView,
        TrustApproval, TrustView, UsageGap,
    },
    local_directory,
};
use klauvie_core::{RegistryLimits, SignalEvidence};
use klauvie_domain::{
    AgentState, AttentionKind, EventIdentity, EventKind, NormalizedEvent, Provider, Session,
    SessionId, SessionKey, SessionLifecycle, SessionMetadata, WorkspaceId,
};
use klauvie_integrations::{
    Action, Configuration, EventCoordinator, HookPlan, Launch, RuntimeHost, Scope, Submission,
};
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
        turn: None,
        agents: Default::default(),
        asks_in_text: false,
    }
}

/// One session waits for an answer (P1), another is ready to review (P2).
fn seed(path: &Path) {
    submit(
        path,
        [
            event(
                "session-question",
                r"C:\work\demo-repo",
                EventKind::Attention(AttentionKind::Question),
                1,
            ),
            event("session-ready", "/home/dev/other-repo/", EventKind::Stop, 1),
        ],
    );
}

/// Writes events through the pipeline before launch, so each notification is stored.
fn submit(path: &Path, events: impl IntoIterator<Item = NormalizedEvent>) {
    let pipeline =
        EventCoordinator::start(Storage::open(path).unwrap(), RegistryLimits::default()).unwrap();
    for event in events {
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

/// Stores `count` sessions directly, each newer than the one before and than `seed`'s.
fn bulk(path: &Path, prefix: &str, count: u64, state: AgentState) {
    let base = SystemTime::now() + Duration::from_secs(60);
    bulk_at(path, Provider::Claude, prefix, count, state, base);
}

fn bulk_at(
    path: &Path,
    provider: Provider,
    prefix: &str,
    count: u64,
    state: AgentState,
    base: SystemTime,
) {
    let mut storage = Storage::open(path).unwrap();
    storage
        .transaction(|tx| {
            for n in 0..count {
                let at = base + Duration::from_secs(n);
                tx.save_session(&Session {
                    key: SessionKey {
                        provider,
                        session_id: SessionId::new(&format!("{prefix}-{n}")).unwrap(),
                    },
                    metadata: SessionMetadata::default(),
                    lifecycle: SessionLifecycle::Observed,
                    state,
                    last_activity: None,
                    last_seen_at: at,
                    state_changed_at: Some(at),
                    agents: Vec::new(),
                    tasks: Vec::new(),
                })?;
            }
            Ok(())
        })
        .unwrap();
}

fn claude(session_id: &str) -> SessionRef {
    SessionRef {
        provider: ProviderView::Claude,
        session_id: session_id.to_owned(),
    }
}

/// Every section except last-known is empty: nothing in these tests is live.
fn only_last_known(view: &DashboardView) -> &SectionView {
    let sections = &view.sections;
    for section in [&sections.waiting, &sections.review, &sections.activity] {
        assert!(section.sessions.is_empty() && section.total == 0 && !section.more);
    }
    &sections.last_known
}

fn ids(sessions: &[SessionView]) -> Vec<&str> {
    sessions
        .iter()
        .map(|session| session.session_id.as_str())
        .collect()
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

/// The service of a build that may ask the Claude account for its limits.
fn account_service(path: &Path) -> RuntimeService {
    let config = ServiceConfig {
        read_claude_limits: true,
        ..ServiceConfig::default()
    };
    RuntimeService::spawn(launcher(path), config, |_| {}).unwrap()
}

fn popup_service(path: &Path) -> (RuntimeService, mpsc::Receiver<PopupEvent>) {
    let (popups, events) = mpsc::channel();
    let service = RuntimeService::spawn_with_popups(
        launcher(path),
        ServiceConfig::default(),
        |_| {},
        move |event| {
            let _ = popups.send(event);
        },
    )
    .unwrap();
    (service, events)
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
    assert_eq!(view.provider, ProviderFilter::All);

    // Nothing is live yet, so both are last-known: the one waiting for an answer first.
    let last_known = only_last_known(&view);
    assert_eq!(
        ids(&last_known.sessions),
        ["session-question", "session-ready"]
    );
    assert_eq!((last_known.total, last_known.more), (2, false));
    assert!(view.sections.other.sessions.is_empty() && view.sections.other.total == 0);
    assert!(
        last_known
            .sessions
            .iter()
            .all(|session| session.freshness == FreshnessView::LastKnown)
    );
    let question = last_known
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
    let ready = last_known
        .sessions
        .iter()
        .find(|session| session.session_id == "session-ready")
        .unwrap();
    assert_eq!(ready.project_name.as_deref(), Some("other-repo"));
    assert_eq!(ready.state, AgentStateView::ReadyToReview);

    // Both sessions are last-known, so the newest comes first; every notification points at a
    // session in the same view.
    assert_eq!(view.notifications.len(), 2);
    assert_eq!(view.notifications[1].priority, PriorityView::P1);
    assert_eq!(
        view.notifications[1].kind,
        NotificationKindView::NeedsAttention {
            attention: AttentionView::Question
        }
    );
    assert_eq!(view.notifications[0].priority, PriorityView::P2);
    assert_eq!(
        view.notifications[0].kind,
        NotificationKindView::ReadyToReview
    );
    for item in &view.notifications {
        assert!(last_known.sessions.iter().any(|session| {
            session.provider == item.provider && session.session_id == item.session_id
        }));
    }
    assert!(
        last_known
            .sessions
            .iter()
            .all(|session| (session.unread_notifications, session.active_notifications) == (1, 1))
    );
    // Counters are stored totals: two sessions, one unread active notification each.
    assert_eq!(view.session_counts.iter().map(|c| c.count).sum::<u32>(), 2);
    assert!(
        view.session_counts
            .iter()
            .all(|count| count.freshness == FreshnessView::LastKnown)
    );
    assert_eq!(view.notification_counts.len(), 2);
    assert!(
        view.notification_counts
            .iter()
            .all(|count| count.count == 1 && !count.read && !count.dismissed)
    );
    assert!(!view.more_notifications);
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
            let view = request.await.unwrap();
            assert_eq!(view.sections.last_known.sessions.len(), 2);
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
    // Startup announces its own revision, which may still be queued: wait for the change's.
    while revisions.recv_timeout(WAIT).unwrap() <= view.revision {}

    let after = dashboard(&service);
    assert!(after.revision > view.revision);
    // A read notification of an earlier run is history: it leaves the desk, and the drawer
    // still lists it.
    assert!(
        after
            .notifications
            .iter()
            .all(|item| item.receipt != receipt)
    );
    let drawer =
        block_on(service.session_notifications(claude(&view.notifications[0].session_id))).unwrap();
    let item = &drawer.active[0];
    assert_eq!(item.receipt, receipt);
    assert!(item.read_at.is_some() && item.dismissed_at.is_none());
    let owner = |view: &DashboardView| {
        let session = view
            .sections
            .last_known
            .sessions
            .iter()
            .find(|session| session.session_id == item.session_id)
            .unwrap();
        (session.unread_notifications, session.active_notifications)
    };
    assert_eq!(owner(&view), (1, 1));
    assert_eq!(owner(&after), (0, 1));

    // Read and dismiss are independent; dismissing does not change the agent state.
    assert!(block_on(service.dismiss(receipt)).unwrap().changed);
    let state_before = view
        .sections
        .last_known
        .sessions
        .iter()
        .map(|s| s.state)
        .collect::<Vec<_>>();
    let dismissed = dashboard(&service);
    assert_eq!(owner(&dismissed), (0, 0));
    assert!(
        dismissed
            .notifications
            .iter()
            .all(|item| item.receipt != receipt)
    );
    let state_after = dismissed
        .sections
        .last_known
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
    assert_eq!(only_last_known(&view).total, 0);
    assert_eq!(view.sections.other.total, 0);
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
    let mut grows = Vec::new();
    let mut filters = Vec::new();
    let mut drawers = Vec::new();
    for index in 0..QUEUE_CAPACITY {
        match index % 5 {
            0 => reads.push(service.dashboard()),
            1 => mutations.push(service.mark_read(receipt)),
            2 => grows.push(service.show_more_sessions(SectionKind::LastKnown)),
            3 => filters.push(service.select_provider(ProviderFilter::Codex)),
            _ => drawers.push(service.session_notifications(claude("session-ready"))),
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
        for request in grows {
            let answer = tokio::time::timeout(WAIT, request).await.unwrap();
            assert!(matches!(answer, Ok(_) | Err(AppError::ShuttingDown)));
        }
        for request in filters {
            let answer = tokio::time::timeout(WAIT, request).await.unwrap();
            assert!(matches!(answer, Ok(_) | Err(AppError::ShuttingDown)));
        }
        for request in drawers {
            let answer = tokio::time::timeout(WAIT, request).await.unwrap();
            assert!(matches!(answer, Ok(_) | Err(AppError::ShuttingDown)));
        }
    });
    let Launch::Host(mut next) = RuntimeHost::launch_portable(&path, vec![]).unwrap() else {
        panic!("the instance lease was still held after Stopped");
    };
    next.shutdown().unwrap();
}

#[test]
fn last_known_attention_past_two_hundred_is_reachable_and_survives_a_change() {
    let (_temp, path) = fixture();
    seed(&path);
    bulk(
        &path,
        "ask",
        450,
        AgentState::NeedsAttention(AttentionKind::Question),
    );
    let (service, _) = service(&path);
    let view = dashboard(&service);
    let last_known = only_last_known(&view);
    assert_eq!(
        last_known.sessions.len(),
        PRIORITY_SECTION_WINDOW.start as usize
    );
    assert_eq!(last_known.total, 452);
    assert!(last_known.more);
    assert_eq!(last_known.sessions[0].session_id, "ask-449");

    let view = block_on(service.show_more_sessions(SectionKind::LastKnown)).unwrap();
    assert_eq!(view.sections.last_known.sessions.len(), 400);
    assert!(view.sections.last_known.more);

    // A change between two "show more" requests: every view is read again from the top of
    // each section, so nothing shifts past the user and nothing repeats.
    let receipt = view
        .notifications
        .iter()
        .find(|item| item.session_id == "session-question")
        .unwrap()
        .receipt;
    assert!(block_on(service.mark_read(receipt)).unwrap().changed);
    let view = block_on(service.show_more_sessions(SectionKind::LastKnown)).unwrap();
    let last_known = only_last_known(&view);
    assert_eq!((last_known.total, last_known.more), (452, false));
    // Waiting for an answer first, then the newest first.
    let mut expected: Vec<String> = (0..450).rev().map(|n| format!("ask-{n}")).collect();
    expected.extend(["session-question".into(), "session-ready".into()]);
    assert_eq!(ids(&last_known.sessions), expected);
    let question = &last_known.sessions[450];
    assert_eq!(question.unread_notifications, 0);

    // Later refreshes keep the larger window.
    let again = dashboard(&service);
    assert_eq!(again.sections.last_known.sessions.len(), 452);
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn other_section_grows_by_fifty_up_to_two_hundred_and_keeps_its_window() {
    let (_temp, path) = fixture();
    seed(&path);
    bulk(&path, "unknown", 260, AgentState::Unknown);
    let (service, _) = service(&path);
    let view = dashboard(&service);
    let other = &view.sections.other;
    assert_eq!(other.sessions.len(), OTHER_SECTION_WINDOW.start as usize);
    assert_eq!(other.total, 260);
    assert!(other.more);
    // Newest first, with no gap: the window always starts at the top.
    assert_eq!(other.sessions[0].session_id, "unknown-259");
    // The older attention session stays on top of its own section.
    assert_eq!(
        view.sections.last_known.sessions[0].session_id,
        "session-question"
    );
    assert_eq!(view.sections.last_known.total, 2);

    for expected in [100, 150, 200, 200] {
        let view = block_on(service.show_more_sessions(SectionKind::Other)).unwrap();
        let other = &view.sections.other;
        assert_eq!(other.sessions.len(), expected);
        // At the maximum the rest is only counted.
        assert_eq!(other.more, expected < OTHER_SECTION_WINDOW.max as usize);
        let expected_names: Vec<String> = (0..expected)
            .map(|n| format!("unknown-{}", 259 - n))
            .collect();
        assert_eq!(ids(&other.sessions), expected_names);
        // Growing one section leaves the others alone.
        assert_eq!(view.sections.last_known.sessions.len(), 2);
    }
    let again = dashboard(&service);
    assert_eq!(again.sections.other.sessions.len(), 200);
    assert_eq!(again.sections.other.total, 260);
    assert!(!again.sections.other.more);
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn provider_filter_scopes_sections_and_notifications_and_resets_windows() {
    let (_temp, path) = fixture();
    seed(&path);
    let now = SystemTime::now();
    // Every Codex session is older than every Claude one, so none is in the first window.
    let claude_base = now + Duration::from_secs(3600);
    let codex_base = now + Duration::from_secs(60);
    let state = AgentState::ActivityObserved;
    bulk_at(&path, Provider::Claude, "claude", 450, state, claude_base);
    bulk_at(&path, Provider::Codex, "codex", 50, state, codex_base);
    let (service, _) = service(&path);
    let is_codex = |session: &SessionView| session.provider == ProviderView::Codex;
    let stored = |view: &DashboardView, provider| {
        view.session_counts
            .iter()
            .filter(|count| count.provider == provider)
            .map(|count| count.count)
            .sum::<u32>()
    };

    let all = dashboard(&service);
    let last_known = only_last_known(&all);
    assert_eq!((last_known.sessions.len(), last_known.total), (200, 502));
    assert!(last_known.more && !last_known.sessions.iter().any(is_codex));
    // Codex sessions are counted, and reachable under "All" by showing more.
    assert_eq!(stored(&all, ProviderView::Codex), 50);
    block_on(service.show_more_sessions(SectionKind::LastKnown)).unwrap();
    let all = block_on(service.show_more_sessions(SectionKind::LastKnown)).unwrap();
    let last_known = only_last_known(&all);
    assert_eq!((last_known.sessions.len(), last_known.more), (502, false));
    assert_eq!(
        last_known.sessions.iter().filter(|s| is_codex(s)).count(),
        50
    );

    // Codex only: its own totals and no Claude notifications, not an empty Claude page.
    let codex = block_on(service.select_provider(ProviderFilter::Codex)).unwrap();
    assert_eq!(codex.provider, ProviderFilter::Codex);
    let last_known = only_last_known(&codex);
    assert_eq!((last_known.sessions.len(), last_known.total), (50, 50));
    assert!(!last_known.more && last_known.sessions.iter().all(is_codex));
    assert_eq!(last_known.sessions[0].session_id, "codex-49");
    assert!(codex.notifications.is_empty() && !codex.more_notifications);
    // Stored counts stay per provider in every filter, so badges need no extra read.
    assert_eq!(stored(&codex, ProviderView::Claude), 452);
    assert_eq!(stored(&codex, ProviderView::Codex), 50);

    // Another provider starts every window again: 200, not the 600 from before.
    let claude = block_on(service.select_provider(ProviderFilter::Claude)).unwrap();
    let last_known = only_last_known(&claude);
    assert_eq!((last_known.sessions.len(), last_known.total), (200, 452));
    assert!(last_known.more && !last_known.sessions.iter().any(is_codex));
    assert_eq!(claude.notifications.len(), 2);
    block_on(service.show_more_sessions(SectionKind::LastKnown)).unwrap();
    // The same provider keeps the windows.
    let same = block_on(service.select_provider(ProviderFilter::Claude)).unwrap();
    assert_eq!(same.sections.last_known.sessions.len(), 400);
    let all = block_on(service.select_provider(ProviderFilter::All)).unwrap();
    assert_eq!(all.provider, ProviderFilter::All);
    assert_eq!(all.sections.last_known.sessions.len(), 200);
    assert_eq!(all.sections.last_known.total, 502);
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn drawer_lists_notifications_outside_the_dashboard_list_and_accepts_their_receipts() {
    let (_temp, path) = fixture();
    // 55 newer sessions fill the dashboard's 50 notifications; "busy" has 120 older ones.
    let questions = (0..55).map(|n| {
        event(
            &format!("ask-{n}"),
            r"C:\work\demo-repo",
            EventKind::Attention(AttentionKind::Question),
            1,
        )
    });
    let stops = (1..=120).map(|n| event("busy", r"C:\work\busy-repo", EventKind::Stop, n));
    submit(&path, stops.chain(questions));
    let (service, _) = service(&path);

    let view = dashboard(&service);
    assert_eq!(view.notifications.len(), 50);
    assert!(view.more_notifications);
    assert!(
        view.notifications
            .iter()
            .all(|item| item.session_id != "busy")
    );
    let busy = view
        .sections
        .last_known
        .sessions
        .iter()
        .find(|session| session.session_id == "busy")
        .unwrap();
    assert_eq!(
        (busy.unread_notifications, busy.active_notifications),
        (120, 120)
    );

    let drawer = block_on(service.session_notifications(claude("busy"))).unwrap();
    assert_eq!(
        (drawer.provider, drawer.session_id.as_str()),
        (ProviderView::Claude, "busy")
    );
    let session = drawer.session.as_ref().unwrap();
    assert_eq!(session.freshness, FreshnessView::LastKnown);
    assert_eq!(
        (session.unread_notifications, session.active_notifications),
        (120, 120)
    );
    assert_eq!(drawer.active.len(), DRAWER_WINDOW.start as usize);
    assert_eq!((drawer.active_total, drawer.more_active), (120, true));
    assert!(drawer.dismissed.is_empty() && drawer.dismissed_total == 0);
    assert!(!drawer.more_dismissed);
    assert!(drawer.active.iter().all(|item| item.session_id == "busy"));

    let more = |list| block_on(service.show_more_notifications(claude("busy"), list)).unwrap();
    assert_eq!(more(NotificationList::Active).active.len(), 100);
    let drawer = more(NotificationList::Active);
    assert_eq!((drawer.active.len(), drawer.more_active), (120, false));
    // Reading the same session again keeps its windows.
    let drawer = block_on(service.session_notifications(claude("busy"))).unwrap();
    assert_eq!(drawer.active.len(), 120);

    // Receipts from the drawer are accepted even though the dashboard never listed them,
    // also after a dashboard refresh.
    let receipt = drawer.active[0].receipt;
    let other = drawer.active[1].receipt;
    assert!(block_on(service.mark_read(receipt)).unwrap().changed);
    dashboard(&service);
    assert!(block_on(service.dismiss(receipt)).unwrap().changed);
    let drawer = block_on(service.session_notifications(claude("busy"))).unwrap();
    assert_eq!((drawer.active_total, drawer.dismissed_total), (119, 1));
    assert_eq!(drawer.dismissed[0].receipt, receipt);
    assert!(drawer.dismissed[0].read_at.is_some());
    let session = drawer.session.as_ref().unwrap();
    assert_eq!(
        (session.unread_notifications, session.active_notifications),
        (119, 119)
    );
    // A dismissed notification is still in the drawer, so its receipt stays valid.
    assert!(!block_on(service.mark_read(receipt)).unwrap().changed);

    // Another session's drawer replaces the receipts and starts its windows again.
    let ask = block_on(service.session_notifications(claude("ask-0"))).unwrap();
    assert_eq!((ask.active.len(), ask.active_total), (1, 1));
    assert_eq!(block_on(service.mark_read(other)), Err(AppError::NotFound));
    let drawer = more(NotificationList::Active);
    assert_eq!(drawer.active.len(), 100, "the window did not start again");

    // A stored-nowhere session has an empty drawer; a malformed one is refused.
    let missing = block_on(service.session_notifications(claude("missing"))).unwrap();
    assert!(missing.session.is_none() && missing.active.is_empty());
    assert_eq!((missing.active_total, missing.dismissed_total), (0, 0));
    let invalid = Err(AppError::InvalidInput {
        field: InputField::Session,
    });
    assert_eq!(
        block_on(service.session_notifications(claude(""))).map(|_| ()),
        invalid
    );
    assert_eq!(
        block_on(service.show_more_notifications(claude(""), NotificationList::Dismissed))
            .map(|_| ()),
        invalid
    );
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

/// One session in an existing local folder, one with a path from another system and one
/// without a workspace.
fn seed_workspaces(path: &Path, workspace: &Path) {
    submit(
        path,
        [
            event(
                "session-local",
                workspace.to_str().unwrap(),
                EventKind::Stop,
                1,
            ),
            event(
                "session-foreign",
                "/home/dev/other-repo/",
                EventKind::Stop,
                1,
            ),
        ],
    );
    bulk(path, "session-bare", 1, AgentState::ReadyToReview);
}

#[test]
fn workspace_folders_open_only_for_sessions_in_view_and_only_local_directories() {
    let (temp, path) = fixture();
    let workspace = temp.path().join("repo");
    std::fs::create_dir(&workspace).unwrap();
    seed_workspaces(&path, &workspace);
    let (service, _) = service(&path);

    // Before any view no session is known, so nothing is opened.
    assert_eq!(
        block_on(service.workspace_folder(claude("session-local"))),
        Err(AppError::NotFound)
    );
    dashboard(&service);
    let folder = block_on(service.workspace_folder(claude("session-local"))).unwrap();
    assert_eq!(
        folder.path(),
        local_directory(workspace.to_str().unwrap()).unwrap().path()
    );
    assert!(!folder.path().to_str().unwrap().starts_with(r"\\"));
    // A second request within the interval is refused without touching the folder.
    assert_eq!(
        block_on(service.workspace_folder(claude("session-local"))),
        Err(AppError::RateLimited)
    );
    std::thread::sleep(FOLDER_INTERVAL);
    assert!(block_on(service.workspace_folder(claude("session-local"))).is_ok());

    assert_eq!(
        block_on(service.workspace_folder(claude("session-bare-0"))),
        Err(AppError::Folder {
            reason: FolderProblem::NoWorkspace
        })
    );
    let foreign = block_on(service.workspace_folder(claude("session-foreign")));
    assert!(
        matches!(
            foreign,
            Err(AppError::Folder {
                reason: FolderProblem::Invalid | FolderProblem::NotFound
            })
        ),
        "{foreign:?}"
    );
    assert_eq!(
        block_on(service.workspace_folder(claude("not-a-session"))),
        Err(AppError::NotFound)
    );
}

#[test]
fn only_a_session_in_view_can_be_gone_to() {
    let (_temp, path) = fixture();
    bulk(&path, "session-bare", 1, AgentState::ReadyToReview);
    let (service, _) = service(&path);
    let target = |id| block_on(service.session_target(claude(id)));
    assert_eq!(target("session-bare-0").err(), Some(AppError::NotFound));
    dashboard(&service);
    assert!(target("session-bare-0").is_ok());
    assert_eq!(target("not-a-session").err(), Some(AppError::NotFound));
    assert_eq!(
        target("").err(),
        Some(AppError::InvalidInput {
            field: InputField::Session
        })
    );
}

#[test]
fn sessions_carry_a_stable_number_and_only_sessions_in_view_can_be_renamed() {
    let (temp, path) = fixture();
    let workspace = temp.path().join("repo");
    std::fs::create_dir(&workspace).unwrap();
    seed_workspaces(&path, &workspace);
    let (service, _) = service(&path);
    let rename = |id: &str, name: Option<&str>| {
        block_on(service.rename_session(claude(id), name.map(str::to_owned)))
    };
    let label = |view: &DashboardView, id: &str| {
        let session = only_last_known(view)
            .sessions
            .iter()
            .find(|session| session.session_id == id)
            .unwrap()
            .clone();
        (session.number, session.name, session.project_key.is_some())
    };

    // Before any view no session is known, so nothing is renamed.
    assert_eq!(
        rename("session-local", Some("Ödeme")),
        Err(AppError::NotFound)
    );
    let view = dashboard(&service);
    assert_eq!(label(&view, "session-local"), (Some(1), None, true));
    // A different folder counts from one again; without a workspace there is no project.
    assert_eq!(label(&view, "session-foreign"), (Some(1), None, true));
    assert_eq!(label(&view, "session-bare-0"), (Some(1), None, false));

    assert!(
        rename("session-local", Some("  Ödeme akışı  "))
            .unwrap()
            .changed
    );
    let view = dashboard(&service);
    assert_eq!(
        label(&view, "session-local"),
        (Some(1), Some("Ödeme akışı".to_owned()), true)
    );
    for invalid in ["x".repeat(65), "a\u{202E}b".to_owned(), "a\nb".to_owned()] {
        assert_eq!(
            rename("session-local", Some(&invalid)),
            Err(AppError::InvalidInput {
                field: InputField::Name
            })
        );
    }
    assert_eq!(rename("not-a-session", Some("x")), Err(AppError::NotFound));
    // Blank text removes the name, like `None`; the number stays.
    assert!(rename("session-local", Some("   ")).unwrap().changed);
    assert_eq!(
        label(&dashboard(&service), "session-local"),
        (Some(1), None, true)
    );
    assert!(rename("session-local", None).unwrap().changed);
}

#[test]
fn hiding_and_forgetting_reach_only_sessions_in_view_and_never_open_work() {
    let (temp, path) = fixture();
    let workspace = temp.path().join("repo");
    std::fs::create_dir(&workspace).unwrap();
    seed_workspaces(&path, &workspace);
    bulk(&path, "session-gone", 2, AgentState::Unknown);
    let (service, _) = service(&path);
    let hide = |id: &str| block_on(service.hide_session(claude(id)));
    let forget = |target: ForgetTarget| block_on(service.forget_sessions(target));
    let one = |id: &str| ForgetTarget::Session {
        session: claude(id),
    };

    // Before any view no session is known.
    assert_eq!(hide("session-local"), Err(AppError::NotFound));
    assert_eq!(forget(one("session-gone-0")), Err(AppError::NotFound));

    let view = dashboard(&service);
    assert_eq!(view.sections.other.total, 2);
    assert!(hide("session-local").unwrap().changed);
    let view = dashboard(&service);
    assert!(!ids(&view.sections.last_known.sessions).contains(&"session-local"));

    // A session that may still be open is not history: nothing is deleted.
    assert_eq!(
        forget(one("session-foreign")),
        Ok(ChangeOutcome {
            affected: 0,
            complete: true
        })
    );
    assert_eq!(
        forget(one("session-gone-0")),
        Ok(ChangeOutcome {
            affected: 1,
            complete: true
        })
    );
    assert_eq!(
        forget(ForgetTarget::History {}),
        Ok(ChangeOutcome {
            affected: 1,
            complete: true
        })
    );
    let view = dashboard(&service);
    assert_eq!(view.sections.other.total, 0);
    assert!(ids(&view.sections.last_known.sessions).contains(&"session-foreign"));
}

fn reference(provider: ProviderView, configuration_id: &str) -> ConfigurationRef {
    ConfigurationRef {
        provider,
        configuration_id: configuration_id.to_owned(),
    }
}

#[test]
fn trust_lists_workspace_configurations_and_refuses_approval_without_a_verified_check() {
    let (temp, path) = fixture();
    let workspace = temp.path().join("repo");
    std::fs::create_dir_all(workspace.join(".claude")).unwrap();
    seed_workspaces(&path, &workspace);
    let (service, _) = service(&path);
    dashboard(&service);

    let view = block_on(service.trust()).unwrap();
    assert_eq!(view.contract_version, 5);
    assert!(view.records.is_empty());
    assert!(!view.load_failed);
    let candidate = view
        .candidates
        .iter()
        .find(|candidate| candidate.scope == ScopeView::Project)
        .expect("the workspace's .claude folder is discovered");
    assert_eq!(candidate.provider, ProviderView::Claude);
    assert_eq!(candidate.health, ConnectionHealthView::NotChecked);
    // The folder was read and has no Klauvie hook; nothing real arrived either.
    assert_eq!(candidate.status, ConnectionStatusView::NotInstalled);
    assert!(!candidate.live_verified);
    assert!(!candidate.trusted);
    assert_eq!(candidate.capabilities.len(), 6);

    // A verified connection check is required first; nothing is stored.
    let approval = TrustApproval {
        provider: ProviderView::Claude,
        configuration_id: candidate.configuration_id.clone(),
        surface: SurfaceView::VsCodePanel,
        capabilities: vec![CapabilityView::Stop],
    };
    assert_eq!(
        block_on(service.approve_trust(approval)),
        Err(AppError::Trust {
            reason: TrustProblem::HealthNotVerified
        })
    );
    assert!(block_on(service.trust()).unwrap().records.is_empty());
}

#[test]
fn removing_the_hooks_of_a_configuration_leaves_the_users_own_settings() {
    let (temp, path) = fixture();
    let workspace = temp.path().join("repo");
    let folder = workspace.join(".claude");
    std::fs::create_dir_all(&folder).unwrap();
    let settings = folder.join("settings.json");
    let own = serde_json::json!({
        "model": "opus",
        "hooks": {"Stop": [{"hooks": [{"type": "command", "command": "mine"}]}]}
    });
    std::fs::write(&settings, own.to_string()).unwrap();
    let forwarder = temp.path().join("klauvie-hook.exe");
    std::fs::write(&forwarder, b"synthetic forwarder").unwrap();
    let configuration =
        Configuration::from_directory(Provider::Claude, Scope::Project, &folder).unwrap();
    HookPlan::prepare(&configuration, Action::Install, &forwarder, &[])
        .unwrap()
        .apply(true)
        .unwrap();
    seed_workspaces(&path, &workspace);
    let (service, _) = service(&path);
    dashboard(&service);
    let status_of = |view: TrustView| {
        view.candidates
            .into_iter()
            .find(|candidate| candidate.configuration_id == configuration.wire_id())
            .unwrap()
            .status
    };
    // The hooks call a program that is not the one beside this test.
    let before = status_of(block_on(service.trust()).unwrap());
    assert_ne!(before, ConnectionStatusView::NotInstalled);

    let plan = block_on(service.plan_setup(
        reference(ProviderView::Claude, &configuration.wire_id()),
        SetupKind::RemoveHooks,
    ))
    .unwrap();
    assert!(plan.removed.contains(&"Stop".to_owned()));
    // Never approved, so there is no approval to withdraw; that is not an error.
    let after = block_on(service.apply_setup(plan.plan_id)).unwrap();
    assert_eq!(status_of(after), ConnectionStatusView::NotInstalled);
    let left: serde_json::Value =
        serde_json::from_slice(&std::fs::read(&settings).unwrap()).unwrap();
    assert_eq!(left, own);
}

#[test]
fn trust_requests_name_known_configurations_by_their_wire_id() {
    let (_temp, path) = fixture();
    let (service, _) = service(&path);
    let unknown = "ab".repeat(32);
    for invalid in [
        "",
        "C:\\Users\\dev\\.claude",
        &"AB".repeat(32),
        &"a".repeat(63),
    ] {
        let invalid_input = Err(AppError::InvalidInput {
            field: InputField::Configuration,
        });
        assert_eq!(
            block_on(service.check_trust(reference(ProviderView::Claude, invalid))),
            invalid_input
        );
        assert_eq!(
            block_on(service.revoke_trust(reference(ProviderView::Claude, invalid))),
            invalid_input
        );
    }
    assert_eq!(
        block_on(service.check_trust(reference(ProviderView::Codex, &unknown))),
        Err(AppError::Trust {
            reason: TrustProblem::ConfigurationNotFound
        })
    );
    assert_eq!(
        block_on(service.approve_trust(TrustApproval {
            provider: ProviderView::Claude,
            configuration_id: unknown.clone(),
            surface: SurfaceView::Cli,
            capabilities: vec![CapabilityView::Stop],
        })),
        Err(AppError::Trust {
            reason: TrustProblem::ConfigurationNotFound
        })
    );
    // Revoking needs no discovery, so an invalid record can always be removed.
    assert_eq!(
        block_on(service.revoke_trust(reference(ProviderView::Claude, &unknown))),
        Err(AppError::NotFound)
    );
}

/// Three notifications in two projects: alpha asks a question and a permission, beta is ready.
fn seed_center(path: &Path) {
    submit(
        path,
        [
            event(
                "alpha-question",
                r"C:\work\alpha",
                EventKind::Attention(AttentionKind::Question),
                1,
            ),
            event("beta-ready", "/home/dev/beta/", EventKind::Stop, 1),
            event(
                "alpha-permission",
                r"C:\work\alpha",
                EventKind::Attention(AttentionKind::Permission),
                1,
            ),
        ],
    );
}

fn query(filter: CenterFilterInput) -> CenterQuery {
    CenterQuery { filter, limit: 50 }
}

fn center(service: &RuntimeService, filter: CenterFilterInput) -> CenterView {
    block_on(service.notification_center(query(filter))).unwrap()
}

fn change(
    service: &RuntimeService,
    action: ChangeAction,
    target: ChangeTarget,
) -> Result<ChangeOutcome, AppError> {
    block_on(service.change_notifications(NotificationChange { action, target }))
}

fn receipts_of(view: &CenterView) -> Vec<Receipt> {
    view.items
        .iter()
        .map(|item| item.notification.receipt)
        .collect()
}

fn states(view: &DashboardView) -> Vec<(String, AgentStateView)> {
    view.sections
        .last_known
        .sessions
        .iter()
        .map(|session| (session.session_id.clone(), session.state))
        .collect()
}

#[test]
fn the_centre_lists_the_whole_history_newest_first_with_true_totals_and_projects() {
    let (_temp, path) = fixture();
    seed_center(&path);
    let (service, _) = service(&path);
    let view = center(&service, CenterFilterInput::default());
    assert_eq!(view.total, 3);
    assert!(!view.more && view.can_grow);
    let sessions: Vec<_> = view
        .items
        .iter()
        .map(|item| item.notification.session_id.as_str())
        .collect();
    assert_eq!(
        sessions,
        ["alpha-permission", "beta-ready", "alpha-question"]
    );
    assert_eq!(view.items[0].project_name.as_deref(), Some("alpha"));
    assert_eq!(view.items[1].project_name.as_deref(), Some("beta"));
    assert_eq!(
        (view.counts.unread, view.counts.read, view.counts.dismissed),
        (3, 0, 0)
    );
    assert_eq!(view.totals, view.counts);
    assert_eq!(view.through, Some(view.items[0].notification.receipt));
    let projects: Vec<_> = view
        .projects
        .iter()
        .map(|project| (project.name.as_str(), project.count))
        .collect();
    assert_eq!(projects, [("alpha", 2), ("beta", 1)]);

    // A small window loads part of the history but keeps the true total.
    let small = block_on(service.notification_center(CenterQuery {
        filter: CenterFilterInput::default(),
        limit: 2,
    }))
    .unwrap();
    assert_eq!((small.items.len(), small.total, small.more), (2, 3, true));
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn the_session_of_any_notification_in_the_centre_can_be_gone_to() {
    let (_temp, path) = fixture();
    seed_center(&path);
    let (service, _) = service(&path);
    let target = |session| block_on(service.session_target(session));
    assert_eq!(
        target(claude("alpha-question")).err(),
        Some(AppError::NotFound),
        "nothing was listed yet"
    );
    // The dashboard was never read: old notifications lead to sessions it does not list.
    let view = center(&service, CenterFilterInput::default());
    let read = change(
        &service,
        ChangeAction::MarkRead,
        ChangeTarget::Receipts {
            receipts: receipts_of(&view),
        },
    );
    assert_eq!(read.unwrap().affected, 3);
    center(&service, CenterFilterInput::default());
    let question = target(claude("alpha-question")).unwrap();
    let permission = target(claude("alpha-permission")).unwrap();
    assert_ne!(question, permission, "same project, two sessions");
    // The same id at the other provider is another session, and an unknown one stays unknown.
    let codex = SessionRef {
        provider: ProviderView::Codex,
        session_id: "alpha-question".to_owned(),
    };
    assert_eq!(target(codex).err(), Some(AppError::NotFound));
    assert_eq!(target(claude("alpha")).err(), Some(AppError::NotFound));
    // The centre and the dashboard name the same session with the same project folder.
    center(&service, CenterFilterInput::default());
    dashboard(&service);
    assert_eq!(target(claude("alpha-question")), Ok(question));
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn a_session_known_only_from_the_centre_can_not_be_changed() {
    let (_temp, path) = fixture();
    seed_center(&path);
    let (service, _) = service(&path);
    center(&service, CenterFilterInput::default());
    let session = || claude("alpha-question");
    assert!(block_on(service.session_target(session())).is_ok());
    assert_eq!(
        block_on(service.rename_session(session(), Some("x".into()))),
        Err(AppError::NotFound)
    );
    assert_eq!(
        block_on(service.workspace_folder(session())),
        Err(AppError::NotFound)
    );
}

#[test]
fn centre_filters_combine_and_validate_their_input() {
    let (_temp, path) = fixture();
    seed_center(&path);
    let (service, _) = service(&path);
    let alpha = center(
        &service,
        CenterFilterInput {
            project: Some("alpha".into()),
            ..Default::default()
        },
    );
    assert_eq!(alpha.total, 2);
    // Counts for the tabs ignore the status but keep the project.
    assert_eq!(alpha.totals.unread, 3);
    assert_eq!(alpha.counts.unread, 2);

    let permission = center(
        &service,
        CenterFilterInput {
            kind: Some(CenterKind::Permission),
            ..Default::default()
        },
    );
    assert_eq!(permission.total, 1);
    assert_eq!(
        permission.items[0].notification.session_id,
        "alpha-permission"
    );
    // A project name matches in search; text in other projects does not leak in.
    let search = center(
        &service,
        CenterFilterInput {
            search: Some("  BET ".into()),
            ..Default::default()
        },
    );
    assert_eq!(search.items.len(), 1);
    assert_eq!(search.items[0].notification.session_id, "beta-ready");
    let nothing = center(
        &service,
        CenterFilterInput {
            project: Some("gone".into()),
            provider: ProviderFilter::Claude,
            ..Default::default()
        },
    );
    assert_eq!(nothing.total, 0);
    let codex = center(
        &service,
        CenterFilterInput {
            provider: ProviderFilter::Codex,
            ..Default::default()
        },
    );
    assert_eq!(codex.total, 0);

    let invalid = |input: CenterQuery, field: InputField| {
        assert_eq!(
            block_on(service.notification_center(input)),
            Err(AppError::InvalidInput { field })
        );
    };
    for limit in [0, 501] {
        invalid(
            CenterQuery {
                filter: CenterFilterInput::default(),
                limit,
            },
            InputField::Window,
        );
    }
    invalid(
        query(CenterFilterInput {
            since: Some(10),
            until: Some(5),
            ..Default::default()
        }),
        InputField::Range,
    );
    invalid(
        query(CenterFilterInput {
            search: Some("x".repeat(65)),
            ..Default::default()
        }),
        InputField::Query,
    );
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn read_dismissed_and_deleted_are_separate_and_leave_agent_states_alone() {
    let (_temp, path) = fixture();
    seed_center(&path);
    let (service, revisions) = service(&path);
    let before = dashboard(&service);
    let view = center(&service, CenterFilterInput::default());
    let [permission, beta, question] = receipts_of(&view)[..] else {
        panic!("three notifications");
    };
    let receipts = |list: &[Receipt]| ChangeTarget::Receipts {
        receipts: list.to_vec(),
    };

    // Read: sets the read time only; repeating it changes nothing.
    let read = change(
        &service,
        ChangeAction::MarkRead,
        receipts(&[permission, permission]),
    )
    .unwrap();
    assert_eq!((read.affected, read.complete), (1, true));
    let again = change(&service, ChangeAction::MarkRead, receipts(&[permission])).unwrap();
    assert_eq!(again.affected, 0);
    // Startup may have queued older revisions; the change must publish a newer one.
    let newest = std::iter::from_fn(|| revisions.recv_timeout(WAIT).ok())
        .find(|revision| *revision > view.revision);
    assert!(newest.is_some(), "a change publishes a new revision");

    // Dismiss keeps the notification and its read state.
    assert_eq!(
        change(
            &service,
            ChangeAction::Dismiss,
            receipts(&[permission, beta])
        )
        .unwrap()
        .affected,
        2
    );
    let tabs = center(&service, CenterFilterInput::default());
    assert_eq!(tabs.total, 3);
    assert_eq!(
        (tabs.counts.unread, tabs.counts.read, tabs.counts.dismissed),
        (1, 0, 2)
    );
    let dismissed = center(
        &service,
        CenterFilterInput {
            status: CenterStatus::Dismissed,
            ..Default::default()
        },
    );
    assert_eq!(dismissed.items.len(), 2);
    let read_item = dismissed
        .items
        .iter()
        .find(|item| item.notification.receipt == permission)
        .unwrap();
    assert!(read_item.notification.read_at.is_some());
    assert!(read_item.notification.dismissed_at.is_some());

    // Unread clears only the read time.
    change(&service, ChangeAction::MarkUnread, receipts(&[permission])).unwrap();
    let item = center(&service, CenterFilterInput::default())
        .items
        .into_iter()
        .find(|item| item.notification.receipt == permission)
        .unwrap();
    assert!(item.notification.read_at.is_none() && item.notification.dismissed_at.is_some());

    // Delete is permanent and removes only the named notification.
    assert_eq!(
        change(&service, ChangeAction::Delete, receipts(&[question, beta]))
            .unwrap()
            .affected,
        2
    );
    let after = center(&service, CenterFilterInput::default());
    assert_eq!(receipts_of(&after), [permission]);
    assert_eq!((after.totals.unread, after.totals.dismissed), (0, 1));
    assert_eq!(after.projects.len(), 1);
    assert_eq!(
        change(&service, ChangeAction::Delete, receipts(&[question]))
            .unwrap()
            .affected,
        0,
        "a deleted receipt is stale, not an error"
    );

    // The dashboard follows and no agent state moved.
    let dashboard_after = dashboard(&service);
    assert_eq!(states(&before), states(&dashboard_after));
    assert_eq!(dashboard_after.notifications.len(), 0);
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn a_selection_must_come_from_a_view_and_stay_within_limits() {
    let (_temp, path) = fixture();
    seed_center(&path);
    let (service, _) = service(&path);
    let one = Receipt::new(1).unwrap();
    let target = |receipts: Vec<Receipt>| ChangeTarget::Receipts { receipts };
    // Nothing was shown yet.
    assert_eq!(
        change(&service, ChangeAction::Delete, target(vec![one])),
        Err(AppError::NotFound)
    );
    let view = center(&service, CenterFilterInput::default());
    let known = view.items[0].notification.receipt;
    // One unknown receipt rejects the whole request: the known one stays.
    assert_eq!(
        change(
            &service,
            ChangeAction::Delete,
            target(vec![known, Receipt::new(i64::MAX).unwrap()])
        ),
        Err(AppError::NotFound)
    );
    assert_eq!(center(&service, CenterFilterInput::default()).total, 3);
    let selection = Err(AppError::InvalidInput {
        field: InputField::Selection,
    });
    assert_eq!(
        change(&service, ChangeAction::Delete, target(Vec::new())),
        selection
    );
    let many: Vec<_> = (1..=501).map(|n| Receipt::new(n).unwrap()).collect();
    assert_eq!(
        change(&service, ChangeAction::Delete, target(many)),
        selection
    );
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

#[test]
fn a_filter_change_covers_the_whole_history_up_to_the_last_read_only() {
    let (_temp, path) = fixture();
    seed_center(&path);
    let (service, _) = service(&path);
    let matching = |filter: CenterFilterInput, through| ChangeTarget::Matching { filter, through };
    let selection = Err(AppError::InvalidInput {
        field: InputField::Selection,
    });
    // No read yet, so no receipt can bound a change.
    assert_eq!(
        change(
            &service,
            ChangeAction::MarkRead,
            matching(CenterFilterInput::default(), Receipt::new(1).unwrap())
        ),
        selection
    );
    let view = center(&service, CenterFilterInput::default());
    let through = view.through.unwrap();
    assert_eq!(
        change(
            &service,
            ChangeAction::MarkRead,
            matching(
                CenterFilterInput::default(),
                Receipt::new(through.get() + 1).unwrap()
            )
        ),
        selection,
        "a bound the UI never received"
    );

    // Mark the unread alpha notifications read; beta stays unread.
    let outcome = change(
        &service,
        ChangeAction::MarkRead,
        matching(
            CenterFilterInput {
                status: CenterStatus::Unread,
                project: Some("alpha".into()),
                ..Default::default()
            },
            through,
        ),
    )
    .unwrap();
    assert_eq!((outcome.affected, outcome.complete), (2, true));
    let after = center(&service, CenterFilterInput::default());
    assert_eq!(
        (
            after.totals.unread,
            after.totals.read,
            after.totals.dismissed
        ),
        (1, 2, 0)
    );

    // Clearing the read ones deletes exactly those, whatever project they belong to.
    let cleared = change(
        &service,
        ChangeAction::Delete,
        matching(
            CenterFilterInput {
                status: CenterStatus::Read,
                ..Default::default()
            },
            through,
        ),
    )
    .unwrap();
    assert_eq!(cleared.affected, 2);
    let last = center(&service, CenterFilterInput::default());
    assert_eq!(last.items.len(), 1);
    assert_eq!(last.items[0].notification.session_id, "beta-ready");
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
}

/// The app layer reaches stored data only through `RuntimeHost`; the trust table in
/// particular is written by the runtime alone.
#[test]
fn the_app_layer_never_opens_storage_directly() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let manifest = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    assert!(!manifest.contains("rusqlite"));
    let mut sources = vec![root.join("src")];
    let mut checked = 0;
    while let Some(dir) = sources.pop() {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources.push(path);
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            for forbidden in [
                "Storage::",
                "rusqlite",
                "upsert_panel_trust",
                "delete_panel_trust",
            ] {
                assert!(
                    !text.contains(forbidden),
                    "{} uses {forbidden}",
                    path.display()
                );
            }
            checked += 1;
        }
    }
    assert!(checked >= 5);
}

#[test]
fn stored_notifications_make_no_popup_after_a_start() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, events) = popup_service(&path);
    // The seeded notifications are old records. Wait for the runtime and for any late flush.
    assert!(!dashboard(&service).sections.last_known.sessions.is_empty());
    assert!(
        events.recv_timeout(Duration::from_millis(400)).is_err(),
        "an old record must not pop up"
    );
    assert_eq!(block_on(service.popup_current()).unwrap(), None);
}

#[test]
fn popup_requests_only_touch_what_is_showing_and_never_a_notification() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, events) = popup_service(&path);
    let before = center(&service, CenterFilterInput::default());
    let receipt = receipts_of(&before)[0];

    // Nothing is showing: open is refused, close and hold are harmless.
    assert_eq!(
        block_on(service.popup_open(PopupId::Notification(receipt))),
        Err(AppError::NotFound)
    );
    block_on(service.popup_close(PopupId::Notification(receipt))).unwrap();
    block_on(service.popup_hold(PopupId::Notification(receipt), true)).unwrap();
    block_on(service.popup_hold(PopupId::Notification(receipt), false)).unwrap();
    block_on(service.popup_suppress(true)).unwrap();
    block_on(service.popup_suppress(false)).unwrap();

    let after = center(&service, CenterFilterInput::default());
    assert_eq!(after.items, before.items, "no read, dismissal or deletion");
    assert!(events.try_recv().is_err());
}

#[test]
fn a_service_without_popups_answers_popup_requests_with_nothing() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, _) = service(&path);
    assert_eq!(block_on(service.popup_current()).unwrap(), None);
    let receipt = Receipt::new(1).unwrap();
    assert_eq!(
        block_on(service.popup_open(PopupId::Notification(receipt))),
        Err(AppError::NotFound)
    );
    block_on(service.popup_close(PopupId::Notification(receipt))).unwrap();
    block_on(service.popup_suppress(true)).unwrap();
}

#[test]
fn retention_reads_back_what_was_stored_and_refuses_an_unknown_value() {
    let (_temp, path) = fixture();
    let (service, _) = service(&path);
    assert_eq!(block_on(service.retention()), Ok(Retention::Seven));
    assert_eq!(block_on(service.set_retention(Retention::Thirty)), Ok(()));
    assert_eq!(block_on(service.retention()), Ok(Retention::Thirty));
    assert_eq!(block_on(service.set_retention(Retention::Seven)), Ok(()));
    assert_eq!(block_on(service.retention()), Ok(Retention::Seven));
    // Dropping the service does not wait for its writer; the file must be closed first.
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
    let storage = Storage::open(&path).unwrap();
    assert_eq!(
        storage.retention_days().unwrap(),
        klauvie_storage::RetentionDays::Seven
    );
    assert!(serde_json::from_str::<Retention>(r#""fourteen""#).is_err());
}

#[test]
fn limits_say_why_they_are_missing_and_notices_can_be_switched_off() {
    let (_temp, path) = fixture();
    let (service, _) = service(&path);
    let view = block_on(service.usage()).unwrap();
    assert!(view.notices, "on until the user says otherwise");
    assert_eq!(
        view.providers
            .iter()
            .map(|usage| usage.provider)
            .collect::<Vec<_>>(),
        [ProviderView::Claude, ProviderView::Codex]
    );
    for usage in &view.providers {
        assert!(usage.accounts.is_empty(), "no value was invented");
        assert!(usage.gap.is_some());
    }
    block_on(service.set_usage_notices(false)).unwrap();
    assert!(!block_on(service.usage()).unwrap().notices);
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
    let (service, _) = self::service(&path);
    assert!(!block_on(service.usage()).unwrap().notices, "kept");
}

fn set_up(service: &RuntimeService, change: OnboardingChange) -> Result<OnboardingView, AppError> {
    block_on(service.change_onboarding(change))
}

#[test]
fn an_unfinished_setup_survives_a_restart_and_is_continued_where_it_was() {
    use OnboardingStepView::{Preferences, Providers, Welcome};
    let (_temp, path) = fixture();
    let (service, _) = self::service(&path);
    let new = block_on(service.onboarding()).unwrap();
    assert_eq!(new.status, OnboardingStatusView::NotStarted);
    set_up(&service, OnboardingChange::Start {}).unwrap();
    set_up(&service, OnboardingChange::Advance { from: Welcome }).unwrap();
    let left = set_up(&service, OnboardingChange::SkipStep { from: Preferences }).unwrap();
    assert_eq!(
        left,
        OnboardingView {
            status: OnboardingStatusView::InProgress,
            step: Providers,
            skipped: vec![Preferences],
            newer_available: false,
        }
    );
    // A window that is only reloaded has not abandoned the setup.
    assert_eq!(block_on(service.onboarding()), Ok(left.clone()));
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);

    let (service, _) = self::service(&path);
    let interrupted = OnboardingView {
        status: OnboardingStatusView::Interrupted,
        ..left.clone()
    };
    assert_eq!(block_on(service.onboarding()), Ok(interrupted));
    assert_eq!(set_up(&service, OnboardingChange::Start {}), Ok(left));
}

#[test]
fn a_setup_action_out_of_order_changes_nothing() {
    use OnboardingStepView::{Celebration, Connections, Welcome};
    let (_temp, path) = fixture();
    let (service, _) = self::service(&path);
    let moved = Err(AppError::OnboardingMoved);
    let too_early = OnboardingChange::Advance { from: Welcome };
    assert_eq!(set_up(&service, too_early), moved);
    let started = set_up(&service, OnboardingChange::Start {}).unwrap();
    for change in [
        OnboardingChange::Advance { from: Connections },
        OnboardingChange::SkipStep { from: Celebration },
        OnboardingChange::Complete {},
    ] {
        assert_eq!(set_up(&service, change), moved, "{change:?}");
    }
    assert_eq!(block_on(service.onboarding()), Ok(started));
    // A second click on the same button.
    set_up(&service, OnboardingChange::Advance { from: Welcome }).unwrap();
    let again = OnboardingChange::Advance { from: Welcome };
    assert_eq!(set_up(&service, again), moved);
    assert_eq!(
        block_on(service.health()).unwrap().storage,
        klauvie_app::dto::StorageHealthView::Healthy
    );
}

#[test]
fn starting_the_setup_again_forgets_its_progress_and_nothing_else() {
    let (_temp, path) = fixture();
    seed(&path);
    let (service, _) = self::service(&path);
    block_on(service.set_retention(Retention::Thirty)).unwrap();
    block_on(service.set_usage_notices(false)).unwrap();
    dashboard(&service); // Only a session in view can be renamed.
    block_on(service.rename_session(claude("session-question"), Some("Ödeme".into()))).unwrap();
    let before = dashboard(&service);
    assert!(
        only_last_known(&before)
            .sessions
            .iter()
            .any(|session| session.name.as_deref() == Some("Ödeme"))
    );
    let skipped = set_up(&service, OnboardingChange::SkipAll {}).unwrap();
    assert_eq!(skipped.status, OnboardingStatusView::Skipped);
    assert_eq!(
        set_up(&service, OnboardingChange::Start {}),
        Err(AppError::OnboardingMoved),
        "only an explicit restart opens it again"
    );
    let again = set_up(&service, OnboardingChange::Restart {}).unwrap();
    assert_eq!(again.status, OnboardingStatusView::InProgress);
    assert_eq!(again.step, OnboardingStepView::Welcome);

    let after = dashboard(&service);
    assert_eq!(after.sections, before.sections);
    assert_eq!(after.notifications, before.notifications);
    assert_eq!(block_on(service.retention()), Ok(Retention::Thirty));
    assert!(!block_on(service.usage()).unwrap().notices);
}

/// Looks at the computer the test runs on, read-only like `trust` above. Only what the fixture
/// itself has is asserted.
#[test]
fn the_environment_includes_projects_in_view_and_no_path() {
    let (temp, path) = fixture();
    let workspace = temp.path().join("Ödeme Projesi");
    std::fs::create_dir_all(workspace.join(".codex")).unwrap();
    seed_workspaces(&path, &workspace);
    let (service, _) = self::service(&path);
    let projects = |service: &RuntimeService| {
        let found = block_on(service.environment()).unwrap();
        let json = serde_json::to_string(&found).unwrap();
        assert!(
            !json.contains(r":\\") && !json.contains("Projesi"),
            "{json}"
        );
        found
            .configurations
            .into_iter()
            .filter(|config| config.scope == ScopeView::Project)
            .collect::<Vec<_>>()
    };
    dashboard(&service);
    let found = projects(&service);
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].provider, ProviderView::Codex);
    assert_eq!(found[0].hooks, klauvie_app::dto::HookView::Absent);
    // The same identity as on the connections screen.
    let trust = block_on(service.trust()).unwrap();
    assert!(
        trust
            .candidates
            .iter()
            .any(|candidate| candidate.configuration_id == found[0].configuration_id)
    );
}

#[test]
fn asking_the_claude_account_is_off_and_needs_an_approved_connection() {
    let (_temp, path) = fixture();
    let service = account_service(&path);
    let limits = |view: TrustView| view.claude_limits;
    assert_eq!(
        limits(block_on(service.trust()).unwrap()),
        AccountLimitsView::Off
    );
    assert_eq!(
        block_on(service.set_claude_limits(true)),
        Err(AppError::Trust {
            reason: TrustProblem::NotApproved,
        })
    );
    assert_eq!(
        limits(block_on(service.trust()).unwrap()),
        AccountLimitsView::Off,
        "a refused request changes nothing"
    );
    assert_eq!(
        limits(block_on(service.set_claude_limits(false)).unwrap()),
        AccountLimitsView::Off
    );
    let gap = block_on(service.usage()).unwrap().providers[0].gap;
    assert_eq!(gap, Some(UsageGap::NotConnected));
}

/// A choice stored by a personal build stays in the database but asks nothing here.
#[test]
fn a_build_without_the_account_never_asks_it() {
    let (_temp, path) = fixture();
    let mut store = Storage::open(&path).unwrap();
    store
        .transaction(|tx| tx.set_reads_claude_account(true))
        .unwrap();
    drop(store);
    let (service, _) = service(&path);
    assert_eq!(
        block_on(service.trust()).unwrap().claude_limits,
        AccountLimitsView::Unavailable
    );
    assert_eq!(
        block_on(service.set_claude_limits(true)),
        Err(AppError::Trust {
            reason: TrustProblem::CapabilityNotAllowed,
        })
    );
    let gap = block_on(service.usage()).unwrap().providers[0].gap;
    assert_eq!(gap, Some(UsageGap::NotConnected));
    assert_eq!(service.shutdown(WAIT), ShutdownReport::Stopped);
    assert!(
        Storage::open(&path)
            .unwrap()
            .reads_claude_account()
            .unwrap()
    );
}
