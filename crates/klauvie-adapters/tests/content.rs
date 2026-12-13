//! Notification content read from the documented question and permission fields.
//!
//! The payloads follow the published tool schemas: Claude `AskUserQuestion` (`questions[]` with
//! `question`, `header`, `multiSelect`, `options[]` of `label` and `description`), Codex
//! `request_user_input` (`questions[]` with `id`, `header`, `question`, `options[]`), the VS Code
//! panel's `request_user_input_async` (`title`, optional `question`, string `options[]`) and the Claude
//! `PermissionRequest` `tool_input` of `Bash`, `Write` and `Read`.

use klauvie_adapters::{
    HookEvent, MAX_OBSERVATION_BYTES, decode_observation, encode_observation, parse_hook,
};
use klauvie_domain::{
    AttentionContent,
    Provider::{self, Claude, Codex},
    content::{
        MAX_OPTIONS, MAX_QUESTION_BYTES, MAX_QUESTIONS, PermissionOperation, PermissionSummary,
        QuestionSet, REDACTED,
    },
};

const MARKER: &str = "SYNTHETIC_CONTENT_MARKER";

fn parse(provider: Provider, json: &str) -> HookEvent {
    parse_hook(provider, json.as_bytes()).unwrap()
}

fn questions(event: &HookEvent) -> &QuestionSet {
    match &event.content {
        Some(AttentionContent::Questions(set)) => set,
        other => panic!("expected questions, got {other:?}"),
    }
}

fn permission(event: &HookEvent) -> &PermissionSummary {
    match &event.content {
        Some(AttentionContent::Permission(summary)) => summary,
        other => panic!("expected a permission summary, got {other:?}"),
    }
}

/// Encodes and decodes the event the way the hook and the app do.
fn through_the_wire(event: &HookEvent) -> HookEvent {
    let encoded = encode_observation(event).unwrap();
    assert!(encoded.len() <= MAX_OBSERVATION_BYTES);
    decode_observation(&encoded).unwrap()
}

#[test]
fn claude_question_keeps_text_options_and_multi_select_only() {
    let event = parse_hook(Claude, include_bytes!("fixtures/claude-question.json")).unwrap();
    let set = questions(&event);
    assert!(!set.truncated());
    let [question] = set.questions() else {
        panic!("one question")
    };
    assert_eq!(
        question.text().as_str(),
        "Which storage should the cache use?"
    );
    assert_eq!(question.header().map(|h| h.as_str()), Some("Storage"));
    assert_eq!(question.multi_select(), Some(false));
    let options: Vec<_> = question
        .options()
        .iter()
        .map(|option| {
            (
                option.label.as_str(),
                option.description.as_ref().map(|d| d.as_str()),
            )
        })
        .collect();
    assert_eq!(
        options,
        [
            ("SQLite", Some("One local file")),
            ("Memory", Some("Lost on restart"))
        ]
    );
    // Undocumented option fields and the transcript path are never read.
    assert!(!format!("{event:?}").contains(MARKER));
    assert_eq!(through_the_wire(&event), event);
}

#[test]
fn several_claude_questions_and_multi_select_survive_the_wire() {
    let event = parse(
        Claude,
        r#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"AskUserQuestion","tool_input":{"questions":[
            {"question":"Which features?","header":"Features","multiSelect":true,"options":[{"label":"Search","description":"Full text"},{"label":"Export"}]},
            {"question":"Ship today?","header":"Release","options":[{"label":"Yes"},{"label":"No"}]}
        ]}}"#,
    );
    let set = questions(&event);
    assert_eq!(set.questions().len(), 2);
    assert_eq!(set.questions()[0].multi_select(), Some(true));
    assert_eq!(set.questions()[0].options()[1].description, None);
    // A missing `multiSelect` stays unknown instead of being guessed.
    assert_eq!(set.questions()[1].multi_select(), None);
    assert_eq!(through_the_wire(&event), event);
}

#[test]
fn codex_request_user_input_reads_object_and_string_arguments() {
    let arguments = r#"{"questions":[{"id":"db","header":"Database","question":"Which database?","options":[{"label":"Postgres (Recommended)","description":"Managed"},{"label":"SQLite","description":"Embedded"}]}]}"#;
    let object = parse(
        Codex,
        &format!(
            r#"{{"hook_event_name":"PreToolUse","session_id":"s","turn_id":"t","tool_name":"request_user_input","tool_input":{arguments}}}"#
        ),
    );
    let string = parse(
        Codex,
        &format!(
            r#"{{"hook_event_name":"PreToolUse","session_id":"s","turn_id":"t","tool_name":"request_user_input_async","tool_input":{}}}"#,
            serde_json::to_string(arguments).unwrap()
        ),
    );
    for event in [&object, &string] {
        let [question] = questions(event).questions() else {
            panic!("one question")
        };
        assert_eq!(question.text().as_str(), "Which database?");
        assert_eq!(question.header().map(|h| h.as_str()), Some("Database"));
        assert_eq!(question.options().len(), 2);
        // Codex has no multi-select field, so none is claimed.
        assert_eq!(question.multi_select(), None);
        assert_eq!(&through_the_wire(event), event);
    }
    assert_eq!(object.content, string.content);
}

