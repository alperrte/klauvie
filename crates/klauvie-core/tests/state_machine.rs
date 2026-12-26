use std::time::{Duration, SystemTime, UNIX_EPOCH};

use klauvie_core::{EventOrder, SessionMismatch, SessionStateMachine};
use klauvie_domain::{
    AgentState, EventIdentity, EventKind, NormalizedEvent, Provider, SessionId, SessionLifecycle,
    WorkspaceId,
};

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn event(kind: EventKind, received: u64, sequence: Option<u64>) -> NormalizedEvent {
    NormalizedEvent {
        provider: Provider::Codex,
        session_id: Some(SessionId::new("test-thread").unwrap()),
        metadata: Default::default(),
        kind,
        identity: EventIdentity::Missing,
        received_at: at(received),
        trusted_occurred_at: None,
        trusted_sequence: sequence,
        turn: None,
        agents: Default::default(),
        asks_in_text: false,
    }
}

#[test]
fn first_stop_sets_ready_to_review_without_provider_order() {
    let stop = event(EventKind::Stop, 5, None);
    let mut state = SessionStateMachine::new(stop.session_key().unwrap(), stop.received_at);
    assert_eq!(state.observe(&stop), Ok(EventOrder::Unsequenced));
    let session = state.snapshot();
    assert_eq!(session.state, AgentState::ReadyToReview);
    assert_eq!(session.lifecycle, SessionLifecycle::Observed);
    assert_eq!(session.last_seen_at, at(5));
    assert_eq!(session.state_changed_at, Some(at(5)));

    state.observe(&event(EventKind::Stop, 7, None)).unwrap();
    assert_eq!(state.snapshot().last_seen_at, at(7));
    assert_eq!(state.snapshot().state_changed_at, Some(at(5)));
}

#[test]
fn unverified_signals_never_change_state_or_lifecycle() {
    let first = event(EventKind::Unknown, 1, None);
    let mut state = SessionStateMachine::new(first.session_key().unwrap(), first.received_at);
    for kind in [
        EventKind::Unknown,
        EventKind::SessionStart,
        EventKind::SessionEnd,
        EventKind::SessionResume,
        EventKind::PermissionRequest,
        EventKind::UserInputRequested,
        EventKind::RateLimited,
    ] {
        state.observe(&event(kind, 4, None)).unwrap();
        assert_eq!(state.snapshot().state, AgentState::Unknown);
        assert_eq!(state.snapshot().lifecycle, SessionLifecycle::Observed);
        assert_eq!(state.snapshot().state_changed_at, None);
    }
    assert_eq!(state.snapshot().last_seen_at, at(4));
}

#[test]
fn stale_and_unsequenced_events_do_not_override_verified_order() {
    let mut first = event(EventKind::Unknown, 1, Some(10));
    first.metadata.workspace = Some(WorkspaceId::new("current-workspace").unwrap());
    let mut state = SessionStateMachine::new(first.session_key().unwrap(), first.received_at);
    assert_eq!(state.observe(&first), Ok(EventOrder::InOrder));
    for (sequence, order) in [
        (Some(9), EventOrder::Stale),
        (Some(10), EventOrder::Stale),
        (None, EventOrder::Unsequenced),
    ] {
        let mut stop = event(EventKind::Stop, 5, sequence);
        stop.trusted_occurred_at = Some(at(3));
        stop.metadata.workspace = Some(WorkspaceId::new("uncertain-workspace").unwrap());
        assert_eq!(state.observe(&stop), Ok(order));
        assert_eq!(state.snapshot().state, AgentState::Unknown);
        assert_eq!(state.snapshot().metadata, first.metadata);
        assert_eq!(state.snapshot().last_seen_at, at(5));
    }
    assert_eq!(
        state.observe(&event(EventKind::Stop, 7, Some(11))),
        Ok(EventOrder::InOrder)
    );
    state
        .observe(&event(EventKind::SessionEnd, 9, Some(6)))
        .unwrap();
    assert_eq!(state.snapshot().state, AgentState::ReadyToReview);
    assert_eq!(state.snapshot().lifecycle, SessionLifecycle::Observed);
    assert_eq!(state.snapshot().last_seen_at, at(9));
    assert_eq!(state.snapshot().state_changed_at, Some(at(7)));
}

fn in_workspace(
    kind: EventKind,
    received: u64,
    sequence: Option<u64>,
    workspace: Option<&str>,
) -> NormalizedEvent {
    let mut event = event(kind, received, sequence);
    event.metadata.workspace = workspace.map(|path| WorkspaceId::new(path).unwrap());
    event
}

fn workspace_of(state: &SessionStateMachine) -> Option<&str> {
    state
        .snapshot()
        .metadata
        .workspace
        .as_ref()
        .map(|workspace| workspace.as_str())
}

