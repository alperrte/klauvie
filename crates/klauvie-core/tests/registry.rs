use std::{
    sync::mpsc,
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use klauvie_core::{
    EventOrder, IngestOutcome, RegistryError, RegistryLimits, SessionRegistry, SignalEvidence,
};
use klauvie_domain::{
    AgentState, ConfigurationId, EventIdentity, EventKind, NormalizedEvent, Provider,
    ProviderEventId, SessionId, SessionLifecycle, SessionMetadata, WorkspaceId,
};

fn at(seconds: u64) -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(seconds)
}

fn stop(provider: Provider, session: Option<&str>, received: u64) -> NormalizedEvent {
    NormalizedEvent {
        provider,
        session_id: session.map(|id| SessionId::new(id).unwrap()),
        metadata: SessionMetadata {
            configuration: Some(ConfigurationId::new("shared-config").unwrap()),
            workspace: Some(WorkspaceId::new("shared-workspace").unwrap()),
        },
        kind: EventKind::Stop,
        identity: EventIdentity::Missing,
        received_at: at(received),
        trusted_occurred_at: None,
        trusted_sequence: None,
        turn: None,
        agents: Default::default(),
        asks_in_text: false,
    }
}

fn registry() -> SessionRegistry {
    SessionRegistry::new(RegistryLimits::default()).unwrap()
}

#[test]
fn tracks_one_hundred_sessions_in_one_workspace_and_configuration() {
    let mut registry = registry();
    for index in 0..100 {
        let event = stop(Provider::Codex, Some(&format!("test-{index}")), index);
        let key = event.session_key().unwrap();
        registry.ingest(event).unwrap();
        let snapshot = registry.get(&key).unwrap();
        assert_eq!(snapshot.session.key, key);
        assert_eq!(snapshot.session.state, AgentState::ReadyToReview);
        assert_eq!(snapshot.history().len(), 1);
    }
    assert_eq!(registry.sessions().len(), 100);
    assert!(registry.sessions().all(|snapshot| {
        snapshot
            .session
            .metadata
            .workspace
            .as_ref()
            .unwrap()
            .as_str()
            == "shared-workspace"
            && snapshot
                .session
                .metadata
                .configuration
                .as_ref()
                .unwrap()
                .as_str()
                == "shared-config"
    }));
}

#[test]
fn provider_namespaces_session_ids() {
    let mut registry = registry();
    let claude = stop(Provider::Claude, Some("same-id"), 1);
    let codex = stop(Provider::Codex, Some("same-id"), 2);
    let claude_key = claude.session_key().unwrap();
    let codex_key = codex.session_key().unwrap();
    registry.ingest(claude).unwrap();
    registry.ingest(codex).unwrap();
    assert_eq!(registry.sessions().len(), 2);
    assert_eq!(
        registry.get(&claude_key).unwrap().session.last_seen_at,
        at(1)
    );
    assert_eq!(
        registry.get(&codex_key).unwrap().session.last_seen_at,
        at(2)
    );
}

#[test]
fn concurrent_producers_deliver_to_one_writer_in_channel_receipt_order() {
    let mut registry = registry();
    let (sender, receiver) = mpsc::channel();
    thread::scope(|scope| {
        for worker in 0..4 {
            let sender = sender.clone();
            scope.spawn(move || {
                for turn in 0..4 {
                    let mut event = stop(Provider::Codex, Some("shared-session"), 1);
                    event.identity = EventIdentity::Local(worker * 4 + turn);
                    sender.send(event).unwrap();
                }
            });
        }
        drop(sender);
        for (index, event) in receiver.into_iter().enumerate() {
            let key = event.session_key().unwrap();
            let identity = event.identity.clone();
            assert_eq!(
                registry.ingest(event),
                Ok(IngestOutcome::Associated {
                    receipt_order: index as u64 + 1,
                    order: EventOrder::Unsequenced,
                })
            );
            assert_eq!(
                registry
                    .get(&key)
                    .unwrap()
                    .history()
                    .last()
                    .unwrap()
                    .identity,
                identity
            );
        }
    });
    assert_eq!(registry.sessions().next().unwrap().history().len(), 16);
}

