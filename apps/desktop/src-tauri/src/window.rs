//! Main window lifecycle: closing hides to the tray (DEC-003); the tray and a second launch
//! bring it back. While the main window is on screen (shown and not minimized) desktop popups
//! are suppressed: the app itself shows the notifications. While it is off screen its webview is
//! hidden too, so the page sees `document.hidden` and stops drawing (WebView2 does not report a
//! minimized or tray-hidden window as hidden on its own).

use std::sync::atomic::{AtomicBool, Ordering};

use klauvie_app::RuntimeService;
use tauri::{AppHandle, Manager, Runtime, Webview, Window, WindowEvent};

/// Label of the only window, as declared in `tauri.conf.json` and `capabilities/main.json`.
pub const MAIN_WINDOW: &str = "main";

/// What the popup layer and the main webview were last told: whether the main window is on
/// screen. The webview starts shown, the popup layer starts with nothing suppressed.
pub struct MainOnScreen {
    popups: AtomicBool,
    webview: AtomicBool,
}

impl Default for MainOnScreen {
    fn default() -> Self {
        Self {
            popups: AtomicBool::new(false),
            webview: AtomicBool::new(true),
        }
    }
}

/// Records `now` and says whether it differs from what was recorded before: only a change is
/// acted on.
fn changed(last: &AtomicBool, now: bool) -> bool {
    last.swap(now, Ordering::SeqCst) != now
}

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
    sync_on_screen(app);
    focused
}

/// Whether the main window is shown and not minimized. A window whose state cannot be read
/// counts as not on screen: popups then stay available.
pub fn main_on_screen<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(MAIN_WINDOW).is_some_and(|window| {
        window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
    })
}

/// Brings the main webview and the popup layer in line with whether the main window is on
/// screen.
pub fn sync_on_screen<R: Runtime>(app: &AppHandle<R>) {
    let on_screen = main_on_screen(app);
    sync_webview(app, on_screen);
    sync_popups(app, on_screen);
}

/// Hides the main webview while its window is off screen and shows it again when the window
/// comes back. The page then sees `document.hidden`: Vie stops drawing and frees its GPU context,
/// and a hidden page leaves voicing to the popup. Only a change is sent.
fn sync_webview<R: Runtime>(app: &AppHandle<R>, on_screen: bool) {
    let (Some(last), Some(window)) = (
        app.try_state::<MainOnScreen>(),
        app.get_webview_window(MAIN_WINDOW),
    ) else {
        return;
    };
    if !changed(&last.webview, on_screen) {
        return;
    }
    let webview: &Webview<R> = window.as_ref();
    let result = if on_screen {
        webview.show()
    } else {
        webview.hide()
    };
    if let Err(error) = result {
        eprintln!("Klauvie could not update its page visibility: {error}");
        // Forget the state so the next window event tries again.
        last.webview.store(!on_screen, Ordering::SeqCst);
    }
}

/// Tells the popup layer when the main window comes on or goes off screen. Only a change is
/// sent. Opening it closes the popup and drops the waiting ones; hiding it again replays
/// nothing (`klauvie-app`'s director).
fn sync_popups<R: Runtime>(app: &AppHandle<R>, on_screen: bool) {
    let (Some(last), Some(service)) = (
        app.try_state::<MainOnScreen>(),
        app.try_state::<RuntimeService>(),
    ) else {
        return;
    };
    if !changed(&last.popups, on_screen) {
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
                last.popups.store(!on_screen, Ordering::SeqCst);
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
            sync_on_screen(window.app_handle());
        }
        // Minimizing and restoring arrive as size and focus changes.
        WindowEvent::Resized(_) | WindowEvent::Focused(_) => sync_on_screen(window.app_handle()),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn webview_starts_shown_and_popups_start_unsuppressed() {
        let state = MainOnScreen::default();
        // The window on screen at start: the webview needs no call, the popup layer does.
        assert!(!changed(&state.webview, true));
        assert!(changed(&state.popups, true));
    }

    #[test]
    fn only_a_change_is_acted_on() {
        let last = AtomicBool::new(true);
        assert!(changed(&last, false), "minimized: hide");
        assert!(
            !changed(&last, false),
            "a second resize while minimized: nothing"
        );
        assert!(changed(&last, true), "restored: show");
        assert!(!changed(&last, true), "a focus change on screen: nothing");
    }
}
