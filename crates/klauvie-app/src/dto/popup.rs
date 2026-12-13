//! Desktop popup contract (KL-012). A popup says only that something needs the user and where
//! it came from: the kind, the provider and the project name. The question, the options, a
//! command or any other provider content is never part of it; the notification centre shows
//! those. Closing a popup changes no notification.

use serde::Serialize;

use super::{CenterKind, PriorityView, ProviderView, Receipt};

/// What the popup window shows now. `None` from `popup_current` means nothing is showing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PopupView {
    /// The real notification this popup stands for; "open" names it, never anything else.
    pub receipt: Receipt,
    pub priority: PriorityView,
    pub kind: CenterKind,
    pub provider: ProviderView,
    /// The project's display name, or null when the session has no workspace.
    pub project: Option<String>,
    /// Notifications waiting behind this one, including any that did not fit the queue. They
    /// stay in the notification centre either way.
    pub more: u32,
}

/// What the shell does with the popup surface. The state is complete, not a difference, so a
/// repeated or late event is harmless.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PopupEvent {
    /// This popup is showing now (or its `more` changed).
    Show(PopupView),
    /// Nothing is showing.
    Hide,
}
