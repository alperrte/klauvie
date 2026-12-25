//! Thin command wrappers. Validation and logic live in `klauvie-app`; every error crossing
//! to the front end is a typed `AppError` without paths or payloads.

use klauvie_app::{
    AppError, DashboardBackend, FolderOpener, InstallSupport, InstallView, ProjectPage,
    ReleaseChannel, RuntimeService, SessionOpener, SessionTarget, UpdateChecker, UpdateView,
    dto::{
        AppInfoView, CenterQuery, CenterView, ChangeOutcome, ConfigurationRef, DashboardView,
        EditorView, EnvironmentView, ForgetTarget, HealthView, MutationOutcome, NotificationChange,
        NotificationList, OnboardingChange, OnboardingView, PopupId, PopupView, ProviderFilter,
        Receipt, Retention, SectionKind, SessionNotificationsView, SessionRef, SetupKind,
        SetupPlanView, TrustApproval, TrustView, UsageView,
    },
};
use tauri::{AppHandle, Emitter, Manager, State, Wry};

use crate::popup::{self, POPUP_OPEN_EVENT};
use crate::tray::{TrayItems, TrayLanguage};
use crate::updater::{self, Updates};
use crate::window;

// The legal texts are compiled in, so nothing is read from disk.
const LICENSE: &str = include_str!("../../../../LICENSE");
const THIRD_PARTY_NOTICES: &str = include_str!("../../../../THIRD_PARTY_NOTICES.txt");

/// The platform's folder opener, kept in Tauri state.
pub struct Opener(pub Box<dyn FolderOpener>);

type Service<'a> = State<'a, RuntimeService>;

#[tauri::command]
pub async fn dashboard(service: Service<'_>) -> Result<DashboardView, AppError> {
    service.dashboard().await
}

#[tauri::command]
pub async fn select_provider(
    service: Service<'_>,
    provider: ProviderFilter,
) -> Result<DashboardView, AppError> {
    service.select_provider(provider).await
}

#[tauri::command]
pub async fn show_more_sessions(
    service: Service<'_>,
    section: SectionKind,
) -> Result<DashboardView, AppError> {
    service.show_more_sessions(section).await
}

#[tauri::command]
pub async fn session_notifications(
    service: Service<'_>,
    session: SessionRef,
) -> Result<SessionNotificationsView, AppError> {
    service.session_notifications(session).await
}

#[tauri::command]
pub async fn show_more_notifications(
    service: Service<'_>,
    session: SessionRef,
    list: NotificationList,
) -> Result<SessionNotificationsView, AppError> {
    service.show_more_notifications(session, list).await
}

#[tauri::command]
pub async fn health(service: Service<'_>) -> Result<HealthView, AppError> {
    service.health().await
}

#[tauri::command]
pub async fn mark_read(
    service: Service<'_>,
    receipt: Receipt,
) -> Result<MutationOutcome, AppError> {
    service.mark_read(receipt).await
}

#[tauri::command]
pub async fn dismiss(service: Service<'_>, receipt: Receipt) -> Result<MutationOutcome, AppError> {
    service.dismiss(receipt).await
}

/// The user's own name for a session; `None` or blank text removes it. Validated in Rust.
#[tauri::command]
pub async fn rename_session(
    service: Service<'_>,
    session: SessionRef,
    name: Option<String>,
) -> Result<MutationOutcome, AppError> {
    service.rename_session(session, name).await
}

/// Hides a session from the dashboard without deleting anything; its next event shows it again.
#[tauri::command]
pub async fn hide_session(
    service: Service<'_>,
    session: SessionRef,
) -> Result<MutationOutcome, AppError> {
    service.hide_session(session).await
}

/// Permanently deletes one finished session or the whole finished history. Open sessions are
/// never touched.
#[tauri::command]
pub async fn forget_sessions(
    service: Service<'_>,
    target: ForgetTarget,
) -> Result<ChangeOutcome, AppError> {
    service.forget_sessions(target).await
}

/// How long finished history is kept.
#[tauri::command]
pub async fn retention(service: Service<'_>) -> Result<Retention, AppError> {
    service.retention().await
}

/// Keeps finished history 7 or 30 days.
#[tauri::command]
pub async fn set_retention(service: Service<'_>, retention: Retention) -> Result<(), AppError> {
    service.set_retention(retention).await
}

/// The last known plan limits. Reads what is stored; it never asks a provider.
#[tauri::command]
pub async fn usage_limits(service: Service<'_>) -> Result<UsageView, AppError> {
    service.usage().await
}

/// Turns the notices about limits that run low on or off.
#[tauri::command]
pub async fn set_usage_notices(service: Service<'_>, enabled: bool) -> Result<(), AppError> {
    service.set_usage_notices(enabled).await
}

/// Lets Klauvie ask the user's Claude account for its plan limits, or stops it. Needs an
/// approved Claude connection.
#[tauri::command]
pub async fn set_claude_limits(service: Service<'_>, enabled: bool) -> Result<TrustView, AppError> {
    service.set_claude_limits(enabled).await
}

