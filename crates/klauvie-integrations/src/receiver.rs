use std::{sync::Mutex, time::SystemTime};

use klauvie_adapters::{HookEvent, HookKind, Tool, decode_observation, normalize_observation};
use klauvie_core::{
    IngestOutcome, NotificationEvent, RegistryError, RegistryLimits, SessionRegistry,
    SignalEvidence,
};
use klauvie_domain::{ConfigurationId, NormalizedEvent, Provider};
use klauvie_ipc::{Ack, Delivery, HEALTH_PROBE};

use crate::{EventCoordinator, PipelineError, ReceiverHealth};

pub struct EventReceiver {
    registry: SessionRegistry,
    panel_trust: Vec<PanelTrust>,
}

/// Exact hook signals eligible for activation after live panel verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelCapability {
    Stop,
    ClaudeWrite,
    ClaudePermissionRequest,
    ClaudeAskUserQuestion,
}

/// Caller attestation for a live-tested configuration dedicated to one panel surface.
/// A configuration ID in an incoming hook is a correlation label, not proof of origin.
#[derive(Clone)]
pub struct PanelTrust {
    provider: Provider,
    configuration: ConfigurationId,
    capabilities: Vec<PanelCapability>,
}

impl PanelTrust {
    /// Call after disclosing the listed capabilities and obtaining explicit approval.
    pub fn approve(
        provider: Provider,
        configuration: ConfigurationId,
        capabilities: Vec<PanelCapability>,
        user_approved: bool,
    ) -> Option<Self> {
        user_approved.then_some(Self {
            provider,
            configuration,
            capabilities,
        })
    }

    fn covers(&self, event: &HookEvent) -> bool {
        if self.provider != event.provider
            || event.configuration.as_ref() != Some(&self.configuration)
        {
            return false;
        }
        let capability = match (event.provider, event.kind) {
            (_, HookKind::Stop) => PanelCapability::Stop,
            (
                Provider::Claude,
                HookKind::PreToolUse(Tool::Write) | HookKind::PostToolUse(Tool::Write),
            ) => PanelCapability::ClaudeWrite,
            (Provider::Claude, HookKind::PermissionRequest) => {
                PanelCapability::ClaudePermissionRequest
            }
            (Provider::Claude, HookKind::PreToolUse(Tool::AskUserQuestion)) => {
                PanelCapability::ClaudeAskUserQuestion
            }
            _ => return false,
        };
        self.capabilities.contains(&capability)
    }
}

pub struct ReceiverResult {
    pub ack: Ack,
    pub notification: Option<NotificationEvent>,
    pub panel_delivery: Option<PanelDelivery>,
}

/// Receipt for a correlated Stop from a configuration explicitly bound to a panel.
#[derive(Debug)]
pub struct PanelDelivery {
    pub(crate) provider: Provider,
    pub(crate) configuration: ConfigurationId,
}

