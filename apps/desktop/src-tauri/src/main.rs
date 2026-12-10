// Release builds use the GUI subsystem so no console window opens next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

fn main() {
    if let Err(error) = klauvie_desktop::run() {
        eprintln!("Klauvie could not start: {error}");
        std::process::exit(1);
    }
}
