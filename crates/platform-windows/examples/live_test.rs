//! Manual smoke-test runner for the Windows keyboard/mouse hook (M2.2).
//!
//! Run with: `cargo run -p ime-platform-windows --example live_test`
//! Then open Notepad and type Vietnamese (Telex). Press Ctrl+Shift to toggle V/E,
//! or Ctrl+C in the terminal to exit. Keystrokes are never logged.

#[cfg(windows)]
fn main() {
    use ime_core::{InputMode, SessionConfig};
    use ime_platform_windows::hook::WindowsHook;

    println!(
        "Typeon live hook started (Telex, mode: V). Press Ctrl+Shift to toggle V/E, Ctrl+C to quit."
    );
    let on_mode = Box::new(|mode: InputMode| match mode {
        InputMode::Vietnamese => println!("Mode: V (Vietnamese)"),
        InputMode::English => println!("Mode: E (English)"),
    });

    if let Err(err) = WindowsHook::run(SessionConfig::default(), Some(on_mode)) {
        eprintln!("Hook error: {err}");
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("live_test is only supported on Windows.");
}
