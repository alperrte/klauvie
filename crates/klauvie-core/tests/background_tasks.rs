//! KL-018.1: Claude can end a main turn with a progress message while a background command, monitor
//! or agent still runs. The hook sequences here are the ones Claude Code 2.1.358 really sent: every
//! round has its own turn, and the end of a task wakes the session with a new one.

use std::time::{Duration, UNIX_EPOCH};

use klauvie_core::{NotificationKind, RegistryLimits, SessionRegistry, SignalEvidence};
use klauvie_domain::{
    Activity, ActivityCategory, AgentId, AgentKind, AgentReport, AgentState, AttentionKind,
    BackgroundTask, EventIdentity, EventKind, NormalizedEvent, Provider, RunningAgent, Session,
    SessionId, SessionKey, TaskKind, TaskReport, TurnId,
};

const MINUTE: u64 = 60;
const READY: Option<NotificationKind> = Some(NotificationKind::ReadyToReview);
const PERMISSION: EventKind = EventKind::Attention(AttentionKind::Permission);
const QUESTION: EventKind = EventKind::Attention(AttentionKind::Question);
/// What `UserPromptSubmit` and `PreToolUse` normalize to.
const WORK: EventKind = EventKind::Activity(Activity {
    category: ActivityCategory::Other,
    tool_name: None,
});

fn event(kind: EventKind, second: u64, turn: &str, agents: AgentReport) -> NormalizedEvent {
    NormalizedEvent {
        provider: Provider::Claude,
        session_id: Some(SessionId::new("synthetic-session").unwrap()),
        metadata: Default::default(),
        kind,
        identity: EventIdentity::Missing,
        received_at: UNIX_EPOCH + Duration::from_secs(second),
        trusted_occurred_at: None,
        trusted_sequence: None,
        turn: Some(TurnId::new(turn).unwrap()),
        agents,
        asks_in_text: false,
    }
}

fn agent(id: &str) -> RunningAgent {
    RunningAgent {
        id: AgentId::new(id).unwrap(),
        kind: AgentKind::Subagent,
        name: None,
    }
}

/// A main `Stop` that lists `agents` and `tasks` as in flight.
fn stop(second: u64, turn: &str, agents: &[&str], tasks: &[(&str, TaskKind)]) -> NormalizedEvent {
    let tasks = tasks
        .iter()
        .map(|&(id, kind)| BackgroundTask {
            id: AgentId::new(id).unwrap(),
            kind,
        })
        .collect();
    let report = AgentReport {
        within: None,
        background: Some(agents.iter().map(|id| agent(id)).collect()),
        tasks: TaskReport::InFlight(tasks),
    };
    event(EventKind::Stop, second, turn, report)
}

fn unreadable_stop(second: u64, turn: &str) -> NormalizedEvent {
    let report = AgentReport {
        tasks: TaskReport::Unreadable,
        ..Default::default()
    };
    event(EventKind::Stop, second, turn, report)
}

fn quiet(kind: EventKind, second: u64, turn: &str) -> NormalizedEvent {
    event(kind, second, turn, AgentReport::default())
}

fn subagent_stop(second: u64, turn: &str, id: &str) -> NormalizedEvent {
    let report = AgentReport {
        within: Some(agent(id)),
        ..Default::default()
    };
    event(EventKind::Stop, second, turn, report)
}

struct Fixture {
    registry: SessionRegistry,
    key: SessionKey,
}

impl Fixture {
    fn new() -> Self {
        Self {
            registry: SessionRegistry::new(RegistryLimits::default()).unwrap(),
            key: quiet(WORK, 0, "t").session_key().unwrap(),
        }
    }

    fn ingest_as(
        &mut self,
        event: NormalizedEvent,
        evidence: SignalEvidence,
    ) -> Option<NotificationKind> {
        self.registry
            .ingest_with_evidence(event, evidence)
            .unwrap()
            .notification
            .map(|notice| notice.kind)
    }

    fn ingest(&mut self, event: NormalizedEvent) -> Option<NotificationKind> {
        self.ingest_as(event, SignalEvidence::LiveVerified)
    }

    fn session(&self) -> &Session {
        self.registry.get(&self.key).unwrap().session
    }

    fn state(&self) -> AgentState {
        self.session().state
    }
}

const SHELL: &[(&str, TaskKind)] = &[("build", TaskKind::Shell)];

#[test]
fn a_single_turn_with_nothing_in_flight_is_ready_once() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.ingest(quiet(WORK, 1, "t1")), None);
    assert_eq!(fixture.ingest(stop(2, "t1", &[], &[])), READY);
    assert_eq!(fixture.state(), AgentState::ReadyToReview);
}

