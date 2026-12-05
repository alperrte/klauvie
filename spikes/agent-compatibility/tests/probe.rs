use std::{
    io::Write,
    process::{Command, Output, Stdio},
};

use agent_compatibility::{Event, EventType, InvalidPayload, Provider, normalize};
use serde_json::{Value, json};

const CLAUDE: &[u8] = include_bytes!("fixtures/claude-permission.json");
const CODEX: &[u8] = include_bytes!("fixtures/codex-stop.json");

fn run_probe(args: &[&str], payload: &[u8]) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_agent-compatibility"))
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(payload).unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn normalizes_claude_permission_request() {
    assert_eq!(
        normalize(Provider::Claude, CLAUDE).unwrap(),
        Event {
            provider: Provider::Claude,
            event_type: EventType::PermissionRequest,
            session_id: Some("11111111-1111-4111-8111-111111111111".into()),
            cwd: Some(r"C:\Scratch\Probe".into()),
        }
    );
}

#[test]
fn normalizes_codex_stop() {
    assert_eq!(
        normalize(Provider::Codex, CODEX).unwrap(),
        Event {
            provider: Provider::Codex,
            event_type: EventType::Stop,
            session_id: Some("22222222-2222-4222-8222-222222222222".into()),
            cwd: Some(r"C:\Scratch\Probe".into()),
        }
    );
}

#[test]
fn accepts_missing_and_null_metadata() {
    for payload in [
        br#"{"hook_event_name":"SessionStart"}"#.as_slice(),
        br#"{"hook_event_name":"SessionStart","session_id":null,"cwd":null}"#,
    ] {
        let event = normalize(Provider::Codex, payload).unwrap();
        assert_eq!(event.event_type, EventType::SessionStart);
        assert_eq!(event.session_id, None);
        assert_eq!(event.cwd, None);
    }
}

#[test]
fn rejects_invalid_json_and_wrong_payload_shapes() {
    for payload in [
        br#"{"hook_event_name":"Stop""#.as_slice(),
        br#"["Stop",null,null,null]"#,
        br#"{"session_id":"synthetic"}"#,
        br#"{"hook_event_name":"Stop","cwd":42}"#,
        br#"{"hook_event_name":"Stop"} {}"#,
    ] {
        assert_eq!(normalize(Provider::Codex, payload), Err(InvalidPayload));
    }
}

#[test]
fn maps_unknown_event_names_to_a_fixed_value() {
    let payload = br#"{"hook_event_name":"synthetic-private-event-name"}"#;
    let output = run_probe(&["claude", "--preview"], payload);
    assert!(output.status.success());
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stdout).unwrap(),
        json!({"provider":"claude","event_type":"unknown","session_id":null,"cwd":null})
    );
}

#[test]
fn distinguishes_sessions_from_one_provider_in_the_same_directory() {
    let first = normalize(Provider::Claude, CLAUDE).unwrap();
    let second = normalize(
        Provider::Claude,
        br#"{"hook_event_name":"PermissionRequest","session_id":"second-session","cwd":"C:\\Scratch\\Probe"}"#,
    )
    .unwrap();
    assert_eq!(first.provider, second.provider);
    assert_eq!(first.cwd, second.cwd);
    assert_eq!(
        first.session_key(),
        Some((Provider::Claude, "11111111-1111-4111-8111-111111111111"))
    );
    assert_eq!(
        second.session_key(),
        Some((Provider::Claude, "second-session"))
    );
}

#[test]
fn session_key_requires_an_id_and_includes_the_provider() {
    let payload = br#"{"hook_event_name":"Stop","session_id":"same-id"}"#;
    let claude = normalize(Provider::Claude, payload).unwrap();
    let codex = normalize(Provider::Codex, payload).unwrap();
    let unidentified = normalize(
        Provider::Codex,
        br#"{"hook_event_name":"Stop","cwd":"same-project"}"#,
    )
    .unwrap();
    assert_ne!(claude.session_key(), codex.session_key());
    assert_eq!(unidentified.session_key(), None);
}