#[test]
fn deduplicates_trusted_ids_but_keeps_missing_and_local_ids() {
    let mut registry = registry();
    let mut event = stop(Provider::Codex, Some("test-thread"), 2);
    let key = event.session_key().unwrap();
    event.identity =
        EventIdentity::TrustedProvider(ProviderEventId::new("provider-event").unwrap());
    registry.ingest(event.clone()).unwrap();
    event.received_at = at(9);
    assert_eq!(registry.ingest(event.clone()), Ok(IngestOutcome::Duplicate));
    assert_eq!(registry.get(&key).unwrap().session.last_seen_at, at(2));
    for identity in [
        EventIdentity::Missing,
        EventIdentity::Missing,
        EventIdentity::Local(1),
        EventIdentity::Local(1),
    ] {
        event.identity = identity;
        registry.ingest(event.clone()).unwrap();
    }
    let snapshot = registry.get(&key).unwrap();
    assert_eq!(snapshot.history().len(), 5);
    assert_eq!(snapshot.session.last_seen_at, at(9));
    assert_eq!(snapshot.session.state_changed_at, Some(at(2)));
}

#[test]
fn retains_late_event_without_changing_current_state_or_metadata() {
    let mut registry = registry();
    let mut first = stop(Provider::Codex, Some("test-thread"), 1);
    first.kind = EventKind::Unknown;
    first.trusted_sequence = Some(12);
    let key = first.session_key().unwrap();
    registry.ingest(first).unwrap();
    let mut late = stop(Provider::Codex, Some("test-thread"), 7);
    late.trusted_sequence = Some(11);
    late.trusted_occurred_at = Some(at(0));
    late.metadata.configuration = Some(ConfigurationId::new("old-config").unwrap());
    assert_eq!(
        registry.ingest(late),
        Ok(IngestOutcome::Associated {
            receipt_order: 2,
            order: EventOrder::Stale,
        })
    );
    let snapshot = registry.get(&key).unwrap();
    assert_eq!(snapshot.session.state, AgentState::Unknown);
    assert_eq!(snapshot.session.last_seen_at, at(7));
    assert_eq!(
        snapshot
            .session
            .metadata
            .configuration
            .as_ref()
            .unwrap()
            .as_str(),
        "shared-config"
    );
    let history: Vec<_> = snapshot.history().collect();
    assert_eq!(history[1].trusted_occurred_at, Some(at(0)));
    assert_eq!(history[1].received_at, at(7));
    assert_eq!(history[1].trusted_sequence, Some(11));
}

#[test]
fn capacity_rejects_new_sessions_without_evicting_or_consuming_order() {
    let limits = RegistryLimits {
        sessions: 1,
        ..RegistryLimits::default()
    };
    let mut registry = SessionRegistry::new(limits).unwrap();
    let first = stop(Provider::Codex, Some("first"), 1);
    let key = first.session_key().unwrap();
    registry.ingest(first.clone()).unwrap();
    assert_eq!(
        registry.ingest(stop(Provider::Codex, Some("second"), 2)),
        Err(RegistryError::SessionCapacityReached { limit: 1 })
    );
    assert_eq!(registry.sessions().len(), 1);
    assert_eq!(registry.get(&key).unwrap().session.last_seen_at, at(1));
    assert_eq!(
        registry.ingest(first),
        Ok(IngestOutcome::Associated {
            receipt_order: 2,
            order: EventOrder::Unsequenced
        })
    );
}