/// The reported bug: three progress messages while `gh run watch` ran in a background shell.
#[test]
fn progress_messages_while_a_background_command_runs_are_never_a_finish() {
    let mut fixture = Fixture::new();
    for (second, turn) in [(1, "t1"), (30, "t2"), (60, "t3")] {
        assert_eq!(fixture.ingest(quiet(WORK, second, turn)), None);
        assert_eq!(fixture.ingest(stop(second + 1, turn, &[], SHELL)), None);
        assert_eq!(fixture.state(), AgentState::ActivityObserved);
        assert!(fixture.session().awaits_tasks());
    }
    // The command ends: the provider starts a new round, and only its Stop is the finish.
    assert_eq!(fixture.ingest(quiet(WORK, 90, "t4")), None);
    assert_eq!(fixture.ingest(stop(95, "t4", &[], &[])), READY);
    assert!(!fixture.session().awaits_tasks());
}

#[test]
fn a_build_that_takes_longer_than_a_server_is_old_is_still_waited_for() {
    let mut fixture = Fixture::new();
    let both = [("build", TaskKind::Shell), ("tests", TaskKind::Shell)];
    assert_eq!(fixture.ingest(stop(1, "t1", &[], &both)), None);
    // The tests end after twenty minutes and wake the session. The build is old now, but this Stop
    // was caused by other work of the same task, so it proves nothing about the build.
    let later = 20 * MINUTE;
    assert_eq!(fixture.ingest(stop(later, "t2", &[], SHELL)), None);
    assert!(fixture.session().awaits_tasks());
    assert_eq!(fixture.ingest(stop(later + 60, "t3", &[], &[])), READY);
}

#[test]
fn a_monitor_or_an_unknown_kind_of_task_is_waited_for_at_any_age() {
    let mut fixture = Fixture::new();
    let monitor = [("log", TaskKind::Other)];
    assert_eq!(fixture.ingest(stop(1, "t1", &[], &monitor)), None);
    assert_eq!(fixture.ingest(stop(60 * MINUTE, "t2", &[], &monitor)), None);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
}

#[test]
fn a_development_server_does_not_keep_the_session_working_for_ever() {
    let mut fixture = Fixture::new();
    let server = [("server", TaskKind::Shell)];
    assert_eq!(fixture.ingest(stop(1, "t1", &[], &server)), None);
    // Young: it could still be a build, so nothing is claimed.
    assert_eq!(fixture.ingest(stop(5 * MINUTE, "t2", &[], &server)), None);
    // The user goes on asking while the same command runs: it holds nothing back.
    assert_eq!(fixture.ingest(stop(16 * MINUTE, "t3", &[], &server)), READY);
    assert!(!fixture.session().awaits_tasks());
    // It stays independent, also when other work ends later.
    let with_build = [("server", TaskKind::Shell), ("build", TaskKind::Shell)];
    assert_eq!(
        fixture.ingest(stop(17 * MINUTE, "t4", &[], &with_build)),
        None
    );
    assert_eq!(fixture.ingest(stop(18 * MINUTE, "t5", &[], &server)), READY);
}

#[test]
fn a_server_does_not_hide_a_running_subagent() {
    let mut fixture = Fixture::new();
    let server = [("server", TaskKind::Shell)];
    fixture.ingest(stop(1, "t1", &[], &server));
    fixture.ingest(stop(16 * MINUTE, "t2", &[], &server));
    assert_eq!(
        fixture.ingest(stop(17 * MINUTE, "t3", &["a1"], &server)),
        None
    );
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert_eq!(fixture.ingest(stop(18 * MINUTE, "t4", &[], &server)), READY);
}

#[test]
fn parallel_agents_finish_only_with_the_last_main_stop() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.ingest(stop(1, "t1", &["a1", "a2"], &[])), None);
    assert_eq!(fixture.ingest(subagent_stop(2, "t1", "a1")), None);
    assert_eq!(fixture.ingest(quiet(WORK, 3, "t2")), None);
    assert_eq!(fixture.ingest(stop(4, "t2", &["a2"], &[])), None);
    // The last agent ends. The main turn goes on by itself; that is not a finish either.
    assert_eq!(fixture.ingest(subagent_stop(5, "t2", "a2")), None);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert_eq!(fixture.ingest(quiet(WORK, 6, "t3")), None);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert_eq!(fixture.ingest(stop(7, "t3", &[], &[])), READY);
}

#[test]
fn a_lost_subagent_stop_is_corrected_by_the_next_main_stop() {
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, "t1", &["a1"], &[]));
    assert_eq!(fixture.ingest(stop(9, "t2", &[], &[])), READY);
    assert!(fixture.session().agents.is_empty());
}

