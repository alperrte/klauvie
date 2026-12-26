//! Klauvie desktop shell. Kept thin: the window, the tray, single-instance handling and the
//! command wrappers around `klauvie-app`.
// `deny`, not `forbid`: the only exception is `region::native` (Win32 calls that give the
// popup window its native shape and keep Windows from painting a title bar on it, approved by the
// owner in KL-014G.1 and for issue #61). Everything else stays safe.
#![deny(unsafe_code)]

mod commands;
mod popup;
mod region;
mod tray;
mod updater;
mod window;

use std::time::Duration;

use klauvie_app::{
    GitHubReleases, RuntimeService, ServiceConfig, SessionOpener, UpdateChecker,
    prepare_session_bridge,
};
use klauvie_integrations::RuntimeHost;
use tauri::{Emitter, Manager, RunEvent};

pub use tray::TrayAction;

/// Event the front end listens to before its first read. The payload is the revision as a
/// decimal string.
pub const CHANGED_EVENT: &str = "dashboard://changed";
/// How long quitting waits for the runtime to stop (DESKTOP.md: at most 3 s).
const SHUTDOWN_WAIT: Duration = Duration::from_secs(3);

/// Builds and runs the Tauri application until the user quits from the tray.
pub fn run() -> tauri::Result<()> {
    let app = tauri::Builder::default()
        // Registered first so a second launch focuses this instance before anything else starts.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show_main_or_log(app);
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .setup(|app| {
            tray::create(app.handle())?;
            app.manage(commands::Opener(folder_opener()));
            app.manage(SessionOpener::default());
            app.manage(UpdateChecker::new(GitHubReleases));
            app.manage(updater::Updates::default());
            app.manage(window::MainOnScreen::default());
            // The window exists by now; the runtime starts last (plugin, window, runtime).
            let handle = app.handle().clone();
            let popup_handle = app.handle().clone();
            let service = RuntimeService::spawn_with_popups(
                || {
                    let launch = RuntimeHost::launch_default(Vec::new());
                    prepare_session_bridge();
                    launch
                },
                ServiceConfig {
                    read_codex: true,
                    read_claude_limits: cfg!(feature = "personal-claude-limits"),
                    read_claude_titles: true,
                    ..ServiceConfig::default()
                },
                move |revision| {
                    if let Err(error) = handle.emit_to(window::MAIN_WINDOW, CHANGED_EVENT, revision)
                    {
                        eprintln!("Klauvie could not notify its window: {error}");
                    }
                },
                move |event| popup::apply(&popup_handle, event),
            )?;
            app.manage(service);
            // The main window may already be on screen at start.
            window::sync_on_screen(app.handle());
            Ok(())
        })
        .on_window_event(window::on_event)
        .invoke_handler(tauri::generate_handler![
            commands::dashboard,
            commands::select_provider,
            commands::show_more_sessions,
            commands::session_notifications,
            commands::show_more_notifications,
            commands::health,
            commands::mark_read,
            commands::dismiss,
            commands::rename_session,
            commands::hide_session,
            commands::forget_sessions,
            commands::retention,
            commands::set_retention,
            commands::usage_limits,
            commands::set_usage_notices,
            commands::set_claude_limits,
            commands::notification_center,
            commands::change_notifications,
            commands::acknowledge_pending_summary,
            commands::retry_runtime,
            commands::open_workspace_folder,
            commands::open_session,
            commands::panel_trust,
            commands::check_panel_trust,
            commands::approve_panel_trust,
            commands::revoke_panel_trust,
            commands::plan_provider_setup,
            commands::apply_provider_setup,
            commands::install_bridge,
            commands::bridge_connected,
            commands::onboarding,
            commands::change_onboarding,
            commands::environment,
            commands::app_info,
            commands::third_party_notices,
            commands::check_for_updates,
            commands::update_install,
            commands::download_update,
            commands::cancel_update,
            commands::install_update,
            commands::open_project_page,
            commands::set_tray_language,
            commands::popup_current,
            commands::popup_open,
            commands::popup_go,
            commands::popup_close,
            commands::popup_hold,
            commands::popup_settled,
        ])
        .build(tauri::generate_context!())?;
    app.run(|app, event| {
        if let RunEvent::ExitRequested { .. } = event
            && let Some(service) = app.try_state::<RuntimeService>()
        {
            // Bounded: a runtime that does not stop in time keeps draining in the background
            // and its instance lease ends with the process.
            let _ = service.shutdown(SHUTDOWN_WAIT);
        }
    });
    Ok(())
}

#[cfg(windows)]
fn folder_opener() -> Box<dyn klauvie_app::FolderOpener> {
    Box::new(klauvie_app::WindowsExplorer)
}

#[cfg(not(windows))]
fn folder_opener() -> Box<dyn klauvie_app::FolderOpener> {
    Box::new(klauvie_app::NoFolderOpener)
}
