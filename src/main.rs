// No console window on Windows release builds.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

fn main() {
    if let Err(e) = tetplayer_app::run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
