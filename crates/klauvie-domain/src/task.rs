//! Background work that is not an agent: shell commands, monitors and other provider tasks. A
//! main-turn `Stop` while such work is in flight may be a progress message, not the end of the
//! work, so Klauvie only calls a session ready when it knows that nothing is waited for.

use std::time::SystemTime;

use crate::AgentId;

/// How many background tasks of one `Stop` Klauvie reads. A longer list is
/// [`TaskReport::Unreadable`], because a part of it could hide the task that matters.
pub const MAX_BACKGROUND_TASKS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TaskKind {
    /// Agent work that ran at the last main `Stop`. Kept only to notice that it ended since.
    Agent,
    /// A command in a background shell: a build, a test run or a development server. The provider
    /// does not say which.
    Shell,
    /// A monitor, an MCP task or a kind Klauvie does not know.
    Other,
}

/// One task the provider reported as in flight.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundTask {
    pub id: AgentId,
    pub kind: TaskKind,
}

/// What a main-turn `Stop` says about background tasks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum TaskReport {
    /// The provider sent no list. Codex never does, and Claude does not when it cannot reach its
    /// task registry.
    #[default]
    NotReported,
    /// There is a list that Klauvie cannot fully read, so nobody knows whether work goes on.
    Unreadable,
    /// The tasks still in flight. An empty list is a verified "nothing in flight".
    InFlight(Vec<BackgroundTask>),
}

/// A task that was in flight at the last main `Stop` of a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningTask {
    pub id: AgentId,
    pub kind: TaskKind,
    /// Local receipt time of the first `Stop` that reported it.
    pub since: SystemTime,
    /// It outlived the work it was started for, like a development server, so the session no
    /// longer waits for it.
    pub independent: bool,
}

impl RunningTask {
    /// Whether the session's work may still depend on this task. Agents are tracked on their own.
    pub fn is_awaited(&self) -> bool {
        self.kind != TaskKind::Agent && !self.independent
    }
}
