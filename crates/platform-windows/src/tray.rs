//! Win32 system tray icon (dynamic V/E badge), context menu, and single-instance app runner.

/// Width and height (in pixels) of the generated tray badge icon.
pub const BADGE_SIZE: usize = 16;

/// Builds a 16x16 BGRA pixel buffer for the system tray badge (`V` on red, `E` on slate-blue).
/// Pure Rust helper so the icon rendering can be unit-tested without Win32 GDI.
#[must_use]
pub fn build_badge_bgra(is_vietnamese: bool) -> [u8; BADGE_SIZE * BADGE_SIZE * 4] {
    // BGRA bytes: Red (#D32F2F) for Vietnamese, Slate (#455A64) for English.
    let bg: [u8; 4] = if is_vietnamese {
        [0x2F, 0x2F, 0xD3, 0xFF]
    } else {
        [0x64, 0x5A, 0x45, 0xFF]
    };
    let fg: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];

    // 16x16 bitmap glyph rows (1 = white letter pixel, 0 = background).
    let glyph: [&str; BADGE_SIZE] = if is_vietnamese {
        [
            "................",
            "................",
            "...##......##...",
            "...##......##...",
            "...##......##...",
            "....##....##....",
            "....##....##....",
            ".....##..##.....",
            ".....##..##.....",
            "......####......",
            "......####......",
            ".......##.......",
            ".......##.......",
            "................",
            "................",
            "................",
        ]
    } else {
        [
            "................",
            "................",
            "....########....",
            "....########....",
            "....##..........",
            "....##..........",
            "....#######.....",
            "....#######.....",
            "....##..........",
            "....##..........",
            "....##..........",
            "....########....",
            "....########....",
            "................",
            "................",
            "................",
        ]
    };

    let mut pixels = [0u8; BADGE_SIZE * BADGE_SIZE * 4];
    for (y, row) in glyph.iter().enumerate() {
        for (x, ch) in row.chars().enumerate().take(BADGE_SIZE) {
            let color = if ch == '#' { fg } else { bg };
            let offset = (y * BADGE_SIZE + x) * 4;
            if let Some(slot) = pixels.get_mut(offset..offset + 4) {
                slot.copy_from_slice(&color);
            }
        }
    }
    pixels
}

#[cfg(windows)]
mod win32 {
    use core::fmt;
    use core::mem::size_of;
    use std::collections::HashMap;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::Mutex;

