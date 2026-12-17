//! Off-thread password control detection (`NFR-05`).
//!
//! Probes Win32 `ES_PASSWORD` style and `EM_GETPASSWORDCHAR` on a dedicated worker thread
//! so keyboard and WinEvent callbacks never block or trigger re-entrant cross-process waits.
//! Note: custom-drawn or Chromium/Electron web password fields may not expose Win32 Edit styles.

/// Win32 Edit control style bit `ES_PASSWORD` (`0x0020`).
pub const ES_PASSWORD_STYLE: u32 = 0x0020;

/// Returns `true` when the given Win32 window style bitmask contains `ES_PASSWORD`.
#[must_use]
pub const fn style_has_password_flag(style: u32) -> bool {
    (style & ES_PASSWORD_STYLE) != 0
}

#[cfg(windows)]
mod win32 {
    use core::mem::size_of;
    use std::sync::mpsc::{SyncSender, sync_channel};
    use std::thread;

    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        GUITHREADINFO, GWL_STYLE, GetGUIThreadInfo, GetWindowLongW, GetWindowThreadProcessId,
        SMTO_ABORTIFHUNG, SendMessageTimeoutW,
    };

    use super::style_has_password_flag;

    /// Win32 Edit control message `EM_GETPASSWORDCHAR` (`0x00D2`).
    const EM_GETPASSWORDCHAR: u32 = 0x00D2;

    /// Checks whether `hwnd` (or the focused child control in its thread) is a Win32 password input.
    /// Intended to be called ONLY on a background worker thread (never inside a hook callback).
    #[must_use]
    pub fn probe_hwnd_is_password(hwnd: HWND) -> bool {
        if hwnd.is_invalid() {
            return false;
        }

        if check_single_control(hwnd) {
            return true;
        }

        // Also inspect the active focused control for the window's GUI thread.
        // SAFETY: `GetWindowThreadProcessId` accepts any `HWND` and optional `None` pid pointer.
        let thread_id = unsafe { GetWindowThreadProcessId(hwnd, None) };
        if thread_id == 0 {
            return false;
        }

        let mut gui = GUITHREADINFO {
            cbSize: u32::try_from(size_of::<GUITHREADINFO>()).unwrap_or(0),
            ..GUITHREADINFO::default()
        };
        // SAFETY: `gui` is initialized with `cbSize == size_of::<GUITHREADINFO>()`.
        let ok = unsafe { GetGUIThreadInfo(thread_id, &mut gui) }.is_ok();
        if ok && !gui.hwndFocus.is_invalid() && gui.hwndFocus != hwnd {
            return check_single_control(gui.hwndFocus);
        }

        false
    }

    fn check_single_control(hwnd: HWND) -> bool {
        // SAFETY: Read-only window style query.
        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
        if style_has_password_flag(style) {
            return true;
        }

        let mut password_char: usize = 0;
        // SAFETY: Bounded cross-process query with 50 ms timeout and `SMTO_ABORTIFHUNG`.
        let res = unsafe {
            SendMessageTimeoutW(
                hwnd,
                EM_GETPASSWORDCHAR,
                WPARAM(0),
                LPARAM(0),
                SMTO_ABORTIFHUNG,
                50,
                Some(&mut password_char),
            )
        };
        res.0 != 0 && password_char != 0
    }

    /// Background worker that probes focus targets asynchronously and reports results via callback.
    pub struct PasswordProbeWorker {
        tx: SyncSender<(isize, String)>,
    }

    impl PasswordProbeWorker {
        /// Spawns the dedicated probe thread.
        pub fn spawn<F>(mut on_result: F) -> Self
        where
            F: FnMut(String, bool) + Send + 'static,
        {
            let (tx, rx) = sync_channel::<(isize, String)>(8);
            let _ = thread::Builder::new()
                .name("typeon-pw-probe".to_string())
                .spawn(move || {
                    while let Ok((hwnd_raw, process_name)) = rx.recv() {
                        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
                        let is_pw = probe_hwnd_is_password(hwnd);
                        on_result(process_name, is_pw);
                    }
                });
            Self { tx }
        }

        /// Non-blocking submission from a WinEvent callback; drops excess events if busy.
        pub fn submit(&self, hwnd: HWND, process_name: String) {
            let _ = self.tx.try_send((hwnd.0 as isize, process_name));
        }
    }
}

#[cfg(windows)]
pub use win32::{PasswordProbeWorker, probe_hwnd_is_password};
