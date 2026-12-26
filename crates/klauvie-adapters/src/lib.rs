#![forbid(unsafe_code)]

use klauvie_domain::{
    AgentReport, AttentionContent, ConfigurationId, Provider, SessionId, TurnId, WorkspaceId,
};
use serde::{Deserialize, Serialize};

mod agents;
mod app_server;
mod claude_control;
mod content;
mod normalize;
mod question;
mod status;
mod wire;
pub use app_server::{
    Call, CodexLimit, CodexThread, Incoming, MAX_REPLY_BYTES, Reply, parse_incoming,
};
pub use claude_control::{
    ClaudeLimit, ClaudeUsage, ControlCall, ControlIncoming, parse_control, usage_fetched_at,
};
pub use normalize::normalize_observation;
pub use status::{
    MAX_STATUS_BYTES, StatusLimit, StatusReport, decode_previous_command, decode_status,
    encode_previous_command, encode_status, parse_status_line,
};
pub use wire::{decode_observation, encode_observation};

pub const MAX_HOOK_BYTES: usize = 1024 * 1024;
/// The largest observation the hook forwards. It must fit one local IPC message.
pub const MAX_OBSERVATION_BYTES: usize = 4096;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Tool {
    Read,
    Edit,
    Write,
    ApplyPatch,
    Bash,
    Glob,
    Grep,
    AskUserQuestion,
    /// Codex `request_user_input`: the model asks the user a question.
    RequestUserInput,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum Notification {
    PermissionPrompt,
    ElicitationPending,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
pub enum HookKind {
    Stop,
    UserPromptSubmit,
    PreToolUse(Tool),
    PostToolUse(Tool),
    PostToolUseFailure(Tool),
    PermissionRequest(Tool),
    Notification(Notification),
    Elicitation,
    ElicitationResult,
    SessionStart,
    SessionEnd,
    StopFailure {
        rate_limited: bool,
    },
    PostModelRequest,
    /// An interrupt ended the main turn. Claude and Codex fire it in place of `Stop`.
    Interrupt,
    /// A subagent began. Never a statement about the main session.
    SubagentStart,
    /// A subagent ended. Never the end of the main turn.
    SubagentStop,
    Unknown,
}

/// Allowlisted identifiers and classifications. No prompt, raw tool arguments, or result is
/// retained; `content` holds only the sanitized, bounded question or permission summary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HookEvent {
    pub provider: Provider,
    pub session_id: Option<SessionId>,
    pub workspace: Option<WorkspaceId>,
    pub configuration: Option<ConfigurationId>,
    /// Claude `prompt_id` or Codex `turn_id`: an opaque turn identifier, never prompt content.
    pub turn: Option<TurnId>,
    pub kind: HookKind,
    /// The question or permission the provider shows, when its documented fields were readable.
    pub content: Option<AttentionContent>,
    /// Allowlisted subagent facts: ids, kinds and type names only, never descriptions or prompts.
    pub agents: AgentReport,
    /// Claude ended its main turn with a question in the chat while other work goes on. Only this
    /// yes or no is taken from the message.
    pub asks_in_text: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError {
    Oversized,
    InvalidPayload,
}

#[derive(Deserialize)]
struct Payload {
    hook_event_name: String,
    session_id: Option<String>,
    cwd: Option<String>,
    tool_name: Option<String>,
    prompt_id: Option<String>,
    turn_id: Option<String>,
    notification_type: Option<String>,
    error: Option<String>,
    // Read as raw values so a field with an unexpected shape loses only itself, not the event.
    agent_id: Option<serde_json::Value>,
    agent_type: Option<serde_json::Value>,
    background_tasks: Option<serde_json::Value>,
    last_assistant_message: Option<serde_json::Value>,
}

pub fn parse_hook(provider: Provider, json: &[u8]) -> Result<HookEvent, ParseError> {
    if json.len() > MAX_HOOK_BYTES {
        return Err(ParseError::Oversized);
    }
    if json.iter().find(|byte| !byte.is_ascii_whitespace()) != Some(&b'{') {
        return Err(ParseError::InvalidPayload);
    }
    let payload: Payload = serde_json::from_slice(json).map_err(|_| ParseError::InvalidPayload)?;
    let tool = || match (provider, payload.tool_name.as_deref()) {
        (Provider::Claude, Some("Read")) => Tool::Read,
        (Provider::Claude, Some("Edit")) => Tool::Edit,
        (Provider::Claude, Some("Write")) => Tool::Write,
        (Provider::Claude, Some("Glob")) => Tool::Glob,
        (Provider::Claude, Some("Grep")) => Tool::Grep,
        (Provider::Claude, Some("AskUserQuestion")) => Tool::AskUserQuestion,
        (Provider::Codex, Some("apply_patch")) => Tool::ApplyPatch,
        // The desktop extension calls the asynchronous variant of the question tool.
        (Provider::Codex, Some("request_user_input" | "request_user_input_async")) => {
            Tool::RequestUserInput
        }
        (_, Some("Bash")) => Tool::Bash,
        _ => Tool::Other,
    };
    let kind = match (provider, payload.hook_event_name.as_str()) {
        (_, "Stop") => HookKind::Stop,
        (_, "UserPromptSubmit") => HookKind::UserPromptSubmit,
        (_, "PreToolUse") => HookKind::PreToolUse(tool()),
        (_, "PostToolUse") => HookKind::PostToolUse(tool()),
        (Provider::Claude, "PostToolUseFailure") => HookKind::PostToolUseFailure(tool()),
        (_, "PermissionRequest") => HookKind::PermissionRequest(tool()),
        (_, "SessionStart") => HookKind::SessionStart,
        (_, "SessionEnd") => HookKind::SessionEnd,
        (Provider::Claude, "Notification") => {
            HookKind::Notification(match payload.notification_type.as_deref() {
                Some("permission_prompt") => Notification::PermissionPrompt,
                Some("elicitation_dialog" | "elicitation_url_dialog") => {
                    Notification::ElicitationPending
                }
                _ => Notification::Other,
            })
        }
        (Provider::Claude, "Elicitation") => HookKind::Elicitation,
        (Provider::Claude, "ElicitationResult") => HookKind::ElicitationResult,
        (Provider::Claude, "StopFailure") => HookKind::StopFailure {
            rate_limited: payload.error.as_deref() == Some("rate_limit"),
        },
        (Provider::Codex, "PostModelRequest") => HookKind::PostModelRequest,
        (_, "Interrupt") => HookKind::Interrupt,
        (_, "SubagentStart") => HookKind::SubagentStart,
        (_, "SubagentStop") => HookKind::SubagentStop,
        _ => HookKind::Unknown,
    };

    // Only Claude's main-turn `Stop` reports the session's in-flight work.
    let in_flight = payload
        .background_tasks
        .as_ref()
        .filter(|_| (provider, kind) == (Provider::Claude, HookKind::Stop));
    let within = agents::within(payload.agent_id.as_ref(), payload.agent_type.as_ref());
    // Without work in flight the turn is a finish that notifies anyway, so nobody looks. A
    // subagent talks to the main agent, not to the user.
    let pauses = within.is_none()
        && in_flight
            .and_then(serde_json::Value::as_array)
            .is_some_and(|tasks| !tasks.is_empty());

    Ok(HookEvent {
        provider,
        configuration: None,
        session_id: payload
            .session_id
            .as_deref()
            .and_then(|id| SessionId::new(id).ok()),
        workspace: payload
            .cwd
            .as_deref()
            .and_then(|cwd| WorkspaceId::new(cwd).ok()),
        // Claude's `prompt_id` and Codex's `turn_id` are opaque turn identifiers. A missing or
        // invalid value means no turn.
        turn: match provider {
            Provider::Claude => payload.prompt_id.as_deref(),
            Provider::Codex => payload.turn_id.as_deref(),
        }
        .and_then(|id| TurnId::new(id).ok()),
        content: content::extract(provider, kind, payload.tool_name.as_deref(), json),
        agents: AgentReport {
            within,
            background: agents::background(in_flight),
            tasks: agents::tasks(in_flight),
        },
        asks_in_text: pauses
            && payload
                .last_assistant_message
                .as_ref()
                .and_then(serde_json::Value::as_str)
                .is_some_and(question::asks),
        kind,
    })
}

pub fn configuration_from_argument(value: &str) -> Option<ConfigurationId> {
    if value.len() != 64
        || !value
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return None;
    }
    ConfigurationId::new(value).ok()
}
