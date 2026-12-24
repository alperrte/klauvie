use std::fmt;

use klauvie_integrations::{HookError, PipelineError, RuntimeError, TrustRejection};
use klauvie_storage::StorageError;
use serde::Serialize;

use crate::{
    bridge_setup::BridgeProblem, folder::FolderProblem, show_session::SessionProblem,
    updates::UpdateProblem,
};

/// Which command argument failed validation. Never carries the rejected value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum InputField {
    Receipt,
    Session,
    Configuration,
    /// Search text, project name or kind of a notification centre query.
    Query,
    /// Dates of a query: before 1970, or `since` after `until`.
    Range,
    /// The window size of a query.
    Window,
    /// The target of a bulk change: empty, too large or beyond the last read.
    Selection,
    /// A session name: too long, or with control or direction characters.
    Name,
}

/// Why a trust change was refused. Nothing was stored or changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum TrustProblem {
    /// The user did not confirm the disclosed capabilities.
    NotApproved,
    /// No recent `Verified` connection check of this same configuration.
    HealthNotVerified,
    /// No capability, or one the contract does not allow for the declared surface.
    CapabilityNotAllowed,
    /// The configuration directory cannot be stored as text.
    UnsupportedDirectory,
    /// The configuration is no longer discovered on this computer.
    ConfigurationNotFound,
}

/// Why a provider's settings file was not changed. The file is as it was before the request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SetupProblem {
    /// The confirmed plan is unknown, already used or too old. A new one is needed.
    Expired,
    /// The settings already are as the plan would make them.
    NothingToChange,
    /// The file changed after the plan was shown, or another program is editing it.
    Changed,
    /// Another or a hand-edited Klauvie entry is in the way.
    Conflict,
    /// The settings file cannot be read as the provider's format.
    InvalidSettings,
    /// Klauvie's own forwarder program is missing next to the application.
    ForwarderMissing,
    /// The location is a link, a share or otherwise not safe to write.
    UnsafeLocation,
    /// Windows refused to read or write the file.
    FileAccess,
}

/// Errors crossing into the UI. Variants carry no paths, payloads or storage messages.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum AppError {
    /// The request queue is full or the runtime's maintenance slot stayed occupied.
    Busy,
    /// The answer did not arrive before the deadline. Started work is not cancelled.
    Timeout,
    /// Klauvie is closing and no longer accepts requests.
    ShuttingDown,
    /// Another Klauvie process owns the data directory.
    AlreadyRunning,
    /// The runtime could not start or is stopped. A manual retry may help.
    RuntimeUnavailable,
    InvalidInput {
        field: InputField,
    },
    /// The referenced item is in neither the most recent dashboard view nor the most recent
    /// session drawer, for example a receipt from a drawer that has since been replaced by
    /// another session's. Nothing changed; the UI refetches and drops the stale item.
    NotFound,
    /// The same action was requested again too soon. Nothing happened.
    RateLimited,
    /// The workspace folder was not opened.
    Folder {
        reason: FolderProblem,
    },
    /// The session was not shown in its window.
    Session {
        reason: SessionProblem,
    },
    /// A trust approval or revocation was refused.
    Trust {
        reason: TrustProblem,
    },
    /// A provider's settings file was not changed.
    Setup {
        reason: SetupProblem,
    },
    /// Klauvie's extension is not in every VS Code the user agreed to.
    Bridge {
        reason: BridgeProblem,
    },
    /// It is unknown whether a newer version exists.
    Update {
        reason: UpdateProblem,
    },
    /// The browser could not be started for one of Klauvie's own pages.
    PageNotOpened,
    /// The first setup is at another step than the action expected, for example after a repeated
    /// click. Nothing changed; the UI reads the progress again.
    OnboardingMoved,
    /// Stored data could not be read or written.
    Storage,
    /// An invariant inside Klauvie was violated.
    Internal,
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Busy => "Klauvie is busy",
            Self::Timeout => "the request timed out",
            Self::ShuttingDown => "Klauvie is shutting down",
            Self::AlreadyRunning => "another Klauvie instance is running",
            Self::RuntimeUnavailable => "the runtime is unavailable",
            Self::InvalidInput { .. } => "invalid input",
            Self::NotFound => "item not found",
            Self::RateLimited => "requested again too soon",
            Self::Folder { .. } => "the folder was not opened",
            Self::Session { .. } => "the session was not shown",
            Self::Trust { .. } => "the trust change was refused",
            Self::Setup { .. } => "the provider settings were not changed",
            Self::Bridge { .. } => "the VS Code extension was not installed",
            Self::Update { .. } => "the published versions were not read",
            Self::PageNotOpened => "the page was not opened",
            Self::OnboardingMoved => "the first setup is at another step",
            Self::Storage => "local storage failed",
            Self::Internal => "internal error",
        })
    }
}

