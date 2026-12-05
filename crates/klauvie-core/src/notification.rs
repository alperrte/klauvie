use klauvie_domain::{AttentionKind, SessionKey};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum NotificationPriority {
    P1,
    P2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationKind {
    NeedsAttention(AttentionKind),
    ReadyToReview,
}

impl NotificationKind {
    pub const fn priority(self) -> NotificationPriority {
        match self {
            Self::NeedsAttention(_) => NotificationPriority::P1,
            Self::ReadyToReview => NotificationPriority::P2,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotificationEvent {
    pub session: SessionKey,
    pub receipt_order: u64,
    pub kind: NotificationKind,
}
