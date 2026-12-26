use std::{
    fmt, mem,
    time::{Duration, SystemTime},
};

use klauvie_domain::{
    ActivityObservation, AgentState, AttentionKind, BackgroundTask, EventKind, MAX_RUNNING_AGENTS,
    NormalizedEvent, Provider, RunningTask, Session, SessionKey, SessionLifecycle, SessionMetadata,
    TaskKind, TaskReport, TurnId,
};

use crate::NotificationKind;

/// A background shell this old may be a development server that never ends. Age alone does not
/// decide it: see [`SessionStateMachine::note_tasks`].
const INDEPENDENT_SHELL_AGE: Duration = Duration::from_secs(15 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SignalEvidence {
    ObservedOnly,
    /// The user approved this configuration's `Stop`, but this kind of event was not verified on
    /// its own. It can only withdraw what a `Stop` claimed and is outdated, never raise or notify.
    ApprovedSource,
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
    /// The turn that set `NeedsAttention`, `Stopped` or `ReadyToReview`. A `Stop` of the same turn
    /// resolves its attention; a stopped turn can no longer ask or finish, and a finished one
    /// finishes once. A newer main turn ends each of these states: see [`Self::is_other_turn`].
    /// Storage keeps it, so the rules survive a restart.
    state_turn: Option<TurnId>,
    /// Another request came while the session already waited. The state names only the first, so
    /// an answer to one question cannot tell that nothing else waits.
    asked_again: bool,
}

/// Whether a state belongs to one known turn.
fn keeps_turn(state: AgentState) -> bool {
    matches!(
        state,
        AgentState::NeedsAttention(_) | AgentState::Stopped | AgentState::ReadyToReview
    )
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
                tasks: Vec::new(),
            },
            latest_sequence: None,
            state_turn: None,
            asked_again: false,
        }
    }

    pub fn snapshot(&self) -> &Session {
        &self.session
    }

    /// Rebuilds a machine from stored state. The turn only matters while the session needs
    /// attention, is stopped or is ready; any other state drops it, so a stale value can never
    /// linger.
    pub fn restore(
        session: Session,
        latest_sequence: Option<u64>,
        state_turn: Option<TurnId>,
        asked_again: bool,
    ) -> Self {
        let state_turn = state_turn.filter(|_| keeps_turn(session.state));
        Self {
            session,
            latest_sequence,
            state_turn,
            asked_again,
        }
    }

    /// The turn that raised the current attention, was stopped or finished, if known. Persisted so
    /// later events of the same turn are still recognised after the machine is rebuilt from storage.
    pub fn state_turn(&self) -> Option<&TurnId> {
        self.state_turn.as_ref()
    }

    /// Whether `event` came from the main turn that is known to have been stopped.
    fn is_stopped_turn(&self, event: &NormalizedEvent) -> bool {
        self.session.state == AgentState::Stopped
            && event.agents.within.is_none()
            && event.turn.is_some()
            && event.turn == self.state_turn
    }

    /// Whether the turn of `event` is the one that already finished: a repeated `Stop`.
    fn is_finished_turn(&self, event: &NormalizedEvent) -> bool {
        self.session.state == AgentState::ReadyToReview
            && event.turn.is_some()
            && event.turn == self.state_turn
    }

    /// Whether `event` shows a new main turn at work after the one that finished.
    fn outdates_the_finish(&self, event: &NormalizedEvent) -> bool {
        self.session.state == AgentState::ReadyToReview
            && matches!(event.kind, EventKind::Activity(_))
            && self.is_other_turn(event)
    }

    /// Whether `event` shows that the user answered the question a paused turn asked in the chat:
    /// a new main turn is at work. The provider also opens one when an agent ends, so as long as
    /// an agent of the last `Stop` ended since, the question still waits.
    fn outdates_the_question(&self, event: &NormalizedEvent) -> bool {
        let agent_ended = self.session.tasks.iter().any(|task| {
            task.kind == TaskKind::Agent
                && self.session.agents.iter().all(|agent| agent.id != task.id)
        });
        self.session.state == AgentState::NeedsAttention(AttentionKind::Question)
            && !self.session.tasks.is_empty()
            && !agent_ended
            && matches!(event.kind, EventKind::Activity(_))
            && self.is_other_turn(event)
    }

    /// Replaces the noted tasks with the ones a main `Stop` reports, agents included.
    ///
    /// A shell counts as independent, like a development server, when a `Stop` arrives that the
    /// shell did not hold back: it is old, and no other background work ended since the last
    /// `Stop`. When some did, the provider woke the session to go on with the same work, and an old
    /// shell may still be the build it waits for.
    fn note_tasks(&mut self, event: &NormalizedEvent) {
        let reported = match &event.agents.tasks {
            TaskReport::InFlight(tasks) => tasks,
            TaskReport::Unreadable => return,
            TaskReport::NotReported => {
                self.session.tasks.clear();
                return;
            }
        };
        let agents = self.session.agents.iter().map(|agent| BackgroundTask {
            id: agent.id.clone(),
            kind: TaskKind::Agent,
        });
        let current: Vec<_> = agents.chain(reported.iter().cloned()).collect();
        let before = mem::take(&mut self.session.tasks);
        let work_ended = before
            .iter()
            .any(|old| current.iter().all(|task| task.id != old.id));
        self.session.tasks = current
            .into_iter()
            .map(|task| {
                let known = before.iter().find(|old| old.id == task.id);
                let since = known.map_or(event.received_at, |old| old.since);
                let is_old = event
                    .received_at
                    .duration_since(since)
                    .is_ok_and(|age| age >= INDEPENDENT_SHELL_AGE);
                RunningTask {
                    independent: known.is_some_and(|old| old.independent)
                        || (task.kind == TaskKind::Shell && is_old && !work_ended),
                    id: task.id,
                    kind: task.kind,
                    since,
                }
            })
            .collect();
    }

    /// Whether the main turn that sent `event` is known not to be the one that asked. An open
    /// dialog blocks its main turn, and the provider waits for each hook, so another main turn
    /// can only report after the dialog is gone. A turn missing on either side proves nothing,
    /// and neither does a hook from within a subagent, which may outlive the turn that started it.
    fn is_other_turn(&self, event: &NormalizedEvent) -> bool {
        event.agents.within.is_none()
            && matches!((&event.turn, &self.state_turn), (Some(new), Some(old)) if new != old)
    }

    /// Whether `event` answers the only thing the session waits for: the question of its own turn.
    /// A missing turn proves nothing, and neither does a hook from within a subagent.
    fn answers_the_wait(&self, event: &NormalizedEvent) -> bool {
        self.session.state == AgentState::NeedsAttention(AttentionKind::Question)
            && !self.asked_again
            && event.agents.within.is_none()
            && event.turn.is_some()
            && event.turn == self.state_turn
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
            if evidence == SignalEvidence::ApprovedSource
                && (self.outdates_the_finish(event) || self.outdates_the_question(event))
            {
                self.session.state = AgentState::ActivityObserved;
                self.session.state_changed_at = Some(event.received_at);
                self.state_turn = None;
            }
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
        let awaited_before = self.session.awaits_tasks();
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
            // The user stopped this turn, so a hook of it that arrives late is not a finish. The
            // agents it reports in flight are still the truth about them.
            EventKind::Stop if self.is_stopped_turn(event) => {
                if let Some(background) = &event.agents.background {
                    self.session.agents = background.clone();
                }
                self.note_tasks(event);
                None
            }
            EventKind::Stop => {
                // A turn can end only after its blocking dialog was resolved, so a `Stop` that names
                // the attention's own turn resolves it. Another turn resolves it only when the
                // provider also says that nothing is in flight: a background agent may be the one
                // that asked. A `Stop` without a turn proves nothing about the attention.
                let nothing_in_flight = event.agents.background.as_ref().is_some_and(Vec::is_empty);
                let resolves_attention = (event.turn.is_some() && event.turn == self.state_turn)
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
                self.note_tasks(event);
                let is_unreadable = event.agents.tasks == TaskReport::Unreadable;
                let paused = !self.session.agents.is_empty()
                    || (!is_unreadable && self.session.awaits_tasks());
                let repeated = self.is_finished_turn(event);
                let (state, notice) = if paused && event.asks_in_text {
                    // Work goes on, but the user is asked something now. One notice per wait: a
                    // question that is already open is not reported again.
                    let question = AttentionKind::Question;
                    let is_open = next == AgentState::NeedsAttention(question);
                    (
                        AgentState::NeedsAttention(question),
                        (!is_open).then_some(NotificationKind::NeedsAttention(question)),
                    )
                } else if paused {
                    // The main turn paused while agents or background tasks run; the provider wakes
                    // it again when they end. This is neither a finish nor a notification.
                    (AgentState::ActivityObserved, None)
                } else if is_unreadable {
                    // Something may still run. Klauvie does not call that finished.
                    (AgentState::Unknown, None)
                } else {
                    (
                        AgentState::ReadyToReview,
                        (!repeated).then_some(NotificationKind::ReadyToReview),
                    )
                };
                if may_replace {
                    next = state;
                    if keeps_turn(state) {
                        self.state_turn = event.turn.clone();
                        self.asked_again = false;
                    }
                }
                notice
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
                    || (next == AgentState::Stopped && self.is_other_turn(event))
                    || self.outdates_the_finish(event)
                    || self.outdates_the_question(event)
                    || (next == AgentState::ReadyToReview && order == EventOrder::InOrder)
                {
                    next = AgentState::ActivityObserved;
                }
                None
            }
            // Its dialog closed together with the turn.
            EventKind::Attention(_) if self.is_stopped_turn(event) => None,
            EventKind::Attention(kind) => {
                // Attention of another main turn replaces one its interrupted turn left behind.
                let replaces = self.is_other_turn(event);
                self.asked_again = matches!(next, AgentState::NeedsAttention(_)) && !replaces;
                if !matches!(next, AgentState::NeedsAttention(_))
                    || order == EventOrder::InOrder
                    || replaces
                {
                    new_wait = replaces;
                    next = AgentState::NeedsAttention(kind);
                    self.state_turn = event.turn.clone();
                }
                Some(NotificationKind::NeedsAttention(kind))
            }
            EventKind::QuestionAnswered => {
                if self.answers_the_wait(event) {
                    next = AgentState::ActivityObserved;
                }
                None
            }
            // Interrupting one agent says nothing about the main turn.
            EventKind::Interrupted if event.agents.within.is_some() => None,
            // The user, a denied permission or a rewind ended the main turn. Nothing finished, so
            // nothing notifies. Like a `Stop`, it resolves the attention of its own turn, and of
            // any turn when it names none: an interrupt closes the open dialog with the turn.
            // Agents may outlive the turn, so they stay listed until they report their own end.
            EventKind::Interrupted => {
                let resolves_attention = event.turn.is_none() || event.turn == self.state_turn;
                if !matches!(next, AgentState::NeedsAttention(_))
                    || order == EventOrder::InOrder
                    || resolves_attention
                {
                    // The turn that finished before is not the one that was stopped now.
                    if event.turn.is_some() || next == AgentState::ReadyToReview {
                        self.state_turn = event.turn.clone();
                    }
                    next = AgentState::Stopped;
                }
                None
            }
            EventKind::SessionEnd if order == EventOrder::InOrder => {
                self.session.lifecycle = SessionLifecycle::Ended;
                self.session.agents.clear();
                self.session.tasks.clear();
                next = AgentState::Unknown;
                None
            }
            // Hook events carry no provider order, and a closed session can be resumed under the
            // same id, so an unsequenced end never closes the session for good. It does prove that
            // no agent of it is still running and that nothing is being worked on: this is also
            // what recovers a lost `SubagentStop`. An open dialog went away with the session, so
            // it no longer waits either. A finished or stopped turn stays what it was.
            EventKind::SessionEnd => {
                self.session.agents.clear();
                self.session.tasks.clear();
                if matches!(
                    next,
                    AgentState::ActivityObserved | AgentState::NeedsAttention(_)
                ) {
                    next = AgentState::Unknown;
                }
                None
            }
            _ => None,
        };
        if !keeps_turn(next) {
            self.state_turn = None;
        }
        if new_wait
            || next != self.session.state
            || agents_before != self.session.agents
            || awaited_before != self.session.awaits_tasks()
        {
            self.session.state = next;
            self.session.state_changed_at = Some(event.received_at);
        }

        Ok((order, notice))
    }
}
