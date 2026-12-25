//! Agent work that runs beside a session's main turn: subagents, workflows, teammates and cloud
//! sessions. A main-turn `Stop` while such work is in flight is a pause, not the end of the work.

use std::fmt;

use crate::TaskReport;

/// How many running agents one session keeps. A provider can report more; the rest are counted
/// as "more" in the interface and never invented.
pub const MAX_RUNNING_AGENTS: usize = 8;
/// The largest provider agent identifier Klauvie accepts, in UTF-8 bytes.
pub const MAX_AGENT_ID_BYTES: usize = 128;
/// The largest agent name Klauvie shows, in UTF-8 bytes.
pub const MAX_AGENT_NAME_BYTES: usize = 64;

/// An opaque provider agent or background-task identifier. Unique within its parent session.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AgentId(Box<str>);

impl AgentId {
    pub fn new(value: &str) -> Option<Self> {
        let valid = !value.trim().is_empty()
            && value.len() <= MAX_AGENT_ID_BYTES
            && value.chars().all(|c| !c.is_control());
        valid.then(|| Self(value.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

/// A provider-defined agent type or workflow name, such as `Explore` or `code-reviewer`. It is a
/// configuration name, never prompt text; anything outside a plain name alphabet is rejected.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct AgentName(Box<str>);

impl AgentName {
    pub fn new(value: &str) -> Option<Self> {
        let value = value.trim();
        let valid = !value.is_empty()
            && value.len() <= MAX_AGENT_NAME_BYTES
            && value
                .chars()
                .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | ':' | '/'));
        valid.then(|| Self(value.into()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for AgentName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AgentKind {
    Subagent,
    Workflow,
    Teammate,
    CloudSession,
}

/// One agent the provider reported as running for a session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunningAgent {
    pub id: AgentId,
    pub kind: AgentKind,
    pub name: Option<AgentName>,
}

/// What an event says about agent work and other background work. The default says nothing.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentReport {
    /// Set when the event fired inside a subagent rather than in the session's main turn.
    pub within: Option<RunningAgent>,
    /// The agent work the provider reported as still in flight. `None` means the provider did not
    /// report it, so coverage is unknown; `Some(empty)` is a verified "nothing in flight".
    pub background: Option<Vec<RunningAgent>>,
    /// The other background work of the same report.
    pub tasks: TaskReport,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agent_names_accept_plain_names_only() {
        assert!(AgentName::new("code-reviewer").is_some());
        assert!(AgentName::new("plugin:Explore").is_some());
        assert_eq!(AgentName::new("  Explore ").unwrap().as_str(), "Explore");
        assert!(AgentName::new("").is_none());
        assert!(AgentName::new("rm -rf; echo").is_none());
        assert!(AgentName::new("line\nbreak").is_none());
        assert!(AgentName::new(&"a".repeat(MAX_AGENT_NAME_BYTES + 1)).is_none());
    }

    #[test]
    fn agent_ids_are_bounded_and_free_of_control_characters() {
        assert!(AgentId::new("agent-abc123").is_some());
        assert!(AgentId::new(" ").is_none());
        assert!(AgentId::new("a\u{1b}b").is_none());
        assert!(AgentId::new(&"x".repeat(MAX_AGENT_ID_BYTES + 1)).is_none());
    }
}
