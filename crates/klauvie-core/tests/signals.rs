use std::time::{Duration, UNIX_EPOCH};

use klauvie_core::{
    IngestOutcome, NotificationKind, NotificationPriority, RegistryLimits, SessionRegistry,
    SignalEvidence,
};
use klauvie_domain::{
    Activity, ActivityCategory, AgentState, AttentionKind, EventIdentity, EventKind,
    NormalizedEvent, Provider, ProviderEventId, SessionId,
};

fn event(kind: EventKind, sequence: Option<u64>) -> NormalizedEvent {
    NormalizedEvent {
        provider: Provider::Codex,
        session_id: Some(SessionId::new("synthetic-session").unwrap()),
        metadata: Default::default(),
        kind,
        identity: EventIdentity::Missing,
        received_at: UNIX_EPOCH + Duration::from_secs(sequence.unwrap_or(0)),
        trusted_occurred_at: None,
        trusted_sequence: sequence,
        turn: None,
        agents: Default::default(),
        asks_in_text: false,
    }
}

const ACTIVITY: EventKind = EventKind::Activity(Activity {
    category: ActivityCategory::CommandExecution,
    tool_name: Some("Bash"),
});

#[test]
fn documented_signals_are_recorded_without_active_state_or_notice() {
    let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
    for kind in [
        ACTIVITY,
        EventKind::Attention(AttentionKind::Question),
        EventKind::Attention(AttentionKind::Permission),
    ] {
        let event = event(kind, None);
        let key = event.session_key().unwrap();
        let result = registry
            .ingest_with_evidence(event, SignalEvidence::ObservedOnly)
            .unwrap();
        assert_eq!(result.notification, None);
        assert_eq!(
            registry.get(&key).unwrap().session.state,
            AgentState::Unknown
        );
    }
    assert_eq!(registry.sessions().next().unwrap().history().len(), 3);
}

#[test]
fn verified_activity_is_silent_and_attention_survives_ambiguous_stop() {
    let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
    let activity = event(ACTIVITY, None);
    let key = activity.session_key().unwrap();
    let verified = SignalEvidence::LiveVerified;
    assert!(
        registry
            .ingest_with_evidence(activity, verified)
            .unwrap()
            .notification
            .is_none()
    );
    assert_eq!(
        registry.get(&key).unwrap().session.state,
        AgentState::ActivityObserved
    );
    assert!(registry.get(&key).unwrap().session.last_activity.is_some());

    for (kind, sequence) in [
        (AttentionKind::Question, None),
        (AttentionKind::Permission, Some(4)),
    ] {
        let result = registry
            .ingest_with_evidence(event(EventKind::Attention(kind), sequence), verified)
            .unwrap();
        let notice = result.notification.unwrap();
        assert_eq!(notice.kind, NotificationKind::NeedsAttention(kind));
        assert_eq!(notice.kind.priority(), NotificationPriority::P1);
        assert_eq!(
            registry.get(&key).unwrap().session.state,
            AgentState::NeedsAttention(kind)
        );
    }
    for seq in [None, Some(3)] {
        assert!(
            registry
                .ingest_with_evidence(event(EventKind::Stop, seq), verified)
                .unwrap()
                .notification
                .is_none()
        );
        assert_eq!(
            registry.get(&key).unwrap().session.state,
            AgentState::NeedsAttention(AttentionKind::Permission)
        );
    }
    let notice = registry
        .ingest_with_evidence(event(EventKind::Stop, Some(5)), verified)
        .unwrap()
        .notification
        .unwrap();
    assert_eq!(notice.kind, NotificationKind::ReadyToReview);
    assert_eq!(notice.kind.priority(), NotificationPriority::P2);
}

