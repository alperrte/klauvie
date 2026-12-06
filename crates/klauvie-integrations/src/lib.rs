#![forbid(unsafe_code)]

mod coordinator;
mod discovery;
mod health;
mod hooks;
mod receiver;
mod storage;

pub use coordinator::{
    EventCoordinator, MaintenanceAction, MaintenanceResult, MaintenanceWait, NORMAL_BATCH_SIZE,
    NORMAL_FLUSH, NORMAL_QUEUE_CAPACITY, PipelineError, PipelineStatus, QUEUE_CAPACITY, Submission,
};
pub use discovery::{Configuration, DiscoveryInput, Scope, discover};
pub use health::{ConnectionEvidence, ConnectionHealth, HealthCheck, HealthReport, ReceiverHealth};
pub use hooks::{Action, Change, HookError, HookPlan};
pub use receiver::{
    EventReceiver, PanelCapability, PanelDelivery, PanelTrust, PersistentEventReceiver,
    ReceiverResult, probe_receiver,
};
