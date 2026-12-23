#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Unknown,
    ActivityObserved,
    NeedsAttention(AttentionKind),
    ReadyToReview,
    /// The main turn was interrupted: it is neither working, waiting nor finished. Agents it
    /// started may still run; they stay in `Session::agents`.
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionLifecycle {
    /// An event for this session was observed.
    Observed,
    /// The session has a verified end signal.
    Ended,
}
use crate::AttentionKind;