#[test]
fn important_results_are_separate_and_duplicates_do_not_notify() {
    let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
    let mut stop = event(EventKind::Stop, None);
    let verified = SignalEvidence::LiveVerified;
    let first = registry
        .ingest_with_evidence(stop.clone(), verified)
        .unwrap()
        .notification
        .unwrap();
    let second = registry
        .ingest_with_evidence(stop.clone(), verified)
        .unwrap()
        .notification
        .unwrap();
    assert_ne!(first.receipt_order, second.receipt_order);
    assert_eq!(first.session, second.session);

    stop.identity =
        EventIdentity::TrustedProvider(ProviderEventId::new("synthetic-event").unwrap());
    assert!(
        registry
            .ingest_with_evidence(stop.clone(), verified)
            .unwrap()
            .notification
            .is_some()
    );
    let repeat = registry
        .ingest_with_evidence(stop.clone(), verified)
        .unwrap();
    assert_eq!(repeat.outcome, IngestOutcome::Duplicate);
    assert!(repeat.notification.is_none());
    stop.session_id = None;
    assert!(
        registry
            .ingest_with_evidence(stop, verified)
            .unwrap()
            .notification
            .is_none()
    );

    let before = registry.get(&first.session).unwrap().session.clone();
    let mut read_notices = vec![first, second];
    read_notices.clear();
    assert_eq!(registry.get(&before.key).unwrap().session, &before);
}

mod turns {
    use super::*;
    use klauvie_domain::TurnId;

    const VERIFIED: SignalEvidence = SignalEvidence::LiveVerified;

    fn claude(kind: EventKind, turn: Option<&str>) -> NormalizedEvent {
        NormalizedEvent {
            provider: Provider::Claude,
            session_id: Some(SessionId::new("turn-session").unwrap()),
            turn: turn.map(|turn| TurnId::new(turn).unwrap()),
            ..event(kind, None)
        }
    }

    fn state_after(
        registry: &mut SessionRegistry,
        kind: EventKind,
        turn: Option<&str>,
    ) -> (AgentState, Option<NotificationKind>) {
        let event = claude(kind, turn);
        let key = event.session_key().unwrap();
        let result = registry.ingest_with_evidence(event, VERIFIED).unwrap();
        (
            registry.get(&key).unwrap().session.state,
            result.notification.map(|notice| notice.kind),
        )
    }

    const PERMISSION: EventKind = EventKind::Attention(AttentionKind::Permission);
    const QUESTION: EventKind = EventKind::Attention(AttentionKind::Question);

    #[test]
    fn stop_of_the_same_turn_resolves_permission_and_question() {
        for kind in [AttentionKind::Permission, AttentionKind::Question] {
            let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
            let attention = EventKind::Attention(kind);
            assert_eq!(
                state_after(&mut registry, attention, Some("a")).0,
                AgentState::NeedsAttention(kind)
            );
            // Activity after the answer does not resolve it. Only the turn's Stop does.
            assert_eq!(
                state_after(&mut registry, ACTIVITY, Some("a")).0,
                AgentState::NeedsAttention(kind)
            );
            assert_eq!(
                state_after(&mut registry, EventKind::Stop, Some("a")),
                (
                    AgentState::ReadyToReview,
                    Some(NotificationKind::ReadyToReview)
                )
            );
        }
    }

    #[test]
    fn an_answer_closes_the_question_of_its_own_turn_silently() {
        let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
        // Each question of the turn waits and is answered on its own.
        for _ in 0..2 {
            assert_eq!(
                state_after(&mut registry, QUESTION, Some("a")),
                (
                    AgentState::NeedsAttention(AttentionKind::Question),
                    Some(NotificationKind::NeedsAttention(AttentionKind::Question))
                )
            );
            assert_eq!(
                state_after(&mut registry, EventKind::QuestionAnswered, Some("a")),
                (AgentState::ActivityObserved, None)
            );
        }
        assert_eq!(
            state_after(&mut registry, EventKind::Stop, Some("a")).0,
            AgentState::ReadyToReview
        );
        // A late answer does not reopen a finished turn.
        assert_eq!(
            state_after(&mut registry, EventKind::QuestionAnswered, Some("a")),
            (AgentState::ReadyToReview, None)
        );
    }