#[test]
fn preview_prints_only_allowlisted_metadata() {
    for (provider, event_type, session_id, payload) in [
        ("claude", "permission_request", "11111111-1111-4111-8111-111111111111", CLAUDE),
        ("codex", "stop", "22222222-2222-4222-8222-222222222222", CODEX),
        (
            "codex",
            "user_prompt_submit",
            "synthetic",
            br#"{"hook_event_name":"UserPromptSubmit","session_id":"synthetic","cwd":"C:\\Scratch\\Probe","prompt":"synthetic-private-prompt","tool_response":"synthetic-private-output"}"#,
        ),
    ] {
        let output = run_probe(&[provider, "--preview"], payload);
        assert!(output.status.success());
        assert!(output.stderr.is_empty());
        assert_eq!(
            serde_json::from_slice::<Value>(&output.stdout).unwrap(),
            json!({
                "provider": provider,
                "event_type": event_type,
                "session_id": session_id,
                "cwd": r"C:\Scratch\Probe",
            })
        );
    }
}

#[test]
fn normalizes_documented_activity_and_attention_signals() {
    for (provider, fields, expected) in [
        (
            Provider::Claude,
            r#""hook_event_name":"UserPromptSubmit""#,
            EventType::UserPromptSubmit,
        ),
        (
            Provider::Codex,
            r#""hook_event_name":"PreToolUse""#,
            EventType::PreToolUse,
        ),
        (
            Provider::Codex,
            r#""hook_event_name":"PostToolUse""#,
            EventType::PostToolUse,
        ),
        (
            Provider::Claude,
            r#""hook_event_name":"PostToolUseFailure""#,
            EventType::PostToolUseFailure,
        ),
        (
            Provider::Claude,
            r#""hook_event_name":"PreToolUse","tool_name":"AskUserQuestion""#,
            EventType::InputToolRequested,
        ),
        (
            Provider::Claude,
            r#""hook_event_name":"Elicitation""#,
            EventType::Elicitation,
        ),
        (
            Provider::Claude,
            r#""hook_event_name":"ElicitationResult""#,
            EventType::ElicitationResult,
        ),
        (
            Provider::Claude,
            r#""hook_event_name":"Notification","notification_type":"elicitation_dialog""#,
            EventType::InputPendingNotification,
        ),
        (
            Provider::Claude,
            r#""hook_event_name":"Notification","notification_type":"permission_prompt""#,
            EventType::PermissionNotification,
        ),
        (
            Provider::Codex,
            r#""hook_event_name":"PostModelRequest","status":"failed","error":"rate_limit""#,
            EventType::ModelRequestFailed,
        ),
        (
            Provider::Codex,
            r#""hook_event_name":"PostModelRequest","status":"completed""#,
            EventType::PostModelRequest,
        ),
        (
            Provider::Codex,
            r#""hook_event_name":"Elicitation""#,
            EventType::Unknown,
        ),
    ] {
        let input = format!("{{{fields}}}");
        assert_eq!(
            normalize(provider, input.as_bytes()).unwrap().event_type,
            expected
        );
    }
}

#[test]
fn drops_metadata_with_control_characters_or_blank_text() {
    let payload = br#"{"hook_event_name":"Stop","session_id":" ","cwd":"bad\u001bpath"}"#;
    let event = normalize(Provider::Codex, payload).unwrap();
    assert_eq!(event.session_id, None);
    assert_eq!(event.cwd, None);
}

#[test]
fn recognizes_only_the_structured_claude_rate_limit_signal() {
    let payload = br#"{"hook_event_name":"StopFailure","error":"rate_limit","error_details":"synthetic-private-error"}"#;
    let other_failure = br#"{"hook_event_name":"StopFailure","error":"server_error"}"#;
    for (provider, input, expected) in [
        (Provider::Claude, payload.as_slice(), EventType::RateLimited),
        (
            Provider::Claude,
            other_failure.as_slice(),
            EventType::StopFailure,
        ),
        (Provider::Codex, payload.as_slice(), EventType::Unknown),
    ] {
        assert_eq!(normalize(provider, input).unwrap().event_type, expected);
    }
}

#[test]
fn hook_mode_stays_silent_and_successful_even_for_malformed_input() {
    for (provider, payload) in [("claude", CLAUDE), ("codex", CODEX), ("codex", b"invalid")] {
        let output = run_probe(&[provider], payload);
        assert!(output.status.success());
        assert!(output.stdout.is_empty());
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn preview_reports_invalid_input_without_echoing_it() {
    let output = run_probe(
        &["codex", "--preview"],
        b"synthetic-private-malformed-input",
    );
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, b"Invalid hook JSON or payload.\n");
}

#[test]
fn preview_rejects_oversized_input() {
    let mut payload = vec![b' '; 1024 * 1024];
    payload.push(b'{');
    let output = run_probe(&["claude", "--preview"], &payload);
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(output.stderr, b"Hook input exceeds 1 MiB.\n");
}
