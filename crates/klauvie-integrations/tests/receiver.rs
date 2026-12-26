use std::time::UNIX_EPOCH;

use klauvie_adapters::{configuration_from_argument, encode_observation, parse_hook};
use klauvie_core::{NotificationKind, RegistryLimits};
use klauvie_domain::{ActivityCategory, AgentState, AttentionKind, ConfigurationId, Provider};
use klauvie_integrations::{
    EventReceiver, PanelCapability, PanelSurface, PanelTrust, allowed_capabilities,
};
use klauvie_ipc::{Ack, HEALTH_PROBE};

#[test]
fn authenticated_messages_get_typed_results_after_registry_processing() {
    let id = configuration_from_argument(&"1".repeat(64)).unwrap();
    let mut receiver = EventReceiver::new(
        RegistryLimits {
            sessions: 1,
            ..RegistryLimits::default()
        },
        vec![
            PanelTrust::approve(
                Provider::Claude,
                id.clone(),
                vec![PanelCapability::Stop],
                true,
            )
            .unwrap(),
        ],
    )
    .unwrap();
    assert_eq!(
        receiver.accept_authenticated(HEALTH_PROBE, UNIX_EPOCH).ack,
        Ack::Healthy
    );
    assert_eq!(
        receiver.accept_authenticated(b"{ invalid", UNIX_EPOCH).ack,
        Ack::Rejected
    );
    for (source, result) in [
        (Provider::Codex, Ack::Accepted),
        (Provider::Claude, Ack::Busy),
    ] {
        let mut parsed = parse_hook(
            source,
            br#"{"hook_event_name":"Stop","session_id":"synthetic-shared"}"#,
        )
        .unwrap();
        parsed.configuration = Some(id.clone());
        let wire = encode_observation(&parsed).unwrap();
        let receipt = receiver.accept_authenticated(&wire, UNIX_EPOCH);
        assert_eq!(receipt.ack, result);
        assert!(receipt.notification.is_none());
    }
    let snapshot = receiver.registry().sessions().next().unwrap();
    assert_eq!(snapshot.session.state, AgentState::Unknown);
    assert_eq!(snapshot.history().len(), 1);
}

