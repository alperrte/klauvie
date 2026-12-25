use std::{
    collections::{BTreeSet, VecDeque},
    sync::{Arc, Mutex, RwLock},
    time::SystemTime,
};

use klauvie_adapters::{
    HookEvent, HookKind, StatusReport, Tool, decode_observation, decode_status,
    normalize_observation,
};
use klauvie_core::{
    IngestOutcome, NotificationEvent, RegistryError, RegistryLimits, SessionRegistry,
    SignalEvidence,
};
use klauvie_domain::{
    Activity, AttentionContent, AttentionKind, ConfigurationId, EventKind, NormalizedEvent,
    Provider, SessionKey, UsageAccount, UsageReport, UsageSource,
};
use klauvie_ipc::{Ack, Delivery, HEALTH_PROBE};

use crate::{EventCoordinator, PipelineError, ProviderReport, ReceiverHealth};

pub struct EventReceiver {
    registry: SessionRegistry,
    panel_trust: Vec<PanelTrust>,
}

/// Exact hook signals eligible for activation after live panel verification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PanelCapability {
    Stop,
    ClaudeWrite,
    ClaudePermissionRequest,
    ClaudeAskUserQuestion,
    /// Codex `PermissionRequest`. Not allowed by the production contract until live-verified.
    CodexPermissionRequest,
    /// Codex `request_user_input`. Not allowed by the production contract until live-verified.
    CodexRequestUserInput,
    /// `SubagentStart` and `SubagentStop`: a named subagent opening and closing. `SessionEnd`
    /// belongs to it: it closes the agents a session leaves behind.
    Subagents,
    /// `Interrupt`: the main turn ended without finishing.
    Interrupt,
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

    pub fn provider(&self) -> Provider {
        self.provider
    }

    pub fn configuration(&self) -> &ConfigurationId {
        &self.configuration
    }

    pub fn capabilities(&self) -> &[PanelCapability] {
        &self.capabilities
    }

    /// The same approval limited to `capabilities`; None when nothing is left.
    pub(crate) fn restricted(&self, capabilities: Vec<PanelCapability>) -> Option<Self> {
        (!capabilities.is_empty()).then(|| Self {
            capabilities,
            ..self.clone()
        })
    }

    fn is_source_of(&self, event: &HookEvent) -> bool {
        self.provider == event.provider && event.configuration.as_ref() == Some(&self.configuration)
    }

    /// Whether the event comes from a configuration whose finished turns the user approved.
    fn approves_stop_of(&self, event: &HookEvent) -> bool {
        self.is_source_of(event) && self.capabilities.contains(&PanelCapability::Stop)
    }

    fn covers(&self, event: &HookEvent) -> bool {
        if !self.is_source_of(event) {
            return false;
        }
        let capability = match (event.provider, event.kind) {
            // A stop from within an agent closes that agent only; see `event_capability`.
            (_, HookKind::Stop | HookKind::SubagentStop | HookKind::SubagentStart)
                if event.agents.within.is_some() =>
            {
                PanelCapability::Subagents
            }
            (_, HookKind::Stop) => PanelCapability::Stop,
            (_, HookKind::SessionEnd) => PanelCapability::Subagents,
            (_, HookKind::Interrupt) if event.agents.within.is_none() => PanelCapability::Interrupt,
            (
                Provider::Claude,
                HookKind::PreToolUse(Tool::Write) | HookKind::PostToolUse(Tool::Write),
            ) => PanelCapability::ClaudeWrite,
            (Provider::Claude, HookKind::PermissionRequest(tool))
                if tool != Tool::AskUserQuestion =>
            {
                PanelCapability::ClaudePermissionRequest
            }
            // Both ends of one tool call: it asks, and it completes with the answer.
            (
                Provider::Claude,
                HookKind::PreToolUse(Tool::AskUserQuestion)
                | HookKind::PostToolUse(Tool::AskUserQuestion),
            ) => PanelCapability::ClaudeAskUserQuestion,
            (Provider::Codex, HookKind::PermissionRequest(tool))
                if tool != Tool::RequestUserInput =>
            {
                PanelCapability::CodexPermissionRequest
            }
            (Provider::Codex, HookKind::PreToolUse(Tool::RequestUserInput)) => {
                PanelCapability::CodexRequestUserInput
            }
            _ => return false,
        };
        self.capabilities.contains(&capability)
    }
}

