//! System tray: left click opens the window; the menu offers "Klauvie'yi aç" and "Çıkış".

use tauri::menu::{Menu, MenuEvent, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Runtime};

use crate::window;

const OPEN_ID: &str = "open";
const QUIT_ID: &str = "quit";

/// What a tray menu item asks for. Kept free of Tauri types so it can be unit tested.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayAction {
    Open,
    Quit,
}

impl TrayAction {
    /// Maps a menu item id to its action. Unknown ids yield `None` and are ignored.
    pub fn from_menu_id(id: &str) -> Option<Self> {
        match id {
            OPEN_ID => Some(Self::Open),
            QUIT_ID => Some(Self::Quit),
            _ => None,
        }
    }
}

/// Creates the tray icon with the application icon and its menu.
pub fn create<R: Runtime>(app: &AppHandle<R>) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, OPEN_ID, "Klauvie'yi aç", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT_ID, "Çıkış", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;

    let mut builder = TrayIconBuilder::with_id("main")
        .tooltip("Klauvie")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(handle_menu_event)
        .on_tray_icon_event(handle_tray_event);
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

fn handle_menu_event<R: Runtime>(app: &AppHandle<R>, event: MenuEvent) {
    match TrayAction::from_menu_id(event.id().as_ref()) {
        Some(TrayAction::Open) => window::show_main_or_log(app),
        Some(TrayAction::Quit) => app.exit(0),
        None => {}
    }
}

fn handle_tray_event<R: Runtime>(tray: &TrayIcon<R>, event: TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        window::show_main_or_log(tray.app_handle());
    }
}

#[cfg(test)]
mod tests {
    use super::TrayAction;

    #[test]
    fn known_menu_ids_map_to_actions() {
        assert_eq!(TrayAction::from_menu_id("open"), Some(TrayAction::Open));
        assert_eq!(TrayAction::from_menu_id("quit"), Some(TrayAction::Quit));
    }

    #[test]
    fn unknown_menu_ids_are_ignored() {
        assert_eq!(TrayAction::from_menu_id(""), None);
        assert_eq!(TrayAction::from_menu_id("Quit"), None);
        assert_eq!(TrayAction::from_menu_id("exit"), None);
    }
}