#[test]
fn caps_history_and_preserves_last_known_state_after_eviction() {
    let limits = RegistryLimits {
        events_per_session: 2,
        ..RegistryLimits::default()
    };
    let mut registry = SessionRegistry::new(limits).unwrap();
    let mut event = stop(Provider::Codex, Some("test-thread"), 1);
    let key = event.session_key().unwrap();
    let trusted = EventIdentity::TrustedProvider(ProviderEventId::new("evicted").unwrap());
    event.identity = trusted.clone();
    registry.ingest(event.clone()).unwrap();
    event.kind = EventKind::Unknown;
    event.identity = EventIdentity::Missing;
    for time in 2..=3 {
        event.received_at = at(time);
        registry.ingest(event.clone()).unwrap();
    }
    let snapshot = registry.get(&key).unwrap();
    assert_eq!(
        snapshot
            .history()
            .map(|e| e.receipt_order)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    assert_eq!(snapshot.session.state, AgentState::ReadyToReview);
    assert_eq!(snapshot.session.state_changed_at, Some(at(1)));
    event.identity = trusted;
    assert!(matches!(
        registry.ingest(event),
        Ok(IngestOutcome::Associated {
            receipt_order: 4,
            ..
        })
    ));
}

#[test]
fn unassociated_events_have_a_separate_capacity_and_expire_on_schedule() {
    let limits = RegistryLimits {
        unassociated_events: 2,
        ..RegistryLimits::default()
    };
    let mut registry = SessionRegistry::new(limits).unwrap();
    for seconds in [1, 2, 3] {
        assert_eq!(
            registry.ingest(stop(Provider::Codex, None, seconds)),
            Ok(IngestOutcome::Unassociated {
                receipt_order: seconds,
                retained: true
            })
        );
    }
    assert_eq!(registry.sessions().len(), 0);
    assert_eq!(
        registry
            .unassociated_events()
            .map(|e| e.receipt_order)
            .collect::<Vec<_>>(),
        [2, 3]
    );
    let first = stop(Provider::Codex, Some("test-thread"), 4);
    let key = first.session_key().unwrap();
    registry.ingest(first).unwrap();
    let snapshot = registry.get(&key).unwrap().session.clone();
    assert_eq!(registry.expire_unassociated(at(601)), 0);
    assert_eq!(registry.expire_unassociated(at(602)), 1);
    assert_eq!(registry.expire_unassociated(at(603)), 1);
    assert_eq!(registry.unassociated_events().len(), 0);
    assert_eq!(registry.get(&key).unwrap().session, &snapshot);
    assert_eq!(
        registry.ingest(stop(Provider::Codex, None, 2)),
        Ok(IngestOutcome::Unassociated {
            receipt_order: 5,
            retained: false
        })
    );
}

#[test]
fn malformed_id_does_not_mutate_any_session() {
    let mut registry = registry();
    let event = stop(Provider::Codex, Some("known"), 1);
    let key = event.session_key().unwrap();
    registry.ingest(event.clone()).unwrap();
    let before = registry.get(&key).unwrap().session.clone();
    let mut missing = event;
    missing.session_id = SessionId::new("invalid\nidentifier").ok();
    missing.kind = EventKind::SessionEnd;
    missing.received_at = at(32);
    registry.ingest(missing).unwrap();
    assert_eq!(registry.get(&key).unwrap().session, &before);
    assert_eq!(registry.get(&key).unwrap().history().len(), 1);
    assert_eq!(before.lifecycle, SessionLifecycle::Observed);
    assert_eq!(registry.sessions().len(), 1);
    assert_eq!(registry.unassociated_events().len(), 1);
}

#[test]
fn default_capacity_bounds_total_associated_history() {
    let mut registry = registry();
    for index in 0..256 {
        let event = stop(Provider::Codex, Some(&format!("bounded-{index}")), 1);
        for _ in 0..33 {
            registry.ingest(event.clone()).unwrap();
        }
    }
    assert_eq!(registry.sessions().len(), 256);
    assert_eq!(
        registry
            .sessions()
            .map(|snapshot| snapshot.history().len())
            .sum::<usize>(),
        8_192
    );
    assert_eq!(
        registry.ingest(stop(Provider::Codex, Some("overflow"), 1)),
        Err(RegistryError::SessionCapacityReached { limit: 256 }),
    );
    for limits in [
        RegistryLimits {
            sessions: 257,
            ..RegistryLimits::default()
        },
        RegistryLimits {
            events_per_session: 0,
            ..RegistryLimits::default()
        },
        RegistryLimits {
            unassociated_events: 101,
            ..RegistryLimits::default()
        },
        RegistryLimits {
            unassociated_ttl: Duration::from_secs(601),
            ..RegistryLimits::default()
        },
        RegistryLimits {
            verified_sessions: 0,
            ..RegistryLimits::default()
        },
        RegistryLimits {
            verified_sessions: 4097,
            ..RegistryLimits::default()
        },
    ] {
        assert!(matches!(
            SessionRegistry::new(limits),
            Err(RegistryError::InvalidLimits)
        ));
    }
}

#[test]
fn verification_outlives_state_cache_eviction_within_its_own_bound() {
    let mut registry = SessionRegistry::new(RegistryLimits {
        sessions: 2,
        verified_sessions: 3,
        ..RegistryLimits::default()
    })
    .unwrap();
    let mut receipt = 0;
    let mut apply = |registry: &mut SessionRegistry, id: &str, evidence, received| {
        receipt += 1;
        let change = SessionRegistry::plan_persisted(
            stop(Provider::Claude, Some(id), received),
            evidence,
            receipt,
            None,
        )
        .unwrap();
        registry.apply_persisted(change);
    };
    let key = |id: &str| stop(Provider::Claude, Some(id), 0).session_key().unwrap();

    for (index, id) in ["a", "b", "c"].into_iter().enumerate() {
        apply(
            &mut registry,
            id,
            SignalEvidence::LiveVerified,
            index as u64 + 1,
        );
    }
    // The state cache holds two sessions; the oldest one left it but is still verified.
    assert_eq!(registry.sessions().len(), 2);
    assert!(registry.get(&key("a")).is_none());
    assert!(registry.is_verified(&key("a")));
    assert_eq!(registry.verified_sessions().len(), 3);

    // Unverified evidence does not add a key, but a returning session keeps its flag.
    apply(&mut registry, "a", SignalEvidence::ObservedOnly, 4);
    apply(&mut registry, "x", SignalEvidence::ObservedOnly, 5);
    assert!(registry.get(&key("a")).unwrap().verified_this_run);
    assert!(!registry.is_verified(&key("x")));

    // A full verified set forgets the key verified longest ago, here "a" (receipt 1).
    apply(&mut registry, "d", SignalEvidence::LiveVerified, 6);
    assert!(!registry.is_verified(&key("a")));
    assert!(registry.is_verified(&key("b")));
    assert!(registry.is_verified(&key("d")));
    assert_eq!(registry.verified_sessions().len(), 3);

    // Retention removes an expired session from both sets.
    registry.forget_persisted_history(&[], &[key("b")]);
    assert!(!registry.is_verified(&key("b")));
    assert_eq!(registry.verified_sessions().len(), 2);
}

#[test]
fn revoked_configuration_loses_verification_but_keeps_state() {
    let mut registry = registry();
    let with_configuration = |id: &str, configuration: Option<&str>, received| {
        let mut event = stop(Provider::Claude, Some(id), received);
        event.metadata.configuration = configuration.map(|id| ConfigurationId::new(id).unwrap());
        event
    };
    let changes = [
        with_configuration("revoked", Some("revoked-config"), 1),
        with_configuration("kept", Some("kept-config"), 2),
        with_configuration("unknown", None, 3),
    ];
    let keys: Vec<_> = changes.iter().map(|e| e.session_key().unwrap()).collect();
    for (receipt, event) in changes.into_iter().enumerate() {
        let change = SessionRegistry::plan_persisted(
            event,
            SignalEvidence::LiveVerified,
            receipt as u64 + 1,
            None,
        )
        .unwrap();
        registry.apply_persisted(change);
    }

    // A change written while trust was being revoked keeps its transition, not its flag.
    let mut late = SessionRegistry::plan_persisted(
        with_configuration("late", Some("revoked-config"), 4),
        SignalEvidence::LiveVerified,
        4,
        None,
    )
    .unwrap();
    assert_eq!(late.configuration().unwrap().as_str(), "revoked-config");
    late.withdraw_verification();
    let late_key = stop(Provider::Claude, Some("late"), 0)
        .session_key()
        .unwrap();
    assert!(registry.apply_persisted(late).is_some());
    assert!(!registry.is_verified(&late_key));
    assert_eq!(
        registry.get(&late_key).unwrap().session.state,
        AgentState::ReadyToReview
    );

    let forgotten = registry.forget_verified_unless(|provider, configuration| {
        provider == Provider::Claude && configuration.is_some_and(|c| c.as_str() == "kept-config")
    });
    assert_eq!(forgotten, 2);
    assert!(!registry.is_verified(&keys[0]));
    assert!(registry.is_verified(&keys[1]));
    assert!(!registry.is_verified(&keys[2]));
    // State and history stay; the session is only no longer verified this run.
    let revoked = registry.get(&keys[0]).unwrap();
    assert_eq!(revoked.session.state, AgentState::ReadyToReview);
    assert!(!revoked.verified_this_run);
    assert_eq!(revoked.history().len(), 1);
}
