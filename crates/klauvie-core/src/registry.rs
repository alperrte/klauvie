use std::{
    collections::{BTreeMap, VecDeque},
    fmt,
    time::{Duration, SystemTime},
};

use klauvie_domain::{
    ConfigurationId, EventIdentity, EventKind, NormalizedEvent, Provider, Session, SessionKey,
};

use crate::{EventOrder, NotificationEvent, SessionMismatch, SessionStateMachine, SignalEvidence};

mod durable;
pub use durable::PersistedChange;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegistryLimits {
    pub sessions: usize,
    pub events_per_session: usize,
    pub unassociated_events: usize,
    pub unassociated_ttl: Duration,
    /// Sessions remembered as verified this run, independent of the state cache above.
    /// A key costs a few hundred bytes, so the default stays well under 2 MiB.
    pub verified_sessions: usize,
}

impl Default for RegistryLimits {
    fn default() -> Self {
        Self {
            sessions: 256,
            events_per_session: 32,
            unassociated_events: 100,
            unassociated_ttl: Duration::from_secs(600),
            verified_sessions: 4096,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegistryError {
    InvalidLimits,
    SessionCapacityReached { limit: usize },
    ReceiptOrderExhausted,
    SessionMismatch(SessionMismatch),
}

impl fmt::Display for RegistryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidLimits => {
                f.write_str("registry limits must be positive and within bounds")
            }
            Self::SessionCapacityReached { limit } => {
                write!(f, "session capacity reached ({limit})")
            }
            Self::ReceiptOrderExhausted => f.write_str("local receipt order exhausted"),
            Self::SessionMismatch(error) => error.fmt(f),
        }
    }
}

impl std::error::Error for RegistryError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IngestOutcome {
    Associated {
        receipt_order: u64,
        order: EventOrder,
    },
    Unassociated {
        receipt_order: u64,
        retained: bool,
    },
    Duplicate,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppliedEvent {
    pub outcome: IngestOutcome,
    pub notification: Option<NotificationEvent>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedEvent {
    pub kind: EventKind,
    pub identity: EventIdentity,
    pub receipt_order: u64,
    pub received_at: SystemTime,
    pub trusted_occurred_at: Option<SystemTime>,
    pub trusted_sequence: Option<u64>,
    pub order: EventOrder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnassociatedEvent {
    pub provider: Provider,
    pub kind: EventKind,
    pub identity: EventIdentity,
    pub receipt_order: u64,
    pub received_at: SystemTime,
}

pub struct SessionSnapshot<'a> {
    pub session: &'a Session,
    /// Verified by an eligible committed event since this registry was started.
    pub verified_this_run: bool,
    history: &'a VecDeque<RecordedEvent>,
}

impl SessionSnapshot<'_> {
    pub fn history(&self) -> impl ExactSizeIterator<Item = &RecordedEvent> {
        self.history.iter()
    }
}

struct SessionEntry {
    machine: SessionStateMachine,
    history: VecDeque<RecordedEvent>,
}

impl SessionEntry {
    fn snapshot(&self, verified_this_run: bool) -> SessionSnapshot<'_> {
        SessionSnapshot {
            session: self.machine.snapshot(),
            verified_this_run,
            history: &self.history,
        }
    }
}

/// One writer assigns receipt order. Event ID deduplication covers retained history.
pub struct SessionRegistry {
    limits: RegistryLimits,
    sessions: BTreeMap<SessionKey, SessionEntry>,
    /// Verified keys with the receipt and hook configuration that last verified them.
    /// Evicting a state cache entry must not make a session look stale, so this set has its
    /// own, larger bound.
    verified: BTreeMap<SessionKey, (u64, Option<ConfigurationId>)>,
    unassociated: VecDeque<UnassociatedEvent>,
    last_receipt_order: u64,
    diagnostic_clock: Option<SystemTime>,
}

impl SessionRegistry {
    pub fn new(limits: RegistryLimits) -> Result<Self, RegistryError> {
        let max = RegistryLimits::default();
        if !(1..=max.sessions).contains(&limits.sessions)
            || !(1..=max.events_per_session).contains(&limits.events_per_session)
            || !(1..=max.unassociated_events).contains(&limits.unassociated_events)
            || limits.unassociated_ttl.is_zero()
            || limits.unassociated_ttl > max.unassociated_ttl
            || !(1..=max.verified_sessions).contains(&limits.verified_sessions)
        {
            return Err(RegistryError::InvalidLimits);
        }
        Ok(Self {
            limits,
            sessions: BTreeMap::new(),
            verified: BTreeMap::new(),
            unassociated: VecDeque::new(),
            last_receipt_order: 0,
            diagnostic_clock: None,
        })
    }

