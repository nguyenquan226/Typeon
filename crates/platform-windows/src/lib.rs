//! Windows adapter for Typeon: low-level keyboard/mouse hooks, focus tracking,
//! Unicode text injection, single-instance guard, and system tray UI.
//!
//! `unsafe` code is strictly isolated to Win32 FFI calls, with `// SAFETY:` comments
//! and `catch_unwind` guards around all callbacks.

pub mod autostart;
pub mod inject;
pub mod keymap;
pub mod password;
pub mod resilience;
pub mod single_instance;
pub mod tray;

#[cfg(windows)]
pub mod hook;
