use std::{fmt, time::SystemTime};

use klauvie_domain::{
    AgentState, EventKind, NormalizedEvent, Session, SessionKey, SessionLifecycle, SessionMetadata,
};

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
}

impl SessionStateMachine {
    pub fn new(key: SessionKey, received_at: SystemTime) -> Self {
        Self {
            session: Session {
                key,
                metadata: SessionMetadata::default(),
                state: AgentState::Unknown,
                lifecycle: SessionLifecycle::Observed,
                last_seen_at: received_at,
                state_changed_at: None,
            },
            latest_sequence: None,
        }
    }

    pub fn snapshot(&self) -> &Session {
        &self.session
    }

    pub fn observe(&mut self, event: &NormalizedEvent) -> Result<EventOrder, SessionMismatch> {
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
            return Ok(order);
        }

        if let Some(configuration) = &event.metadata.configuration {
            self.session.metadata.configuration = Some(configuration.clone());
        }
        if let Some(workspace) = &event.metadata.workspace {
            self.session.metadata.workspace = Some(workspace.clone());
        }

        if (self.session.lifecycle, self.session.state, event.kind)
            == (
                SessionLifecycle::Observed,
                AgentState::Unknown,
                EventKind::Stop,
            )
        {
            self.session.state = AgentState::ReadyToReview;
            self.session.state_changed_at = Some(event.received_at);
        }

        Ok(order)
    }
}
