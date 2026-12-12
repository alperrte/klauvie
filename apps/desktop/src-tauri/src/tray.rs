//! System tray: left click opens the window; the menu offers "open" and "quit" in the language
//! the window currently shows (English until the front end reports its language).

use tauri::menu::{Menu, MenuEvent, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Runtime, Wry};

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

/// A language the tray menu is written in. Unknown language tags are rejected, never guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrayLanguage {
    En,
    Tr,
}

impl TrayLanguage {
    /// Maps the front end's language tag to a language. Anything else yields `None`.
    pub fn from_tag(tag: &str) -> Option<Self> {
        match tag {
            "en" => Some(Self::En),
            "tr" => Some(Self::Tr),
            _ => None,
        }
    }

    /// The menu texts: (open, quit).
    pub fn menu_texts(self) -> (&'static str, &'static str) {
        match self {
            Self::En => ("Open Klauvie", "Quit"),
            Self::Tr => ("Klauvie'yi aç", "Çıkış"),
        }
    }
}

/// The two menu items, kept in Tauri state so their text can change with the language.
pub struct TrayItems {
    open: MenuItem<Wry>,
    quit: MenuItem<Wry>,
}

impl TrayItems {
    /// Rewrites the menu texts. Item ids, and so the actions, never change.
    pub fn set_language(&self, language: TrayLanguage) -> tauri::Result<()> {
        let (open, quit) = language.menu_texts();
        self.open.set_text(open)?;
        self.quit.set_text(quit)
    }
}

/// Creates the tray icon with the application icon and its menu.
pub fn create(app: &AppHandle<Wry>) -> tauri::Result<()> {
    let (open_text, quit_text) = TrayLanguage::En.menu_texts();
    let open = MenuItem::with_id(app, OPEN_ID, open_text, true, None::<&str>)?;
    let quit = MenuItem::with_id(app, QUIT_ID, quit_text, true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;
    app.manage(TrayItems { open, quit });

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
    use super::{TrayAction, TrayLanguage};

    #[test]
    fn known_language_tags_map_to_languages() {
        assert_eq!(TrayLanguage::from_tag("en"), Some(TrayLanguage::En));
        assert_eq!(TrayLanguage::from_tag("tr"), Some(TrayLanguage::Tr));
    }

    #[test]
    fn unknown_language_tags_are_rejected() {
        for tag in ["", "EN", "tr-TR", "de", "en ", "system"] {
            assert_eq!(TrayLanguage::from_tag(tag), None, "{tag:?}");
        }
    }

    #[test]
    fn each_language_has_its_own_menu_texts() {
        assert_eq!(TrayLanguage::En.menu_texts(), ("Open Klauvie", "Quit"));
        assert_eq!(TrayLanguage::Tr.menu_texts(), ("Klauvie'yi aç", "Çıkış"));
    }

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
