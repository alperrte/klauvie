#![forbid(unsafe_code)]

mod codex_server;
mod contract;
mod coordinator;
mod discovery;
mod health;
mod hooks;
mod receiver;
mod runtime;
mod status_line;
mod storage;
mod vscode_bridge;

pub use codex_server::{
    CodexRead, CodexReadError, CodexReading, MAX_CODEX_TITLES, NoCodexLimits, find_codex_program,
    read_codex_thread,
};
pub use contract::{
    CAPABILITY_CONTRACT_VERSION, PanelSurface, allowed_capabilities, production_allowed,
};
pub use coordinator::{
    EventCoordinator, MaintenanceAction, MaintenanceResult, MaintenanceWait, NORMAL_BATCH_SIZE,
    NORMAL_FLUSH, NORMAL_QUEUE_CAPACITY, PanelTrustChange, PipelineError, PipelineStatus,
    ProviderReport, QUEUE_CAPACITY, SHUTDOWN_BUDGET, StorageHealth, Submission, UsageOverview,
};
pub use discovery::{Configuration, DiscoveryInput, Scope, discover};
pub use health::{ConnectionEvidence, ConnectionHealth, HealthCheck, HealthReport, ReceiverHealth};
pub use hooks::{Action, Change, HookChanges, HookError, HookPlan};
pub use receiver::{
    EventReceiver, PanelCapability, PanelDelivery, PanelTrust, PersistentEventReceiver,
    ProviderHealth, ReceiverResult, probe_receiver,
};
pub use runtime::{
    CenterEntry, CenterSnapshot, DataSnapshot, HostIntent, IpcHealth, Launch, NotificationSummary,
    OverviewEntry, OverviewGroup, OverviewSnapshot, PanelTrustStatus, PanelTrustValidity,
    RuntimeError, RuntimeHealth, RuntimeHost, RuntimePhase, SessionFreshness,
    SessionNotificationsSnapshot, SessionSummary, SessionTally, ShutdownOutcome,
    SilentPendingSummary, TrustRejection, UnixMillis,
};
pub use status_line::{StatusLineAction, StatusLinePlan, StatusLineState};
pub use vscode_bridge::{
    Candidates, ClaudeTitleRead, Editor, EditorWindow, MAX_CLAUDE_TITLES, ProvenWindow, ShowError,
    VsCodeBridge,
};
