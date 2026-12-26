//! A main-turn `Stop` while agent work is in flight is a pause, never "ready to review".

use std::time::{Duration, UNIX_EPOCH};

use klauvie_core::{NotificationKind, RegistryLimits, SessionRegistry, SignalEvidence};
use klauvie_domain::{
    Activity, ActivityCategory, AgentId, AgentKind, AgentName, AgentReport, AgentState,
    AttentionKind, EventIdentity, EventKind, NormalizedEvent, Provider, RunningAgent, SessionId,
    SessionKey, TurnId,
};

fn agent(id: &str, name: Option<&str>) -> RunningAgent {
    RunningAgent {
        id: AgentId::new(id).unwrap(),
        kind: AgentKind::Subagent,
        name: name.map(|name| AgentName::new(name).unwrap()),
    }
}

fn event(kind: EventKind, second: u64, agents: AgentReport) -> NormalizedEvent {
    NormalizedEvent {
        provider: Provider::Claude,
        session_id: Some(SessionId::new("synthetic-parent").unwrap()),
        metadata: Default::default(),
        kind,
        identity: EventIdentity::Missing,
        received_at: UNIX_EPOCH + Duration::from_secs(second),
        trusted_occurred_at: None,
        trusted_sequence: None,
        turn: Some(TurnId::new("turn-1").unwrap()),
        agents,
        asks_in_text: false,
    }
}

fn stop(second: u64, background: Option<Vec<RunningAgent>>) -> NormalizedEvent {
    event(
        EventKind::Stop,
        second,
        AgentReport {
            background,
            ..Default::default()
        },
    )
}

const WRITE: EventKind = EventKind::Activity(Activity {
    category: ActivityCategory::FileEdit,
    tool_name: Some("Write"),
});

struct Fixture {
    registry: SessionRegistry,
    key: SessionKey,
}

impl Fixture {
    fn new() -> Self {
        Self {
            registry: SessionRegistry::new(RegistryLimits::default()).unwrap(),
            key: stop(0, None).session_key().unwrap(),
        }
    }

    fn ingest(&mut self, event: NormalizedEvent) -> Option<NotificationKind> {
        self.registry
            .ingest_with_evidence(event, SignalEvidence::LiveVerified)
            .unwrap()
            .notification
            .map(|notice| notice.kind)
    }

    fn state(&self) -> AgentState {
        self.registry.get(&self.key).unwrap().session.state
    }

    fn agent_ids(&self) -> Vec<String> {
        self.registry
            .get(&self.key)
            .unwrap()
            .session
            .agents
            .iter()
            .map(|agent| agent.id.as_str().to_owned())
            .collect()
    }
}

#[test]
fn stop_with_running_subagents_is_silent_and_keeps_the_session_working() {
    let mut fixture = Fixture::new();
    let notice = fixture.ingest(stop(
        1,
        Some(vec![agent("a1", Some("Explore")), agent("a2", None)]),
    ));
    assert_eq!(notice, None);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert_eq!(fixture.agent_ids(), ["a1", "a2"]);
}

#[test]
fn the_next_stop_with_nothing_in_flight_is_ready_to_review() {
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, Some(vec![agent("a1", None)])));
    // A background subagent reports back: the parent resumes and stops again.
    fixture.ingest(event(WRITE, 2, AgentReport::default()));
    let notice = fixture.ingest(stop(3, Some(Vec::new())));
    assert_eq!(notice, Some(NotificationKind::ReadyToReview));
    assert_eq!(fixture.state(), AgentState::ReadyToReview);
    assert!(fixture.agent_ids().is_empty());
}

#[test]
fn a_subagent_stopping_is_never_a_finish_even_when_it_is_the_last_one() {
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, Some(vec![agent("a1", None)])));
    let subagent_stop = event(
        EventKind::Stop,
        2,
        AgentReport {
            within: Some(agent("a1", None)),
            ..Default::default()
        },
    );
    assert_eq!(fixture.ingest(subagent_stop.clone()), None);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert!(fixture.agent_ids().is_empty());
    // A duplicate or reordered subagent stop changes nothing either.
    assert_eq!(fixture.ingest(subagent_stop), None);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
}

