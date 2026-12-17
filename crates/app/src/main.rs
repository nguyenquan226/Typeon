//! Entry point for the Typeon Windows desktop application.
//!
//! Runs silently in the system tray in release builds (no console window) and never logs keystrokes.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![forbid(unsafe_code)]

#[cfg(windows)]
fn main() {
    use ime_core::SessionConfig;
    use ime_platform_windows::tray::run_tray_app;

    if let Err(err) = run_tray_app(SessionConfig::default()) {
        eprintln!("Typeon failed to start: {err}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Typeon desktop app is currently supported on Windows only.");
}