/// How far the first setup is. Reading it changes nothing.
#[tauri::command]
pub async fn onboarding(service: Service<'_>) -> Result<OnboardingView, AppError> {
    service.onboarding().await
}

/// One step of the first setup. An action that does not fit the stored progress is refused.
#[tauri::command]
pub async fn change_onboarding(
    service: Service<'_>,
    change: OnboardingChange,
) -> Result<OnboardingView, AppError> {
    service.change_onboarding(change).await
}

/// What is installed on this computer. Read-only, starts no program and returns no path.
#[tauri::command]
pub async fn environment(service: Service<'_>) -> Result<EnvironmentView, AppError> {
    service.environment().await
}

/// What the release build says it is; empty in every other build.
fn channel() -> ReleaseChannel {
    ReleaseChannel::from_build(option_env!("KLAUVIE_RELEASE_CHANNEL"))
}

/// The version, the channel and the licence of this copy, for Settings.
#[tauri::command]
pub fn app_info(app: AppHandle<Wry>) -> AppInfoView {
    AppInfoView {
        version: app.package_info().version.to_string(),
        channel: channel(),
        updates: updater::support(&app, channel()),
        license: LICENSE.to_owned(),
    }
}

/// The licences of the packages in Klauvie. Apart from [`app_info`]: hundreds of kilobytes that
/// are only wanted when the user opens them.
#[tauri::command]
pub fn third_party_notices() -> &'static str {
    THIRD_PARTY_NOTICES
}

/// Asks GitHub for the published versions. Downloads no version.
/// It waits for the network, so it runs on a thread that may wait.
#[tauri::command]
pub async fn check_for_updates(app: AppHandle<Wry>) -> Result<UpdateView, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<UpdateChecker>()
            .check(&app.package_info().version, channel())
    })
    .await
    .map_err(|_| AppError::Internal)?
}

/// How far the installation of a newer version is. Changes come as an event.
#[tauri::command]
pub fn update_install(updates: State<'_, Updates>) -> InstallView {
    updates.view()
}

/// Downloads the version the last check found and checks its signature. Installs nothing.
#[tauri::command]
pub fn download_update(app: AppHandle<Wry>) -> Result<(), AppError> {
    if updater::support(&app, channel()) != InstallSupport::Available {
        return Err(AppError::NotFound);
    }
    updater::start_download(&app)
}

/// Stops the download or throws the finished one away.
#[tauri::command]
pub fn cancel_update(app: AppHandle<Wry>) {
    updater::cancel(&app);
}

/// Closes Klauvie, installs the downloaded version and opens it. The UI asks the user first.
#[tauri::command]
pub async fn install_update(app: AppHandle<Wry>) -> Result<(), AppError> {
    // Closing the runtime and writing the installer take a moment.
    tauri::async_runtime::spawn_blocking(move || updater::install(&app))
        .await
        .map_err(|_| AppError::Internal)?
}

/// Opens one of Klauvie's own pages in the browser. The UI names the page, never an address.
#[tauri::command]
pub fn open_project_page(page: ProjectPage) -> Result<(), AppError> {
    klauvie_app::open_project_page(page)
}

/// A window of the notification history with filters. The UI sends a project name, never a path.
#[tauri::command]
pub async fn notification_center(
    service: Service<'_>,
    query: CenterQuery,
) -> Result<CenterView, AppError> {
    service.notification_center(query).await
}

/// Marks, dismisses or permanently deletes notifications. Touches no session, agent state,
/// trust record or hook setting.
#[tauri::command]
pub async fn change_notifications(
    service: Service<'_>,
    change: NotificationChange,
) -> Result<ChangeOutcome, AppError> {
    service.change_notifications(change).await
}

#[tauri::command]
pub async fn acknowledge_pending_summary(service: Service<'_>) -> Result<(), AppError> {
    service.acknowledge_pending_summary().await
}

#[tauri::command]
pub async fn retry_runtime(service: Service<'_>) -> Result<(), AppError> {
    service.retry_runtime().await
}

/// The front end sends only the session; the path is looked up and validated in Rust.
#[tauri::command]
pub async fn open_workspace_folder(
    service: Service<'_>,
    opener: State<'_, Opener>,
    session: SessionRef,
) -> Result<(), AppError> {
    let directory = service.workspace_folder(session).await?;
    opener
        .0
        .open(&directory)
        .map_err(|reason| AppError::Folder { reason })
}

/// Asks VS Code windows, so it runs on a thread that may wait. `SessionOpener` allows one at
/// a time.
#[tauri::command]
pub async fn open_session(
    app: AppHandle,
    service: Service<'_>,
    session: SessionRef,
) -> Result<(), AppError> {
    let target = service.session_target(session).await?;
    // The main window has the focus, so VS Code may take it from there.
    show_session(app, target, |_| {}).await
}