#[test]
fn work_inside_a_subagent_lists_it_under_its_parent_once() {
    let mut fixture = Fixture::new();
    let inside = || {
        event(
            WRITE,
            1,
            AgentReport {
                within: Some(agent("a9", Some("code-reviewer"))),
                ..Default::default()
            },
        )
    };
    fixture.ingest(inside());
    fixture.ingest(inside());
    assert_eq!(fixture.agent_ids(), ["a9"]);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert_eq!(fixture.registry.sessions().count(), 1);
}

#[test]
fn unknown_coverage_keeps_the_old_ready_to_review_behaviour_and_drops_stale_agents() {
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, Some(vec![agent("a1", None)])));
    let notice = fixture.ingest(stop(2, None));
    assert_eq!(notice, Some(NotificationKind::ReadyToReview));
    assert_eq!(fixture.state(), AgentState::ReadyToReview);
    assert!(fixture.agent_ids().is_empty());
}

#[test]
fn a_pending_question_survives_a_stop_with_running_subagents() {
    let mut fixture = Fixture::new();
    fixture.ingest(event(
        EventKind::Attention(AttentionKind::Question),
        1,
        AgentReport::default(),
    ));
    let mut paused = stop(2, Some(vec![agent("a1", None)]));
    paused.turn = Some(TurnId::new("turn-2").unwrap());
    assert_eq!(fixture.ingest(paused), None);
    assert_eq!(
        fixture.state(),
        AgentState::NeedsAttention(AttentionKind::Question)
    );
}

#[test]
fn session_end_clears_running_agents() {
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, Some(vec![agent("a1", None)])));
    let end = event(EventKind::SessionEnd, 2, AgentReport::default());
    assert_eq!(fixture.ingest(end), None);
    assert!(fixture.agent_ids().is_empty());
    // Nothing finished, so it is neither working nor ready to review.
    assert_eq!(fixture.state(), AgentState::Unknown);
    // The same session can be resumed: hook events have no order that would forbid it.
    fixture.ingest(subagent_start(3, "a2"));
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert_eq!(fixture.agent_ids(), ["a2"]);
}

#[test]
fn session_end_keeps_a_finished_turn_and_closes_an_open_question() {
    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, Some(Vec::new())));
    fixture.ingest(event(EventKind::SessionEnd, 2, AgentReport::default()));
    assert_eq!(fixture.state(), AgentState::ReadyToReview);

    let mut fixture = Fixture::new();
    fixture.ingest(event(
        EventKind::Attention(AttentionKind::Question),
        1,
        AgentReport::default(),
    ));
    // The dialog went away with the session, so nobody can answer it any more.
    let end = event(EventKind::SessionEnd, 2, AgentReport::default());
    assert_eq!(fixture.ingest(end), None);
    assert_eq!(fixture.state(), AgentState::Unknown);
}

#[test]
fn a_lost_subagent_stop_is_recovered_by_the_next_report_or_the_session_end() {
    // Claude: the next main Stop reports what is really in flight.
    let mut fixture = Fixture::new();
    fixture.ingest(subagent_start(1, "a1"));
    assert_eq!(
        fixture.ingest(stop(2, Some(Vec::new()))),
        Some(NotificationKind::ReadyToReview)
    );
    assert!(fixture.agent_ids().is_empty());

    // Codex never reports a list: the session's own end closes what was left open.
    let mut fixture = Fixture::new();
    fixture.key = codex(stop(0, None)).session_key().unwrap();
    fixture.ingest(codex(subagent_start(1, "c1")));
    assert_eq!(fixture.ingest(codex(stop(2, None))), None);
    fixture.ingest(codex(event(
        EventKind::SessionEnd,
        3,
        AgentReport::default(),
    )));
    assert!(fixture.agent_ids().is_empty());
    assert_eq!(fixture.state(), AgentState::Unknown);
}

