use std::{fmt, time::SystemTime};

use klauvie_domain::{
    ActivityObservation, AgentState, EventKind, MAX_RUNNING_AGENTS, NormalizedEvent, Provider,
    Session, SessionKey, SessionLifecycle, SessionMetadata, TurnId,
};

use crate::NotificationKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalEvidence {
    ObservedOnly,
    /// Set by receiver policy for a provider, event and surface verified in a live test.
    LiveVerified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventOrder {
    /// The event advances the verified provider sequence.
    InOrder,
    /// The event is at or behind the latest verified sequence.
    Stale,
    /// The adapter provided no verified sequence.
    Unsequenced,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionMismatch;

impl fmt::Display for SessionMismatch {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("event does not identify this session")
    }
}

impl std::error::Error for SessionMismatch {}

/// State for one session. Updates use the receipt time supplied by the caller.
pub struct SessionStateMachine {
    session: Session,
    latest_sequence: Option<u64>,
    /// The turn of the attention that set `NeedsAttention`. A `Stop` of the same turn resolves it.
    /// A turn the user interrupts sends no `Stop`, so a newer main turn can close it as well: see
    /// [`Self::is_other_turn`]. Storage keeps it, so both rules survive a restart.
    attention_turn: Option<TurnId>,
}

impl SessionStateMachine {
    pub fn new(key: SessionKey, received_at: SystemTime) -> Self {
        Self {
            session: Session {
                key,
                metadata: SessionMetadata::default(),
                state: AgentState::Unknown,
                lifecycle: SessionLifecycle::Observed,
                last_activity: None,
                last_seen_at: received_at,
                state_changed_at: None,
                agents: Vec::new(),
            },
            latest_sequence: None,
            attention_turn: None,
        }
    }

    pub fn snapshot(&self) -> &Session {
        &self.session
    }

    /// Rebuilds a machine from stored state. The attention turn only matters while the session
    /// still needs attention; any other state drops it, so a stale value can never linger.
    pub fn restore(
        session: Session,
        latest_sequence: Option<u64>,
        attention_turn: Option<TurnId>,
    ) -> Self {
        let attention_turn =
            attention_turn.filter(|_| matches!(session.state, AgentState::NeedsAttention(_)));
        Self {
            session,
            latest_sequence,
            attention_turn,
        }
    }

    /// The turn that raised the current attention, if known. Persisted so a `Stop` of the same
    /// turn can still resolve it after the machine is rebuilt from storage.
    pub fn attention_turn(&self) -> Option<&TurnId> {
        self.attention_turn.as_ref()
    }

    /// Whether the main turn that sent `event` is known not to be the one that asked. An open
    /// dialog blocks its main turn, and the provider waits for each hook, so another main turn
    /// can only report after the dialog is gone. A turn missing on either side proves nothing,
    /// and neither does a hook from within a subagent, which may outlive the turn that started it.
    fn is_other_turn(&self, event: &NormalizedEvent) -> bool {
        event.agents.within.is_none()
            && matches!((&event.turn, &self.attention_turn), (Some(new), Some(old)) if new != old)
    }

    pub fn latest_trusted_sequence(&self) -> Option<u64> {
        self.latest_sequence
    }

    pub fn observe(&mut self, event: &NormalizedEvent) -> Result<EventOrder, SessionMismatch> {
        let evidence = if event.kind == EventKind::Stop {
            SignalEvidence::LiveVerified
        } else {
            SignalEvidence::ObservedOnly
        };
        self.observe_with_evidence(event, evidence)
            .map(|(order, _)| order)
    }

    pub(crate) fn observe_with_evidence(
        &mut self,
        event: &NormalizedEvent,
        evidence: SignalEvidence,
    ) -> Result<(EventOrder, Option<NotificationKind>), SessionMismatch> {
        if event.provider != self.session.key.provider
            || event.session_id.as_ref() != Some(&self.session.key.session_id)
        {
            return Err(SessionMismatch);
        }

        self.session.last_seen_at = self.session.last_seen_at.max(event.received_at);
        let order = match event.trusted_sequence {
            Some(sequence)
                if self
                    .latest_sequence
                    .is_some_and(|latest| sequence <= latest) =>
            {
                EventOrder::Stale
            }
            Some(sequence) => {
                self.latest_sequence = Some(sequence);
                EventOrder::InOrder
            }
            None => EventOrder::Unsequenced,
        };

        if order == EventOrder::Stale
            || (order == EventOrder::Unsequenced && self.latest_sequence.is_some())
        {
            return Ok((order, None));
        }

        if let Some(configuration) = &event.metadata.configuration {
            self.session.metadata.configuration = Some(configuration.clone());
        }
        // The workspace is the first working directory the session reported. Hook `cwd` follows
        // the agent (`cd`), so a later value is a subfolder move, not a different project, and
        // letting it win made the project name flap. This is the single place where a more
        // reliable, provider-verified project root could later be ranked above the first `cwd`;
        // none is verified today (`CLAUDE_PROJECT_DIR` is the launch directory, Codex has none).
        if self.session.metadata.workspace.is_none() {
            self.session.metadata.workspace = event.metadata.workspace.clone();
        }

        if evidence != SignalEvidence::LiveVerified {
            return Ok((order, None));
        }
        if event.kind == EventKind::SessionResume && order == EventOrder::InOrder {
            self.session.lifecycle = SessionLifecycle::Observed;
        }
        if self.session.lifecycle == SessionLifecycle::Ended {
            return Ok((order, None));
        }
        let mut next = self.session.state;
        let agents_before = self.session.agents.clone();
        let mut new_wait = false;
        let notice = match event.kind {
            // A hook that fired inside a subagent ends or advances that subagent only. Its stop
            // is never the end of the main turn, and the last subagent stopping is not a finish.
            EventKind::Stop if event.agents.within.is_some() => {
                if let Some(within) = &event.agents.within {
                    self.session.agents.retain(|agent| agent.id != within.id);
                }
                None
            }
            EventKind::Stop => {
                // A turn can end only after its blocking dialog was resolved, so a `Stop` that names
                // the attention's own turn resolves it. Another turn resolves it only when the
                // provider also says that nothing is in flight: a background agent may be the one
                // that asked. A `Stop` without a turn proves nothing about the attention.
                let nothing_in_flight = event.agents.background.as_ref().is_some_and(Vec::is_empty);
                let resolves_attention = (event.turn.is_some()
                    && event.turn == self.attention_turn)
                    || (nothing_in_flight && self.is_other_turn(event));
                let may_replace = !matches!(next, AgentState::NeedsAttention(_))
                    || order == EventOrder::InOrder
                    || resolves_attention;
                // The provider's in-flight list replaces the old one. Claude reports one when it
                // can; without it the old list is dropped, as keeping it would show agents nobody
                // vouches for any more. Codex never reports a list: its subagents are opened and
                // closed only by their own `SubagentStart` and `SubagentStop`, so the ones still
                // open stay, and the main turn pausing for them is not a finish.
                match &event.agents.background {
                    Some(background) => self.session.agents = background.clone(),
                    None if event.provider == Provider::Codex => {}
                    None => self.session.agents.clear(),
                }
                if self.session.agents.is_empty() {
                    if may_replace {
                        next = AgentState::ReadyToReview;
                    }
                    Some(NotificationKind::ReadyToReview)
                } else {
                    // The main turn paused while agent work runs; the agents wake it again. This
                    // is neither a finish nor a notification.
                    if may_replace {
                        next = AgentState::ActivityObserved;
                    }
                    None
                }
            }
            EventKind::Activity(activity) => {
                if let Some(within) = &event.agents.within
                    && !self
                        .session
                        .agents
                        .iter()
                        .any(|agent| agent.id == within.id)
                    && self.session.agents.len() < MAX_RUNNING_AGENTS
                {
                    self.session.agents.push(within.clone());
                }
                if self
                    .session
                    .last_activity
                    .is_none_or(|previous| previous.received_at <= event.received_at)
                {
                    self.session.last_activity = Some(ActivityObservation {
                        activity,
                        received_at: event.received_at,
                    });
                }
                if next == AgentState::Unknown
                    || (next == AgentState::ReadyToReview && order == EventOrder::InOrder)
                {
                    next = AgentState::ActivityObserved;
                }
                None
            }
            EventKind::Attention(kind) => {
                // Attention of another main turn replaces one its interrupted turn left behind.
                let replaces = self.is_other_turn(event);
                if !matches!(next, AgentState::NeedsAttention(_))
                    || order == EventOrder::InOrder
                    || replaces
                {
                    new_wait = replaces;
                    next = AgentState::NeedsAttention(kind);
                    self.attention_turn = event.turn.clone();
                }
                Some(NotificationKind::NeedsAttention(kind))
            }
            // The user, a denied permission or a rewind ended the main turn. Nothing finished, so
            // nothing notifies. Like a `Stop`, it resolves the attention of its own turn, and of
            // any turn when it names none: an interrupt closes the open dialog with the turn.
            EventKind::Interrupted => {
                let resolves_attention = event.turn.is_none() || event.turn == self.attention_turn;
                if !matches!(next, AgentState::NeedsAttention(_))
                    || order == EventOrder::InOrder
                    || resolves_attention
                {
                    next = if self.session.agents.is_empty() {
                        AgentState::ReadyToReview
                    } else {
                        AgentState::ActivityObserved
                    };
                }
                None
            }
            EventKind::SessionEnd if order == EventOrder::InOrder => {
                self.session.lifecycle = SessionLifecycle::Ended;
                self.session.agents.clear();
                next = AgentState::Unknown;
                None
            }
            // Hook events carry no provider order, and a closed session can be resumed under the
            // same id, so an unsequenced end never closes the session for good. It does prove that
            // no agent of it is still running and that nothing is being worked on: this is also
            // what recovers a lost `SubagentStop`. A finished turn or an open question stays.
            EventKind::SessionEnd => {
                self.session.agents.clear();
                if next == AgentState::ActivityObserved {
                    next = AgentState::Unknown;
                }
                None
            }
            _ => None,
        };
        if !matches!(next, AgentState::NeedsAttention(_)) {
            self.attention_turn = None;
        }
        if new_wait || next != self.session.state || agents_before != self.session.agents {
            self.session.state = next;
            self.session.state_changed_at = Some(event.received_at);
        }

        Ok((order, notice))
    }
}
