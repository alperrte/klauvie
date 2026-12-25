//! JSON contract shared with the desktop UI. Field names are camelCase and enums are tagged
//! with `kind`. 64-bit identifiers travel as decimal strings because JavaScript numbers lose
//! precision above 2^53 - 1. The UI treats them as opaque values and compares with BigInt.

use std::fmt;

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

use crate::{AppError, InputField, InstallSupport, ReleaseChannel};

mod center;
mod onboarding;
mod popup;
mod usage;

pub use center::{
    CENTER_MAX, CENTER_PAGE, CenterCounts, CenterFilterInput, CenterItem, CenterKind,
    CenterProject, CenterQuery, CenterStatus, CenterView, ChangeAction, ChangeOutcome,
    ChangeTarget, MAX_SEARCH, MAX_SELECTION, NotificationChange,
};
pub use onboarding::{
    BridgeTargetView, BridgeView, EditorView, EnvironmentView, FoundConfigurationView, HookView,
    OnboardingChange, OnboardingStatusView, OnboardingStepView, OnboardingView, PresenceView,
};
pub use popup::{PopupEvent, PopupId, PopupKind, PopupView};
pub use usage::{
    AccountUsageView, LimitKind, LimitNoticeView, ProviderUsageView, UsageGap, UsageView,
    UsageWindowView,
};

/// Largest integer a JavaScript number represents exactly: 2^53 - 1.
pub const MAX_SAFE_INTEGER: i64 = (1 << 53) - 1;

/// This copy of Klauvie, for Settings. The desktop shell fills it: only the shell knows them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AppInfoView {
    pub version: String,
    pub channel: ReleaseChannel,
    /// Whether this copy can install a newer version, or only say that there is one.
    pub updates: InstallSupport,
    pub license: String,
}

/// Monotonic dashboard data revision. Serialized as a decimal string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Revision(pub u64);

impl Serialize for Revision {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

/// A notification's receipt order: always positive. Serialized as a decimal string.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Receipt(i64);

impl Receipt {
    pub fn new(value: i64) -> Result<Self, AppError> {
        if value > 0 {
            Ok(Self(value))
        } else {
            Err(AppError::InvalidInput {
                field: InputField::Receipt,
            })
        }
    }

    /// Accepts only the canonical form the UI received: ASCII digits, no sign, no leading zero.
    pub fn parse(text: &str) -> Result<Self, AppError> {
        positive_decimal(text)
            .map(Self)
            .ok_or(AppError::InvalidInput {
                field: InputField::Receipt,
            })
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

/// A positive number in canonical form: ASCII digits, no sign, no leading zero.
fn positive_decimal(text: &str) -> Option<i64> {
    let canonical = !text.is_empty()
        && text.len() <= 19
        && text.bytes().all(|byte| byte.is_ascii_digit())
        && !text.starts_with('0');
    canonical.then(|| text.parse().ok()).flatten()
}

impl fmt::Display for Receipt {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Serialize for Receipt {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

impl<'de> Deserialize<'de> for Receipt {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Visitor;

        impl de::Visitor<'_> for Visitor {
            type Value = Receipt;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a positive decimal string")
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<Receipt, E> {
                Receipt::parse(text).map_err(|_| E::custom("invalid receipt"))
            }
        }

        deserializer.deserialize_str(Visitor)
    }
}

/// Milliseconds since the Unix epoch, within JavaScript's exact integer range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(transparent)]
pub struct Millis(i64);

impl Millis {
    pub fn new(value: i64) -> Result<Self, AppError> {
        if (-MAX_SAFE_INTEGER..=MAX_SAFE_INTEGER).contains(&value) {
            Ok(Self(value))
        } else {
            Err(AppError::Storage)
        }
    }

    pub fn get(self) -> i64 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderView {
    Claude,
    Codex,
}

/// The dashboard's provider filter. Sections and the notification list follow it; the
/// session and notification counts always cover every provider.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderFilter {
    #[default]
    All,
    Claude,
    Codex,
}

/// Dashboard sections. A session belongs to exactly one, decided in Rust.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SectionKind {
    /// Live sessions that need attention, the longest-waiting first.
    Waiting,
    /// Live sessions ready to review, the most recent first.
    Review,
    /// Live sessions with observed activity, the most recently seen first.
    Activity,
    /// Unfinished sessions Klauvie has not verified since it started: needing attention
    /// first, then the most recently seen.
    LastKnown,
    /// Ended sessions and sessions in an unknown state, the most recently seen first.
    Other,
}

/// A session named by the UI. Validated in Rust before use.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct SessionRef {
    pub provider: ProviderView,
    pub session_id: String,
}

/// What a forget removes from the session history.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase",
    deny_unknown_fields
)]
pub enum ForgetTarget {
    /// One finished session the UI was shown.
    Session { session: SessionRef },
    /// Every finished session that is not open now.
    History {},
}

