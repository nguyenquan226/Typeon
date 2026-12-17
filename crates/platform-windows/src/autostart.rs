//! Windows login autostart management via `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.

use core::fmt;
use std::path::Path;

/// Registry subkey under `HKEY_CURRENT_USER` for per-user startup programs.
pub const RUN_KEY_PATH: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";

/// Registry value name used by Typeon.
pub const AUTOSTART_VALUE_NAME: &str = "Typeon";

/// Formats an executable path as a safely quoted command line for the Windows Run key.
#[must_use]
pub fn format_run_command(exe_path: &Path) -> String {
    format!("\"{}\"", exe_path.display())
}

/// Errors returned when updating the Windows autostart registry entry.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutostartError {
    /// Failed to open the `Run` registry key.
    OpenKey(String),
    /// Failed to write or delete the registry value.
    UpdateValue(String),
}

impl fmt::Display for AutostartError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OpenKey(msg) => write!(f, "failed to open Run registry key: {msg}"),
            Self::UpdateValue(msg) => write!(f, "failed to update autostart value: {msg}"),
        }
    }
}

impl std::error::Error for AutostartError {}

#[cfg(windows)]
mod win32 {
    use std::path::Path;

    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RegCloseKey,
        RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    };
    use windows::core::w;

    use super::{AutostartError, format_run_command};

    struct RegKeyGuard(HKEY);

    impl Drop for RegKeyGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` was opened by `RegOpenKeyExW` and is closed once here.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }

    /// Enables or disables starting `exe_path` automatically at user login.
    pub fn set_autostart(enabled: bool, exe_path: &Path) -> Result<(), AutostartError> {
        let mut hkey = HKEY::default();
        // SAFETY: Opens the current user's Run key with `KEY_SET_VALUE` permission.
        let open_err = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                Some(0),
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if open_err.is_err() {
            return Err(AutostartError::OpenKey(format!("{open_err:?}")));
        }
        let _guard = RegKeyGuard(hkey);

        if enabled {
            let cmd = format_run_command(exe_path);
            let mut wide: Vec<u16> = cmd.encode_utf16().collect();
            wide.push(0);
            let bytes: Vec<u8> = wide.iter().flat_map(|u| u.to_le_bytes()).collect();

            // SAFETY: `bytes` is a NUL-terminated UTF-16LE buffer matching `REG_SZ`.
            let set_err =
                unsafe { RegSetValueExW(hkey, w!("Typeon"), Some(0), REG_SZ, Some(&bytes)) };
            if set_err.is_err() {
                return Err(AutostartError::UpdateValue(format!("{set_err:?}")));
            }
        } else {
            // SAFETY: Deletes the `Typeon` value if present; missing value is treated as success.
            let del_err = unsafe { RegDeleteValueW(hkey, w!("Typeon")) };
            if del_err.is_err() && del_err != ERROR_FILE_NOT_FOUND {
                return Err(AutostartError::UpdateValue(format!("{del_err:?}")));
            }
        }

        Ok(())
    }

    /// Returns `true` if the `Typeon` entry currently exists in the user's Run key.
    #[must_use]
    pub fn is_autostart_enabled() -> bool {
        let mut hkey = HKEY::default();
        // SAFETY: Read-only query on `HKCU\...\Run`.
        let open_err = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
                Some(0),
                KEY_QUERY_VALUE,
                &mut hkey,
            )
        };
        if open_err.is_err() {
            return false;
        }
        let _guard = RegKeyGuard(hkey);

        // SAFETY: Passing `None` for data/size probes whether the value exists.
        let query_err = unsafe { RegQueryValueExW(hkey, w!("Typeon"), None, None, None, None) };
        query_err.is_ok()
    }
}

#[cfg(windows)]
pub use win32::{is_autostart_enabled, set_autostart};
