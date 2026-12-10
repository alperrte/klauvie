//! Klauvie desktop shell. Kept thin: the window, the tray and single-instance handling.
//! Application commands and the runtime arrive in KL-007 T9 through `klauvie-app`.
#![forbid(unsafe_code)]

mod tray;
mod window;

pub use tray::TrayAction;

/// Builds and runs the Tauri application until the user quits from the tray.
pub fn run() -> tauri::Result<()> {
    tauri::Builder::default()
        // Registered first so a second launch focuses this instance before anything else starts.
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            window::show_main_or_log(app);
        }))
        .setup(|app| {
            tray::create(app.handle())?;
            Ok(())
        })
        .on_window_event(window::hide_on_close)
        .run(tauri::generate_context!())
}
