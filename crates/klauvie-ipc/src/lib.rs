#![forbid(unsafe_code)]

use std::time::Duration;

pub const MAX_MESSAGE_BYTES: usize = 4096;
pub const CONNECTION_BUDGET: Duration = Duration::from_millis(150);
pub const IPC_BUDGET: Duration = Duration::from_millis(500);
pub const HEALTH_PROBE: &[u8] = b"klauvie-health-v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ack {
    Accepted,
    Duplicate,
    Rejected,
    Busy,
    Healthy,
    Durable,
    Queued,
    DurableDuplicate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Acknowledged(Ack),
    Busy,
    Unavailable,
    Unsupported,
    Timeout,
    UnknownDelivery,
}

#[cfg(windows)]
mod protocol;
#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub use windows::{Endpoint, forward};

#[cfg(all(windows, feature = "panel-validation"))]
pub use windows::PanelScope;

#[cfg(not(windows))]
pub fn forward(_: &[u8]) -> Delivery {
    Delivery::Unsupported
}