#[test]
fn a_command_outlives_the_agent_that_ran_beside_it() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.ingest(stop(1, "t1", &["a1"], SHELL)), None);
    assert_eq!(fixture.ingest(stop(5, "t2", &[], SHELL)), None);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    // Even an old one: the agent ended in between, so the same work goes on.
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, "t1", &["a1"], SHELL));
    assert_eq!(fixture.ingest(stop(20 * MINUTE, "t2", &[], SHELL)), None);
}

#[test]
fn a_repeated_stop_of_a_finished_turn_notifies_once() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.ingest(stop(1, "t1", &[], &[])), READY);
    assert_eq!(fixture.ingest(stop(2, "t1", &[], &[])), None);
    assert_eq!(fixture.state(), AgentState::ReadyToReview);
    assert_eq!(fixture.ingest(stop(3, "t2", &[], &[])), READY);
}

#[test]
fn a_new_turn_withdraws_the_finish_and_a_late_event_of_the_old_one_does_not() {
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, "t1", &[], &[]));
    fixture.ingest(quiet(WORK, 2, "t1"));
    assert_eq!(fixture.state(), AgentState::ReadyToReview);
    assert_eq!(fixture.ingest(quiet(WORK, 3, "t2")), None);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert_eq!(fixture.ingest(stop(4, "t2", &[], &[])), READY);
}

/// Activity hooks have no approval of their own. From an approved configuration they may take back
/// an outdated claim; they never make one.
#[test]
fn an_approved_source_only_withdraws_an_outdated_finish() {
    let approved = SignalEvidence::ApprovedSource;
    let mut fixture = Fixture::new();
    fixture.ingest_as(quiet(WORK, 1, "t1"), approved);
    assert_eq!(fixture.state(), AgentState::Unknown);
    assert_eq!(fixture.ingest_as(stop(2, "t1", &[], &[]), approved), None);
    assert_eq!(fixture.state(), AgentState::Unknown);

    fixture.ingest(stop(3, "t1", &[], &[]));
    fixture.ingest_as(quiet(WORK, 4, "t2"), SignalEvidence::ObservedOnly);
    fixture.ingest_as(quiet(WORK, 5, "t1"), approved);
    assert_eq!(fixture.state(), AgentState::ReadyToReview);
    fixture.ingest_as(quiet(WORK, 6, "t2"), approved);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);

    fixture.ingest(quiet(QUESTION, 7, "t2"));
    fixture.ingest_as(quiet(WORK, 8, "t3"), approved);
    assert_eq!(
        fixture.state(),
        AgentState::NeedsAttention(AttentionKind::Question)
    );
}

#[test]
fn a_list_klauvie_cannot_read_is_unknown_and_never_a_finish() {
    let mut fixture = Fixture::new();
    fixture.ingest(quiet(WORK, 1, "t1"));
    assert_eq!(fixture.ingest(unreadable_stop(2, "t1")), None);
    assert_eq!(fixture.state(), AgentState::Unknown);
    // It says nothing about the shell noted before, which stays the same task afterwards.
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, "t1", &[], SHELL));
    let since = fixture.session().tasks[0].since;
    assert_eq!(fixture.ingest(unreadable_stop(2, "t2")), None);
    fixture.ingest(stop(3, "t3", &[], SHELL));
    assert_eq!(fixture.session().tasks[0].since, since);
}

#[test]
fn questions_and_permissions_keep_their_priority_beside_background_work() {
    for (kind, attention) in [
        (QUESTION, AttentionKind::Question),
        (PERMISSION, AttentionKind::Permission),
    ] {
        let mut fixture = Fixture::new();
        fixture.ingest(stop(1, "t1", &[], SHELL));
        assert_eq!(
            fixture.ingest(quiet(kind, 2, "t2")),
            Some(NotificationKind::NeedsAttention(attention))
        );
        assert_eq!(fixture.state(), AgentState::NeedsAttention(attention));
        // Its own turn ends with a progress message: nothing waits, nothing is finished.
        assert_eq!(fixture.ingest(stop(3, "t2", &[], SHELL)), None);
        assert_eq!(fixture.state(), AgentState::ActivityObserved);
    }
}

#[test]
fn an_interrupted_turn_is_stopped_and_a_later_one_can_finish() {
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, "t1", &[], SHELL));
    assert_eq!(fixture.ingest(quiet(EventKind::Interrupted, 2, "t2")), None);
    assert_eq!(fixture.state(), AgentState::Stopped);
    assert_eq!(fixture.ingest(stop(3, "t2", &[], &[])), None);
    assert_eq!(fixture.state(), AgentState::Stopped);
    assert_eq!(fixture.ingest(stop(4, "t3", &[], &[])), READY);
}