/// The capability a live-verified event can only have come from, following `PanelTrust::covers`.
/// Used to withdraw verification after trust narrows, never to grant it; None is untrusted.
pub(crate) fn event_capability(event: &NormalizedEvent) -> Option<PanelCapability> {
    match (event.provider, event.kind) {
        (_, EventKind::Stop) if event.agents.within.is_some() => Some(PanelCapability::Subagents),
        (_, EventKind::Stop) => Some(PanelCapability::Stop),
        (
            _,
            EventKind::Activity(Activity {
                tool_name: None, ..
            }),
        ) if event.agents.within.is_some() => Some(PanelCapability::Subagents),
        (_, EventKind::SessionEnd) => Some(PanelCapability::Subagents),
        (_, EventKind::Interrupted) => Some(PanelCapability::Interrupt),
        (
            Provider::Claude,
            EventKind::Activity(Activity {
                tool_name: Some("Write"),
                ..
            }),
        ) => Some(PanelCapability::ClaudeWrite),
        (Provider::Claude, EventKind::Attention(AttentionKind::Permission)) => {
            Some(PanelCapability::ClaudePermissionRequest)
        }
        (
            Provider::Claude,
            EventKind::Attention(AttentionKind::Question) | EventKind::QuestionAnswered,
        ) => Some(PanelCapability::ClaudeAskUserQuestion),
        (Provider::Codex, EventKind::Attention(AttentionKind::Permission)) => {
            Some(PanelCapability::CodexPermissionRequest)
        }
        (Provider::Codex, EventKind::Attention(AttentionKind::Question)) => {
            Some(PanelCapability::CodexRequestUserInput)
        }
        _ => None,
    }
}

pub struct ReceiverResult {
    pub ack: Ack,
    pub notification: Option<NotificationEvent>,
    pub panel_delivery: Option<PanelDelivery>,
}

/// Receipt for an authenticated Stop that named its configuration and session. It confirms
/// that the configuration's hook reached Klauvie, whether or not the configuration is trusted;
/// it grants no trust. Only this crate can create one.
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
        // The in-memory receiver keeps no notification content.
        let Some(Prepared {
            event,
            evidence,
            receipt,
            ..
        }) = prepare(body, now, &self.panel_trust)
        else {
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
    /// Replaced as a whole; readers keep the list they started with.
    panel_trust: RwLock<Arc<[PanelTrust]>>,
    providers: Mutex<[ProviderHealth; 2]>,
    /// Configurations with a confirmed delivery in this run, oldest first.
    deliveries: Mutex<VecDeque<(Provider, ConfigurationId)>>,
}

