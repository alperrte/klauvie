use klauvie_adapters::{HookKind, MAX_HOOK_BYTES, Notification, ParseError, Tool, parse_hook};
use klauvie_domain::Provider::{Claude, Codex};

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
    assert!(!format!("{codex:?}").contains("synthetic-turn-id"));
}

#[test]
fn classifies_documented_event_names_per_provider() {
    for provider in [Claude, Codex] {
        for (event, kind) in [
            ("Stop", HookKind::Stop),
            ("UserPromptSubmit", HookKind::UserPromptSubmit),
            ("SessionStart", HookKind::SessionStart),
            ("SessionEnd", HookKind::SessionEnd),
            ("PermissionRequest", HookKind::PermissionRequest),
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
            HookKind::PreToolUse(Tool::Other),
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
