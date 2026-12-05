use std::time::UNIX_EPOCH;

use klauvie_adapters::{configuration_from_argument, encode_observation, parse_hook};
use klauvie_core::RegistryLimits;
use klauvie_domain::{AgentState, Provider};
use klauvie_integrations::EventReceiver;
use klauvie_ipc::{Ack, HEALTH_PROBE};

#[test]
fn authenticated_messages_get_typed_results_after_registry_processing() {
    let id = configuration_from_argument(&"1".repeat(64)).unwrap();
    let mut receiver = EventReceiver::new(
        RegistryLimits {
            sessions: 1,
            ..RegistryLimits::default()
        },
        vec![(Provider::Claude, id.clone())],
    )
    .unwrap();
    assert_eq!(
        receiver.accept_authenticated(HEALTH_PROBE, UNIX_EPOCH).ack,
        Ack::Healthy
    );
    assert_eq!(
        receiver.accept_authenticated(b"{ invalid", UNIX_EPOCH).ack,
        Ack::Rejected
    );
    for (source, result) in [
        (Provider::Codex, Ack::Accepted),
        (Provider::Claude, Ack::Busy),
    ] {
        let mut parsed = parse_hook(
            source,
            br#"{"hook_event_name":"Stop","session_id":"synthetic-shared"}"#,
        )
        .unwrap();
        parsed.configuration = Some(id.clone());
        let wire = encode_observation(&parsed).unwrap();
        let receipt = receiver.accept_authenticated(&wire, UNIX_EPOCH);
        assert_eq!(receipt.ack, result);
        assert!(receipt.notification.is_none());
    }
    let snapshot = receiver.registry().sessions().next().unwrap();
    assert_eq!(snapshot.session.state, AgentState::Unknown);
    assert_eq!(snapshot.history().len(), 1);
}
