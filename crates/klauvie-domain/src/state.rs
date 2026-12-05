#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentState {
    Unknown,
    ActivityObserved,
    NeedsAttention(AttentionKind),
    ReadyToReview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionLifecycle {
    /// An event for this session was observed.
    Observed,
    /// The session has a verified end signal.
    Ended,
}
use crate::AttentionKind;