#[test]
fn first_working_directory_stays_the_workspace_after_a_cd() {
    let root = r"C:\Users\ada\klauvie";
    let first = in_workspace(EventKind::SessionStart, 1, None, Some(root));
    let mut state = SessionStateMachine::new(first.session_key().unwrap(), first.received_at);
    state.observe(&first).unwrap();
    for (received, cwd) in [
        (2, r"C:\Users\ada\klauvie\apps\desktop"),
        (3, r"C:\Users\ada\klauvie\crates\klauvie-app"),
        (4, r"C:\Users\ada\elsewhere"),
    ] {
        state
            .observe(&in_workspace(EventKind::Stop, received, None, Some(cwd)))
            .unwrap();
        assert_eq!(workspace_of(&state), Some(root));
    }
}

#[test]
fn a_session_launched_in_a_subfolder_keeps_that_folder() {
    // Nothing verified says the launch folder is not the project root, so it is not guessed away.
    let launch = r"C:\Users\ada\colverano\frontend";
    let first = in_workspace(EventKind::SessionStart, 1, None, Some(launch));
    let mut state = SessionStateMachine::new(first.session_key().unwrap(), first.received_at);
    state.observe(&first).unwrap();
    state
        .observe(&in_workspace(
            EventKind::Stop,
            2,
            None,
            Some(r"C:\Users\ada\colverano\backend\src"),
        ))
        .unwrap();
    assert_eq!(workspace_of(&state), Some(launch));
}

#[test]
fn an_event_without_a_working_directory_neither_sets_nor_clears_it() {
    let first = in_workspace(EventKind::Unknown, 1, None, None);
    let mut state = SessionStateMachine::new(first.session_key().unwrap(), first.received_at);
    state.observe(&first).unwrap();
    assert_eq!(workspace_of(&state), None);

    state
        .observe(&in_workspace(
            EventKind::Stop,
            2,
            None,
            Some("/home/ada/app"),
        ))
        .unwrap();
    assert_eq!(workspace_of(&state), Some("/home/ada/app"));

    state
        .observe(&in_workspace(EventKind::Stop, 3, None, None))
        .unwrap();
    assert_eq!(workspace_of(&state), Some("/home/ada/app"));
}

#[test]
fn the_first_working_directory_survives_a_restore() {
    let first = in_workspace(
        EventKind::SessionStart,
        1,
        Some(1),
        Some(r"C:\Çalışma\Proje"),
    );
    let mut state = SessionStateMachine::new(first.session_key().unwrap(), first.received_at);
    state.observe(&first).unwrap();

    let mut restored = SessionStateMachine::restore(
        state.snapshot().clone(),
        state.latest_trusted_sequence(),
        None,
        false,
    );
    restored
        .observe(&in_workspace(
            EventKind::Stop,
            2,
            Some(2),
            Some(r"C:\Çalışma\Proje\alt"),
        ))
        .unwrap();
    assert_eq!(workspace_of(&restored), Some(r"C:\Çalışma\Proje"));
}

#[test]
fn sessions_of_two_projects_with_the_same_folder_name_keep_their_own_paths() {
    let mut machines = Vec::new();
    for (session, path) in [("a", r"C:\work\one\app"), ("b", r"D:\work\two\app")] {
        let mut start = in_workspace(EventKind::SessionStart, 1, None, Some(path));
        start.session_id = Some(SessionId::new(session).unwrap());
        let mut state = SessionStateMachine::new(start.session_key().unwrap(), start.received_at);
        state.observe(&start).unwrap();
        machines.push(state);
    }
    assert_eq!(workspace_of(&machines[0]), Some(r"C:\work\one\app"));
    assert_eq!(workspace_of(&machines[1]), Some(r"D:\work\two\app"));
}

#[test]
fn receipt_clock_regression_does_not_move_last_seen_backwards() {
    let stop = event(EventKind::Stop, 10, Some(1));
    let mut state = SessionStateMachine::new(stop.session_key().unwrap(), stop.received_at);
    state.observe(&stop).unwrap();
    state
        .observe(&event(EventKind::Unknown, 9, Some(2)))
        .unwrap();
    assert_eq!(state.snapshot().last_seen_at, at(10));
    assert_eq!(state.snapshot().state_changed_at, Some(at(10)));
}

#[test]
fn time_and_ui_state_are_independent_of_the_agent_state() {
    let stop = event(EventKind::Stop, 5, None);
    let mut state = SessionStateMachine::new(stop.session_key().unwrap(), stop.received_at);
    state.observe(&stop).unwrap();
    let original = state.snapshot().clone();

    let mut ui_copy = original.clone();
    ui_copy.state = AgentState::Unknown;
    ui_copy.last_seen_at = at(10_000);
    assert_ne!(ui_copy, original);
    assert_eq!(state.snapshot(), &original);
}

#[test]
fn rejects_events_for_a_different_or_missing_session() {
    let stop = event(EventKind::Stop, 5, None);
    let mut state = SessionStateMachine::new(stop.session_key().unwrap(), stop.received_at);
    let original = state.snapshot().clone();
    let mut other = event(EventKind::Stop, 7, Some(10));
    other.provider = Provider::Claude;
    assert_eq!(state.observe(&other), Err(SessionMismatch));
    other.provider = Provider::Codex;
    other.session_id = None;
    assert_eq!(state.observe(&other), Err(SessionMismatch));
    assert_eq!(state.snapshot(), &original);
}