#[test]
fn claude_verified_signals_emit_separate_p1_and_p2_without_clearing_attention() {
    let id = configuration_from_argument(&"2".repeat(64)).unwrap();
    let capabilities = vec![
        PanelCapability::Stop,
        PanelCapability::ClaudeWrite,
        PanelCapability::ClaudePermissionRequest,
        PanelCapability::ClaudeAskUserQuestion,
    ];
    assert!(
        PanelTrust::approve(Provider::Claude, id.clone(), capabilities.clone(), false).is_none()
    );
    let trust = PanelTrust::approve(Provider::Claude, id.clone(), capabilities, true).unwrap();
    let mut receiver = EventReceiver::new(RegistryLimits::default(), vec![trust]).unwrap();
    let mut accept = |provider, config, name, extra| {
        let body =
            format!(r#"{{"hook_event_name":"{name}","session_id":"synthetic-session"{extra}}}"#);
        let mut event = parse_hook(provider, body.as_bytes()).unwrap();
        event.configuration = config;
        let wire = encode_observation(&event).unwrap();
        assert!(!String::from_utf8_lossy(&wire).contains("SYNTHETIC_CONTENT_MARKER"));
        let result = receiver.accept_authenticated(&wire, UNIX_EPOCH);
        assert_eq!(result.ack, Ack::Accepted);
        result
    };
    let foreign_id = configuration_from_argument(&"3".repeat(64)).unwrap();
    for (provider, config, name, extra) in [
        (Provider::Claude, Some(foreign_id), "PermissionRequest", ""),
        (Provider::Claude, None, "PermissionRequest", ""),
        (Provider::Codex, Some(id.clone()), "PermissionRequest", ""),
        (Provider::Codex, Some(id.clone()), "Stop", ""),
        (Provider::Claude, Some(id.clone()), "Elicitation", ""),
        (
            Provider::Claude,
            Some(id.clone()),
            "Notification",
            r#","notification_type":"permission_prompt""#,
        ),
        (
            Provider::Claude,
            Some(id.clone()),
            "PreToolUse",
            r#","tool_name":"Read""#,
        ),
    ] {
        let result = accept(provider, config, name, extra);
        assert!(result.notification.is_none());
        // An untrusted Stop still proves its own connection, but grants nothing.
        assert_eq!(result.panel_delivery.is_some(), name == "Stop");
    }

    let mut accept_claude = |name, extra| accept(Provider::Claude, Some(id.clone()), name, extra);
    let write = accept_claude(
        "PreToolUse",
        r#","tool_name":"Write","tool_input":{"content":"SYNTHETIC_CONTENT_MARKER"}"#,
    );
    assert!(write.notification.is_none());
    let question = accept_claude("PreToolUse", r#","tool_name":"AskUserQuestion""#);
    let request = accept_claude("PermissionRequest", r#","tool_name":"AskUserQuestion""#);
    let next_request = accept_claude("PermissionRequest", r#","tool_name":"AskUserQuestion""#);
    let independent = accept_claude("PermissionRequest", r#","tool_name":"Write""#);
    let stop = accept_claude(
        "Stop",
        r#","last_assistant_message":"SYNTHETIC_CONTENT_MARKER""#,
    );
    for result in [&write, &question, &request, &next_request, &independent] {
        assert!(result.panel_delivery.is_none());
    }
    // The question already notified through its own PreToolUse: its permission requests add
    // no second P1, but a request for another tool is a genuinely independent P1.
    assert!(request.notification.is_none());
    assert!(next_request.notification.is_none());
    assert!(stop.panel_delivery.is_some());
    let notices = [question, independent, stop].map(|result| result.notification.unwrap());
    assert_eq!(
        notices.each_ref().map(|notice| notice.kind),
        [
            NotificationKind::NeedsAttention(AttentionKind::Question),
            NotificationKind::NeedsAttention(AttentionKind::Permission),
            NotificationKind::ReadyToReview,
        ]
    );
    assert!(
        notices
            .windows(2)
            .all(|pair| pair[0].receipt_order < pair[1].receipt_order)
    );
    let snapshot = receiver.registry().get(&notices[0].session).unwrap();
    assert_eq!(
        snapshot.session.state,
        AgentState::NeedsAttention(AttentionKind::Question)
    );
    assert_eq!(
        snapshot.session.last_activity.unwrap().activity.category,
        ActivityCategory::FileEdit
    );
}

#[test]
fn a_completed_claude_question_is_live_only_under_its_own_approval() {
    let id = configuration_from_argument(&"4".repeat(64)).unwrap();
    let state = |capabilities: Vec<PanelCapability>, last: &str| {
        let trust = PanelTrust::approve(Provider::Claude, id.clone(), capabilities, true).unwrap();
        let mut receiver = EventReceiver::new(RegistryLimits::default(), vec![trust]).unwrap();
        for (name, tool) in [("PreToolUse", "AskUserQuestion"), (last, "AskUserQuestion")] {
            let body = format!(
                r#"{{"hook_event_name":"{name}","session_id":"asks","prompt_id":"turn-a",
                    "tool_name":"{tool}","tool_response":{{"answers":{{"q":"SYNTHETIC_CONTENT_MARKER"}}}}}}"#
            );
            let mut event = parse_hook(Provider::Claude, body.as_bytes()).unwrap();
            event.configuration = Some(id.clone());
            let wire = encode_observation(&event).unwrap();
            assert!(!String::from_utf8_lossy(&wire).contains("SYNTHETIC_CONTENT_MARKER"));
            receiver.accept_authenticated(&wire, UNIX_EPOCH);
        }
        let mut sessions = receiver.registry().sessions();
        sessions.next().unwrap().session.state
    };
    let question = vec![PanelCapability::ClaudeAskUserQuestion];
    let waiting = AgentState::NeedsAttention(AttentionKind::Question);
    assert_eq!(
        state(question.clone(), "PostToolUse"),
        AgentState::ActivityObserved
    );
    // The tool's own permission request arrives before the answer, and a failure is no answer.
    for last in ["PermissionRequest", "PostToolUseFailure"] {
        assert_eq!(state(question.clone(), last), waiting, "{last}");
    }
    assert_eq!(
        state(vec![PanelCapability::ClaudeWrite], "PostToolUse"),
        AgentState::Unknown
    );
}

#[test]
fn codex_p1_is_live_only_under_an_explicit_approval_and_resolves_by_turn() {
    let id = configuration_from_argument(&"4".repeat(64)).unwrap();
    let run = |capabilities: Vec<PanelCapability>, steps: &[(&str, &str)]| {
        let trust = PanelTrust::approve(Provider::Codex, id.clone(), capabilities, true).unwrap();
        let mut receiver = EventReceiver::new(RegistryLimits::default(), vec![trust]).unwrap();
        let results: Vec<_> = steps
            .iter()
            .map(|(name, extra)| {
                let body = format!(
                    r#"{{"hook_event_name":"{name}","session_id":"synthetic-codex"{extra}}}"#
                );
                let mut event = parse_hook(Provider::Codex, body.as_bytes()).unwrap();
                event.configuration = Some(id.clone());
                let result =
                    receiver.accept_authenticated(&encode_observation(&event).unwrap(), UNIX_EPOCH);
                assert_eq!(result.ack, Ack::Accepted);
                result
            })
            .collect();
        let state = receiver
            .registry()
            .sessions()
            .next()
            .map(|s| s.session.state);
        (results, state)
    };
    let permission = (
        "PermissionRequest",
        r#","turn_id":"t1","tool_name":"Bash","tool_input":{"command":"SYNTHETIC_CONTENT_MARKER"}"#,
    );

    // The production approval (Stop only) never makes Codex P1 live.
    let (results, state) = run(vec![PanelCapability::Stop], &[permission]);
    assert!(results[0].notification.is_none());
    assert_eq!(state, Some(AgentState::Unknown));

    let all = vec![
        PanelCapability::Stop,
        PanelCapability::CodexPermissionRequest,
        PanelCapability::CodexRequestUserInput,
    ];
    let (results, state) = run(
        all.clone(),
        &[
            permission,
            // A subagent stopping is not the main turn ending.
            ("SubagentStop", r#","turn_id":"t1","agent_id":"a""#),
            ("Stop", r#","turn_id":"other""#),
        ],
    );
    assert_eq!(
        results[0].notification.as_ref().unwrap().kind,
        NotificationKind::NeedsAttention(AttentionKind::Permission)
    );
    assert!(results[1].notification.is_none());
    // A Stop of another turn still notifies P2 but leaves the attention in place.
    assert_eq!(
        state,
        Some(AgentState::NeedsAttention(AttentionKind::Permission))
    );
    let (_, state) = run(all.clone(), &[permission, ("Stop", r#","turn_id":"t1""#)]);
    assert_eq!(state, Some(AgentState::ReadyToReview));

    let (results, state) = run(
        all,
        &[
            (
                "PreToolUse",
                r#","turn_id":"t2","tool_name":"request_user_input""#,
            ),
            (
                "PermissionRequest",
                r#","turn_id":"t2","tool_name":"request_user_input""#,
            ),
        ],
    );
    assert_eq!(
        results[0].notification.as_ref().unwrap().kind,
        NotificationKind::NeedsAttention(AttentionKind::Question)
    );
    assert!(results[1].notification.is_none());
    assert_eq!(
        state,
        Some(AgentState::NeedsAttention(AttentionKind::Question))
    );
}

/// The VS Code panel calls the question tool `request_user_input_async`. Without the explicit
/// "Codex questions" approval the question is only observed, so the turn's `Stop` is the one and
/// only (P2, ready-to-review) notification. With the approval the question is P1 and stays
/// current until the turn ends.
#[test]
fn codex_panel_question_needs_its_own_approval_and_a_stop_alone_is_p2() {
    let id = configuration_from_argument(&"5".repeat(64)).unwrap();
    let run = |capabilities: Vec<PanelCapability>| {
        let trust = PanelTrust::approve(Provider::Codex, id.clone(), capabilities, true).unwrap();
        let mut receiver = EventReceiver::new(RegistryLimits::default(), vec![trust]).unwrap();
        let steps = [
            (
                "PreToolUse",
                r#","turn_id":"t1","tool_name":"request_user_input_async""#,
            ),
            (
                "PostToolUse",
                r#","turn_id":"t1","tool_name":"request_user_input_async""#,
            ),
            ("Stop", r#","turn_id":"t1""#),
        ];
        let kinds: Vec<_> = steps
            .iter()
            .map(|(name, extra)| {
                let body = format!(
                    r#"{{"hook_event_name":"{name}","session_id":"synthetic-codex"{extra}}}"#
                );
                let mut event = parse_hook(Provider::Codex, body.as_bytes()).unwrap();
                event.configuration = Some(id.clone());
                let result =
                    receiver.accept_authenticated(&encode_observation(&event).unwrap(), UNIX_EPOCH);
                assert_eq!(result.ack, Ack::Accepted);
                result.notification.map(|notice| notice.kind)
            })
            .collect();
        kinds
    };

    // The production approval (Stop only): the question is invisible, the Stop is P2.
    assert_eq!(
        run(vec![PanelCapability::Stop]),
        [None, None, Some(NotificationKind::ReadyToReview)]
    );
    // With the explicit question approval the same flow raises P1 first.
    assert_eq!(
        run(vec![
            PanelCapability::Stop,
            PanelCapability::CodexRequestUserInput
        ]),
        [
            Some(NotificationKind::NeedsAttention(AttentionKind::Question)),
            None,
            Some(NotificationKind::ReadyToReview)
        ]
    );
}

/// The order a real Codex panel sent on 2026-12-23: two subagents open under the parent session,
/// both stop, then the main turn stops. Only the main turn is a finish. The capabilities pass
/// through the production contract, so this also proves that it lets Codex subagents through.
#[test]
fn codex_subagents_open_and_close_under_the_production_contract() {
    let id = configuration_from_argument(&"6".repeat(64)).unwrap();
    let run = |selected: &[PanelCapability]| {
        let allowed = allowed_capabilities(Provider::Codex, PanelSurface::VsCodePanel, selected);
        let trust = PanelTrust::approve(Provider::Codex, id.clone(), allowed, true).unwrap();
        let mut receiver = EventReceiver::new(RegistryLimits::default(), vec![trust]).unwrap();
        let steps = [
            (
                "SubagentStart",
                r#","turn_id":"a1","agent_id":"one","agent_type":"worker""#,
            ),
            (
                "SubagentStart",
                r#","turn_id":"b1","agent_id":"two","agent_type":"worker""#,
            ),
            (
                "SubagentStop",
                r#","turn_id":"a1","agent_id":"one","agent_type":"worker""#,
            ),
            (
                "SubagentStop",
                r#","turn_id":"b1","agent_id":"two","agent_type":"worker""#,
            ),
            ("Stop", r#","turn_id":"main""#),
        ];
        let mut open = Vec::new();
        let mut notices = Vec::new();
        for (name, extra) in steps {
            let body =
                format!(r#"{{"hook_event_name":"{name}","session_id":"synthetic-codex"{extra}}}"#);
            let mut event = parse_hook(Provider::Codex, body.as_bytes()).unwrap();
            event.configuration = Some(id.clone());
            let result =
                receiver.accept_authenticated(&encode_observation(&event).unwrap(), UNIX_EPOCH);
            assert_eq!(result.ack, Ack::Accepted);
            notices.push(result.notification.map(|notice| notice.kind));
            let session = receiver.registry().sessions().next().unwrap();
            open.push(session.session.agents.len());
        }
        (open, notices)
    };

    let finish = Some(NotificationKind::ReadyToReview);
    let (open, notices) = run(&[PanelCapability::Stop, PanelCapability::Subagents]);
    assert_eq!(open, [1, 2, 1, 0, 0]);
    assert_eq!(notices, [None, None, None, None, finish]);

    // An older approval without subagents is not widened: they stay invisible.
    let (open, notices) = run(&[PanelCapability::Stop]);
    assert_eq!(open, [0; 5]);
    assert_eq!(notices, [None, None, None, None, finish]);
}

/// Subagent and interrupt hooks change state only under their own approval. `Stop` alone never
/// lets a subagent's stop, or an interrupt, through.
#[test]
fn subagent_and_interrupt_hooks_are_live_only_under_their_own_approval() {
    let id = configuration_from_argument(&"5".repeat(64)).unwrap();
    let run = |capabilities: Vec<PanelCapability>, steps: &[(&str, &str)]| {
        let trust = PanelTrust::approve(Provider::Claude, id.clone(), capabilities, true).unwrap();
        let mut receiver = EventReceiver::new(RegistryLimits::default(), vec![trust]).unwrap();
        let notices: Vec<_> = steps
            .iter()
            .map(|(name, extra)| {
                let body = format!(
                    r#"{{"hook_event_name":"{name}","session_id":"synthetic-claude"{extra}}}"#
                );
                let mut event = parse_hook(Provider::Claude, body.as_bytes()).unwrap();
                event.configuration = Some(id.clone());
                let result =
                    receiver.accept_authenticated(&encode_observation(&event).unwrap(), UNIX_EPOCH);
                assert_eq!(result.ack, Ack::Accepted);
                result.notification.map(|notice| notice.kind)
            })
            .collect();
        let session = receiver
            .registry()
            .sessions()
            .next()
            .map(|s| s.session.clone())
            .unwrap();
        (notices, session)
    };
    let agent = r#","agent_id":"agent-1","agent_type":"Explore""#;
    let steps = [("SubagentStart", agent), ("SubagentStop", agent)];

    let (notices, session) = run(vec![PanelCapability::Stop], &steps[..1]);
    assert_eq!(notices, [None]);
    assert!(session.agents.is_empty());
    assert_eq!(session.state, AgentState::Unknown);

    let both = vec![PanelCapability::Stop, PanelCapability::Subagents];
    let (notices, session) = run(both.clone(), &steps[..1]);
    assert_eq!(notices, [None]);
    assert_eq!(session.agents.len(), 1);
    assert_eq!(session.agents[0].id.as_str(), "agent-1");
    assert_eq!(session.state, AgentState::ActivityObserved);

    let (notices, session) = run(both.clone(), &steps);
    assert_eq!(
        notices,
        [None, None],
        "a subagent stopping is never a finish"
    );
    assert!(session.agents.is_empty());
    assert_eq!(session.state, AgentState::ActivityObserved);

    // A session that ends with an agent still open closes it, under the same approval only.
    let ended = [steps[0], ("SessionEnd", r#","reason":"other""#)];
    let (notices, session) = run(both.clone(), &ended);
    assert_eq!(notices, [None, None], "a session end is never a finish");
    assert!(session.agents.is_empty());
    assert_eq!(session.state, AgentState::Unknown);
    let finished = [
        ("Stop", r#","background_tasks":[]"#),
        ("SessionEnd", r#","reason":"other""#),
    ];
    let (_, session) = run(vec![PanelCapability::Stop], &finished);
    assert_eq!(session.state, AgentState::ReadyToReview);

    let interrupt = [("Interrupt", r#","source":"user","reason":"stop""#)];
    let (notices, session) = run(both, &interrupt);
    assert_eq!(notices, [None]);
    assert_eq!(session.state, AgentState::Unknown);
    let (notices, session) = run(
        vec![PanelCapability::Stop, PanelCapability::Interrupt],
        &interrupt,
    );
    assert_eq!(notices, [None], "an interrupt is never a finish");
    assert_eq!(session.state, AgentState::Stopped);
}

/// The approval of finished turns also lets the start of the next one take the old claim back. A
/// prompt has no approval of its own, so it can do nothing else.
#[test]
fn a_new_prompt_withdraws_the_finish_only_under_the_stop_approval() {
    let id = configuration_from_argument(&"6".repeat(64)).unwrap();
    let other = configuration_from_argument(&"7".repeat(64)).unwrap();
    let state_after = |capability, prompt_from: &ConfigurationId, prompt: &str| {
        let approve = |configuration: &ConfigurationId, capability| {
            PanelTrust::approve(
                Provider::Claude,
                configuration.clone(),
                vec![capability],
                true,
            )
            .unwrap()
        };
        let trust = vec![
            approve(&id, PanelCapability::Stop),
            approve(&other, capability),
        ];
        let mut receiver = EventReceiver::new(RegistryLimits::default(), trust).unwrap();
        for (configuration, body) in [
            (
                &id,
                r#"{"hook_event_name":"Stop","session_id":"s","prompt_id":"p1","background_tasks":[]}"#,
            ),
            (prompt_from, prompt),
        ] {
            let mut event = parse_hook(Provider::Claude, body.as_bytes()).unwrap();
            event.configuration = Some(configuration.clone());
            let message = encode_observation(&event).unwrap();
            receiver.accept_authenticated(&message, UNIX_EPOCH);
        }
        receiver.registry().sessions().next().unwrap().session.state
    };
    let prompt = r#"{"hook_event_name":"UserPromptSubmit","session_id":"s","prompt_id":"p2"}"#;
    let same_turn = r#"{"hook_event_name":"UserPromptSubmit","session_id":"s","prompt_id":"p1"}"#;
    let question = PanelCapability::ClaudeAskUserQuestion;
    assert_eq!(
        state_after(question, &id, prompt),
        AgentState::ActivityObserved
    );
    assert_eq!(
        state_after(question, &id, same_turn),
        AgentState::ReadyToReview
    );
    assert_eq!(
        state_after(question, &other, prompt),
        AgentState::ReadyToReview
    );
}

/// A question in plain text arrives with `Stop`, so that approval is enough, and nothing else is
/// widened by it: the answer closes it under the same approval.
#[test]
fn a_question_in_text_needs_only_the_stop_approval() {
    let id = configuration_from_argument(&"6".repeat(64)).unwrap();
    let stop = r#"{"hook_event_name":"Stop","session_id":"s","prompt_id":"p1","last_assistant_message":"Hangisi?","background_tasks":[{"id":"b1","type":"shell","status":"running"}]}"#;
    let answer = r#"{"hook_event_name":"UserPromptSubmit","session_id":"s","prompt_id":"p2"}"#;
    let state_after = |capability, bodies: &[&str]| {
        let trust = PanelTrust::approve(Provider::Claude, id.clone(), vec![capability], true);
        let mut receiver =
            EventReceiver::new(RegistryLimits::default(), vec![trust.unwrap()]).unwrap();
        for body in bodies {
            let mut event = parse_hook(Provider::Claude, body.as_bytes()).unwrap();
            event.configuration = Some(id.clone());
            receiver.accept_authenticated(&encode_observation(&event).unwrap(), UNIX_EPOCH);
        }
        receiver.registry().sessions().next().unwrap().session.state
    };
    let question = AgentState::NeedsAttention(AttentionKind::Question);
    assert_eq!(state_after(PanelCapability::Stop, &[stop]), question);
    assert_eq!(
        state_after(PanelCapability::Stop, &[stop, answer]),
        AgentState::ActivityObserved
    );
    assert_ne!(
        state_after(PanelCapability::ClaudeAskUserQuestion, &[stop]),
        question
    );
}
