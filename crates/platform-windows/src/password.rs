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

/// Returns whether the class is a Win32 Edit or RichEdit control.
#[must_use]
pub fn is_edit_control_class(class_name: &str) -> bool {
    class_name.eq_ignore_ascii_case("Edit")
        || class_name.to_ascii_lowercase().starts_with("richedit")
}

/// Outcome of the synchronous, non-blocking window-style password probe.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FastPasswordProbe {
    /// Confirmed Win32 Edit/RichEdit control with `ES_PASSWORD` set.
    Password,
    /// Not confirmed via window style; background worker must probe `EM_GETPASSWORDCHAR`.
    Unknown,
}

use ime_core::WindowContext;

/// Tracks the latest focus target and the context already delivered to the session.
#[derive(Debug, Clone, Default)]
pub struct FocusTracker {
    generation: u64,
    active_hwnd_raw: isize,
    active_process_name: String,
    active_is_password: bool,
}
impl FocusTracker {
    /// Starts with no known foreground window.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }
    /// Returns the process last reported to the session.
    #[must_use]
    pub fn current_process_name(&self) -> &str {
        &self.active_process_name
    }
    /// Returns the generation accepted for probe results.
    #[must_use]
    pub fn current_generation(&self) -> u64 {
        self.generation
    }
    /// Starts a new foreground context pending password detection.
    pub fn on_foreground(&mut self, hwnd_raw: isize, process_name: String) -> (u64, WindowContext) {
        self.on_foreground_with_probe(hwnd_raw, process_name, FastPasswordProbe::Unknown)
    }

    /// Starts a foreground context using the synchronous style probe.
    pub fn on_foreground_with_probe(
        &mut self,
        hwnd_raw: isize,
        process_name: String,
        fast_probe: FastPasswordProbe,
    ) -> (u64, WindowContext) {
        self.generation = self.generation.wrapping_add(1);
        self.active_hwnd_raw = hwnd_raw;
        self.active_process_name = process_name.clone();
        self.active_is_password = fast_probe == FastPasswordProbe::Password;
        (
            self.generation,
            WindowContext {
                process_name,
                is_password: self.active_is_password,
            },
        )
    }
    /// Invalidates older targets without changing the session context.
    pub fn on_object_focus(&mut self, hwnd_raw: isize, process_name: String) -> u64 {
        self.on_object_focus_with_probe(hwnd_raw, process_name, FastPasswordProbe::Unknown)
            .0
    }

    /// Invalidates older targets and immediately reports confirmed password contexts.
    pub fn on_object_focus_with_probe(
        &mut self,
        hwnd_raw: isize,
        process_name: String,
        fast_probe: FastPasswordProbe,
    ) -> (u64, Option<WindowContext>) {
        self.generation = self.generation.wrapping_add(1);
        self.active_hwnd_raw = hwnd_raw;
        if fast_probe == FastPasswordProbe::Password
            && (!self.active_is_password
                || !process_name.eq_ignore_ascii_case(&self.active_process_name))
        {
            self.active_process_name = process_name.clone();
            self.active_is_password = true;
            return (
                self.generation,
                Some(WindowContext {
                    process_name,
                    is_password: true,
                }),
            );
        }
        (self.generation, None)
    }
    /// Returns only current results that change the session context.
    pub fn on_probe_result(
        &mut self,
        generation: u64,
        process_name: String,
        is_password: bool,
    ) -> Option<WindowContext> {
        if generation != self.generation
            || (process_name.eq_ignore_ascii_case(&self.active_process_name)
                && is_password == self.active_is_password)
        {
            return None;
        }
        self.active_process_name = process_name.clone();
        self.active_is_password = is_password;
        Some(WindowContext {
            process_name,
            is_password,
        })
    }
}

