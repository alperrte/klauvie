use std::time::SystemTime;

use crate::{
    AgentReport, Provider, ProviderEventId, SessionId, SessionKey, SessionMetadata, TurnId,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    Stop,
    Activity(Activity),
    Attention(AttentionKind),
    SessionStart,
    SessionEnd,
    SessionResume,
    PermissionRequest,
    UserInputRequested,
    RateLimited,
    /// An interrupt ended the main turn: the user stopped it, a permission was denied, or the
    /// conversation was rewound. It is not a finish, so it never notifies.
    Interrupted,
    /// The question tool of the main turn completed. It only completes once the user has answered,
    /// so the question of that turn no longer waits. It never notifies.
    QuestionAnswered,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivityCategory {
    FileRead,
    FileEdit,
    CommandExecution,
    Search,
    ToolActivity,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Activity {
    pub category: ActivityCategory,
    /// A static name chosen by the adapter from its allowlist.
    pub tool_name: Option<&'static str>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttentionKind {
    Question,
    Permission,
    Other,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventIdentity {
    Missing,
    Local(u64),
    /// The adapter has verified that the provider ID identifies a single event.
    TrustedProvider(ProviderEventId),
}

/// The input boundary for the core. It carries metadata and has no raw payload field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NormalizedEvent {
    pub provider: Provider,
    pub session_id: Option<SessionId>,
    pub metadata: SessionMetadata,
    pub kind: EventKind,
    pub identity: EventIdentity,
    /// Local receipt time. The caller supplies it for deterministic processing.
    pub received_at: SystemTime,
    /// Only set when the adapter has verified the provider clock information.
    pub trusted_occurred_at: Option<SystemTime>,
    /// Only set when the adapter has verified a monotonic order within the session.
    pub trusted_sequence: Option<u64>,
    /// The provider turn the event belongs to. It groups events and never orders them.
    pub turn: Option<TurnId>,
    /// Subagent and background-work facts the adapter could verify from the payload.
    pub agents: AgentReport,
    /// A main `Stop` whose message asks the user something in the chat, without the question tool.
    pub asks_in_text: bool,
}

impl NormalizedEvent {
    pub fn session_key(&self) -> Option<SessionKey> {
        Some(SessionKey {
            provider: self.provider,
            session_id: self.session_id.clone()?,
        })
    }
}