#[test]
fn an_interrupt_before_the_subagent_stops_waits_for_it_without_a_finish() {
    let mut fixture = Fixture::new();
    fixture.ingest(subagent_start(1, "a1"));
    assert_eq!(
        fixture.ingest(event(EventKind::Interrupted, 2, AgentReport::default())),
        None
    );
    // The turn stopped; its subagent is still listed until it reports its own end.
    assert_eq!(fixture.state(), AgentState::Stopped);
    assert_eq!(fixture.agent_ids(), ["a1"]);
    assert_eq!(fixture.ingest(subagent_stop(3, "a1")), None);
    assert!(fixture.agent_ids().is_empty());
    assert_eq!(fixture.state(), AgentState::Stopped);
}

/// What `SubagentStart` normalizes to: an activity from within the named agent.
fn subagent_start(second: u64, id: &str) -> NormalizedEvent {
    event(
        EventKind::Activity(Activity {
            category: ActivityCategory::ToolActivity,
            tool_name: None,
        }),
        second,
        AgentReport {
            within: Some(agent(id, Some("Explore"))),
            ..Default::default()
        },
    )
}

/// What `SubagentStop` normalizes to: a stop from within the named agent.
fn subagent_stop(second: u64, id: &str) -> NormalizedEvent {
    event(
        EventKind::Stop,
        second,
        AgentReport {
            within: Some(agent(id, Some("Explore"))),
            ..Default::default()
        },
    )
}

fn codex(mut event: NormalizedEvent) -> NormalizedEvent {
    event.provider = Provider::Codex;
    event
}

#[test]
fn a_foreground_subagent_opens_and_closes_under_its_parent_without_a_finish() {
    let mut fixture = Fixture::new();
    assert_eq!(fixture.ingest(subagent_start(1, "a1")), None);
    assert_eq!(fixture.agent_ids(), ["a1"]);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert_eq!(fixture.ingest(subagent_stop(2, "a1")), None);
    assert!(fixture.agent_ids().is_empty());
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    // Only the main turn's own Stop finishes it.
    assert_eq!(
        fixture.ingest(stop(3, Some(Vec::new()))),
        Some(NotificationKind::ReadyToReview)
    );
}

#[test]
fn a_codex_stop_never_finishes_while_its_subagent_runs() {
    let mut fixture = Fixture::new();
    fixture.key = codex(stop(0, None)).session_key().unwrap();
    fixture.ingest(codex(subagent_start(1, "c1")));
    // Codex reports no in-flight list. The open subagent keeps the session working, silently.
    assert_eq!(fixture.ingest(codex(stop(2, None))), None);
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    assert_eq!(fixture.agent_ids(), ["c1"]);
    // The subagent's own stop is not a finish either.
    assert_eq!(fixture.ingest(codex(subagent_stop(3, "c1"))), None);
    assert!(fixture.agent_ids().is_empty());
    assert_eq!(
        fixture.ingest(codex(stop(4, None))),
        Some(NotificationKind::ReadyToReview)
    );
    assert_eq!(fixture.state(), AgentState::ReadyToReview);
}

#[test]
fn an_interrupt_ends_the_turn_silently_and_closes_its_dialog() {
    let mut fixture = Fixture::new();
    fixture.ingest(event(
        EventKind::Attention(AttentionKind::Permission),
        1,
        AgentReport::default(),
    ));
    let mut interrupt = event(EventKind::Interrupted, 2, AgentReport::default());
    interrupt.turn = None;
    assert_eq!(fixture.ingest(interrupt), None);
    assert_eq!(fixture.state(), AgentState::Stopped);
}