/// The shape the VS Code panel really sends for `request_user_input_async`, taken from the schema
/// of recorded Codex sessions (keys and value types only, the texts here are synthetic): `title`
/// instead of `question`, options as plain strings, no `id`, no descriptions.
#[test]
fn codex_async_title_and_string_options_are_read() {
    let arguments = r#"{"questions":[{"title":"Which database should we use?","options":["Postgres","SQLite"]}]}"#;
    let object = parse(
        Codex,
        &format!(
            r#"{{"hook_event_name":"PreToolUse","session_id":"s","turn_id":"t","tool_name":"request_user_input_async","tool_input":{arguments}}}"#
        ),
    );
    let string = parse(
        Codex,
        &format!(
            r#"{{"hook_event_name":"PreToolUse","session_id":"s","turn_id":"t","tool_name":"request_user_input_async","tool_input":{}}}"#,
            serde_json::to_string(arguments).unwrap()
        ),
    );
    for event in [&object, &string] {
        let [question] = questions(event).questions() else {
            panic!("one question")
        };
        assert_eq!(question.text().as_str(), "Which database should we use?");
        // `title` is the question here, not a second heading.
        assert_eq!(question.header(), None);
        let options: Vec<_> = question
            .options()
            .iter()
            .map(|o| (o.label.as_str(), o.description.is_some()))
            .collect();
        assert_eq!(options, [("Postgres", false), ("SQLite", false)]);
        // No multi-select field exists, so none is claimed.
        assert_eq!(question.multi_select(), None);
        assert_eq!(&through_the_wire(event), event);
    }
    assert_eq!(object.content, string.content);
}

#[test]
fn codex_async_with_both_title_and_question_keeps_title_as_heading() {
    let event = parse(
        Codex,
        r#"{"hook_event_name":"PreToolUse","session_id":"s","turn_id":"t","tool_name":"request_user_input_async","tool_input":{"questions":[{"title":"Database","options":["Postgres","SQLite"],"question":"Which database should we use?"}]}}"#,
    );
    let [question] = questions(&event).questions() else {
        panic!("one question")
    };
    assert_eq!(question.text().as_str(), "Which database should we use?");
    assert_eq!(question.header().map(|h| h.as_str()), Some("Database"));
    assert_eq!(question.options().len(), 2);
    assert_eq!(through_the_wire(&event), event);
}

#[test]
fn codex_async_keeps_several_questions_and_free_form_questions() {
    let event = parse(
        Codex,
        r#"{"hook_event_name":"PreToolUse","session_id":"s","turn_id":"t","tool_name":"request_user_input_async","tool_input":{"questions":[{"title":"Pick one","options":["A","B","C"]},{"title":"Anything else?"},{"options":["orphan"]}]}}"#,
    );
    let set = questions(&event);
    // The entry without any text is skipped and marked; the free-form one has no options.
    assert!(set.truncated());
    let texts: Vec<_> = set.questions().iter().map(|q| q.text().as_str()).collect();
    assert_eq!(texts, ["Pick one", "Anything else?"]);
    assert_eq!(set.questions()[0].options().len(), 3);
    assert!(set.questions()[1].options().is_empty());
    assert_eq!(through_the_wire(&event), event);
}

/// A string option is a Codex-only shape: Claude's `AskUserQuestion` still needs `label` objects,
/// and Claude's text never comes from `title`.
#[test]
fn claude_does_not_accept_the_codex_async_shape() {
    let event = parse(
        Claude,
        r#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"AskUserQuestion","tool_input":{"questions":[{"title":"Not a Claude field","options":["x"]}]}}"#,
    );
    assert_eq!(event.content, None);
    let event = parse(
        Claude,
        r#"{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Kept?","options":["plain","x"]}]}}"#,
    );
    let [question] = questions(&event).questions() else {
        panic!("one question")
    };
    assert!(question.options().is_empty());
}

