#![forbid(unsafe_code)]

mod registry;
mod state_machine;

pub use registry::{
    IngestOutcome, RecordedEvent, RegistryError, RegistryLimits, SessionRegistry, SessionSnapshot,
    UnassociatedEvent,
};
pub use state_machine::{EventOrder, SessionMismatch, SessionStateMachine};
