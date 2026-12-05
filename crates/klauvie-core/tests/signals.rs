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
