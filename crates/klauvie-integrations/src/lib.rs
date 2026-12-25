#![forbid(unsafe_code)]

mod bridge_install;
mod claude_usage;
mod codex_server;
mod contract;
mod coordinator;
mod discovery;
mod environment;
mod health;
mod hooks;
mod limits_plugin;
mod provider_read;
mod receiver;
mod runtime;
mod status_line;
mod storage;
mod vscode_bridge;

pub use bridge_install::{BridgePackage, without_editor_variables};
pub use claude_usage::{ClaudeRead, find_claude_program};
pub use codex_server::{
    CodexRead, CodexReading, MAX_CODEX_TITLES, find_codex_program, read_codex_thread,
};
pub use contract::{
    CAPABILITY_CONTRACT_VERSION, PanelSurface, allowed_capabilities, production_allowed,
};
pub use coordinator::{
    EventCoordinator, MaintenanceAction, MaintenanceResult, MaintenanceWait, NORMAL_BATCH_SIZE,
    NORMAL_FLUSH, NORMAL_QUEUE_CAPACITY, PanelTrustChange, PipelineError, PipelineStatus,
    ProviderReport, QUEUE_CAPACITY, SHUTDOWN_BUDGET, StorageHealth, Submission, UsageOverview,
};
pub use discovery::{Configuration, Discovery, DiscoveryInput, Scope, discover};
pub use environment::{BridgeState, BridgeTarget, Environment, EnvironmentInput, Presence};
pub use health::{ConnectionEvidence, ConnectionHealth, HealthCheck, HealthReport, ReceiverHealth};
pub use hooks::{Action, Change, HookChanges, HookError, HookPlan, HookState, starts_forwarder};
pub use limits_plugin::{LimitsPluginAction, LimitsPluginPlan, LimitsPluginState};
pub use provider_read::{NoLimits, ProviderRead, ProviderReadError, quiet_command};
pub use receiver::{
    EventReceiver, PanelCapability, PanelDelivery, PanelTrust, PersistentEventReceiver,
    ProviderHealth, ReceiverResult, probe_receiver,
};
pub use runtime::{
    CenterEntry, CenterSnapshot, DataSnapshot, HostIntent, IpcHealth, Launch, NotificationSummary,
    OverviewEntry, OverviewGroup, OverviewSnapshot, PanelTrustStatus, PanelTrustValidity,
    RuntimeError, RuntimeHealth, RuntimeHost, RuntimePhase, SessionFreshness,
    SessionNotificationsSnapshot, SessionSummary, SessionTally, ShutdownOutcome,
    SilentPendingSummary, StoppedRuntime, TrustRejection, UnixMillis,
};
pub use status_line::{StatusLineAction, StatusLinePlan, StatusLineState};
pub use vscode_bridge::{
    Candidates, ClaudeTitleRead, Editor, EditorWindow, MAX_CLAUDE_TITLES, ProvenWindow, ShowError,
    VsCodeBridge,
};
