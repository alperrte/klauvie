//! Plan limits as the desktop UI sees them. Only what a provider reported is here: a value
//! nobody gave is absent, and an old one keeps the time it was read.

use serde::Serialize;

use super::{Millis, ProviderView, Revision};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageView {
    pub revision: Revision,
    /// Whether the user wants to be told when a limit runs low.
    pub notices: bool,
    /// Every provider, with or without limits.
    pub providers: Vec<ProviderUsageView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUsageView {
    pub provider: ProviderView,
    /// The most recently read account first.
    pub accounts: Vec<AccountUsageView>,
    /// Why there are no current limits, or null when nothing is known to be wrong.
    pub gap: Option<UsageGap>,
}

/// An account carries no name or address: the UI says "Account 2" when there are several.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountUsageView {
    pub number: u32,
    pub read_at: Millis,
    /// Shortest window first, only those the provider reported.
    pub windows: Vec<UsageWindowView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageWindowView {
    pub period_minutes: u32,
    /// The used share in hundredths of a percent, 0 to 10 000.
    pub used: u16,
    pub resets_at: Option<Millis>,
    pub read_at: Millis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UsageGap {
    /// Everything is connected; the provider has not reported anything yet.
    Waiting,
    /// Only terminal conversations are connected, and none has reported anything yet.
    WaitingTerminal,
    /// Neither way to get Claude's limits is set up.
    NotConnected,
    /// The user has not approved this provider's connection.
    NotApproved,
    /// The provider's program was not found.
    NotInstalled,
    /// The provider says this account has no plan limits.
    NoPlan,
    /// The last reading failed.
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitKind {
    /// 75 or 90 percent is used.
    LimitWarning,
    /// Nothing is left.
    LimitReached,
    /// A limit the user was warned about started again, confirmed by the provider.
    LimitRenewed,
}

/// One limit notice. Raised once per account, window, period and level.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LimitNoticeView {
    pub kind: LimitKind,
    pub provider: ProviderView,
    /// The account number, only when the provider has several.
    pub account: Option<u32>,
    pub period_minutes: u32,
    pub used: u16,
    pub resets_at: Option<Millis>,
}