async fn show_session(
    app: AppHandle,
    target: SessionTarget,
    before_front: impl FnOnce(&AppHandle) + Send + 'static,
) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        app.state::<SessionOpener>()
            .show(&target, || before_front(&app))
    })
    .await
    .map_err(|_| AppError::Internal)?
}

#[tauri::command]
pub async fn panel_trust(service: Service<'_>) -> Result<TrustView, AppError> {
    service.trust().await
}

#[tauri::command]
pub async fn check_panel_trust(
    service: Service<'_>,
    configuration: ConfigurationRef,
) -> Result<TrustView, AppError> {
    service.check_trust(configuration).await
}

#[tauri::command]
pub async fn approve_panel_trust(
    service: Service<'_>,
    approval: TrustApproval,
) -> Result<TrustView, AppError> {
    service.approve_trust(approval).await
}

#[tauri::command]
pub async fn revoke_panel_trust(
    service: Service<'_>,
    configuration: ConfigurationRef,
) -> Result<TrustView, AppError> {
    service.revoke_trust(configuration).await
}

/// Says what a change to a provider's settings file would do. Writes nothing.
#[tauri::command]
pub async fn plan_provider_setup(
    service: Service<'_>,
    configuration: ConfigurationRef,
    kind: SetupKind,
) -> Result<SetupPlanView, AppError> {
    service.plan_setup(configuration, kind).await
}

/// Applies the plan the user confirmed. The UI names the plan, never a file or its contents.
#[tauri::command]
pub async fn apply_provider_setup(
    service: Service<'_>,
    plan_id: u32,
) -> Result<TrustView, AppError> {
    service.apply_setup(plan_id).await
}

/// Adds Klauvie's extension to the VS Codes the user agreed to. The UI names the kind of
/// VS Code, never a path, a package or a command.
#[tauri::command]
pub async fn install_bridge(
    service: Service<'_>,
    editors: Vec<EditorView>,
) -> Result<(), AppError> {
    service.install_bridge(editors).await
}

/// Asks the open VS Code windows whether Klauvie's extension answers. Opens nothing.
#[tauri::command]
pub async fn bridge_connected(service: Service<'_>) -> Result<bool, AppError> {
    service.bridge_connected().await
}

/// The popup that is showing now, or null. The popup page asks once when it starts.
#[tauri::command]
pub async fn popup_current(service: Service<'_>) -> Result<Option<PopupView>, AppError> {
    service.popup_current().await
}

/// The user opens the visible popup: it closes, the main window comes forward and is told
/// which notification or limit it was. A notification is marked read (the popup layer does it
/// in the service); closing or timing out a popup never does.
#[tauri::command]
pub async fn popup_open(
    app: AppHandle<Wry>,
    service: Service<'_>,
    id: PopupId,
) -> Result<(), AppError> {
    service.popup_open(id).await?;
    window::show_main_or_log(&app);
    app.emit_to(window::MAIN_WINDOW, POPUP_OPEN_EVENT, id)
        .map_err(|_| AppError::Internal)
}

/// The user goes from the visible popup straight to its session; the main window stays as it is.
/// The UI names the popup, the service knows the session. The popup closes and its notification
/// is marked read only when VS Code really showed the session. Otherwise both stay.
#[tauri::command]
pub async fn popup_go(
    app: AppHandle<Wry>,
    service: Service<'_>,
    id: PopupId,
) -> Result<(), AppError> {
    let target = service.popup_go(id).await?;
    let shown = show_session(app, target, popup::take_focus).await;
    // A lost message only ends the wait by itself and leaves the notification unread; it does
    // not change whether the session was shown.
    let _ = service.popup_went(id, shown.is_ok()).await;
    shown
}

/// The user closes the visible popup. The notification stays unread and in the centre.
#[tauri::command]
pub async fn popup_close(service: Service<'_>, id: PopupId) -> Result<(), AppError> {
    service.popup_close(id).await
}

/// The pointer is over the popup (`true`) or left it: its timer pauses and restarts.
#[tauri::command]
pub async fn popup_hold(service: Service<'_>, id: PopupId, held: bool) -> Result<(), AppError> {
    service.popup_hold(id, held).await
}

/// Vie has arrived next to the popup (`true`) or is flying in (`false`). Only the popup window's
/// shape follows: once she has arrived, its empty transparent area lets clicks through to the
/// desktop. Changes no popup, notification or session state.
#[tauri::command]
pub fn popup_settled(app: AppHandle<Wry>, settled: bool) {
    popup::settle(&app, settled);
}

/// Switches the tray menu language. The front end sends `"en"` or `"tr"`; any other value is
/// refused and the menu stays as it was. Changes no state other than the two menu texts.
#[tauri::command]
pub fn set_tray_language(tray: State<'_, TrayItems>, language: String) -> Result<(), AppError> {
    let language = TrayLanguage::from_tag(&language).ok_or(AppError::Internal)?;
    tray.set_language(language).map_err(|_| AppError::Internal)
}