#[test]
fn missing_or_malformed_input_falls_back_to_the_generic_notification() {
    for json in [
        r#"{"hook_event_name":"PreToolUse","tool_name":"AskUserQuestion"}"#,
        r#"{"hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","tool_input":42}"#,
        r#"{"hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","tool_input":"not json"}"#,
        r#"{"hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","tool_input":{"questions":"x"}}"#,
        r#"{"hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","tool_input":{"questions":[]}}"#,
        r#"{"hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"   "}]}}"#,
        r#"{"hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":7}]}}"#,
    ] {
        let event = parse(Claude, json);
        assert_eq!(event.content, None, "{json}");
    }
    // A question without text is skipped and marked, an option without a label likewise.
    let event = parse(
        Claude,
        r#"{"hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","tool_input":{"questions":[{"header":"x"},{"question":"Kept?","options":[{"description":"no label"},{"label":"Yes"}]}]}}"#,
    );
    let set = questions(&event);
    assert!(set.truncated());
    assert_eq!(set.questions().len(), 1);
    assert_eq!(set.questions()[0].options().len(), 1);
}

#[test]
fn oversized_questions_are_bounded_and_still_fit_one_message() {
    let long = "ş".repeat(2_000);
    let option = format!(r#"{{"label":"{long}","description":"{long}"}}"#);
    let options = vec![option; 8].join(",");
    let question = format!(r#"{{"question":"{long}","header":"{long}","options":[{options}]}}"#);
    let all = vec![question; 9].join(",");
    let json = format!(
        r#"{{"hook_event_name":"PreToolUse","session_id":"s","tool_name":"AskUserQuestion","tool_input":{{"questions":[{all}]}}}}"#
    );
    let event = parse(Claude, &json);
    let set = questions(&event);
    assert!(set.truncated());
    assert_eq!(set.questions().len(), MAX_QUESTIONS);
    for question in set.questions() {
        assert!(question.text().as_str().len() <= MAX_QUESTION_BYTES);
        assert!(question.text().as_str().ends_with('…'));
        assert_eq!(question.options().len(), MAX_OPTIONS);
    }
    // The hook shortens the content to fit the IPC message and says it did.
    let received = through_the_wire(&event);
    let set = questions(&received);
    assert!(set.truncated());
    assert!(!set.questions().is_empty());
    assert_eq!(received.kind, event.kind);
    assert_eq!(received.session_id, event.session_id);
}

#[test]
fn claude_permission_summary_never_keeps_the_command_or_file_content() {
    let bash = parse(
        Claude,
        &format!(
            r#"{{"hook_event_name":"PermissionRequest","session_id":"s","tool_name":"Bash","tool_input":{{"command":"API_TOKEN=abc123 git push origin {MARKER}","description":"Push the branch","timeout":60}}}}"#
        ),
    );
    let summary = permission(&bash);
    assert_eq!(summary.tool.as_str(), "Bash");
    assert_eq!(summary.operation, PermissionOperation::Command);
    assert_eq!(summary.program.as_ref().map(|p| p.as_str()), Some("git"));
    assert_eq!(
        summary.detail.as_ref().map(|d| d.as_str()),
        Some("Push the branch")
    );
    assert_eq!(summary.target, None);
    let wire = String::from_utf8(encode_observation(&bash).unwrap()).unwrap();
    for hidden in [MARKER, "abc123", "API_TOKEN", "origin"] {
        assert!(!format!("{bash:?}").contains(hidden), "{hidden}");
        assert!(!wire.contains(hidden), "{hidden}");
    }
    assert_eq!(through_the_wire(&bash), bash);

    let write = parse(
        Claude,
        &format!(
            r#"{{"hook_event_name":"PermissionRequest","tool_name":"Write","tool_input":{{"file_path":"C:\\Users\\someone\\private\\notes.md","content":"{MARKER}"}}}}"#
        ),
    );
    let summary = permission(&write);
    assert_eq!(summary.operation, PermissionOperation::FileEdit);
    assert_eq!(
        summary.target.as_ref().map(|t| t.as_str()),
        Some("notes.md")
    );
    for hidden in [MARKER, "someone", "private"] {
        assert!(!format!("{write:?}").contains(hidden), "{hidden}");
    }

    let read = parse(
        Claude,
        r#"{"hook_event_name":"PermissionRequest","tool_name":"Read","tool_input":{"file_path":"/home/someone/.env"}}"#,
    );
    assert_eq!(permission(&read).operation, PermissionOperation::FileRead);
    assert_eq!(
        permission(&read).target.as_ref().map(|t| t.as_str()),
        Some(".env")
    );

    // A description that carries a secret is hidden, not shown.
    let secret = parse(
        Claude,
        r#"{"hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"curl x","description":"Use password=hunter2hunter2 to log in"}}"#,
    );
    let detail = permission(&secret).detail.as_ref().unwrap().as_str();
    assert!(!detail.contains("hunter2"));
    assert!(detail.contains(REDACTED));
}

#[test]
fn unverified_or_closed_signals_carry_no_content() {
    for (provider, json) in [
        // Codex permission requests stay closed in production; nothing is read from them.
        (
            Codex,
            r#"{"hook_event_name":"PermissionRequest","tool_name":"Bash","tool_input":{"command":"git status","description":"Check"}}"#,
        ),
        // The permission request that accompanies a question adds no second content.
        (
            Claude,
            r#"{"hook_event_name":"PermissionRequest","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Q?"}]}}"#,
        ),
        (
            Claude,
            r#"{"hook_event_name":"Notification","notification_type":"permission_prompt","message":"Claude needs your permission"}"#,
        ),
        (
            Claude,
            r#"{"hook_event_name":"Elicitation","tool_input":{"questions":[{"question":"Q?"}]}}"#,
        ),
        (
            Claude,
            r#"{"hook_event_name":"PostToolUse","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Q?"}]}}"#,
        ),
        (
            Codex,
            r#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"ls"}}"#,
        ),
    ] {
        assert_eq!(parse(provider, json).content, None, "{json}");
    }
}

#[test]
fn received_content_is_validated_again_and_never_breaks_the_event() {
    let question = r#"{"Questions":{"questions":[{"header":null,"text":"Proceed?","options":[],"multi_select":null}],"truncated":false}}"#;
    let decode = |kind: &str, content: &str| {
        decode_observation(
            format!(r#"{{"provider":"Claude","session_id":"s","workspace":null,"configuration":null,"kind":{kind},"content":{content}}}"#)
                .as_bytes(),
        )
        .unwrap()
    };
    let asked = decode(r#"{"PreToolUse":"AskUserQuestion"}"#, question);
    assert_eq!(questions(&asked).questions()[0].text().as_str(), "Proceed?");
    // Content that does not belong to the event kind is dropped; the event is kept.
    assert_eq!(decode(r#""Stop""#, question).content, None);
    assert_eq!(
        decode(r#"{"PermissionRequest":"Bash"}"#, question).content,
        None
    );
    for broken in [
        r#""text""#,
        r#"{"Questions":{"questions":[],"truncated":false}}"#,
        r#"{"Questions":{"questions":[{"header":null,"text":"","options":[],"multi_select":null}],"truncated":false}}"#,
        r#"{"Questions":{"questions":[{"header":null,"text":"Q","options":[],"multi_select":null,"extra":1}],"truncated":false}}"#,
        r#"{"Permission":{"tool":"Bash; rm","operation":"Command","target":null,"program":null,"detail":null,"truncated":false}}"#,
    ] {
        let event = decode(r#"{"PreToolUse":"AskUserQuestion"}"#, broken);
        assert_eq!(event.content, None, "{broken}");
        assert_eq!(event.session_id.as_ref().map(|s| s.as_str()), Some("s"));
    }
    // Control and direction characters sent over the wire are cleaned on arrival.
    let dirty = r#"{"Questions":{"questions":[{"header":null,"text":"Pro\u202eceed\u0007?","options":[],"multi_select":null}],"truncated":false}}"#;
    let cleaned = decode(r#"{"PreToolUse":"AskUserQuestion"}"#, dirty);
    assert_eq!(
        questions(&cleaned).questions()[0].text().as_str(),
        "Proceed?"
    );
    // A Codex permission request never accepts content, even from the wire.
    let codex = decode_observation(
        br#"{"provider":"Codex","session_id":null,"workspace":null,"configuration":null,"kind":{"PermissionRequest":"Bash"},"content":{"Permission":{"tool":"Bash","operation":"Command","target":null,"program":"git","detail":null,"truncated":false}}}"#,
    )
    .unwrap();
    assert_eq!(codex.content, None);
}

#[test]
fn an_observation_without_content_encodes_as_before() {
    let event = parse(Claude, r#"{"hook_event_name":"Stop","session_id":"s"}"#);
    let encoded = String::from_utf8(encode_observation(&event).unwrap()).unwrap();
    assert!(!encoded.contains("content"));
}

#[test]
fn secrets_in_question_text_and_option_descriptions_are_hidden_through_the_wire() {
    let event = parse(
        Claude,
        r#"{"hook_event_name":"PreToolUse","tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Deploy with password=hunter2hunter2 now?","header":"Deploy","multiSelect":false,"options":[{"label":"Yes","description":"Uses token ghp_ABCDEFGHIJKLMNOPQRST"},{"label":"No","description":"Stop"}]}]}}"#,
    );
    for event in [&event, &through_the_wire(&event)] {
        let [question] = questions(event).questions() else {
            panic!("one question")
        };
        assert!(!question.text().as_str().contains("hunter2"));
        assert!(question.text().as_str().contains(REDACTED));
        let description = question.options()[0].description.as_ref().unwrap();
        assert!(!description.as_str().contains("ghp_"));
        assert!(description.as_str().contains(REDACTED));
    }
}
