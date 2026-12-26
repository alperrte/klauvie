use klauvie_adapters::{HookKind, MAX_HOOK_BYTES, Notification, ParseError, Tool, parse_hook};
use klauvie_domain::{
    AgentId, BackgroundTask, MAX_BACKGROUND_TASKS,
    Provider::{Claude, Codex},
    TaskKind, TaskReport,
};

#[test]
fn normalized_signals_never_infer_provider_order_or_identity() {
    use klauvie_domain::{Activity, ActivityCategory, AttentionKind, EventIdentity, EventKind};
    use std::time::UNIX_EPOCH;
    let time = UNIX_EPOCH;
    let question = parse_hook(Claude, include_bytes!("fixtures/claude-question.json")).unwrap();
    let event = klauvie_adapters::normalize_observation(question, None, time);
    assert_eq!(event.kind, EventKind::Attention(AttentionKind::Question));
    assert_eq!(event.identity, EventIdentity::Missing);
    assert_eq!(event.trusted_sequence, None);
    assert_eq!(event.trusted_occurred_at, None);
    let command = parse_hook(Codex, br#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"SYNTHETIC_CONTENT_MARKER"}}"#).unwrap();
    let event = klauvie_adapters::normalize_observation(command, None, time);
    assert_eq!(
        event.kind,
        EventKind::Activity(Activity {
            category: ActivityCategory::CommandExecution,
            tool_name: Some("Bash")
        })
    );
    assert!(!format!("{event:?}").contains("SYNTHETIC_CONTENT_MARKER"));
}

#[test]
fn wire_only_carries_the_observation() {
    let event = parse_hook(Codex, include_bytes!("fixtures/codex-stop.json")).unwrap();
    let encoded = klauvie_adapters::encode_observation(&event).unwrap();
    assert_eq!(klauvie_adapters::decode_observation(&encoded), Ok(event));
    assert!(
        !String::from_utf8(encoded)
            .unwrap()
            .contains("SYNTHETIC_CONTENT_MARKER")
    );
    for invalid in [
        br#"{"provider":"Codex","kind":"Stop","prompt":"extra"}"#.as_slice(),
        br#"{"provider":"Codex","kind":"Stop","session_id":"bad\n"}"#,
        br#"["Codex",null,null,"Stop"]"#,
        br#"{"provider":"Codex","kind":"Elicitation"}"#,
        br#"{"provider":"Claude","kind":{"PreToolUse":"ApplyPatch"}}"#,
    ] {
        assert_eq!(
            klauvie_adapters::decode_observation(invalid),
            Err(ParseError::InvalidPayload)
        );
    }
}

#[test]
fn fixture_metadata_uses_an_allowlist() {
    let claude = parse_hook(Claude, include_bytes!("fixtures/claude-question.json")).unwrap();
    let codex = parse_hook(Codex, include_bytes!("fixtures/codex-stop.json")).unwrap();
    assert_eq!(claude.kind, HookKind::PreToolUse(Tool::AskUserQuestion));
    assert_eq!(codex.kind, HookKind::Stop);
    assert_ne!(claude.provider, codex.provider);
    assert_eq!(claude.session_id, codex.session_id);
    assert_eq!(claude.workspace, codex.workspace);
    assert!(!format!("{claude:?} {codex:?}").contains("SYNTHETIC_CONTENT_MARKER"));
    // The Codex `turn_id` is an opaque turn identifier and is the only turn data kept.
    assert_eq!(
        codex.turn.as_ref().map(|turn| turn.as_str()),
        Some("synthetic-turn-id")
    );
}

#[test]
fn classifies_documented_event_names_per_provider() {
    for provider in [Claude, Codex] {
        for (event, kind) in [
            ("Stop", HookKind::Stop),
            ("UserPromptSubmit", HookKind::UserPromptSubmit),
            ("SessionStart", HookKind::SessionStart),
            ("SessionEnd", HookKind::SessionEnd),
            (
                "PermissionRequest",
                HookKind::PermissionRequest(Tool::Other),
            ),
            ("PreToolUse", HookKind::PreToolUse(Tool::Other)),
            ("PostToolUse", HookKind::PostToolUse(Tool::Other)),
            ("RequestUserInput", HookKind::Unknown),
        ] {
            let json = format!(r#"{{"hook_event_name":"{event}"}}"#);
            assert_eq!(parse_hook(provider, json.as_bytes()).unwrap().kind, kind);
        }
    }
    for (provider, fields, kind) in [
        (
            Claude,
            r#""hook_event_name":"Elicitation""#,
            HookKind::Elicitation,
        ),
        (
            Claude,
            r#""hook_event_name":"ElicitationResult""#,
            HookKind::ElicitationResult,
        ),
        (
            Claude,
            r#""hook_event_name":"Notification","notification_type":"permission_prompt""#,
            HookKind::Notification(Notification::PermissionPrompt),
        ),
        (
            Claude,
            r#""hook_event_name":"Notification","notification_type":"elicitation_dialog""#,
            HookKind::Notification(Notification::ElicitationPending),
        ),
        (
            Claude,
            r#""hook_event_name":"StopFailure","error":"rate_limit""#,
            HookKind::StopFailure { rate_limited: true },
        ),
        (
            Codex,
            r#""hook_event_name":"Elicitation""#,
            HookKind::Unknown,
        ),
        (
            Codex,
            r#""hook_event_name":"Interrupt""#,
            HookKind::Interrupt,
        ),
        (
            Claude,
            r#""hook_event_name":"Interrupt","source":"user","reason":"stop""#,
            HookKind::Interrupt,
        ),
        (
            Codex,
            r#""hook_event_name":"PostModelRequest""#,
            HookKind::PostModelRequest,
        ),
        (
            Codex,
            r#""hook_event_name":"PostToolUse","tool_name":"apply_patch""#,
            HookKind::PostToolUse(Tool::ApplyPatch),
        ),
        (
            Codex,
            r#""hook_event_name":"PreToolUse","tool_name":"request_user_input""#,
            HookKind::PreToolUse(Tool::RequestUserInput),
        ),
        (
            Codex,
            r#""hook_event_name":"PreToolUse","tool_name":"request_user_input_async""#,
            HookKind::PreToolUse(Tool::RequestUserInput),
        ),
    ] {
        let json = format!("{{{fields}}}");
        assert_eq!(parse_hook(provider, json.as_bytes()).unwrap().kind, kind);
    }
}

#[test]
fn rejects_malformed_inputs_and_never_replaces_invalid_session_id() {
    for input in [
        b"[]".as_slice(),
        b"{",
        br#"{"hook_event_name":[]}"#,
        br#"{}"#,
    ] {
        assert_eq!(parse_hook(Claude, input), Err(ParseError::InvalidPayload));
    }
    assert_eq!(
        parse_hook(Claude, &vec![b' '; MAX_HOOK_BYTES + 1]),
        Err(ParseError::Oversized)
    );
    let event = parse_hook(
        Claude,
        br#"{"hook_event_name":"Stop","session_id":"bad\nidentifier","cwd":"fixture"}"#,
    )
    .unwrap();
    assert_eq!(event.session_id, None);
    assert!(event.workspace.is_some());
}

fn claude_event(json: &str) -> klauvie_domain::NormalizedEvent {
    let hook = parse_hook(Claude, json.as_bytes()).unwrap();
    klauvie_adapters::normalize_observation(hook, None, std::time::UNIX_EPOCH)
}

#[test]
fn ask_user_question_permission_request_adds_no_second_attention() {
    use klauvie_domain::{AttentionKind, EventKind};
    let request = |tool: &str| {
        claude_event(&format!(
            r#"{{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"{tool}"}}"#
        ))
        .kind
    };
    // The question is reported by its own PreToolUse, so its permission request only observes.
    assert!(matches!(
        request("AskUserQuestion"),
        EventKind::Activity(activity) if activity.tool_name == Some("AskUserQuestion")
    ));
    // Independent permission requests, including unknown and missing tools, still need attention.
    for tool in ["Write", "Bash", "Unlisted", ""] {
        assert_eq!(
            request(tool),
            EventKind::Attention(AttentionKind::Permission)
        );
    }
    let without_tool = claude_event(r#"{"hook_event_name":"PermissionRequest","session_id":"s"}"#);
    assert_eq!(
        without_tool.kind,
        EventKind::Attention(AttentionKind::Permission)
    );
}

#[test]
fn prompt_id_is_an_optional_claude_turn_that_never_orders_events() {
    let with = |provider, id: &str| {
        let json = format!(r#"{{"hook_event_name":"Stop","session_id":"s","prompt_id":"{id}"}}"#);
        parse_hook(provider, json.as_bytes()).unwrap().turn
    };
    assert_eq!(with(Claude, "turn-1").unwrap().as_str(), "turn-1");
    // Codex has its own turn ID that this change does not use.
    assert_eq!(with(Codex, "turn-1"), None);
    // Invalid values mean "no turn" and never reject the event.
    assert_eq!(with(Claude, ""), None);
    assert_eq!(with(Claude, &"x".repeat(513)), None);
    assert_eq!(
        parse_hook(Claude, br#"{"hook_event_name":"Stop","session_id":"s"}"#)
            .unwrap()
            .turn,
        None
    );
    let event = claude_event(r#"{"hook_event_name":"Stop","session_id":"s","prompt_id":"turn-1"}"#);
    assert_eq!(event.turn.unwrap().as_str(), "turn-1");
    assert_eq!(event.trusted_sequence, None);
    assert_eq!(event.identity, klauvie_domain::EventIdentity::Missing);
}

#[test]
fn wire_carries_the_turn_and_stays_compatible_without_it() {
    let claude = parse_hook(
        Claude,
        br#"{"hook_event_name":"Stop","session_id":"s","prompt_id":"turn-1"}"#,
    )
    .unwrap();
    let encoded = klauvie_adapters::encode_observation(&claude).unwrap();
    assert_eq!(klauvie_adapters::decode_observation(&encoded), Ok(claude));

    // An event without a turn encodes exactly as before: no new field appears.
    let plain = parse_hook(Claude, br#"{"hook_event_name":"Stop","session_id":"s"}"#).unwrap();
    let encoded = String::from_utf8(klauvie_adapters::encode_observation(&plain).unwrap()).unwrap();
    assert!(!encoded.contains("turn"));

    let invalid = r#"{"provider":"Claude","session_id":"s","turn":"","kind":"Stop"}"#;
    assert_eq!(
        klauvie_adapters::decode_observation(invalid.as_bytes()),
        Err(ParseError::InvalidPayload)
    );
}

fn codex(json: &str) -> klauvie_adapters::HookEvent {
    parse_hook(Codex, json.as_bytes()).unwrap()
}

fn normalized(event: klauvie_adapters::HookEvent) -> klauvie_domain::NormalizedEvent {
    klauvie_adapters::normalize_observation(event, None, std::time::UNIX_EPOCH)
}

#[test]
fn codex_turn_id_is_the_turn_and_survives_the_wire() {
    let event = codex(
        r#"{"hook_event_name":"PermissionRequest","session_id":"s","turn_id":"turn-1","tool_name":"Bash","tool_input":{"command":"SYNTHETIC_CONTENT_MARKER"}}"#,
    );
    assert_eq!(
        event.turn.as_ref().map(|turn| turn.as_str()),
        Some("turn-1")
    );
    let encoded = klauvie_adapters::encode_observation(&event).unwrap();
    assert!(!String::from_utf8_lossy(&encoded).contains("SYNTHETIC_CONTENT_MARKER"));
    assert_eq!(klauvie_adapters::decode_observation(&encoded), Ok(event));
    // Claude's `prompt_id` is not read from Codex payloads, nor `turn_id` from Claude's.
    assert!(
        codex(r#"{"hook_event_name":"Stop","prompt_id":"x"}"#)
            .turn
            .is_none()
    );
    let claude = parse_hook(Claude, br#"{"hook_event_name":"Stop","turn_id":"x"}"#).unwrap();
    assert!(claude.turn.is_none());
}

#[test]
fn codex_permission_and_question_are_distinct_attention() {
    use klauvie_domain::{AttentionKind, EventKind};
    let permission = normalized(codex(
        r#"{"hook_event_name":"PermissionRequest","tool_name":"Bash"}"#,
    ));
    assert_eq!(
        permission.kind,
        EventKind::Attention(AttentionKind::Permission)
    );
    let question = codex(r#"{"hook_event_name":"PreToolUse","tool_name":"request_user_input"}"#);
    assert_eq!(question.kind, HookKind::PreToolUse(Tool::RequestUserInput));
    assert_eq!(
        normalized(question).kind,
        EventKind::Attention(AttentionKind::Question)
    );
    // The asynchronous variant that the Codex desktop extension actually calls.
    let asynchronous =
        codex(r#"{"hook_event_name":"PreToolUse","tool_name":"request_user_input_async"}"#);
    assert_eq!(
        normalized(asynchronous).kind,
        EventKind::Attention(AttentionKind::Question)
    );
    // The permission request for the question tool adds no second attention.
    let companion = normalized(codex(
        r#"{"hook_event_name":"PermissionRequest","tool_name":"request_user_input"}"#,
    ));
    assert!(matches!(companion.kind, EventKind::Activity(_)));
    let after = normalized(codex(
        r#"{"hook_event_name":"PostToolUse","tool_name":"request_user_input"}"#,
    ));
    assert!(matches!(after.kind, EventKind::Activity(_)));
}

#[test]
fn subagent_events_name_their_agent_and_never_look_like_the_main_session_ending() {
    use klauvie_domain::{Activity, ActivityCategory, EventKind};
    for provider in [Claude, Codex] {
        for (name, expected) in [
            (
                "SubagentStart",
                EventKind::Activity(Activity {
                    category: ActivityCategory::ToolActivity,
                    tool_name: None,
                }),
            ),
            ("SubagentStop", EventKind::Stop),
        ] {
            let body = format!(
                r#"{{"hook_event_name":"{name}","session_id":"s","turn_id":"t","agent_id":"a","agent_type":"Explore","last_assistant_message":"SYNTHETIC_CONTENT_MARKER","agent_transcript_path":"C:/SYNTHETIC_CONTENT_MARKER"}}"#
            );
            let event = parse_hook(provider, body.as_bytes()).unwrap();
            let encoded = klauvie_adapters::encode_observation(&event).unwrap();
            assert!(!String::from_utf8_lossy(&encoded).contains("SYNTHETIC_CONTENT_MARKER"));
            let decoded = klauvie_adapters::decode_observation(&encoded).unwrap();
            let event = normalized(decoded);
            assert_eq!(event.kind, expected, "{provider:?} {name}");
            let within = event.agents.within.expect("the agent is named");
            assert_eq!(within.id.as_str(), "a");
            assert_eq!(
                within.name.as_ref().map(|name| name.as_str()),
                Some("Explore")
            );
            // Without an agent the event says nothing, least of all that the turn ended.
            let anonymous = parse_hook(
                provider,
                format!(r#"{{"hook_event_name":"{name}","session_id":"s"}}"#).as_bytes(),
            )
            .unwrap();
            assert_eq!(normalized(anonymous).kind, EventKind::Unknown);
        }
        let interrupt = parse_hook(
            provider,
            br#"{"hook_event_name":"Interrupt","session_id":"s","source":"user","reason":"stop"}"#,
        )
        .unwrap();
        assert_eq!(normalized(interrupt).kind, EventKind::Interrupted);
        // An interrupt that names an agent is not the main turn's: it says nothing.
        let inside = parse_hook(
            provider,
            br#"{"hook_event_name":"Interrupt","session_id":"s","agent_id":"a"}"#,
        )
        .unwrap();
        assert_eq!(normalized(inside).kind, EventKind::Unknown);
    }
    for invalid in [
        br#"{"provider":"Claude","kind":{"PreToolUse":"RequestUserInput"}}"#.as_slice(),
        br#"{"provider":"Codex","kind":{"PermissionRequest":"AskUserQuestion"}}"#,
    ] {
        assert_eq!(
            klauvie_adapters::decode_observation(invalid),
            Err(ParseError::InvalidPayload)
        );
    }
}

#[test]
fn claude_stop_reports_running_subagents_without_their_text() {
    let event = parse_hook(
        Claude,
        include_bytes!("fixtures/claude-stop-background.json"),
    )
    .unwrap();
    assert_eq!(event.kind, HookKind::Stop);
    let background = event.agents.background.as_ref().unwrap();
    assert_eq!(background.len(), 1);
    assert_eq!(background[0].id.as_str(), "task-agent-1");
    assert_eq!(background[0].name.as_ref().unwrap().as_str(), "Explore");
    assert_eq!(event.agents.within, None);
    assert!(!format!("{event:?}").contains("SYNTHETIC_CONTENT_MARKER"));
    let encoded = klauvie_adapters::encode_observation(&event).unwrap();
    assert!(
        !String::from_utf8(encoded.clone())
            .unwrap()
            .contains("SYNTHETIC_CONTENT_MARKER")
    );
    assert_eq!(klauvie_adapters::decode_observation(&encoded), Ok(event));
}

/// The closing message is only looked at when Claude's main turn pauses with work in flight, and
/// nothing but the answer to "does it ask something" leaves the hook program.
#[test]
fn a_pausing_stop_tells_only_whether_its_message_asks_something() {
    let stop = |provider, extra: &str, message: &str| {
        let json = format!(
            r#"{{"hook_event_name":"Stop","session_id":"s","last_assistant_message":{message}{extra}}}"#
        );
        parse_hook(provider, json.as_bytes()).unwrap()
    };
    let running = r#","background_tasks":[{"id":"b1","type":"shell","status":"running"}]"#;
    let question = r#""SYNTHETIC_CONTENT_MARKER: hangisini yapayım?""#;

    let asking = stop(Claude, running, question);
    assert!(asking.asks_in_text);
    assert!(!format!("{asking:?}").contains("SYNTHETIC_CONTENT_MARKER"));
    let encoded = klauvie_adapters::encode_observation(&asking).unwrap();
    let text = String::from_utf8(encoded.clone()).unwrap();
    assert!(text.contains(r#""asks_in_text":true"#));
    assert!(!text.contains("SYNTHETIC_CONTENT_MARKER"));
    assert_eq!(klauvie_adapters::decode_observation(&encoded), Ok(asking));

    let telling = stop(Claude, running, r#""Testler sürüyor.""#);
    assert!(!telling.asks_in_text);
    // An event that asks nothing encodes as before, and one from an older hook still reads.
    let encoded = klauvie_adapters::encode_observation(&telling).unwrap();
    assert!(
        !String::from_utf8(encoded.clone())
            .unwrap()
            .contains("asks_in_text")
    );
    assert_eq!(klauvie_adapters::decode_observation(&encoded), Ok(telling));

    let inside_agent = format!(r#"{running},"agent_id":"a1","agent_type":"Explore""#);
    for (provider, extra) in [
        (Claude, ""),
        (Claude, r#","background_tasks":[]"#),
        (Claude, r#","background_tasks":7"#),
        (Claude, inside_agent.as_str()),
        (Codex, running),
    ] {
        assert!(!stop(provider, extra, question).asks_in_text, "{extra}");
    }
    // Another shape loses only this answer, never the event.
    assert!(!stop(Claude, running, r#"["Hangisi?"]"#).asks_in_text);
}

#[test]
fn stops_without_a_task_registry_report_unknown_coverage() {
    let claude = parse_hook(Claude, br#"{"hook_event_name":"Stop","session_id":"s"}"#).unwrap();
    assert_eq!(claude.agents.background, None);
    let empty = parse_hook(
        Claude,
        br#"{"hook_event_name":"Stop","session_id":"s","background_tasks":[],"session_crons":[{"id":"c"}]}"#,
    )
    .unwrap();
    assert_eq!(empty.agents.background, Some(Vec::new()));
    // Codex documents no in-flight list; a field of that name is not read.
    let codex = parse_hook(
        Codex,
        br#"{"hook_event_name":"Stop","session_id":"s","background_tasks":[]}"#,
    )
    .unwrap();
    assert_eq!(codex.agents.background, None);
    // An unexpected shape loses only the field, never the event.
    let odd = parse_hook(
        Claude,
        br#"{"hook_event_name":"Stop","session_id":"s","background_tasks":{"x":1},"agent_id":7}"#,
    )
    .unwrap();
    assert_eq!(odd.kind, HookKind::Stop);
    assert_eq!((&odd.agents.within, &odd.agents.background), (&None, &None));
    assert_eq!(odd.agents.tasks, TaskReport::Unreadable);
}

#[test]
fn a_stop_names_its_background_commands_by_id_and_kind_only() {
    let event = parse_hook(
        Claude,
        br#"{"hook_event_name":"Stop","session_id":"s","background_tasks":[{"id":"b1","type":"shell","status":"running","description":"SECRET_TEXT","command":"SECRET_TEXT"},{"id":"m1","type":"monitor","status":"running"}]}"#,
    )
    .unwrap();
    let task = |id, kind| BackgroundTask {
        id: AgentId::new(id).unwrap(),
        kind,
    };
    assert_eq!(event.agents.background, Some(Vec::new()));
    assert_eq!(
        event.agents.tasks,
        TaskReport::InFlight(vec![
            task("b1", TaskKind::Shell),
            task("m1", TaskKind::Other)
        ])
    );
    let encoded = klauvie_adapters::encode_observation(&event).unwrap();
    assert!(!String::from_utf8_lossy(&encoded).contains("SECRET_TEXT"));
    assert_eq!(klauvie_adapters::decode_observation(&encoded), Ok(event));

    // The other two answers survive the pipe too: "cannot read it" must not become "nothing runs".
    for (tasks, expected) in [
        (r#","background_tasks":[7]"#, TaskReport::Unreadable),
        ("", TaskReport::NotReported),
    ] {
        let payload = format!(r#"{{"hook_event_name":"Stop","session_id":"s"{tasks}}}"#);
        let event = parse_hook(Claude, payload.as_bytes()).unwrap();
        assert_eq!(event.agents.tasks, expected);
        let encoded = klauvie_adapters::encode_observation(&event).unwrap();
        assert_eq!(klauvie_adapters::decode_observation(&encoded), Ok(event));
    }
}

#[test]
fn the_wire_rejects_invalid_or_oversized_task_lists() {
    let many: Vec<_> = (0..=MAX_BACKGROUND_TASKS)
        .map(|i| format!(r#"{{"id":"b{i}","kind":"Shell"}}"#))
        .collect();
    for tasks in [
        r#"{"InFlight":[{"id":" ","kind":"Shell"}]}"#.to_owned(),
        r#"{"InFlight":[{"id":"b1","kind":"Agent"}]}"#.to_owned(),
        r#"{"InFlight":[{"id":"b1","kind":"Shell","command":"x"}]}"#.to_owned(),
        r#""Finished""#.to_owned(),
        format!(r#"{{"InFlight":[{}]}}"#, many.join(",")),
    ] {
        let message = format!(
            r#"{{"provider":"Claude","session_id":"s","workspace":null,"configuration":null,"kind":"Stop","tasks":{tasks}}}"#
        );
        assert!(
            klauvie_adapters::decode_observation(message.as_bytes()).is_err(),
            "{tasks}"
        );
    }
}

#[test]
fn hooks_inside_a_subagent_name_it_and_reach_the_wire() {
    let event = parse_hook(
        Claude,
        br#"{"hook_event_name":"PostToolUse","session_id":"s","tool_name":"Write","agent_id":"agent-7","agent_type":"code-reviewer"}"#,
    )
    .unwrap();
    let within = event.agents.within.as_ref().unwrap();
    assert_eq!(within.id.as_str(), "agent-7");
    assert_eq!(within.name.as_ref().unwrap().as_str(), "code-reviewer");
    let encoded = klauvie_adapters::encode_observation(&event).unwrap();
    assert_eq!(klauvie_adapters::decode_observation(&encoded), Ok(event));
}

#[test]
fn the_wire_rejects_invalid_or_oversized_agent_lists() {
    let too_many: Vec<String> = (0..9)
        .map(|i| format!(r#"{{"id":"a{i}","kind":"Subagent"}}"#))
        .collect();
    for invalid in [
        r#"{"provider":"Claude","session_id":"s","workspace":null,"configuration":null,"kind":"Stop","agent":{"id":" ","kind":"Subagent"}}"#.to_owned(),
        r#"{"provider":"Claude","session_id":"s","workspace":null,"configuration":null,"kind":"Stop","agent":{"id":"a","kind":"Subagent","name":"bad;name"}}"#.to_owned(),
        r#"{"provider":"Claude","session_id":"s","workspace":null,"configuration":null,"kind":"Stop","agent":{"id":"a","kind":"Shell"}}"#.to_owned(),
        format!(
            r#"{{"provider":"Claude","session_id":"s","workspace":null,"configuration":null,"kind":"Stop","background":[{}]}}"#,
            too_many.join(",")
        ),
    ] {
        assert_eq!(
            klauvie_adapters::decode_observation(invalid.as_bytes()),
            Err(ParseError::InvalidPayload),
            "{invalid}"
        );
    }
}

#[test]
fn a_codex_stop_inside_a_subagent_is_never_the_main_finish() {
    // Codex subagent hooks carry the parent session id, so only `agent_id` tells them apart.
    let event = parse_hook(
        Codex,
        br#"{"hook_event_name":"Stop","session_id":"parent","turn_id":"t","agent_id":"worker-1","agent_type":"explorer"}"#,
    )
    .unwrap();
    assert_eq!(event.session_id.as_ref().unwrap().as_str(), "parent");
    assert_eq!(
        event.agents.within.as_ref().unwrap().id.as_str(),
        "worker-1"
    );
    // Codex reports no task registry, so coverage stays unknown rather than "nothing running".
    assert_eq!(event.agents.background, None);
}