    pub fn get(&self, key: &SessionKey) -> Option<SessionSnapshot<'_>> {
        self.sessions
            .get(key)
            .map(|entry| entry.snapshot(self.is_verified(key)))
    }

    pub fn sessions(&self) -> impl ExactSizeIterator<Item = SessionSnapshot<'_>> {
        self.sessions
            .iter()
            .map(|(key, entry)| entry.snapshot(self.is_verified(key)))
    }

    /// Verified by an eligible committed event since this registry was started, even when
    /// the session's state has since left the bounded cache.
    pub fn is_verified(&self, key: &SessionKey) -> bool {
        self.verified.contains_key(key)
    }

    pub fn verified_sessions(&self) -> impl ExactSizeIterator<Item = &SessionKey> {
        self.verified.keys()
    }

    /// Forget verification whose configuration no longer passes `keep`, for example after the
    /// user revoked trust. Session state and history are kept and become last known.
    pub fn forget_verified_unless(
        &mut self,
        mut keep: impl FnMut(Provider, Option<&ConfigurationId>) -> bool,
    ) -> usize {
        let before = self.verified.len();
        self.verified
            .retain(|key, (_, configuration)| keep(key.provider, configuration.as_ref()));
        before - self.verified.len()
    }

    pub fn unassociated_events(&self) -> impl ExactSizeIterator<Item = &UnassociatedEvent> {
        self.unassociated.iter()
    }

    /// Advance diagnostic time even when events stop arriving. Session state is unchanged.
    pub fn expire_unassociated(&mut self, now: SystemTime) -> usize {
        let now = self
            .diagnostic_clock
            .map_or(now, |previous| previous.max(now));
        self.diagnostic_clock = Some(now);
        let before = self.unassociated.len();
        self.unassociated
            .retain(|e| within_ttl(e.received_at, now, self.limits.unassociated_ttl));
        before - self.unassociated.len()
    }

    pub fn ingest(&mut self, event: NormalizedEvent) -> Result<IngestOutcome, RegistryError> {
        let evidence = if event.kind == EventKind::Stop {
            SignalEvidence::LiveVerified
        } else {
            SignalEvidence::ObservedOnly
        };
        self.ingest_with_evidence(event, evidence)
            .map(|applied| applied.outcome)
    }

    pub fn ingest_with_evidence(
        &mut self,
        event: NormalizedEvent,
        evidence: SignalEvidence,
    ) -> Result<AppliedEvent, RegistryError> {
        let Some(key) = event.session_key() else {
            return self.ingest_unassociated(event).map(|outcome| AppliedEvent {
                outcome,
                notification: None,
            });
        };

        if let Some(entry) = self.sessions.get(&key) {
            if is_duplicate(&event.identity, entry.history.iter().map(|e| &e.identity)) {
                return Ok(AppliedEvent {
                    outcome: IngestOutcome::Duplicate,
                    notification: None,
                });
            }
        } else if self.sessions.len() == self.limits.sessions {
            return Err(RegistryError::SessionCapacityReached {
                limit: self.limits.sessions,
            });
        }

        let receipt_order = self.next_receipt_order()?;
        let entry = self
            .sessions
            .entry(key.clone())
            .or_insert_with(|| SessionEntry {
                machine: SessionStateMachine::new(key, event.received_at),
                history: VecDeque::new(),
            });
        let (order, notice) = entry
            .machine
            .observe_with_evidence(&event, evidence)
            .map_err(RegistryError::SessionMismatch)?;
        let notification = notice.map(|kind| NotificationEvent {
            session: entry.machine.snapshot().key.clone(),
            receipt_order,
            kind,
        });
        push_bounded(
            &mut entry.history,
            self.limits.events_per_session,
            RecordedEvent {
                kind: event.kind,
                identity: event.identity,
                receipt_order,
                received_at: event.received_at,
                trusted_occurred_at: event.trusted_occurred_at,
                trusted_sequence: event.trusted_sequence,
                order,
            },
        );
        self.last_receipt_order = receipt_order;
        self.expire_unassociated(event.received_at);
        Ok(AppliedEvent {
            outcome: IngestOutcome::Associated {
                receipt_order,
                order,
            },
            notification,
        })
    }

    fn ingest_unassociated(
        &mut self,
        event: NormalizedEvent,
    ) -> Result<IngestOutcome, RegistryError> {
        let receipt_order = self.next_receipt_order()?;
        let now = self
            .diagnostic_clock
            .map_or(event.received_at, |old| old.max(event.received_at));
        self.expire_unassociated(now);
        if is_duplicate(
            &event.identity,
            self.unassociated
                .iter()
                .filter(|e| e.provider == event.provider)
                .map(|e| &e.identity),
        ) {
            return Ok(IngestOutcome::Duplicate);
        }
        let retained = within_ttl(event.received_at, now, self.limits.unassociated_ttl);
        if retained {
            push_bounded(
                &mut self.unassociated,
                self.limits.unassociated_events,
                UnassociatedEvent {
                    provider: event.provider,
                    kind: event.kind,
                    identity: event.identity,
                    receipt_order,
                    received_at: event.received_at,
                },
            );
        }
        self.last_receipt_order = receipt_order;
        Ok(IngestOutcome::Unassociated {
            receipt_order,
            retained,
        })
    }

    fn next_receipt_order(&self) -> Result<u64, RegistryError> {
        self.last_receipt_order
            .checked_add(1)
            .ok_or(RegistryError::ReceiptOrderExhausted)
    }
}

fn within_ttl(received_at: SystemTime, now: SystemTime, ttl: Duration) -> bool {
    now.duration_since(received_at).is_ok_and(|age| age < ttl)
}

fn is_duplicate<'a>(
    identity: &EventIdentity,
    mut retained: impl Iterator<Item = &'a EventIdentity>,
) -> bool {
    matches!(identity, EventIdentity::TrustedProvider(_)) && retained.any(|old| old == identity)
}

fn push_bounded<T>(queue: &mut VecDeque<T>, limit: usize, item: T) {
    if queue.len() == limit {
        queue.pop_front();
    }
    queue.push_back(item);
}
