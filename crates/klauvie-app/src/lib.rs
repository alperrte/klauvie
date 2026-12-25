//! Application layer between the desktop shell and the runtime. Has no Tauri dependency:
//! the shell only registers commands that call `DashboardBackend`.
#![forbid(unsafe_code)]

mod bridge_setup;
mod center;
mod connection;
pub mod dto;
mod environment;
mod error;
mod folder;
mod mapping;
mod popup;
mod project_name;
mod project_page;
mod release_feed;
mod service;
mod setup;
mod show_session;
mod trust;
mod turn;
mod uninstall;
mod update_install;
mod updates;
mod usage;

pub use bridge_setup::BridgeProblem;
pub use error::{AppError, InputField, SetupProblem, TrustProblem};
#[cfg(windows)]
pub use folder::WindowsExplorer;
pub use folder::{FolderOpener, FolderProblem, LocalDirectory, NoFolderOpener, local_directory};
pub use project_name::project_name;
pub use project_page::{ProjectPage, open_project_page};
pub use release_feed::GitHubReleases;
pub use service::{
    DRAWER_WINDOW, DashboardBackend, FOLDER_INTERVAL, OTHER_SECTION_WINDOW,
    PRIORITY_SECTION_WINDOW, QUEUE_CAPACITY, RuntimeService, ServiceConfig, ShutdownReport,
    WindowPolicy, section_window,
};
pub use show_session::{SessionOpener, SessionProblem, SessionTarget, prepare_session_bridge};
pub use uninstall::{delete_local_data, remove_integrations};
pub use update_install::{
    DownloadId, InstallProblem, InstallSupport, InstallView, Progress, UpdateInstall,
    is_package_of, manifest_address, may_follow,
};
pub use updates::{ReleaseChannel, ReleaseFeed, UpdateChecker, UpdateProblem, UpdateView};

// Tauri keeps managed state behind `Send + Sync` and moves command results across threads.
// These fail to compile if a later change breaks that.
const _: fn() = || {
    fn assert_thread_safe<T: Send + Sync>() {}
    assert_thread_safe::<RuntimeService>();
    assert_thread_safe::<dto::DashboardView>();
    assert_thread_safe::<dto::SessionNotificationsView>();
    assert_thread_safe::<dto::CenterView>();
    assert_thread_safe::<dto::NotificationChange>();
    assert_thread_safe::<dto::HealthView>();
    assert_thread_safe::<dto::TrustView>();
    assert_thread_safe::<dto::SetupPlanView>();
    assert_thread_safe::<dto::UsageView>();
    assert_thread_safe::<dto::OnboardingView>();
    assert_thread_safe::<dto::EnvironmentView>();
    assert_thread_safe::<LocalDirectory>();
    assert_thread_safe::<SessionOpener>();
    assert_thread_safe::<SessionTarget>();
    assert_thread_safe::<UpdateChecker>();
    assert_thread_safe::<UpdateView>();
    assert_thread_safe::<UpdateInstall<Vec<u8>>>();
    assert_thread_safe::<AppError>();
};
