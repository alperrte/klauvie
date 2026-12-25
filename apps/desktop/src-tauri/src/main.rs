// Release builds use the GUI subsystem so no console window opens next to the app.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

/// The uninstaller starts the program with one of these, after its own question to the user. Both
/// do their work without a window and end with the exit code the uninstaller reads.
fn uninstall_step(argument: &std::ffi::OsStr) -> Option<fn() -> i32> {
    if argument == "--remove-integrations" {
        Some(klauvie_app::remove_integrations)
    } else if argument == "--delete-local-data" {
        Some(klauvie_app::delete_local_data)
    } else {
        None
    }
}

fn main() {
    if let Some(step) = std::env::args_os()
        .nth(1)
        .and_then(|argument| uninstall_step(&argument))
    {
        std::process::exit(step());
    }
    if let Err(error) = klauvie_desktop::run() {
        eprintln!("Klauvie could not start: {error}");
        std::process::exit(1);
    }
}
