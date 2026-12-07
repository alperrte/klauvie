use super::*;

/// A proposed in-memory update identified by SQLite's receipt, applied only after commit.
pub struct PersistedChange {
    event: NormalizedEvent,
    receipt_order: u64,
    machine: Option<SessionStateMachine>,
    order: EventOrder,
    notification: Option<NotificationEvent>,
    verified: bool,
}

impl PersistedChange {
    pub fn receipt_order(&self) -> u64 {
        self.receipt_order
    }

    pub fn machine(&self) -> Option<&SessionStateMachine> {
        self.machine.as_ref()
    }

    pub fn notification(&self) -> Option<&NotificationEvent> {
        self.notification.as_ref()
    }

    /// The hook configuration that delivered the event, when known.
    pub fn configuration(&self) -> Option<&ConfigurationId> {
        self.event.metadata.configuration.as_ref()
    }

    /// Keep the committed transition but do not count it as live verification, for example
    /// when trust was revoked while the change was being written.
    pub fn withdraw_verification(&mut self) {
        self.verified = false;
    }
}

impl SessionRegistry {
    /// Reflect a committed storage cleanup without changing remaining session states.
    pub fn forget_persisted_history(&mut self, receipts: &[u64], expired_sessions: &[SessionKey]) {
        for key in expired_sessions {
            self.sessions.remove(key);
            self.verified.remove(key);
        }
        for entry in self.sessions.values_mut() {
            entry
                .history
                .retain(|event| !receipts.contains(&event.receipt_order));
        }
        self.unassociated
            .retain(|event| !receipts.contains(&event.receipt_order));
    }

    /// Calculate the transition on one session loaded from the storage transaction.
    /// Trusted ID deduplication has already been decided by the storage transaction.
    pub fn plan_persisted(
        event: NormalizedEvent,
        evidence: SignalEvidence,
        receipt_order: u64,
        previous: Option<SessionStateMachine>,
    ) -> Result<PersistedChange, SessionMismatch> {
        let (machine, order, notification) = if let Some(key) = event.session_key() {
            let mut machine = previous
                .unwrap_or_else(|| SessionStateMachine::new(key.clone(), event.received_at));
            let (order, notice) = machine.observe_with_evidence(&event, evidence)?;
            let notification = notice.map(|kind| NotificationEvent {
                session: key,
                receipt_order,
                kind,
            });
            (Some(machine), order, notification)
        } else {
            if previous.is_some() {
                return Err(SessionMismatch);
            }
            (None, EventOrder::Unsequenced, None)
        };
        Ok(PersistedChange {
            verified: evidence == SignalEvidence::LiveVerified
                && (order == EventOrder::InOrder
                    || (order == EventOrder::Unsequenced
                        && machine
                            .as_ref()
                            .is_some_and(|machine| machine.latest_trusted_sequence().is_none()))),
            event,
            receipt_order,
            machine,
            order,
            notification,
        })
    }

    /// Apply committed changes in increasing receipt order. Eviction affects only the cache.
    pub fn apply_persisted(&mut self, change: PersistedChange) -> Option<NotificationEvent> {
        let PersistedChange {
            event,
            receipt_order,
            machine,
            order,
            notification,
            verified,
        } = change;
        debug_assert!(receipt_order > self.last_receipt_order);
        self.last_receipt_order = receipt_order;
        self.expire_unassociated(event.received_at);
        if let Some(machine) = machine {
            let key = machine.snapshot().key.clone();
            if self.sessions.len() == self.limits.sessions
                && !self.sessions.contains_key(&key)
                && let Some(oldest) = self
                    .sessions
                    .iter()
                    .min_by_key(|(_, entry)| entry.machine.snapshot().last_seen_at)
                    .map(|(key, _)| key.clone())
            {
                self.sessions.remove(&oldest);
            }
            let record = RecordedEvent {
                kind: event.kind,
                identity: event.identity,
                receipt_order,
                received_at: event.received_at,
                trusted_occurred_at: event.trusted_occurred_at,
                trusted_sequence: event.trusted_sequence,
                order,
            };
            if verified {
                self.remember_verified(
                    key.clone(),
                    receipt_order,
                    event.metadata.configuration.clone(),
                );
            }
            match self.sessions.entry(key) {
                std::collections::btree_map::Entry::Occupied(mut entry) => {
                    let entry = entry.get_mut();
                    entry.machine = machine;
                    push_bounded(&mut entry.history, self.limits.events_per_session, record);
                }
                std::collections::btree_map::Entry::Vacant(entry) => {
                    entry.insert(SessionEntry {
                        machine,
                        history: VecDeque::from([record]),
                    });
                }
            }
        } else if within_ttl(
            event.received_at,
            self.diagnostic_clock.unwrap_or(event.received_at),
            self.limits.unassociated_ttl,
        ) {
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
        notification
    }

    /// Remember the latest verifying receipt. When full, forget the key verified longest ago:
    /// that session is then shown as last known until it sends a new eligible event.
    fn remember_verified(
        &mut self,
        key: SessionKey,
        receipt_order: u64,
        configuration: Option<ConfigurationId>,
    ) {
        if self.verified.len() == self.limits.verified_sessions
            && !self.verified.contains_key(&key)
            && let Some(oldest) = self
                .verified
                .iter()
                .min_by_key(|(_, (receipt, _))| *receipt)
                .map(|(key, _)| key.clone())
        {
            self.verified.remove(&oldest);
        }
        self.verified.insert(key, (receipt_order, configuration));
    }
}
