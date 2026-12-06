#![forbid(unsafe_code)]

mod notification;
mod registry;
mod state_machine;

pub use notification::{NotificationEvent, NotificationKind, NotificationPriority};
pub use registry::{
    AppliedEvent, IngestOutcome, PersistedChange, RecordedEvent, RegistryError, RegistryLimits,
    SessionRegistry, SessionSnapshot, UnassociatedEvent,
};
pub use state_machine::{EventOrder, SessionMismatch, SessionStateMachine, SignalEvidence};
