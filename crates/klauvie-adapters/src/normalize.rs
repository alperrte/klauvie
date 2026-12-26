use std::time::SystemTime;

use klauvie_domain::{
    Activity, ActivityCategory as Category, AttentionKind, ConfigurationId, EventIdentity,
    EventKind, NormalizedEvent, SessionMetadata,
};

use crate::{HookEvent, HookKind, Notification, Tool};

pub fn normalize_observation(
    hook: HookEvent,
    configuration: Option<ConfigurationId>,
    received_at: SystemTime,
) -> NormalizedEvent {
    let kind = match hook.kind {
        HookKind::Stop => EventKind::Stop,
        HookKind::SessionStart => EventKind::SessionStart,
        HookKind::SessionEnd => EventKind::SessionEnd,
        HookKind::UserPromptSubmit => EventKind::Activity(Activity {
            category: Category::Other,
            tool_name: None,
        }),
        HookKind::PreToolUse(Tool::AskUserQuestion | Tool::RequestUserInput)
        | HookKind::Notification(Notification::ElicitationPending)
        | HookKind::Elicitation => EventKind::Attention(AttentionKind::Question),
        // Claude's `AskUserQuestion` also raises a permission request. The question is already
        // reported by its own `PreToolUse`, so this request adds no second attention.
        HookKind::PermissionRequest(tool @ (Tool::AskUserQuestion | Tool::RequestUserInput)) => {
            EventKind::Activity(tool_activity(tool))
        }
        // Claude completes the question tool only with the user's answer. Codex's `_async` tool
        // completes right after it asks, so its `PostToolUse` says nothing about an answer.
        HookKind::PostToolUse(Tool::AskUserQuestion) if hook.agents.within.is_none() => {
            EventKind::QuestionAnswered
        }
        HookKind::PermissionRequest(_) | HookKind::Notification(Notification::PermissionPrompt) => {
            EventKind::Attention(AttentionKind::Permission)
        }
        HookKind::PreToolUse(tool)
        | HookKind::PostToolUse(tool)
        | HookKind::PostToolUseFailure(tool) => EventKind::Activity(tool_activity(tool)),
        HookKind::StopFailure { rate_limited: true } => EventKind::RateLimited,
        // A subagent's start and stop name the agent, so they open and close that agent only:
        // the state machine treats an activity or a `Stop` from within an agent that way, and
        // neither is ever the end of the main turn. Without an agent they say nothing.
        HookKind::SubagentStart if hook.agents.within.is_some() => EventKind::Activity(Activity {
            category: Category::ToolActivity,
            tool_name: None,
        }),
        HookKind::SubagentStop if hook.agents.within.is_some() => EventKind::Stop,
        // Both providers fire `Interrupt` for the main turn only.
        HookKind::Interrupt if hook.agents.within.is_none() => EventKind::Interrupted,
        _ => EventKind::Unknown,
    };
    NormalizedEvent {
        provider: hook.provider,
        session_id: hook.session_id,
        metadata: SessionMetadata {
            configuration: configuration.or(hook.configuration),
            workspace: hook.workspace,
        },
        kind,
        identity: EventIdentity::Missing,
        received_at,
        trusted_occurred_at: None,
        trusted_sequence: None,
        turn: hook.turn,
        agents: hook.agents,
        asks_in_text: hook.asks_in_text,
    }
}

fn tool_activity(tool: Tool) -> Activity {
    let (category, name) = match tool {
        Tool::Read => (Category::FileRead, Some("Read")),
        Tool::Edit => (Category::FileEdit, Some("Edit")),
        Tool::Write => (Category::FileEdit, Some("Write")),
        Tool::ApplyPatch => (Category::FileEdit, Some("apply_patch")),
        Tool::Bash => (Category::CommandExecution, Some("Bash")),
        Tool::Glob => (Category::Search, Some("Glob")),
        Tool::Grep => (Category::Search, Some("Grep")),
        Tool::AskUserQuestion => (Category::ToolActivity, Some("AskUserQuestion")),
        Tool::RequestUserInput => (Category::ToolActivity, Some("request_user_input")),
        Tool::Other => (Category::ToolActivity, None),
    };
    Activity {
        category,
        tool_name: name,
    }
}
