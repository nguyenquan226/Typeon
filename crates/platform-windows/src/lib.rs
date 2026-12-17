//! Windows adapter for Typeon: low-level keyboard/mouse hooks and Unicode text injection.
//!
//! `unsafe` code is strictly isolated to Win32 FFI calls in `inject` and `hook`, with
//! `// SAFETY:` comments and `catch_unwind` guards around all hook callbacks.

pub mod inject;
pub mod keymap;

#[cfg(windows)]
pub mod hook;