/// Remembered delivery confirmations; the oldest is forgotten first.
const MAX_PANEL_DELIVERIES: usize = 64;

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
    /// Installs the coordinator's trust gate: from now on only configurations in the current
    /// trust list can commit live-verified changes.
    pub fn new(coordinator: EventCoordinator, panel_trust: Vec<PanelTrust>) -> Self {
        coordinator.set_trust_gate(trust_keys(&panel_trust));
        let receiver = Self {
            coordinator,
            panel_trust: RwLock::new(Arc::from([])),
            providers: Mutex::new([ProviderHealth::Unknown; 2]),
            deliveries: Mutex::new(VecDeque::new()),
        };
        receiver.store_trust(panel_trust);
        receiver
    }

    /// Replace the trust list without restarting. Events prepared afterwards use the new list.
    /// Queued or in-flight changes for a capability no longer listed commit without live
    /// verification; sessions of configurations no longer listed become last known. State and
    /// notifications are kept. Only `RuntimeHost` changes trust, through its approval methods.
    pub(crate) fn replace_panel_trust(&self, panel_trust: Vec<PanelTrust>) {
        let keys = trust_keys(&panel_trust);
        let narrowed = trust_keys(&self.trust()).difference(&keys).next().is_some();
        if !narrowed {
            // Widening: open the gate before events can be prepared as verified.
            self.coordinator.set_trust_gate(keys);
            self.store_trust(panel_trust);
        } else {
            // Narrowing: stop preparing verified events before the gate sweeps the rest.
            self.store_trust(panel_trust);
            self.coordinator.set_trust_gate(keys);
        }
    }

    fn store_trust(&self, panel_trust: Vec<PanelTrust>) {
        for trust in &panel_trust {
            self.note_provider(trust.provider, ProviderHealth::Configured);
        }
        *self
            .panel_trust
            .write()
            .unwrap_or_else(|error| error.into_inner()) = Arc::from(panel_trust);
    }

    fn trust(&self) -> Arc<[PanelTrust]> {
        self.panel_trust
            .read()
            .unwrap_or_else(|error| error.into_inner())
            .clone()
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
        crate::contract::production_allowed(
            provider,
            crate::contract::PanelSurface::VsCodePanel,
            capability,
        ) && self.trust().iter().any(|trust| {
            trust.provider == provider
                && trust.configuration == *configuration
                && trust.capabilities.contains(&capability)
        })
    }

    /// A fresh receipt when `configuration`'s hook delivered a Stop in this run.
    pub(crate) fn delivery(
        &self,
        provider: Provider,
        configuration: &ConfigurationId,
    ) -> Option<PanelDelivery> {
        self.deliveries
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .iter()
            .any(|(known, id)| *known == provider && id == configuration)
            .then(|| PanelDelivery {
                provider,
                configuration: configuration.clone(),
            })
    }

    fn note_delivery(&self, delivery: &PanelDelivery) {
        let key = (delivery.provider, delivery.configuration.clone());
        let mut deliveries = self
            .deliveries
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        deliveries.retain(|known| *known != key);
        if deliveries.len() == MAX_PANEL_DELIVERIES {
            deliveries.pop_front();
        }
        deliveries.push_back(key);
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
        if let Ok(status) = decode_status(body) {
            return self.accept_status(status, now).map(|ack| (ack, None));
        }
        let Some(Prepared {
            event,
            evidence,
            receipt,
            content,
        }) = prepare(body, now, &self.trust())
        else {
            return Ok((Ack::Rejected, None));
        };
        let provider = event.provider;
        self.note_provider(provider, ProviderHealth::AuthenticatedLocalTransport);
        let ack = self
            .coordinator
            .submit_with_content(event, evidence, content)?
            .result()
            .await?;
        // An untrusted Stop is observed only and queued; its delivery still confirms the
        // connection, without state or notifications.
        let receipt = receipt.filter(|_| matches!(ack, Ack::Durable | Ack::Queued));
        if let Some(delivery) = &receipt {
            self.note_delivery(delivery);
            if ack == Ack::Durable && evidence == SignalEvidence::LiveVerified {
                self.note_provider(provider, ProviderHealth::VerifiedPanelDelivery);
            }
        }
        Ok((ack, receipt))
    }

    /// A status line report counts only for a Claude configuration the user approved. It names
    /// a session and limits, so it can never change a session's state or verify a capability.
    fn accept_status(&self, status: StatusReport, now: SystemTime) -> Result<Ack, PipelineError> {
        let approved = status.configuration.as_ref().filter(|configuration| {
            self.trust().iter().any(|trust| {
                trust.provider == Provider::Claude && trust.configuration == **configuration
            })
        });
        let Some(configuration) = approved else {
            return Ok(Ack::Rejected);
        };
        // Claude Code keeps one sign-in per configuration and reports no account of its own.
        let usage = UsageAccount::new(configuration.as_str()).and_then(|account| {
            UsageReport::new(
                Provider::Claude,
                account,
                UsageSource::Session,
                now,
                status.windows(now),
            )
        });
        let session = SessionKey {
            provider: Provider::Claude,
            session_id: status.session,
        };
        let titles: Vec<_> = status
            .title
            .map(|title| (session, title))
            .into_iter()
            .collect();
        if titles.is_empty() && usage.is_none() {
            return Ok(Ack::Rejected);
        }
        self.coordinator
            .submit_report(ProviderReport { titles, usage })?;
        Ok(Ack::Queued)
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

fn trust_keys(
    panel_trust: &[PanelTrust],
) -> BTreeSet<(Provider, ConfigurationId, PanelCapability)> {
    panel_trust
        .iter()
        .flat_map(|trust| {
            trust
                .capabilities
                .iter()
                .map(|capability| (trust.provider, trust.configuration.clone(), *capability))
        })
        .collect()
}

struct Prepared {
    event: NormalizedEvent,
    evidence: SignalEvidence,
    receipt: Option<PanelDelivery>,
    /// Already validated by the wire decoder; stored only with a matching notification.
    content: Option<AttentionContent>,
}

fn prepare(body: &[u8], now: SystemTime, panel_trust: &[PanelTrust]) -> Option<Prepared> {
    let mut observation = decode_observation(body).ok()?;
    let content = observation.content.take();
    let verified = panel_trust.iter().any(|trust| trust.covers(&observation));
    let evidence = if verified {
        SignalEvidence::LiveVerified
    } else if panel_trust
        .iter()
        .any(|trust| trust.approves_stop_of(&observation))
    {
        SignalEvidence::ApprovedSource
    } else {
        SignalEvidence::ObservedOnly
    };
    // Independent of trust: connection health may be confirmed before approval.
    let receipt = if observation.kind == HookKind::Stop && observation.session_id.is_some() {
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
    Some(Prepared {
        event: normalize_observation(observation, None, now),
        evidence,
        receipt,
        content,
    })
}

/// Read-only health check. A successful probe verifies the receiver, not panel delivery.
pub fn probe_receiver() -> ReceiverHealth {
    match klauvie_ipc::forward(HEALTH_PROBE) {
        Delivery::Acknowledged(Ack::Healthy) => ReceiverHealth::Authenticated,
        Delivery::Unavailable => ReceiverHealth::Offline,
        _ => ReceiverHealth::Unknown,
    }
}
