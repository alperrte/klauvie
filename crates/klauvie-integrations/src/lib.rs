#![forbid(unsafe_code)]

mod discovery;
mod health;
mod hooks;
mod receiver;
mod storage;

pub use discovery::{Configuration, DiscoveryInput, Scope, discover};
pub use health::{ConnectionEvidence, ConnectionHealth, HealthCheck, HealthReport, ReceiverHealth};
pub use hooks::{Action, Change, HookError, HookPlan};
pub use receiver::{EventReceiver, PanelDelivery, ReceiverResult, probe_receiver};