#[test]
fn a_stopped_turn_never_finishes_or_asks_afterwards() {
    let mut fixture = Fixture::new();
    fixture.ingest(event(WRITE, 1, AgentReport::default()));
    fixture.ingest(event(EventKind::Interrupted, 2, AgentReport::default()));
    // Hooks of the same turn that arrive late.
    for late in [
        stop(3, Some(Vec::new())),
        event(WRITE, 4, AgentReport::default()),
        event(PERMISSION, 5, AgentReport::default()),
        event(EventKind::Interrupted, 6, AgentReport::default()),
        event(EventKind::SessionEnd, 7, AgentReport::default()),
    ] {
        assert_eq!(fixture.ingest(late), None);
        assert_eq!(fixture.state(), AgentState::Stopped);
    }
}

#[test]
fn a_new_turn_after_a_stopped_one_works_asks_and_finishes_as_usual() {
    let stopped = || {
        let mut fixture = Fixture::new();
        fixture.ingest(event(EventKind::Interrupted, 1, AgentReport::default()));
        fixture
    };
    let mut fixture = stopped();
    fixture.ingest(in_turn(event(WRITE, 2, AgentReport::default()), "turn-2"));
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
    // The stopped turn stays silent only as long as it is the last one.
    assert_eq!(
        fixture.ingest(in_turn(stop(3, Some(Vec::new())), "turn-2")),
        Some(NotificationKind::ReadyToReview)
    );

    let mut fixture = stopped();
    assert_eq!(
        fixture.ingest(in_turn(
            event(PERMISSION, 2, AgentReport::default()),
            "turn-2"
        )),
        Some(NotificationKind::NeedsAttention(AttentionKind::Permission))
    );
    assert_eq!(
        fixture.state(),
        AgentState::NeedsAttention(AttentionKind::Permission)
    );
}

#[test]
fn a_subagent_that_outlives_the_stopped_turn_can_still_ask() {
    let mut fixture = Fixture::new();
    fixture.ingest(subagent_start(1, "a1"));
    fixture.ingest(event(EventKind::Interrupted, 2, AgentReport::default()));
    let within = AgentReport {
        within: Some(agent("a1", None)),
        ..Default::default()
    };
    assert_eq!(
        fixture.ingest(event(PERMISSION, 3, within)),
        Some(NotificationKind::NeedsAttention(AttentionKind::Permission))
    );
    assert_eq!(
        fixture.state(),
        AgentState::NeedsAttention(AttentionKind::Permission)
    );
}

#[test]
fn an_interrupt_that_names_no_turn_remembers_the_turn_whose_dialog_it_closed() {
    let mut fixture = Fixture::new();
    fixture.ingest(event(PERMISSION, 1, AgentReport::default()));
    let mut interrupt = event(EventKind::Interrupted, 2, AgentReport::default());
    interrupt.turn = None;
    fixture.ingest(interrupt);
    assert_eq!(fixture.ingest(stop(3, Some(Vec::new()))), None);
    assert_eq!(fixture.state(), AgentState::Stopped);
}

#[test]
fn an_interrupt_of_another_turn_leaves_the_dialog_and_running_agents_keep_working() {
    let mut fixture = Fixture::new();
    fixture.ingest(event(
        EventKind::Attention(AttentionKind::Question),
        1,
        AgentReport::default(),
    ));
    let mut other = event(EventKind::Interrupted, 2, AgentReport::default());
    other.turn = Some(TurnId::new("turn-0").unwrap());
    assert_eq!(fixture.ingest(other), None);
    assert_eq!(
        fixture.state(),
        AgentState::NeedsAttention(AttentionKind::Question)
    );

    let mut fixture = Fixture::new();
    fixture.ingest(stop(1, Some(vec![agent("a1", None)])));
    assert_eq!(
        fixture.ingest(event(EventKind::Interrupted, 2, AgentReport::default())),
        None
    );
    assert_eq!(fixture.state(), AgentState::Stopped);
    assert_eq!(fixture.agent_ids(), ["a1"]);
}