    #[test]
    fn an_answer_that_proves_nothing_keeps_the_session_waiting() {
        // Another or an unknown turn, on either side.
        for (asked, answered) in [
            (Some("a"), Some("b")),
            (Some("a"), None),
            (None, Some("a")),
            (None, None),
        ] {
            let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
            state_after(&mut registry, QUESTION, asked);
            assert_eq!(
                state_after(&mut registry, EventKind::QuestionAnswered, answered).0,
                AgentState::NeedsAttention(AttentionKind::Question),
                "{asked:?} then {answered:?}"
            );
        }
        // A permission is not a question, and a second request may still be open.
        for requests in [
            &[PERMISSION][..],
            &[QUESTION, PERMISSION],
            &[QUESTION, QUESTION],
        ] {
            let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
            for request in requests {
                state_after(&mut registry, *request, Some("a"));
            }
            let (state, notice) =
                state_after(&mut registry, EventKind::QuestionAnswered, Some("a"));
            assert!(
                matches!(state, AgentState::NeedsAttention(_)),
                "{requests:?}"
            );
            assert_eq!(notice, None);
        }
    }

    #[test]
    fn stop_without_matching_turn_never_clears_attention() {
        let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
        state_after(&mut registry, PERMISSION, Some("a"));
        for turn in [None, Some("b"), Some("A")] {
            let (state, notice) = state_after(&mut registry, EventKind::Stop, turn);
            assert_eq!(state, AgentState::NeedsAttention(AttentionKind::Permission));
            // The Stop itself is still reported.
            assert_eq!(notice, Some(NotificationKind::ReadyToReview));
        }

        // Attention without a turn is never resolved by a Stop without a turn.
        let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
        state_after(&mut registry, QUESTION, None);
        for turn in [None, Some("a")] {
            assert_eq!(
                state_after(&mut registry, EventKind::Stop, turn).0,
                AgentState::NeedsAttention(AttentionKind::Question)
            );
        }
    }

    #[test]
    fn a_later_turn_is_resolved_only_by_its_own_stop() {
        let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
        state_after(&mut registry, PERMISSION, Some("a"));
        state_after(&mut registry, EventKind::Stop, Some("a"));
        // The earlier turn's Stop must not close attention of the next turn.
        state_after(&mut registry, QUESTION, Some("b"));
        assert_eq!(
            state_after(&mut registry, EventKind::Stop, Some("a")).0,
            AgentState::NeedsAttention(AttentionKind::Question)
        );
        assert_eq!(
            state_after(&mut registry, EventKind::Stop, Some("b")).0,
            AgentState::ReadyToReview
        );
    }

    #[test]
    fn attention_of_a_newer_turn_replaces_one_left_by_an_interrupted_turn() {
        let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
        state_after(&mut registry, QUESTION, Some("a"));
        // The user interrupted turn a: no Stop of it will ever come. Turn b can only ask once
        // the dialog of turn a is gone.
        assert_eq!(
            state_after(&mut registry, PERMISSION, Some("b")).0,
            AgentState::NeedsAttention(AttentionKind::Permission)
        );
        assert_eq!(
            state_after(&mut registry, EventKind::Stop, Some("b")).0,
            AgentState::ReadyToReview
        );
    }

    #[test]
    fn attention_without_a_known_newer_turn_keeps_the_first() {
        for (first, second) in [(Some("a"), Some("a")), (Some("a"), None), (None, Some("b"))] {
            let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
            state_after(&mut registry, QUESTION, first);
            assert_eq!(
                state_after(&mut registry, PERMISSION, second).0,
                AgentState::NeedsAttention(AttentionKind::Question),
                "{first:?} then {second:?}"
            );
        }
    }

    #[test]
    fn independent_permission_requests_in_one_turn_each_notify() {
        let mut registry = SessionRegistry::new(RegistryLimits::default()).unwrap();
        for _ in 0..2 {
            assert_eq!(
                state_after(&mut registry, PERMISSION, Some("a")).1,
                Some(NotificationKind::NeedsAttention(AttentionKind::Permission))
            );
        }
    }
}
