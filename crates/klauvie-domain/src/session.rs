use std::time::SystemTime;

use crate::{
    Activity, AgentState, ConfigurationId, RunningAgent, SessionKey, SessionLifecycle, WorkspaceId,
};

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
    pub last_activity: Option<ActivityObservation>,
    /// Most recent local receipt time for a distinct associated event.
    pub last_seen_at: SystemTime,
    /// Local receipt time of the event that last changed the agent state.
    pub state_changed_at: Option<SystemTime>,
    /// Agent work the provider last reported as running beside the main turn. While it is not
    /// empty, a main-turn `Stop` is a pause and never "ready to review".
    pub agents: Vec<RunningAgent>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivityObservation {
    pub activity: Activity,
    pub received_at: SystemTime,
}
