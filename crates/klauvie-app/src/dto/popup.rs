//! Desktop popup contract (KL-012). A popup says only that something needs the user and where
//! it came from: the kind, the provider and the project name, or the plan limit it is about.
//! The question, the options, a command or any other provider content is never part of it; the
//! notification centre shows those. Closing a popup changes no notification.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use super::{
    CenterKind, LimitKind, LimitNoticeView, PriorityView, ProviderView, Receipt, positive_decimal,
};
use crate::{AppError, InputField};

/// Before the number of a limit notice, so it can never be taken for a receipt.
const LIMIT_PREFIX: &str = "limit-";

/// What a popup stands for. On the wire a notification is its receipt (`"12"`) and a limit
/// notice is `"limit-5"`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PopupId {
    /// A stored notification.
    Notification(Receipt),
    /// A stored limit notice: always positive.
    Limit(i64),
}

impl PopupId {
    pub fn parse(text: &str) -> Result<Self, AppError> {
        match text.strip_prefix(LIMIT_PREFIX) {
            None => Receipt::parse(text).map(Self::Notification),
            Some(number) => {
                positive_decimal(number)
                    .map(Self::Limit)
                    .ok_or(AppError::InvalidInput {
                        field: InputField::Receipt,
                    })
            }
        }
    }

    /// The stored notification, or None for a limit notice.
    pub fn receipt(self) -> Option<Receipt> {
        match self {
            Self::Notification(receipt) => Some(receipt),
            Self::Limit(_) => None,
        }
    }
}

impl fmt::Display for PopupId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Notification(receipt) => receipt.fmt(f),
            Self::Limit(number) => write!(f, "{LIMIT_PREFIX}{number}"),
        }
    }
}

impl Serialize for PopupId {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for PopupId {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        Self::parse(&text).map_err(|_| de::Error::custom("invalid popup"))
    }
}

/// Every notification kind, and the three limit notices.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PopupKind {
    Question,
    Permission,
    OtherAttention,
    ReadyToReview,
    LimitWarning,
    LimitReached,
    LimitRenewed,
}

impl From<CenterKind> for PopupKind {
    fn from(kind: CenterKind) -> Self {
        match kind {
            CenterKind::Question => Self::Question,
            CenterKind::Permission => Self::Permission,
            CenterKind::OtherAttention => Self::OtherAttention,
            CenterKind::ReadyToReview => Self::ReadyToReview,
        }
    }
}

impl From<LimitKind> for PopupKind {
    fn from(kind: LimitKind) -> Self {
        match kind {
            LimitKind::LimitWarning => Self::LimitWarning,
            LimitKind::LimitReached => Self::LimitReached,
            LimitKind::LimitRenewed => Self::LimitRenewed,
        }
    }
}

/// What the popup window shows now. `None` from `popup_current` means nothing is showing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PopupView {
    /// What this popup stands for; "open" names it, never anything else.
    pub id: PopupId,
    pub priority: PriorityView,
    pub kind: PopupKind,
    pub provider: ProviderView,
    /// The project's display name, or null when there is none.
    pub project: Option<String>,
    /// The limit, for the three limit kinds only.
    pub limit: Option<LimitNoticeView>,
    /// Notifications waiting behind this one, including any that did not fit the queue. They
    /// stay in the notification centre either way.
    pub more: u32,
}

/// What the shell does with the popup surface. `Show` and `Hide` are the complete state, not a
/// difference, so a repeated or late one is harmless.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopupEvent {
    /// This popup is showing now (or its `more` changed).
    Show(PopupView),
    /// Nothing is showing.
    Hide,
    /// The main window is open, so it announces this notice instead of a popup. Not a state of
    /// the popup surface. A notice goes to exactly one of the two, so it is never spoken twice.
    InApp(PopupView),
}