#[cfg(windows)]
mod win32 {
    use core::mem::size_of;
    use std::sync::{Arc, Condvar, Mutex};
    use std::thread;

    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        GUITHREADINFO, GWL_STYLE, GetClassNameW, GetGUIThreadInfo, GetWindowLongW,
        GetWindowThreadProcessId, SMTO_ABORTIFHUNG, SendMessageTimeoutW,
    };

    use super::{FastPasswordProbe, is_edit_control_class, style_has_password_flag};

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

    fn window_class_name(hwnd: HWND) -> String {
        let mut buf = [0u16; 256];
        // SAFETY: The buffer is writable for the duration of the class-name query.
        let len = unsafe { GetClassNameW(hwnd, &mut buf) };
        buf.get(..usize::try_from(len).unwrap_or(0))
            .map(String::from_utf16_lossy)
            .unwrap_or_default()
    }

    fn single_control_style_is_password(hwnd: HWND) -> bool {
        if !is_edit_control_class(&window_class_name(hwnd)) {
            return false;
        }
        // SAFETY: Read-only window style query.
        let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
        style_has_password_flag(style)
    }

    /// Checks Edit/RichEdit password styles without sending window messages.
    #[must_use]
    pub fn probe_hwnd_style_is_password(hwnd: HWND) -> FastPasswordProbe {
        if hwnd.is_invalid() {
            return FastPasswordProbe::Unknown;
        }
        if single_control_style_is_password(hwnd) {
            return FastPasswordProbe::Password;
        }
        // SAFETY: The optional process ID pointer is omitted.
        let thread_id = unsafe { GetWindowThreadProcessId(hwnd, None) };
        if thread_id == 0 {
            return FastPasswordProbe::Unknown;
        }
        let mut gui = GUITHREADINFO {
            cbSize: u32::try_from(size_of::<GUITHREADINFO>()).unwrap_or(0),
            ..GUITHREADINFO::default()
        };
        // SAFETY: The GUI thread info structure is initialized with its size.
        let ok = unsafe { GetGUIThreadInfo(thread_id, &mut gui) }.is_ok();
        if ok
            && !gui.hwndFocus.is_invalid()
            && gui.hwndFocus != hwnd
            && single_control_style_is_password(gui.hwndFocus)
        {
            return FastPasswordProbe::Password;
        }
        FastPasswordProbe::Unknown
    }

    fn check_single_control(hwnd: HWND) -> bool {
        if single_control_style_is_password(hwnd) {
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

    #[derive(Default)]
    struct PendingProbe {
        latest: Option<(u64, isize, String)>,
        closed: bool,
    }
    type ProbeSlot = Arc<(Mutex<PendingProbe>, Condvar)>;

    /// Background worker that probes focus targets asynchronously and reports results via callback.
    pub struct PasswordProbeWorker {
        slot: ProbeSlot,
    }

    impl PasswordProbeWorker {
        /// Spawns the dedicated probe thread.
        pub fn spawn<F>(mut on_result: F) -> Self
        where
            F: FnMut(u64, String, bool) + Send + 'static,
        {
            let slot: ProbeSlot = Arc::default();
            let worker = Arc::clone(&slot);
            let _ = thread::Builder::new()
                .name("typeon-pw-probe".to_string())
                .spawn(move || {
                    loop {
                        let (lock, ready) = &*worker;
                        let Ok(pending) = lock.lock() else { return };
                        let Ok(mut pending) =
                            ready.wait_while(pending, |item| item.latest.is_none() && !item.closed)
                        else {
                            return;
                        };
                        let Some((generation, hwnd_raw, process_name)) = pending.latest.take()
                        else {
                            return;
                        };
                        drop(pending);
                        let hwnd = HWND(hwnd_raw as *mut core::ffi::c_void);
                        let is_pw = probe_hwnd_is_password(hwnd);
                        on_result(generation, process_name, is_pw);
                    }
                });
            Self { slot }
        }
        /// Replaces any pending probe with the latest focus target.
        pub fn submit(&self, generation: u64, hwnd: HWND, process_name: String) {
            if let Ok(mut pending) = self.slot.0.lock() {
                pending.latest = Some((generation, hwnd.0 as isize, process_name));
                self.slot.1.notify_one();
            }
        }
    }
    impl Drop for PasswordProbeWorker {
        fn drop(&mut self) {
            if let Ok(mut pending) = self.slot.0.lock() {
                pending.closed = true;
                pending.latest = None;
                self.slot.1.notify_one();
            }
        }
    }
}

#[cfg(windows)]
pub use win32::{PasswordProbeWorker, probe_hwnd_is_password, probe_hwnd_style_is_password};
