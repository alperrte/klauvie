#![forbid(unsafe_code)]

mod discovery;
mod health;
mod hooks;
mod storage;

pub use discovery::{Configuration, DiscoveryInput, Scope, discover};
pub use health::{ConnectionEvidence, ConnectionHealth, HealthCheck, HealthReport, ReceiverHealth};
pub use hooks::{Action, Change, HookError, HookPlan};