impl EventReceiver {
    /// The application associates these configuration identities with the tested panel surface.
    pub fn new(
        limits: RegistryLimits,
        panel_trust: Vec<PanelTrust>,
    ) -> Result<Self, RegistryError> {
        Ok(Self {
            registry: SessionRegistry::new(limits)?,
            panel_trust,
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
        let Some((event, evidence, receipt)) = prepare(body, now, &self.panel_trust) else {
            return result(Ack::Rejected);
        };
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

/// Production pipeline boundary for authenticated hook observations.
pub struct PersistentEventReceiver {
    coordinator: EventCoordinator,
    panel_trust: Vec<PanelTrust>,
    providers: Mutex<[ProviderHealth; 2]>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ProviderHealth {
    Unknown,
    Configured,
    AuthenticatedLocalTransport,
    VerifiedPanelDelivery,
}

fn provider_index(provider: Provider) -> usize {
    match provider {
        Provider::Claude => 0,
        Provider::Codex => 1,
    }
}

impl PersistentEventReceiver {
    pub fn new(coordinator: EventCoordinator, panel_trust: Vec<PanelTrust>) -> Self {
        let mut providers = [ProviderHealth::Unknown; 2];
        for trust in &panel_trust {
            providers[provider_index(trust.provider)] = ProviderHealth::Configured;
        }
        Self {
            coordinator,
            panel_trust,
            providers: Mutex::new(providers),
        }
    }

    pub fn coordinator(&self) -> &EventCoordinator {
        &self.coordinator
    }

    pub fn into_coordinator(self) -> EventCoordinator {
        self.coordinator
    }

    pub fn provider_health(&self, provider: Provider) -> ProviderHealth {
        self.providers
            .lock()
            .unwrap_or_else(|error| error.into_inner())[provider_index(provider)]
    }

    pub fn capability_verified(
        &self,
        provider: Provider,
        configuration: &ConfigurationId,
        capability: PanelCapability,
    ) -> bool {
        (provider == Provider::Claude || capability == PanelCapability::Stop)
            && self.panel_trust.iter().any(|trust| {
                trust.provider == provider
                    && trust.configuration == *configuration
                    && trust.capabilities.contains(&capability)
            })
    }

    fn note_provider(&self, provider: Provider, health: ProviderHealth) {
        let mut providers = self
            .providers
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let value = &mut providers[provider_index(provider)];
        *value = (*value).max(health);
    }

    /// Call after IPC authentication. Status and post-commit notifications are read from the coordinator.
    pub async fn accept_authenticated(
        &self,
        body: &[u8],
        now: SystemTime,
    ) -> Result<(Ack, Option<PanelDelivery>), PipelineError> {
        if body == HEALTH_PROBE {
            return Ok((Ack::Healthy, None));
        }
        let Some((event, evidence, receipt)) = prepare(body, now, &self.panel_trust) else {
            return Ok((Ack::Rejected, None));
        };
        let provider = event.provider;
        self.note_provider(provider, ProviderHealth::AuthenticatedLocalTransport);
        let ack = self.coordinator.submit(event, evidence)?.result().await?;
        if ack == Ack::Durable && receipt.is_some() {
            self.note_provider(provider, ProviderHealth::VerifiedPanelDelivery);
        }
        Ok((ack, if ack == Ack::Durable { receipt } else { None }))
    }

    #[cfg(windows)]
    pub async fn receive_once(&self, endpoint: &mut klauvie_ipc::Endpoint) -> std::io::Result<()> {
        endpoint
            .receive_async(|body| async move {
                match self.accept_authenticated(&body, SystemTime::now()).await {
                    Ok((ack, _)) => ack,
                    Err(error) => error.ack(),
                }
            })
            .await
    }

    #[cfg(windows)]
    pub(crate) async fn serve_once(
        &self,
        endpoint: &mut klauvie_ipc::Endpoint,
    ) -> std::io::Result<()> {
        let _connection = endpoint
            .receive_connection(|body| async move {
                match self.accept_authenticated(&body, SystemTime::now()).await {
                    Ok((ack, _)) => ack,
                    Err(error) => error.ack(),
                }
            })
            .await?;
        Ok(())
    }
}

fn prepare(
    body: &[u8],
    now: SystemTime,
    panel_trust: &[PanelTrust],
) -> Option<(NormalizedEvent, SignalEvidence, Option<PanelDelivery>)> {
    let observation = decode_observation(body).ok()?;
    let verified = panel_trust.iter().any(|trust| trust.covers(&observation));
    let evidence = if verified {
        SignalEvidence::LiveVerified
    } else {
        SignalEvidence::ObservedOnly
    };
    let receipt =
        if verified && observation.kind == HookKind::Stop && observation.session_id.is_some() {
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
    Some((
        normalize_observation(observation, None, now),
        evidence,
        receipt,
    ))
}

/// Read-only health check. A successful probe verifies the receiver, not panel delivery.
pub fn probe_receiver() -> ReceiverHealth {
    match klauvie_ipc::forward(HEALTH_PROBE) {
        Delivery::Acknowledged(Ack::Healthy) => ReceiverHealth::Authenticated,
        Delivery::Unavailable => ReceiverHealth::Offline,
        _ => ReceiverHealth::Unknown,
    }
}