/// How long finished history is kept: 7 days (the default) or 30 days.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Retention {
    Seven,
    Thirty,
}

/// The two notification lists of the session drawer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationList {
    Active,
    Dismissed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AttentionView {
    Question,
    Permission,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AgentStateView {
    Unknown,
    ActivityObserved,
    NeedsAttention {
        attention: AttentionView,
    },
    ReadyToReview,
    /// The main turn was interrupted. A count by state reports it as `Unknown`.
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LifecycleView {
    Observed,
    Ended,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FreshnessView {
    LastKnown,
    LiveVerified,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ActivityCategoryView {
    FileRead,
    FileEdit,
    CommandExecution,
    Search,
    ToolActivity,
    Other,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityView {
    pub category: ActivityCategoryView,
    /// A static allowlisted tool name chosen by the adapter.
    pub tool_name: Option<&'static str>,
    pub at: Millis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AgentKindView {
    Subagent,
    Workflow,
    Teammate,
    CloudSession,
}

/// A subagent or other background agent still running under its parent session.
/// The provider's agent id stays in Rust; the UI gets only what it shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunningAgentView {
    pub kind: AgentKindView,
    /// The provider's agent type or workflow name, when it sent a valid one.
    pub name: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub provider: ProviderView,
    pub session_id: String,
    /// Last folder name of the workspace, derived in Rust.
    pub project_name: Option<String>,
    /// Raw workspace value reported by the hook. Untrusted; display only.
    pub workspace: Option<String>,
    pub configuration_id: Option<String>,
    pub state: AgentStateView,
    pub lifecycle: LifecycleView,
    pub last_seen_at: Millis,
    pub state_changed_at: Option<Millis>,
    pub last_activity: Option<ActivityView>,
    pub freshness: FreshnessView,
    /// This session's notifications that are neither read nor dismissed.
    pub unread_notifications: u32,
    /// This session's notifications that are not dismissed.
    pub active_notifications: u32,
    /// Agents the provider still reports in flight under this session.
    pub agents: Vec<RunningAgentView>,
    /// Other background work, such as a build, ran at the last Stop and may still be waited for.
    pub awaits_tasks: bool,
    /// Stable number of the session within its project, kept from first sight.
    pub number: Option<u32>,
    /// The user's own name for the session. Klauvie never fills it in.
    pub name: Option<String>,
    /// What the provider calls the session, shown when the user gave it no name.
    pub title: Option<String>,
    /// Groups sessions of one folder; namesake folders elsewhere get their own key.
    pub project_key: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum NotificationKindView {
    NeedsAttention { attention: AttentionView },
    ReadyToReview,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PriorityView {
    P1,
    P2,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationItem {
    pub receipt: Receipt,
    /// The notification belongs to the session with this provider and id.
    pub provider: ProviderView,
    pub session_id: String,
    pub kind: NotificationKindView,
    pub priority: PriorityView,
    pub created_at: Millis,
    pub read_at: Option<Millis>,
    pub dismissed_at: Option<Millis>,
    /// What the question or permission request asked, as the provider sent it and already
    /// bounded. Null when the provider sent nothing usable: show the generic text instead.
    pub content: Option<NotificationContentView>,
}

/// Read-only content of an attention notification. Klauvie never answers or approves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum NotificationContentView {
    Questions {
        questions: Vec<QuestionView>,
        /// Something was shortened or left out to fit the limits.
        truncated: bool,
    },
    Permission {
        tool: String,
        operation: PermissionOperationView,
        /// A file name, never a full path.
        target: Option<String>,
        /// The command's program name, never its arguments.
        program: Option<String>,
        /// The provider's own description of the request, with secrets masked.
        detail: Option<String>,
        truncated: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionView {
    pub header: Option<String>,
    pub text: String,
    pub options: Vec<QuestionOptionView>,
    /// Null when the provider does not say.
    pub multi_select: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuestionOptionView {
    pub label: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PermissionOperationView {
    Command,
    FileEdit,
    FileRead,
    Search,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PhaseView {
    Starting,
    MonitoringReady,
    Degraded,
    ShuttingDown,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum StorageHealthView {
    Healthy,
    Busy,
    ManualRetryRequired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
// `rename_all` renames variants only; `rename_all_fields` also renames `delay_ms`.
#[serde(
    tag = "kind",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum IpcHealthView {
    Ready,
    Disconnected,
    Retrying { attempt: u8, delay_ms: u32 },
    Unavailable,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ProviderHealthView {
    Unknown,
    Configured,
    AuthenticatedLocalTransport,
    VerifiedPanelDelivery,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthView {
    pub phase: PhaseView,
    pub storage: StorageHealthView,
    pub ipc: IpcHealthView,
    pub claude: ProviderHealthView,
    pub codex: ProviderHealthView,
    pub maintenance_failed: bool,
    pub quarantined_recovery_copies: u32,
    pub startup_failed: bool,
    /// Stored trust approvals could not be read at start; monitoring runs without them.
    pub trust_load_failed: bool,
}

/// Notifications that arrived while Klauvie was closed. Shown once per process start.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PendingSummaryView {
    pub count: u32,
}

/// How many stored sessions share these values. Covers every stored session, so filter
/// badges show real totals rather than the number of loaded cards.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCountView {
    pub provider: ProviderView,
    pub state: AgentStateView,
    pub lifecycle: LifecycleView,
    pub freshness: FreshnessView,
    pub count: u32,
}

/// How many stored notifications share these values, read and dismissed ones included.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationCountView {
    pub provider: ProviderView,
    pub kind: NotificationKindView,
    pub priority: PriorityView,
    pub read: bool,
    pub dismissed: bool,
    pub count: u32,
}

/// The first sessions of one section, in the section's order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionView {
    pub sessions: Vec<SessionView>,
    /// Sessions in this section for the selected provider, loaded or not.
    pub total: u32,
    /// `show_more_sessions` for this section would list more of them. False when every
    /// session is listed or the window reached its maximum; `total` still counts the rest.
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SectionsView {
    pub waiting: SectionView,
    pub review: SectionView,
    pub activity: SectionView,
    pub last_known: SectionView,
    pub other: SectionView,
}

/// One consistent dashboard read: every list and count comes from the same revision.
/// Each view replaces the previous one; the UI never merges two views.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DashboardView {
    pub revision: Revision,
    pub health: HealthView,
    /// The filter this view was read with.
    pub provider: ProviderFilter,
    pub sections: SectionsView,
    /// Every stored session, whatever the provider filter.
    pub session_counts: Vec<SessionCountView>,
    /// Every stored notification, whatever the provider filter.
    pub notification_counts: Vec<NotificationCountView>,
    /// Notifications of the selected provider that can be a note on Vie's desk. Not the history:
    /// a read or outdated one is in the drawer and the notification centre only.
    pub notifications: Vec<NotificationItem>,
    pub more_notifications: bool,
    pub pending_summary: Option<PendingSummaryView>,
}

/// One session's notifications for its drawer, read at one revision. Independent of the
/// dashboard's notification list, so no notification of the session is left out.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionNotificationsView {
    pub revision: Revision,
    pub provider: ProviderView,
    pub session_id: String,
    /// None when the session is no longer stored.
    pub session: Option<SessionView>,
    /// Not dismissed: P1 first, then the newest first.
    pub active: Vec<NotificationItem>,
    pub active_total: u32,
    pub more_active: bool,
    /// Dismissed: the newest first. They can still be marked read.
    pub dismissed: Vec<NotificationItem>,
    pub dismissed_total: u32,
    pub more_dismissed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MutationOutcome {
    /// False when the notification was already read or dismissed (idempotent).
    pub changed: bool,
}

/// A configuration named by the UI by its identity. The path is never sent from the UI.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConfigurationRef {
    pub provider: ProviderView,
    pub configuration_id: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScopeView {
    User,
    Project,
}

/// Where the user says a configuration's events come from: a declaration, not evidence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SurfaceView {
    VsCodePanel,
    Cli,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CapabilityView {
    Stop,
    ClaudeWrite,
    ClaudePermissionRequest,
    ClaudeAskUserQuestion,
    CodexRequestUserInput,
    Subagents,
    Interrupt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TrustValidityView {
    Valid,
    NeedsReapproval,
    Unreadable,
}

/// The live connection check of one configuration. `Verified` is a prerequisite for trust,
/// never trust itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionHealthView {
    NotChecked,
    Checking,
    Configured,
    Verified,
    NeedsRepair,
    Unknown,
    Disconnected,
}

/// The one status of a connection that every screen shows. Decided in `connection`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ConnectionStatusView {
    Checking,
    /// Klauvie could not tell. Never the same as not installed.
    Undetermined,
    /// The configuration was read and has no Klauvie hook.
    NotInstalled,
    Problem,
    WaitingForActivity,
    ApprovalNeeded,
    /// Approved, the hook is in place and Klauvie's receiver answers. Whether a real event
    /// arrived in this run is `live_verified`.
    Connected,
}

/// A stored approval, including invalid ones only the user may remove.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustRecordView {
    pub provider: ProviderView,
    pub configuration_id: String,
    pub scope: Option<ScopeView>,
    pub surface: Option<SurfaceView>,
    pub directory: String,
    pub approved_at: Millis,
    pub contract_version: u16,
    pub validity: TrustValidityView,
    /// The same as the candidate's when the configuration was found.
    pub status: ConnectionStatusView,
    pub selected: Vec<CapabilityView>,
    /// Selected, allowed by the current contract and valid: these produce state.
    pub active: Vec<CapabilityView>,
    /// Selected but no longer allowed by the current contract.
    pub withdrawn: Vec<CapabilityView>,
}

/// Whether the current contract allows a capability for each declared surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CapabilityOptionView {
    pub capability: CapabilityView,
    pub vs_code_panel: bool,
    pub cli: bool,
}

/// A provider configuration found on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustCandidateView {
    pub provider: ProviderView,
    pub configuration_id: String,
    pub scope: ScopeView,
    pub directory: String,
    pub status: ConnectionStatusView,
    /// A real session delivered an event through exactly this hook in this run.
    pub live_verified: bool,
    pub health: ConnectionHealthView,
    pub provider_review_may_be_required: bool,
    /// The check reached Klauvie's local receiver and it answered authenticated.
    pub receiver_authenticated: bool,
    /// The hooks work but carry an older, shorter time limit that a repair would renew.
    pub time_limit_outdated: bool,
    pub capabilities: Vec<CapabilityOptionView>,
    /// A stored approval exists for this configuration.
    pub trusted: bool,
    /// None where the provider has no status line Klauvie could read limits from.
    pub status_line: Option<LimitSourceView>,
    /// Klauvie's own plugin in Claude Code, which reports limits from every kind of session.
    pub limits_plugin: Option<LimitSourceView>,
}

/// How one source of Claude's plan limits is set up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LimitSourceView {
    NotInstalled,
    Installed,
    /// Klauvie's entry names an earlier program path. Installing again repairs it.
    Outdated,
    /// It could not be read or is not Klauvie's to change, so Klauvie leaves it alone.
    Unreadable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrustView {
    pub contract_version: u16,
    pub records: Vec<TrustRecordView>,
    pub candidates: Vec<TrustCandidateView>,
    /// Providers with a configuration folder that is there but could not be used.
    pub unreadable: Vec<ProviderView>,
    pub claude_limits: AccountLimitsView,
    pub load_failed: bool,
}

/// Whether Klauvie asks the user's Claude account for its plan limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum AccountLimitsView {
    /// This build cannot ask. The plugin and the status line are its sources.
    Unavailable,
    /// The user has not turned it on.
    Off,
    On,
}

/// The user's explicit approval of the listed capabilities for one configuration.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrustApproval {
    pub provider: ProviderView,
    pub configuration_id: String,
    pub surface: SurfaceView,
    pub capabilities: Vec<CapabilityView>,
}

/// A change to a provider's settings file that the user can ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SetupKind {
    /// Adds missing Klauvie hooks and replaces outdated ones.
    RepairHooks,
    /// Takes Klauvie's own hooks out of the file and withdraws the approval that used them.
    RemoveHooks,
    /// Lets Claude's status line report plan limits. The user's own status line keeps working.
    InstallStatusLine,
    /// Puts the status line back as it was before Klauvie.
    RemoveStatusLine,
    /// Adds Klauvie's plugin, through which Claude Code reports plan limits.
    InstallLimitsPlugin,
    RemoveLimitsPlugin,
}

/// What a prepared change would do, shown before the user confirms it. Nothing has changed yet.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupPlanView {
    /// Confirms exactly this plan, once.
    pub plan_id: u32,
    pub kind: SetupKind,
    pub provider: ProviderView,
    pub file: String,
    /// Provider event names, as the provider writes them.
    pub added: Vec<String>,
    pub updated: Vec<String>,
    pub removed: Vec<String>,
    pub keeps_backup: bool,
    /// The provider asks the user to trust changed hooks again.
    pub provider_review_required: bool,
    /// The user has their own status line, which this change keeps or puts back.
    pub keeps_own_status_line: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn invalid() -> AppError {
        AppError::InvalidInput {
            field: InputField::Receipt,
        }
    }

    #[test]
    fn receipt_accepts_only_canonical_positive_decimals() {
        assert_eq!(Receipt::parse("1").unwrap().get(), 1);
        assert_eq!(
            Receipt::parse("9223372036854775807").unwrap().get(),
            i64::MAX
        );
        assert_eq!(
            Receipt::parse("9007199254740993").unwrap().get(),
            (1 << 53) + 1
        );
        for text in [
            "",
            "0",
            "-1",
            "+1",
            "01",
            " 1",
            "1 ",
            "1.0",
            "1e3",
            "0x10",
            "9223372036854775808",
            "99999999999999999999",
            "١",
        ] {
            assert_eq!(Receipt::parse(text), Err(invalid()), "{text:?}");
        }
        assert_eq!(Receipt::new(0), Err(invalid()));
        assert_eq!(Receipt::new(i64::MIN), Err(invalid()));
    }

    #[test]
    fn millis_stays_inside_the_exact_javascript_range() {
        assert!(Millis::new(MAX_SAFE_INTEGER).is_ok());
        assert!(Millis::new(-MAX_SAFE_INTEGER).is_ok());
        assert_eq!(Millis::new(MAX_SAFE_INTEGER + 1), Err(AppError::Storage));
        assert_eq!(Millis::new(i64::MIN), Err(AppError::Storage));
    }
}
