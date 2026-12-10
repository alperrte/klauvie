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