    use ime_core::{InputMode, SessionConfig};
    use ime_engine::{InputMethodKind, ToneStyle};
    use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, POINT, WPARAM};
    use windows::Win32::Graphics::Gdi::{CreateBitmap, DeleteObject, HBITMAP};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::RemoteDesktop::{
        NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
    };
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW,
        DestroyIcon, DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
        HICON, ICONINFO, MF_CHECKED, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, MSG,
        PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PostMessageW, PostQuitMessage,
        RegisterClassW, RegisterWindowMessageW, SetForegroundWindow, TPM_BOTTOMALIGN,
        TPM_LEFTALIGN, TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WINDOW_EX_STYLE,
        WINDOW_STYLE, WM_APP, WM_COMMAND, WM_DESTROY, WM_LBUTTONUP, WM_POWERBROADCAST,
        WM_RBUTTONUP, WM_WTSSESSION_CHANGE, WNDCLASSW, WTS_SESSION_UNLOCK,
    };
    use windows::core::{PCWSTR, w};

    use super::{BADGE_SIZE, build_badge_bgra};
    use crate::hook::{
        HookError, WindowsHook, active_state, reinstall_active_hooks, set_active_input_method,
        set_active_spell_check, set_active_tone_style, snapshot_remembered_modes,
        toggle_active_mode,
    };
    use crate::single_instance::{DEFAULT_MUTEX_NAME, SingleInstanceError, SingleInstanceGuard};

    const WM_TRAY_ICON: u32 = WM_APP + 1;
    const WM_MODE_SYNC: u32 = WM_APP + 2;
    const WM_REINSTALL_HOOKS: u32 = WM_APP + 3;
    const TRAY_UID: u32 = 1;

    const CMD_TOGGLE_MODE: usize = 1001;
    const CMD_METHOD_TELEX: usize = 1002;
    const CMD_METHOD_VNI: usize = 1003;
    const CMD_TONE_OLD: usize = 1004;
    const CMD_TONE_NEW: usize = 1005;
    const CMD_TOGGLE_AUTOSTART: usize = 1006;
    const CMD_REINSTALL_HOOKS: usize = 1007;
    const CMD_TOGGLE_SPELL_CHECK: usize = 1008;
    const CMD_EXIT: usize = 1099;

    /// Snapshot of user-changeable preferences controlled from the tray menu.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct TrayPreferences {
        /// Active input method (Telex or VNI).
        pub input_method: InputMethodKind,
        /// Active tone placement style (Old or New).
        pub tone_style: ToneStyle,
        /// Whether spell checking and invalid-word restoration are enabled.
        pub spell_check: bool,
        /// Whether autostart on Windows login is enabled.
        pub autostart: bool,
    }

    type PrefsCallback = Box<dyn FnMut(TrayPreferences) + Send>;

    struct TrayState {
        hwnd_raw: isize,
        icon_v: isize,
        icon_e: isize,
        autostart: bool,
        taskbar_created_msg: u32,
        on_prefs_changed: Option<PrefsCallback>,
    }

    static TRAY_STATE: Mutex<Option<TrayState>> = Mutex::new(None);

    /// Errors returned by [`run_tray_app`].
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum TrayAppError {
        /// Another Typeon instance is already running.
        SingleInstance(SingleInstanceError),
        /// Failed to install keyboard/mouse hooks.
        Hook(HookError),
        /// Failed to create the hidden tray window or icon.
        Win32(String),
    }

    impl fmt::Display for TrayAppError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::SingleInstance(e) => write!(f, "{e}"),
                Self::Hook(e) => write!(f, "{e}"),
                Self::Win32(msg) => write!(f, "Win32 tray error: {msg}"),
            }
        }
    }

    impl std::error::Error for TrayAppError {}

    fn create_badge_icon(is_vietnamese: bool) -> Result<HICON, TrayAppError> {
        let pixels = build_badge_bgra(is_vietnamese);
        let mask_bits = [0u8; BADGE_SIZE * BADGE_SIZE / 8];
        let size_i32 = i32::try_from(BADGE_SIZE).unwrap_or(16);

        // SAFETY: `pixels` holds 16x16x4 BGRA bytes; `mask_bits` holds 16x16 1bpp zero mask.
        let color_bmp: HBITMAP =
            unsafe { CreateBitmap(size_i32, size_i32, 1, 32, Some(pixels.as_ptr().cast())) };
        let mask_bmp: HBITMAP =
            unsafe { CreateBitmap(size_i32, size_i32, 1, 1, Some(mask_bits.as_ptr().cast())) };

        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };

        // SAFETY: `info` references valid GDI bitmaps created above; we delete the temporary
        // bitmaps immediately after `CreateIconIndirect` copies them.
        let icon = unsafe { CreateIconIndirect(&info) }
            .map_err(|e| TrayAppError::Win32(format!("CreateIconIndirect failed: {e}")));

        // SAFETY: Both temporary bitmaps are owned here and no longer needed after `CreateIconIndirect`.
        unsafe {
            let _ = DeleteObject(color_bmp.into());
            let _ = DeleteObject(mask_bmp.into());
        }

        icon
    }

    fn write_tooltip(buf: &mut [u16; 128], text: &str) {
        buf.fill(0);
        for (dst, src) in buf.iter_mut().zip(text.encode_utf16()).take(127) {
            *dst = src;
        }
    }

    fn update_tray_icon(hwnd: HWND, icon: HICON, mode: InputMode, add: bool) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).unwrap_or(0),
            hWnd: hwnd,
            uID: TRAY_UID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: icon,
            ..NOTIFYICONDATAW::default()
        };
        let tip = match mode {
            InputMode::Vietnamese => "Typeon — Vietnamese (V)",
            InputMode::English => "Typeon — English (E)",
        };
        write_tooltip(&mut nid.szTip, tip);

        let action = if add { NIM_ADD } else { NIM_MODIFY };
        // SAFETY: `nid` is a properly initialized `NOTIFYICONDATAW` with matching `cbSize`.
        unsafe {
            let _ = Shell_NotifyIconW(action, &nid);
        }
    }

    fn remove_tray_icon(hwnd: HWND) {
        let nid = NOTIFYICONDATAW {
            cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).unwrap_or(0),
            hWnd: hwnd,
            uID: TRAY_UID,
            ..NOTIFYICONDATAW::default()
        };
        // SAFETY: `nid` identifies the tray icon previously registered with `TRAY_UID`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    fn sync_icon_from_mode(mode: InputMode) {
        if let Ok(guard) = TRAY_STATE.lock()
            && let Some(state) = guard.as_ref()
        {
            let hwnd = HWND(state.hwnd_raw as *mut core::ffi::c_void);
            let icon_raw = match mode {
                InputMode::Vietnamese => state.icon_v,
                InputMode::English => state.icon_e,
            };
            let icon = HICON(icon_raw as *mut core::ffi::c_void);
            update_tray_icon(hwnd, icon, mode, false);
        }
    }

    fn show_context_menu(hwnd: HWND) {
        let (mode, method, tone_style, spell_check) = active_state().unwrap_or((
            InputMode::Vietnamese,
            InputMethodKind::Telex,
            ToneStyle::Old,
            true,
        ));
        let autostart = TRAY_STATE
            .lock()
            .ok()
            .and_then(|g| g.as_ref().map(|s| s.autostart))
            .unwrap_or(false);

        // SAFETY: Win32 popup menu creation and population on the UI thread.
        unsafe {
            let Ok(menu) = CreatePopupMenu() else {
                return;
            };

            let mode_label = match mode {
                InputMode::Vietnamese => w!("Mode: Vietnamese (V) — Switch to E"),
                InputMode::English => w!("Mode: English (E) — Switch to V"),
            };
            let _ = AppendMenuW(menu, MF_STRING, CMD_TOGGLE_MODE, mode_label);
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            let telex_flag = if method == InputMethodKind::Telex {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING | MF_UNCHECKED
            };
            let vni_flag = if method == InputMethodKind::Vni {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING | MF_UNCHECKED
            };
            let _ = AppendMenuW(menu, telex_flag, CMD_METHOD_TELEX, w!("Telex"));
            let _ = AppendMenuW(menu, vni_flag, CMD_METHOD_VNI, w!("VNI"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            let old_flag = if tone_style == ToneStyle::Old {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING | MF_UNCHECKED
            };
            let new_flag = if tone_style == ToneStyle::New {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING | MF_UNCHECKED
            };
            let _ = AppendMenuW(
                menu,
                old_flag,
                CMD_TONE_OLD,
                w!("Old tone style (hòa, thúy)"),
            );
            let _ = AppendMenuW(
                menu,
                new_flag,
                CMD_TONE_NEW,
                w!("New tone style (hoà, thuý)"),
            );
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());

            let spell_flag = if spell_check {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING | MF_UNCHECKED
            };
            let _ = AppendMenuW(
                menu,
                spell_flag,
                CMD_TOGGLE_SPELL_CHECK,
                w!("Spell check & restore English"),
            );

            let autostart_flag = if autostart {
                MF_STRING | MF_CHECKED
            } else {
                MF_STRING | MF_UNCHECKED
            };
            let _ = AppendMenuW(
                menu,
                autostart_flag,
                CMD_TOGGLE_AUTOSTART,
                w!("Start with Windows"),
            );
            let _ = AppendMenuW(menu, MF_STRING, CMD_REINSTALL_HOOKS, w!("Reinstall hooks"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, w!("Exit Typeon"));

            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(hwnd);
            let _ = TrackPopupMenu(
                menu,
                TPM_LEFTALIGN | TPM_BOTTOMALIGN | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                None,
                hwnd,
                None,
            );
            let _ = DestroyMenu(menu);
        }
    }

    fn notify_prefs_changed() {
        let Some((_, input_method, tone_style, spell_check)) = active_state() else {
            return;
        };
        if let Ok(mut guard) = TRAY_STATE.lock()
            && let Some(state) = guard.as_mut()
        {
            let prefs = TrayPreferences {
                input_method,
                tone_style,
                spell_check,
                autostart: state.autostart,
            };
            if let Some(cb) = state.on_prefs_changed.as_mut() {
                cb(prefs);
            }
        }
    }

    fn re_add_tray_icon() {
        let mode = active_state()
            .map(|(m, _, _, _)| m)
            .unwrap_or(InputMode::Vietnamese);
        if let Ok(guard) = TRAY_STATE.lock()
            && let Some(state) = guard.as_ref()
        {
            let hwnd = HWND(state.hwnd_raw as *mut core::ffi::c_void);
            let icon_raw = match mode {
                InputMode::Vietnamese => state.icon_v,
                InputMode::English => state.icon_e,
            };
            let icon = HICON(icon_raw as *mut core::ffi::c_void);
            update_tray_icon(hwnd, icon, mode, true);
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        let handled = catch_unwind(AssertUnwindSafe(|| {
            let taskbar_msg = TRAY_STATE
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|s| s.taskbar_created_msg))
                .unwrap_or(0);
            if taskbar_msg != 0 && msg == taskbar_msg {
                re_add_tray_icon();
                return true;
            }

            match msg {
                WM_TRAY_ICON => {
                    let mouse_msg = u32::try_from(l_param.0 & 0xFFFF).unwrap_or(0);
                    match mouse_msg {
                        WM_LBUTTONUP => {
                            let _ = toggle_active_mode();
                        }
                        WM_RBUTTONUP => show_context_menu(hwnd),
                        _ => {}
                    }
                    true
                }
                WM_MODE_SYNC => {
                    let mode = if w_param.0 == 0 {
                        InputMode::Vietnamese
                    } else {
                        InputMode::English
                    };
                    sync_icon_from_mode(mode);
                    true
                }
                WM_REINSTALL_HOOKS => {
                    let _ = reinstall_active_hooks(true);
                    true
                }
                WM_WTSSESSION_CHANGE => {
                    if u32::try_from(w_param.0).ok() == Some(WTS_SESSION_UNLOCK) {
                        let _ = reinstall_active_hooks(true);
                    }
                    true
                }
                WM_POWERBROADCAST => {
                    if matches!(
                        u32::try_from(w_param.0).ok(),
                        Some(PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND)
                    ) {
                        let _ = reinstall_active_hooks(true);
                    }
                    true
                }
                WM_COMMAND => {
                    let cmd = w_param.0 & 0xFFFF;
                    match cmd {
                        CMD_TOGGLE_MODE => {
                            let _ = toggle_active_mode();
                        }
                        CMD_METHOD_TELEX => {
                            set_active_input_method(InputMethodKind::Telex);
                            notify_prefs_changed();
                        }
                        CMD_METHOD_VNI => {
                            set_active_input_method(InputMethodKind::Vni);
                            notify_prefs_changed();
                        }
                        CMD_TONE_OLD => {
                            set_active_tone_style(ToneStyle::Old);
                            notify_prefs_changed();
                        }
                        CMD_TONE_NEW => {
                            set_active_tone_style(ToneStyle::New);
                            notify_prefs_changed();
                        }
                        CMD_TOGGLE_SPELL_CHECK => {
                            let current = active_state().map(|(_, _, _, s)| s).unwrap_or(true);
                            set_active_spell_check(!current);
                            notify_prefs_changed();
                        }
                        CMD_TOGGLE_AUTOSTART => {
                            if let Ok(mut guard) = TRAY_STATE.lock()
                                && let Some(state) = guard.as_mut()
                            {
                                state.autostart = !state.autostart;
                            }
                            notify_prefs_changed();
                        }
                        CMD_REINSTALL_HOOKS => {
                            let _ = reinstall_active_hooks(false);
                        }
                        CMD_EXIT => {
                            // SAFETY: Signals the UI thread message loop to exit cleanly.
                            unsafe { PostQuitMessage(0) };
                        }
                        _ => {}
                    }
                    true
                }
                WM_DESTROY => {
                    remove_tray_icon(hwnd);
                    // SAFETY: Signals the UI thread message loop to exit cleanly.
                    unsafe { PostQuitMessage(0) };
                    true
                }
                _ => false,
            }
        }))
        .unwrap_or(false);

        if handled {
            LRESULT(0)
        } else {
            // SAFETY: Default Win32 window procedure for unhandled messages.
            unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
        }
    }

    struct TrayCleanup {
        hwnd: HWND,
        icon_v: HICON,
        icon_e: HICON,
        wts_registered: bool,
    }

    impl Drop for TrayCleanup {
        fn drop(&mut self) {
            remove_tray_icon(self.hwnd);
            // SAFETY: Window, WTS notification, and icons were created by `run_tray_app`.
            unsafe {
                if self.wts_registered {
                    let _ = WTSUnRegisterSessionNotification(self.hwnd);
                }
                let _ = DestroyWindow(self.hwnd);
                let _ = DestroyIcon(self.icon_v);
                let _ = DestroyIcon(self.icon_e);
            }
            if let Ok(mut guard) = TRAY_STATE.lock() {
                *guard = None;
            }
        }
    }

    /// Runs the full Windows tray application: acquires the single-instance mutex, creates the
    /// V/E system tray icon & menu, installs keyboard/mouse/focus hooks, and pumps the Win32 loop.
    ///
    /// Returns the final map of remembered per-application V/E modes on clean exit so the caller
    /// can persist `state.toml`.
    pub fn run_tray_app(
        config: SessionConfig,
        remembered_modes: HashMap<String, InputMode>,
        initial_autostart: bool,
        on_prefs_changed: Option<PrefsCallback>,
    ) -> Result<HashMap<String, InputMode>, TrayAppError> {
        let _instance = SingleInstanceGuard::acquire(DEFAULT_MUTEX_NAME)
            .map_err(TrayAppError::SingleInstance)?;

        // SAFETY: Queries the current executable module handle.
        let module = unsafe { GetModuleHandleW(None) }
            .map_err(|e| TrayAppError::Win32(format!("GetModuleHandleW failed: {e}")))?;
        let hinstance = HINSTANCE(module.0);
        let class_name = w!("TypeonTrayWindowClass");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinstance,
            lpszClassName: class_name,
            ..WNDCLASSW::default()
        };
        // SAFETY: `wc` is valid and `class_name` is a static UTF-16 literal.
        let _ = unsafe { RegisterClassW(&wc) };

        // SAFETY: Creates a hidden top-level window to own the tray icon and popup menu.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("Typeon"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance),
                None,
            )
        }
        .map_err(|e| TrayAppError::Win32(format!("CreateWindowExW failed: {e}")))?;

        let icon_v = create_badge_icon(true)?;
        let icon_e = create_badge_icon(false)?;

        // SAFETY: Registers for Windows session lock/unlock notifications on this window.
        let wts_registered =
            unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) }.is_ok();
        // SAFETY: Queries the shell broadcast message ID sent when Explorer restarts the taskbar.
        let taskbar_created_msg = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };

        let hwnd_raw = hwnd.0 as isize;
        let _cleanup = TrayCleanup {
            hwnd,
            icon_v,
            icon_e,
            wts_registered,
        };

        if let Ok(mut guard) = TRAY_STATE.lock() {
            *guard = Some(TrayState {
                hwnd_raw,
                icon_v: icon_v.0 as isize,
                icon_e: icon_e.0 as isize,
                autostart: initial_autostart,
                taskbar_created_msg,
                on_prefs_changed,
            });
        }

        let initial_mode = config.default_mode;
        let initial_icon = match initial_mode {
            InputMode::Vietnamese => icon_v,
            InputMode::English => icon_e,
        };
        update_tray_icon(hwnd, initial_icon, initial_mode, true);

        // Post a lightweight message to the tray window whenever mode changes from a hook callback.
        let on_mode_changed = Box::new(move |mode: InputMode| {
            let target = HWND(hwnd_raw as *mut core::ffi::c_void);
            let wparam = match mode {
                InputMode::Vietnamese => WPARAM(0),
                InputMode::English => WPARAM(1),
            };
            // SAFETY: `PostMessageW` is asynchronous and safe to call from hook callbacks.
            unsafe {
                let _ = PostMessageW(Some(target), WM_MODE_SYNC, wparam, LPARAM(0));
            }
        });

        let on_reinstall_needed = Box::new(move || {
            let target = HWND(hwnd_raw as *mut core::ffi::c_void);
            // SAFETY: `PostMessageW` dispatches hook reinstall onto the UI message loop.
            unsafe {
                let _ = PostMessageW(Some(target), WM_REINSTALL_HOOKS, WPARAM(0), LPARAM(0));
            }
        });

        let _hooks = WindowsHook::install(
            config,
            remembered_modes,
            Some(on_mode_changed),
            Some(on_reinstall_needed),
        )
        .map_err(TrayAppError::Hook)?;

        let mut msg = MSG::default();
        // SAFETY: Standard Win32 message loop; exits cleanly on `WM_QUIT` or error.
        while unsafe { GetMessageW(&mut msg, None, 0, 0).as_bool() } {
            // SAFETY: `msg` was populated by `GetMessageW`.
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }

        Ok(snapshot_remembered_modes())
    }
}

#[cfg(windows)]
pub use win32::{TrayAppError, TrayPreferences, run_tray_app};