fn in_turn(mut event: NormalizedEvent, turn: &str) -> NormalizedEvent {
    event.turn = Some(TurnId::new(turn).unwrap());
    event
}

const PERMISSION: EventKind = EventKind::Attention(AttentionKind::Permission);

#[test]
fn a_newer_turn_that_ends_with_nothing_running_closes_an_interrupted_dialog() {
    let mut fixture = Fixture::new();
    // Turn 1 asks and is interrupted, so its own Stop never comes.
    fixture.ingest(event(PERMISSION, 1, AgentReport::default()));
    assert_eq!(
        fixture.ingest(in_turn(stop(9, Some(Vec::new())), "turn-2")),
        Some(NotificationKind::ReadyToReview)
    );
    assert_eq!(fixture.state(), AgentState::ReadyToReview);
}

#[test]
fn a_newer_turn_keeps_the_dialog_when_it_cannot_prove_that_it_is_gone() {
    let mut without_turn = stop(2, Some(Vec::new()));
    without_turn.turn = None;
    for ending in [
        // Work is still in flight, so a background agent may be the one that asked.
        in_turn(stop(2, Some(vec![agent("a1", None)])), "turn-2"),
        // Claude did not say what is in flight.
        in_turn(stop(2, None), "turn-2"),
        without_turn,
        // The end of an agent is not the end of a main turn.
        in_turn(subagent_stop(2, "a1"), "turn-2"),
    ] {
        let mut fixture = Fixture::new();
        fixture.ingest(event(PERMISSION, 1, AgentReport::default()));
        fixture.ingest(ending.clone());
        assert_eq!(
            fixture.state(),
            AgentState::NeedsAttention(AttentionKind::Permission),
            "{ending:?}"
        );
    }
}

#[test]
fn a_question_from_within_an_agent_does_not_replace_the_open_one() {
    let mut fixture = Fixture::new();
    fixture.ingest(event(PERMISSION, 1, AgentReport::default()));
    let within = AgentReport {
        within: Some(agent("a1", None)),
        ..Default::default()
    };
    let question = EventKind::Attention(AttentionKind::Question);
    fixture.ingest(in_turn(event(question, 2, within), "turn-2"));
    assert_eq!(
        fixture.state(),
        AgentState::NeedsAttention(AttentionKind::Permission)
    );
}

#[test]
fn an_answer_from_within_an_agent_does_not_close_the_question() {
    let mut fixture = Fixture::new();
    let question = EventKind::Attention(AttentionKind::Question);
    fixture.ingest(event(question, 1, AgentReport::default()));
    let within = AgentReport {
        within: Some(agent("a1", None)),
        ..Default::default()
    };
    fixture.ingest(event(EventKind::QuestionAnswered, 2, within));
    assert_eq!(
        fixture.state(),
        AgentState::NeedsAttention(AttentionKind::Question)
    );
    fixture.ingest(event(
        EventKind::QuestionAnswered,
        3,
        AgentReport::default(),
    ));
    assert_eq!(fixture.state(), AgentState::ActivityObserved);
}

#[test]
fn a_replaced_dialog_waits_from_its_own_time() {
    let mut fixture = Fixture::new();
    let changed = |fixture: &Fixture| {
        let session = fixture.registry.get(&fixture.key).unwrap().session;
        session.state_changed_at
    };
    let at = |second| Some(UNIX_EPOCH + Duration::from_secs(second));
    fixture.ingest(event(PERMISSION, 1, AgentReport::default()));
    // A second permission of the same turn is the same wait.
    fixture.ingest(event(PERMISSION, 2, AgentReport::default()));
    assert_eq!(changed(&fixture), at(1));
    // The same kind in a newer turn is a new wait.
    fixture.ingest(in_turn(
        event(PERMISSION, 50, AgentReport::default()),
        "turn-2",
    ));
    assert_eq!(changed(&fixture), at(50));
}
