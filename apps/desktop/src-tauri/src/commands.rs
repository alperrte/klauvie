//! Thin command wrappers. Validation and logic live in `klauvie-app`; every error crossing
//! to the front end is a typed `AppError` without paths or payloads.

use klauvie_app::{
    AppError, DashboardBackend, FolderOpener, RuntimeService,
    dto::{
        CenterQuery, CenterView, ChangeOutcome, ConfigurationRef, DashboardView, HealthView,
        MutationOutcome, NotificationChange, NotificationList, ProviderFilter, Receipt,
        SectionKind, SessionNotificationsView, SessionRef, TrustApproval, TrustView,
    },
};
use tauri::State;

use crate::tray::{TrayItems, TrayLanguage};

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

/// Switches the tray menu language. The front end sends `"en"` or `"tr"`; any other value is
/// refused and the menu stays as it was. Changes no state other than the two menu texts.
#[tauri::command]
pub fn set_tray_language(tray: State<'_, TrayItems>, language: String) -> Result<(), AppError> {
    let language = TrayLanguage::from_tag(&language).ok_or(AppError::Internal)?;
    tray.set_language(language).map_err(|_| AppError::Internal)
}
