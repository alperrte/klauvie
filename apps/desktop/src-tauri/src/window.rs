//! Main window lifecycle: closing hides to the tray (DEC-003); the tray and a second launch
//! bring it back.

use tauri::{AppHandle, Manager, Runtime, Window, WindowEvent};

/// Label of the only window, as declared in `tauri.conf.json` and `capabilities/main.json`.
pub const MAIN_WINDOW: &str = "main";

/// Shows, restores and focuses the main window.
pub fn show_main<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return Ok(());
    };
    if window.is_minimized()? {
        window.unminimize()?;
    }
    window.show()?;
    window.set_focus()
}

/// Event handlers cannot return errors, so failures are reported instead of swallowed.
pub fn show_main_or_log<R: Runtime>(app: &AppHandle<R>) {
    if let Err(error) = show_main(app) {
        eprintln!("Klauvie could not show its window: {error}");
    }
}

/// Turns the window's close button into "hide to tray". Quitting happens only from the tray.
pub fn hide_on_close<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if let WindowEvent::CloseRequested { api, .. } = event {
        if window.label() != MAIN_WINDOW {
            return;
        }
        api.prevent_close();
        if let Err(error) = window.hide() {
            eprintln!("Klauvie could not hide its window: {error}");
        }
    }
}
