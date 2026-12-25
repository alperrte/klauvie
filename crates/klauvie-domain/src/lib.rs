#![forbid(unsafe_code)]

mod agent;
pub mod content;
mod event;
mod identity;
mod label;
mod onboarding;
mod session;
mod state;
mod task;
mod usage;

pub use agent::{
    AgentId, AgentKind, AgentName, AgentReport, MAX_AGENT_ID_BYTES, MAX_AGENT_NAME_BYTES,
    MAX_RUNNING_AGENTS, RunningAgent,
};
pub use content::AttentionContent;
pub use event::{
    Activity, ActivityCategory, AttentionKind, EventIdentity, EventKind, NormalizedEvent,
};
pub use identity::{
    ConfigurationId, InvalidIdentifier, Provider, ProviderEventId, SessionId, SessionKey, TurnId,
    WorkspaceId,
};
pub use label::{MAX_SESSION_NAME_CHARS, SessionLabel, SessionName, SessionTitle, project_key};
pub use onboarding::{
    InvalidOnboardingAction, ONBOARDING_FLOW, Onboarding, OnboardingAction, OnboardingStatus,
    OnboardingStep, OnboardingSteps,
};
pub use session::{ActivityObservation, Session, SessionMetadata};
pub use state::{AgentState, SessionLifecycle};
pub use task::{BackgroundTask, MAX_BACKGROUND_TASKS, RunningTask, TaskKind, TaskReport};
pub use usage::{
    MAX_USAGE_WINDOWS, RESET_TOLERANCE, UsageAccount, UsageChange, UsageLevel, UsageNotice,
    UsagePeriod, UsageReport, UsageSource, UsageWindow, UsedShare, same_reset,
};
