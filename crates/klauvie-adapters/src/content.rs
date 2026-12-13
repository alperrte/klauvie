//! Reads the documented question and permission fields of `tool_input` and nothing else.
//!
//! Claude `AskUserQuestion`: `questions[]` with `question`, `header`, `multiSelect` and
//! `options[]` of `label` and `description`. Codex `request_user_input`: `questions[]` with `id`,
//! `header`, `question` and `options[]` of `label` and `description`; it has no multi-select field.
//! The VS Code panel's `request_user_input_async` (seen in real Codex sessions) sends
//! `questions[]` with `title`, an optional `question` and `options[]` of plain strings: `title` is
//! the question when no `question` is given, otherwise its short heading, and an option string is
//! its label (there are no descriptions). Both shapes are read; nothing else is guessed.
//! Claude `PermissionRequest`: `tool_name` and `tool_input`, of which only `file_path` (reduced to
//! its file name), the program of a Bash `command` and the Bash `description` are read.

use klauvie_domain::{
    AttentionContent, Provider,
    content::{
        self, ContentText, MAX_DETAIL_BYTES, MAX_HEADER_BYTES, MAX_LABEL_BYTES,
        MAX_OPTION_DESCRIPTION_BYTES, MAX_QUESTION_BYTES, MAX_QUESTIONS, MAX_TARGET_BYTES,
        MAX_TOOL_BYTES, PermissionOperation, PermissionSummary, Question, QuestionOption,
        QuestionSet,
    },
};
use serde::Deserialize;
use serde_json::Value;

use crate::{HookKind, Tool};

/// Codex may pass tool arguments as a JSON string. Larger strings are not parsed.
const MAX_ARGUMENT_STRING_BYTES: usize = 64 * 1024;

#[derive(Deserialize)]
struct ToolInput {
    tool_input: Option<Value>,
}

/// Content for the attention this hook raises, or `None` to keep the generic notification text.
/// A second, separate parse keeps a malformed `tool_input` from affecting the event itself.
pub(crate) fn extract(
    provider: Provider,
    kind: HookKind,
    tool_name: Option<&str>,
    json: &[u8],
) -> Option<AttentionContent> {
    let wanted = matches!(
        (provider, kind),
        (
            Provider::Claude,
            HookKind::PreToolUse(Tool::AskUserQuestion)
        ) | (
            Provider::Codex,
            HookKind::PreToolUse(Tool::RequestUserInput)
        ) | (Provider::Claude, HookKind::PermissionRequest(_))
    );
    if !wanted {
        return None;
    }
    let input = serde_json::from_slice::<ToolInput>(json).ok()?.tool_input?;
    let input = match input {
        Value::String(text) if text.len() <= MAX_ARGUMENT_STRING_BYTES => {
            serde_json::from_str(&text).ok()?
        }
        other => other,
    };
    match (provider, kind) {
        (Provider::Claude, HookKind::PermissionRequest(Tool::AskUserQuestion)) => None,
        (Provider::Claude, HookKind::PermissionRequest(tool)) => {
            permission(tool, tool_name?, &input).map(AttentionContent::Permission)
        }
        (Provider::Claude, _) => questions(&input, false).map(AttentionContent::Questions),
        (Provider::Codex, _) => questions(&input, true).map(AttentionContent::Questions),
    }
}

fn questions(input: &Value, codex: bool) -> Option<QuestionSet> {
    let items = input.get("questions")?.as_array()?;
    let mut truncated = items.len() > MAX_QUESTIONS;
    let mut questions = Vec::new();
    for item in items.iter().take(MAX_QUESTIONS) {
        // `question` is the text. Only Codex's async tool may lack it: then `title` is the text,
        // and with it `title` is just a heading.
        let (text_key, heading_key) = match (codex, string(item, "question").is_some()) {
            (true, false) => ("title", "header"),
            (true, true) => ("question", "title"),
            (false, _) => ("question", "header"),
        };
        let Some((text, short)) = text_field(item, text_key, MAX_QUESTION_BYTES) else {
            truncated = true;
            continue;
        };
        truncated |= short;
        let heading = text_field(item, heading_key, MAX_HEADER_BYTES)
            .or_else(|| text_field(item, "header", MAX_HEADER_BYTES));
        let header = heading.map(|(header, short)| {
            truncated |= short;
            header
        });
        let mut options = Vec::new();
        for option in item
            .get("options")
            .and_then(Value::as_array)
            .map_or(&[][..], Vec::as_slice)
        {
            // The async tool lists options as plain strings.
            let label = match (option.as_str(), codex) {
                (Some(label), true) => ContentText::bounded(label, MAX_LABEL_BYTES),
                _ => text_field(option, "label", MAX_LABEL_BYTES),
            };
            let Some((label, short)) = label else {
                truncated = true;
                continue;
            };
            truncated |= short;
            let description = text_field(option, "description", MAX_OPTION_DESCRIPTION_BYTES).map(
                |(description, short)| {
                    truncated |= short;
                    description
                },
            );
            options.push(QuestionOption { label, description });
        }
        let multi_select = if codex {
            None
        } else {
            item.get("multiSelect").and_then(Value::as_bool)
        };
        let (question, dropped) = Question::new(header, text, options, multi_select);
        truncated |= dropped;
        questions.push(question);
    }
    QuestionSet::new(questions, truncated)
}

fn permission(tool: Tool, name: &str, input: &Value) -> Option<PermissionSummary> {
    let tool_name = ContentText::identifier(name, MAX_TOOL_BYTES)?;
    let operation = match tool {
        Tool::Bash => PermissionOperation::Command,
        Tool::Edit | Tool::Write | Tool::ApplyPatch => PermissionOperation::FileEdit,
        Tool::Read => PermissionOperation::FileRead,
        Tool::Glob | Tool::Grep => PermissionOperation::Search,
        Tool::AskUserQuestion | Tool::RequestUserInput | Tool::Other => PermissionOperation::Other,
    };
    let mut truncated = false;
    let mut bounded = |raw: &str, max| {
        ContentText::bounded(raw, max).map(|(text, short)| {
            truncated |= short;
            text
        })
    };
    let (target, program, detail) = match operation {
        PermissionOperation::FileEdit | PermissionOperation::FileRead => {
            let target = string(input, "file_path")
                .and_then(content::file_name)
                .and_then(|name| bounded(name, MAX_TARGET_BYTES));
            (target, None, None)
        }
        PermissionOperation::Command => (
            None,
            string(input, "command").and_then(content::command_program),
            string(input, "description").and_then(|text| bounded(text, MAX_DETAIL_BYTES)),
        ),
        PermissionOperation::Search | PermissionOperation::Other => (None, None, None),
    };
    Some(PermissionSummary {
        tool: tool_name,
        operation,
        target,
        program,
        detail,
        truncated,
    })
}

fn string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key)?.as_str()
}

fn text_field(value: &Value, key: &str, max: usize) -> Option<(ContentText, bool)> {
    ContentText::bounded(string(value, key)?, max)
}
