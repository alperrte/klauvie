use std::time::SystemTime;

use crate::{AgentState, ConfigurationId, SessionKey, SessionLifecycle, WorkspaceId};

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SessionMetadata {
    pub configuration: Option<ConfigurationId>,
    pub workspace: Option<WorkspaceId>,
}

/// The observed session state exposed to otherwise independent consumers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub key: SessionKey,
    pub metadata: SessionMetadata,
    pub lifecycle: SessionLifecycle,
    pub state: AgentState,
    /// Most recent local receipt time for a distinct associated event.
    pub last_seen_at: SystemTime,
    /// Local receipt time of the event that last changed the agent state.
    pub state_changed_at: Option<SystemTime>,
}