impl std::error::Error for AppError {}

impl From<RuntimeError> for AppError {
    fn from(error: RuntimeError) -> Self {
        match error {
            RuntimeError::Pipeline(error) => error.into(),
            RuntimeError::Storage(error) => error.into(),
            RuntimeError::Writer(_)
            | RuntimeError::Transport(_)
            | RuntimeError::NotRunning
            | RuntimeError::ShutdownPending => Self::RuntimeUnavailable,
            RuntimeError::Trust(rejection) => Self::Trust {
                reason: match rejection {
                    TrustRejection::NotApproved => TrustProblem::NotApproved,
                    TrustRejection::HealthNotVerified => TrustProblem::HealthNotVerified,
                    TrustRejection::CapabilityNotAllowed => TrustProblem::CapabilityNotAllowed,
                    TrustRejection::UnsupportedDirectory => TrustProblem::UnsupportedDirectory,
                },
            },
        }
    }
}

impl From<HookError> for AppError {
    fn from(error: HookError) -> Self {
        Self::Setup {
            reason: match error {
                // Consent is always given by the confirmed plan; this is a missing one.
                HookError::ApprovalRequired => SetupProblem::Expired,
                HookError::ConcurrentChange => SetupProblem::Changed,
                HookError::ConflictingHook => SetupProblem::Conflict,
                HookError::InvalidSettings => SetupProblem::InvalidSettings,
                HookError::InvalidForwarder => SetupProblem::ForwarderMissing,
                HookError::UnsafePath | HookError::UnsafePermissions => {
                    SetupProblem::UnsafeLocation
                }
                HookError::Io(_) => SetupProblem::FileAccess,
            },
        }
    }
}

impl From<PipelineError> for AppError {
    fn from(error: PipelineError) -> Self {
        match error {
            PipelineError::Capacity => Self::Busy,
            PipelineError::Storage(error) => error.into(),
            PipelineError::Stopped | PipelineError::ShutdownPending => Self::RuntimeUnavailable,
        }
    }
}

impl From<StorageError> for AppError {
    fn from(error: StorageError) -> Self {
        match error {
            StorageError::Busy => Self::Busy,
            // Arguments are validated before they reach storage.
            StorageError::InvalidInput(_) => Self::Internal,
            _ => Self::Storage,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runtime_errors_map_to_typed_kinds_without_details() {
        assert_eq!(
            AppError::from(RuntimeError::Pipeline(PipelineError::Capacity)),
            AppError::Busy
        );
        assert_eq!(
            AppError::from(RuntimeError::Storage(StorageError::Busy)),
            AppError::Busy
        );
        assert_eq!(
            AppError::from(RuntimeError::Storage(StorageError::InsecurePath)),
            AppError::Storage
        );
        assert_eq!(
            AppError::from(RuntimeError::NotRunning),
            AppError::RuntimeUnavailable
        );
        assert_eq!(
            AppError::from(RuntimeError::Pipeline(PipelineError::Storage(
                StorageError::InvalidInput("receipt")
            ))),
            AppError::Internal
        );
        assert_eq!(
            AppError::from(RuntimeError::Trust(TrustRejection::HealthNotVerified)),
            AppError::Trust {
                reason: TrustProblem::HealthNotVerified
            }
        );
        assert_eq!(
            AppError::from(RuntimeError::Trust(TrustRejection::CapabilityNotAllowed)),
            AppError::Trust {
                reason: TrustProblem::CapabilityNotAllowed
            }
        );
    }
}
