//! Notification centre contract (KL-011): the whole notification history, filtered and
//! windowed, and the bulk changes the UI can request. Receipts stay opaque decimal strings.
//! The UI names a project by its display name, never by a path.

use serde::{Deserialize, Serialize};

use super::{NotificationItem, ProviderFilter, Receipt, Revision};

/// First window of the centre and how much each "show more" adds.
pub const CENTER_PAGE: u32 = 50;
/// Largest window the centre reads. Past it the list only reports its total.
pub const CENTER_MAX: u32 = 500;
/// Most receipts one selection can name.
pub const MAX_SELECTION: usize = 500;
/// Longest search text, in characters.
pub const MAX_SEARCH: usize = 64;

/// The state filters. A dismissed notification is dismissed whether or not it was read.
/// The centre's two tabs are `Unread` ("New") and `Earlier` (read or dismissed).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CenterStatus {
    #[default]
    All,
    Unread,
    Read,
    Dismissed,
    /// Everything the user has dealt with: read, or dismissed whether read or not.
    Earlier,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CenterKind {
    Question,
    Permission,
    OtherAttention,
    ReadyToReview,
}

/// Which notifications a read or a bulk change covers. Dates are UTC milliseconds: `since`
/// is inclusive, `until` exclusive. The UI derives them from the local calendar day.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CenterFilterInput {
    #[serde(default)]
    pub status: CenterStatus,
    #[serde(default)]
    pub provider: ProviderFilter,
    /// A project display name from `CenterView::projects`.
    #[serde(default)]
    pub project: Option<String>,
    #[serde(default)]
    pub kind: Option<CenterKind>,
    #[serde(default)]
    pub since: Option<i64>,
    #[serde(default)]
    pub until: Option<i64>,
    /// Matched in project names and in the stored question and permission text.
    #[serde(default)]
    pub search: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CenterQuery {
    pub filter: CenterFilterInput,
    /// How many notifications to load, newest first. `1..=CENTER_MAX`.
    pub limit: u32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CenterCounts {
    pub unread: u32,
    pub read: u32,
    pub dismissed: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CenterItem {
    pub notification: NotificationItem,
    pub project_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CenterProject {
    pub name: String,
    pub count: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CenterView {
    pub revision: Revision,
    /// Newest first. Only the requested window is loaded.
    pub items: Vec<CenterItem>,
    /// Notifications that match every filter, loaded or not.
    pub total: u32,
    /// Whether a larger window would show more of them.
    pub more: bool,
    /// Whether the window can still grow within `CENTER_MAX`.
    pub can_grow: bool,
    /// The newest receipt this read considered. A change on a filter names it so that later
    /// arrivals are never touched. Null while the history is empty.
    pub through: Option<Receipt>,
    /// States under every filter except the status tab.
    pub counts: CenterCounts,
    /// States of the whole history.
    pub totals: CenterCounts,
    /// Projects that have notifications, newest first, with their whole-history counts.
    pub projects: Vec<CenterProject>,
}

/// The four independent things a bulk change can do. Deleting is permanent and removes the
/// notification's stored content; the other three only set or clear a timestamp.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ChangeAction {
    MarkRead,
    MarkUnread,
    Dismiss,
    Delete,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ChangeTarget {
    /// Exactly these notifications, at most `MAX_SELECTION`, all of which the UI was shown.
    Receipts { receipts: Vec<Receipt> },
    /// Everything matching the filter up to `through`, the value of the last centre read.
    Matching {
        filter: CenterFilterInput,
        through: Receipt,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NotificationChange {
    pub action: ChangeAction,
    pub target: ChangeTarget,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeOutcome {
    /// Notifications this call changed. Stale or already changed ones are not counted.
    pub affected: u32,
    /// False when the time budget ended first: repeat the change to finish it.
    pub complete: bool,
}
