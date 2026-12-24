//! The first setup: how far the user came and what is installed on this computer. Neither says
//! that a connection works; that is `ConnectionStatusView` and `live_verified`.

use serde::{Deserialize, Serialize};

use super::{ProviderView, ScopeView};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum OnboardingStepView {
    Welcome,
    Preferences,
    Providers,
    Connections,
    ProviderApproval,
    Verification,
    Celebration,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OnboardingStatusView {
    /// A new installation: the setup opens by itself.
    NotStarted,
    InProgress,
    /// Left unfinished in an earlier run of Klauvie and not continued in this one yet.
    Interrupted,
    Completed,
    Skipped,
    /// Klauvie was in use before the setup existed. It never opens by itself.
    NotRequired,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OnboardingView {
    pub status: OnboardingStatusView,
    /// Where the setup is, or where it was when it ended.
    pub step: OnboardingStepView,
    /// Steps the user left for later, in flow order.
    pub skipped: Vec<OnboardingStepView>,
    /// This version of Klauvie has a newer setup than the one that ended. Offered, never opened.
    pub newer_available: bool,
}

/// What the user did in the setup. An action that does not fit the stored progress is refused
/// with `AppError::OnboardingMoved`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase", deny_unknown_fields)]
pub enum OnboardingChange {
    /// Opens the setup, or continues an unfinished one where it was.
    Start {},
    /// Finishes `from`, the step the UI was showing.
    Advance {
        from: OnboardingStepView,
    },
    SkipStep {
        from: OnboardingStepView,
    },
    SkipAll {},
    Complete {},
    /// Forgets the progress of the setup and nothing else.
    Restart {},
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PresenceView {
    Found,
    NotFound,
    /// Klauvie could not tell. Never the same as not found.
    Undetermined,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum BridgeView {
    Current,
    Outdated,
    Missing,
    Undetermined,
}

/// Which of the two kinds of VS Code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditorView {
    Stable,
    Insiders,
}

/// A VS Code that Klauvie can add its extension to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BridgeTargetView {
    pub editor: EditorView,
    pub state: BridgeView,
}

/// What a provider's settings file says about Klauvie's hooks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HookView {
    Absent,
    Installed,
    Broken,
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundConfigurationView {
    pub provider: ProviderView,
    pub configuration_id: String,
    pub scope: ScopeView,
    pub hooks: HookView,
}

/// Programs and settings found on this computer, without any path. Found is not trusted,
/// approved or connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnvironmentView {
    pub claude_code: PresenceView,
    pub claude_code_extension: PresenceView,
    pub codex: PresenceView,
    pub codex_extension: PresenceView,
    pub vs_code: PresenceView,
    pub bridge: BridgeView,
    /// Empty when VS Code is only where Klauvie does not start it, such as in a folder on `PATH`.
    pub bridge_targets: Vec<BridgeTargetView>,
    pub configurations: Vec<FoundConfigurationView>,
    /// Providers with a configuration folder that is there but could not be used.
    pub unreadable: Vec<ProviderView>,
}
