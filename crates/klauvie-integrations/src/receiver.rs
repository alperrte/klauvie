use std::time::SystemTime;

use klauvie_adapters::{HookKind, decode_observation, normalize_observation};
use klauvie_core::{
    IngestOutcome, NotificationEvent, RegistryError, RegistryLimits, SessionRegistry,
    SignalEvidence,
};
use klauvie_domain::{ConfigurationId, Provider};
use klauvie_ipc::{Ack, Delivery, HEALTH_PROBE};

use crate::ReceiverHealth;

pub struct EventReceiver {
    registry: SessionRegistry,
    verified_panel_stops: Vec<(Provider, ConfigurationId)>,
}

pub struct ReceiverResult {
    pub ack: Ack,
    pub notification: Option<NotificationEvent>,
    pub panel_delivery: Option<PanelDelivery>,
}

/// Receipt for a correlated Stop from a configuration explicitly bound to a panel.
pub struct PanelDelivery {
    pub(crate) provider: Provider,
    pub(crate) configuration: ConfigurationId,
}

impl EventReceiver {
    /// The application associates these configuration identities with the tested panel surface.
    pub fn new(
        limits: RegistryLimits,
        verified_panel_stops: Vec<(Provider, ConfigurationId)>,
    ) -> Result<Self, RegistryError> {
        Ok(Self {
            registry: SessionRegistry::new(limits)?,
            verified_panel_stops,
        })
    }

    pub fn registry(&self) -> &SessionRegistry {
        &self.registry
    }

    /// Call only after the transport has authenticated the peer and body.
    pub fn accept_authenticated(&mut self, body: &[u8], now: SystemTime) -> ReceiverResult {
        let result = |ack| ReceiverResult {
            ack,
            notification: None,
            panel_delivery: None,
        };
        if body == HEALTH_PROBE {
            return result(Ack::Healthy);
        }
        let Ok(observation) = decode_observation(body) else {
            return result(Ack::Rejected);
        };
        let verified = observation.kind == HookKind::Stop
            && observation.configuration.as_ref().is_some_and(|id| {
                self.verified_panel_stops
                    .iter()
                    .any(|(provider, configured)| {
                        *provider == observation.provider && configured == id
                    })
            });
        let evidence = if verified {
            SignalEvidence::LiveVerified
        } else {
            SignalEvidence::ObservedOnly
        };
        let receipt = if verified && observation.session_id.is_some() {
            observation
                .configuration
                .clone()
                .map(|configuration| PanelDelivery {
                    provider: observation.provider,
                    configuration,
                })
        } else {
            None
        };
        let event = normalize_observation(observation, None, now);
        match self.registry.ingest_with_evidence(event, evidence) {
            Ok(applied) => {
                let ack = match applied.outcome {
                    IngestOutcome::Associated { .. }
                    | IngestOutcome::Unassociated { retained: true, .. } => Ack::Accepted,
                    IngestOutcome::Unassociated {
                        retained: false, ..
                    } => Ack::Rejected,
                    IngestOutcome::Duplicate => Ack::Duplicate,
                };
                ReceiverResult {
                    ack,
                    notification: applied.notification,
                    panel_delivery: if ack == Ack::Accepted { receipt } else { None },
                }
            }
            Err(
                RegistryError::SessionCapacityReached { .. } | RegistryError::ReceiptOrderExhausted,
            ) => result(Ack::Busy),
            Err(_) => result(Ack::Rejected),
        }
    }

    #[cfg(windows)]
    pub async fn receive_once(
        &mut self,
        endpoint: &mut klauvie_ipc::Endpoint,
        mut notify: impl FnMut(NotificationEvent),
    ) -> std::io::Result<Option<PanelDelivery>> {
        let mut delivery = None;
        endpoint
            .receive(|body| {
                let result = self.accept_authenticated(body, SystemTime::now());
                if let Some(event) = result.notification {
                    notify(event);
                }
                delivery = result.panel_delivery;
                result.ack
            })
            .await?;
        Ok(delivery)
    }
}

/// Read-only health check. A successful probe verifies the receiver, not panel delivery.
pub fn probe_receiver() -> ReceiverHealth {
    match klauvie_ipc::forward(HEALTH_PROBE) {
        Delivery::Acknowledged(Ack::Healthy) => ReceiverHealth::Authenticated,
        Delivery::Unavailable => ReceiverHealth::Offline,
        _ => ReceiverHealth::Unknown,
    }
}
