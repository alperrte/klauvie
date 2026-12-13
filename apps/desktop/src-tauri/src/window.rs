//! Main window lifecycle: closing hides to the tray (DEC-003); the tray and a second launch
//! bring it back. While the main window is on screen (shown and not minimized) desktop popups
//! are suppressed: the app itself shows the notifications.

use std::sync::atomic::{AtomicBool, Ordering};

use klauvie_app::RuntimeService;
use tauri::{AppHandle, Manager, Runtime, Window, WindowEvent};

/// Label of the only window, as declared in `tauri.conf.json` and `capabilities/main.json`.
pub const MAIN_WINDOW: &str = "main";

/// What the popup layer was last told: whether the main window is on screen.
#[derive(Default)]
pub struct MainOnScreen(AtomicBool);

/// Shows, restores and focuses the main window.
pub fn show_main<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let Some(window) = app.get_webview_window(MAIN_WINDOW) else {
        return Ok(());
    };
    if window.is_minimized()? {
        window.unminimize()?;
    }
    window.show()?;
    let focused = window.set_focus();
    sync_popups(app);
    focused
}

/// Whether the main window is shown and not minimized. A window whose state cannot be read
/// counts as not on screen: popups then stay available.
pub fn main_on_screen<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(MAIN_WINDOW).is_some_and(|window| {
        window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
    })
}

/// Tells the popup layer when the main window comes on or goes off screen. Only a change is
/// sent. Opening it closes the popup and drops the waiting ones; hiding it again replays
/// nothing (`klauvie-app`'s director).
pub fn sync_popups<R: Runtime>(app: &AppHandle<R>) {
    let (Some(last), Some(service)) = (
        app.try_state::<MainOnScreen>(),
        app.try_state::<RuntimeService>(),
    ) else {
        return;
    };
    let on_screen = main_on_screen(app);
    if last.0.swap(on_screen, Ordering::SeqCst) == on_screen {
        return;
    }
    // The request is queued now, so changes reach the runtime in the order they happened.
    let sent = service.popup_suppress(on_screen);
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = sent.await {
            eprintln!("Klauvie could not update its popups: {error:?}");
            // Forget the state so the next window event sends it again.
            if let Some(last) = handle.try_state::<MainOnScreen>() {
                last.0.store(!on_screen, Ordering::SeqCst);
            }
        }
    });
}

/// Event handlers cannot return errors, so failures are reported instead of swallowed.
pub fn show_main_or_log<R: Runtime>(app: &AppHandle<R>) {
    if let Err(error) = show_main(app) {
        eprintln!("Klauvie could not show its window: {error}");
    }
}

/// Window events of the main window: its close button hides it to the tray (quitting happens
/// only from the tray), and every change of what is on screen reaches the popup layer.
pub fn on_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    if window.label() != MAIN_WINDOW {
        return;
    }
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            if let Err(error) = window.hide() {
                eprintln!("Klauvie could not hide its window: {error}");
            }
            sync_popups(window.app_handle());
        }
        // Minimizing and restoring arrive as size and focus changes.
        WindowEvent::Resized(_) | WindowEvent::Focused(_) => sync_popups(window.app_handle()),
        _ => {}
    }
}