#[test]
fn a_session_end_leaves_no_background_work_behind() {
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, "t1", &[], SHELL));
    assert_eq!(fixture.ingest(quiet(EventKind::SessionEnd, 2, "t1")), None);
    assert!(fixture.session().tasks.is_empty());
    assert_eq!(fixture.state(), AgentState::Unknown);
}

/// A main `Stop` whose message ends with a question in the chat.
fn asking_stop(
    second: u64,
    turn: &str,
    agents: &[&str],
    tasks: &[(&str, TaskKind)],
) -> NormalizedEvent {
    NormalizedEvent {
        asks_in_text: true,
        ..stop(second, turn, agents, tasks)
    }
}

const ASKS: Option<NotificationKind> =
    Some(NotificationKind::NeedsAttention(AttentionKind::Question));
const WAITS: AgentState = AgentState::NeedsAttention(AttentionKind::Question);

#[test]
fn a_question_in_the_chat_notifies_while_work_goes_on_and_the_finish_still_does() {
    for (agents, tasks) in [(&["a1"][..], &[][..]), (&[], SHELL), (&["a1"], SHELL)] {
        let mut fixture = Fixture::new();
        fixture.ingest(quiet(WORK, 1, "t1"));
        assert_eq!(fixture.ingest(asking_stop(2, "t1", agents, tasks)), ASKS);
        assert_eq!(fixture.state(), WAITS);
        // A repeated delivery is the same question.
        assert_eq!(fixture.ingest(asking_stop(3, "t1", agents, tasks)), None);
        assert_eq!(fixture.ingest(stop(9, "t2", &[], &[])), READY);
        assert_eq!(fixture.state(), AgentState::ReadyToReview);
    }
}

#[test]
fn a_question_that_ends_the_work_is_the_usual_finish() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.ingest(asking_stop(1, "t1", &[], &[])), READY);
    assert_eq!(fixture.state(), AgentState::ReadyToReview);
    assert_eq!(fixture.ingest(asking_stop(2, "t1", &[], &[])), None);
}

#[test]
fn the_answer_of_the_user_closes_a_question_in_the_chat() {
    for (agents, tasks) in [(&["a1"][..], &[][..]), (&[], SHELL)] {
        for evidence in [SignalEvidence::LiveVerified, SignalEvidence::ApprovedSource] {
            let mut fixture = Fixture::new();
            fixture.ingest(asking_stop(1, "t1", agents, tasks));
            // Late events of the asking turn and of its agent are not an answer.
            fixture.ingest_as(quiet(WORK, 2, "t1"), evidence);
            let within = AgentReport {
                within: Some(agent("a1")),
                ..Default::default()
            };
            fixture.ingest_as(event(WORK, 3, "t2", within), evidence);
            assert_eq!(fixture.state(), WAITS);
            assert_eq!(fixture.ingest_as(quiet(WORK, 4, "t2"), evidence), None);
            assert_eq!(fixture.state(), AgentState::ActivityObserved);
            // The next question is a new one.
            assert_eq!(fixture.ingest(asking_stop(5, "t2", agents, tasks)), ASKS);
        }
    }
}

/// The end of each agent opens a turn of its own. The user has not answered by then.
#[test]
fn a_question_in_the_chat_outlasts_the_agents_that_end_beside_it() {
    let mut fixture = Fixture::new();
    let approved = SignalEvidence::ApprovedSource;
    assert_eq!(
        fixture.ingest(asking_stop(1, "t1", &["a1", "a2", "a3"], &[])),
        ASKS
    );
    fixture.ingest(subagent_stop(2, "t1", "a1"));
    fixture.ingest_as(quiet(WORK, 3, "t2"), approved);
    assert_eq!(fixture.ingest(stop(4, "t2", &["a2", "a3"], &[])), None);
    assert_eq!(fixture.state(), WAITS);
    // The provider repeats its question: still the same wait.
    fixture.ingest(subagent_stop(5, "t2", "a2"));
    fixture.ingest_as(quiet(WORK, 6, "t3"), approved);
    assert_eq!(fixture.ingest(asking_stop(7, "t3", &["a3"], &[])), None);
    assert_eq!(fixture.state(), WAITS);
    // Now the user answers.
    fixture.ingest_as(quiet(WORK, 8, "t4"), approved);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert_eq!(fixture.ingest(stop(9, "t5", &[], &[])), READY);
}

#[test]
fn a_question_in_the_chat_leaves_an_open_permission_first() {
    let mut fixture = Fixture::new();
    let within = AgentReport {
        within: Some(agent("a1")),
        ..Default::default()
    };
    fixture.ingest(event(PERMISSION, 1, "t0", within));
    assert_eq!(fixture.ingest(asking_stop(2, "t1", &["a1"], &[])), ASKS);
    assert_eq!(
        fixture.state(),
        AgentState::NeedsAttention(AttentionKind::Permission)
    );
}
