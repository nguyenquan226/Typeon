//! Low-level Win32 keyboard (`WH_KEYBOARD_LL`), mouse (`WH_MOUSE_LL`),
//! foreground-window (`EVENT_SYSTEM_FOREGROUND`), and focus (`EVENT_OBJECT_FOCUS`)
//! hook runtime with off-thread password probing and safe reinstall support.

use core::fmt;
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

use ime_core::{
    InputMode, KeyState, Modifiers, Session, SessionConfig, SessionEvent, SessionKey, SessionOutput,
};
use ime_engine::{InputMethodKind, ToneStyle};
use windows::Win32::Foundation::{CloseHandle, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, VK_CAPITAL, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, EVENT_OBJECT_FOCUS, EVENT_SYSTEM_FOREGROUND,
    GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, HHOOK, KBDLLHOOKSTRUCT, MSG,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL,
    WINEVENT_OUTOFCONTEXT, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};
use windows::core::PWSTR;

use crate::inject::{
    TrailingKey, send_alt_menu_mask, send_bypass_restore_for_process, send_commit_for_process,
    send_edit_for_process,
};
use crate::keymap::{BypassKeyLatch, BypassLatchAction, is_self_injected, vk_to_session_key};
use crate::password::{FocusTracker, PasswordProbeWorker, probe_hwnd_style_is_password};
use crate::resilience::{should_reinstall_on_idle_focus, should_reinstall_on_system_event};

type ModeCallback = Box<dyn FnMut(InputMode) + Send>;
type ReinstallCallback = Box<dyn FnMut() + Send>;

struct HookRuntime {
    session: Session,
    on_mode_changed: Option<ModeCallback>,
    on_reinstall_needed: Option<ReinstallCallback>,
    pw_worker: PasswordProbeWorker,
    focus_tracker: FocusTracker,
    kb_hook_raw: isize,
    mouse_hook_raw: isize,
    last_key_event: Instant,
    last_reinstall: Instant,
    bypass_latch: BypassKeyLatch,
    runtime_epoch: u64,
}

static NEXT_RUNTIME_EPOCH: AtomicU64 = AtomicU64::new(1);
static RUNTIME: Mutex<Option<HookRuntime>> = Mutex::new(None);

/// Errors returned when installing or running the Windows hook loop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HookError {
    /// Another hook runtime is already active in this process.
    AlreadyRunning,
    /// Failed to obtain the current module handle.
    ModuleHandle(String),
    /// Failed to install the low-level keyboard hook.
    KeyboardHookInstall(String),
    /// Failed to install the low-level mouse hook.
    MouseHookInstall(String),
}

impl fmt::Display for HookError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AlreadyRunning => f.write_str("Windows hook runtime is already active"),
            Self::ModuleHandle(err) => write!(f, "GetModuleHandleW failed: {err}"),
            Self::KeyboardHookInstall(err) => write!(f, "WH_KEYBOARD_LL install failed: {err}"),
            Self::MouseHookInstall(err) => write!(f, "WH_MOUSE_LL install failed: {err}"),
        }
    }
}

impl std::error::Error for HookError {}

/// RAII guard that keeps `WH_KEYBOARD_LL`, `WH_MOUSE_LL`, `EVENT_SYSTEM_FOREGROUND`,
/// and `EVENT_OBJECT_FOCUS` active until dropped.
pub struct ActiveHooks {
    fg_event_hook: HWINEVENTHOOK,
    focus_event_hook: HWINEVENTHOOK,
}

impl Drop for ActiveHooks {
    fn drop(&mut self) {
        let (kb_raw, mouse_raw) = if let Ok(mut guard) = RUNTIME.lock() {
            let handles = guard
                .as_ref()
                .map(|rt| (rt.kb_hook_raw, rt.mouse_hook_raw))
                .unwrap_or((0, 0));
            *guard = None;
            handles
        } else {
            (0, 0)
        };

        // SAFETY: All non-zero handles were returned by Win32 hook installation calls on this
        // thread and have not yet been unhooked.
        unsafe {
            if kb_raw != 0 {
                let _ = UnhookWindowsHookEx(HHOOK(kb_raw as *mut core::ffi::c_void));
            }
            if mouse_raw != 0 {
                let _ = UnhookWindowsHookEx(HHOOK(mouse_raw as *mut core::ffi::c_void));
            }
            if !self.fg_event_hook.is_invalid() {
                let _ = UnhookWinEvent(self.fg_event_hook);
            }
            if !self.focus_event_hook.is_invalid() {
                let _ = UnhookWinEvent(self.focus_event_hook);
            }
        }
    }
}

/// Low-level Windows keyboard, mouse, and focus hook runner.
pub struct WindowsHook;

impl WindowsHook {
    /// Installs hooks and returns an RAII [`ActiveHooks`] guard without starting a message loop.
    /// Useful when the caller (e.g. system tray) drives its own Win32 message loop on this thread.
    pub fn install(
        config: SessionConfig,
        remembered_modes: HashMap<String, InputMode>,
        on_mode_changed: Option<ModeCallback>,
        on_reinstall_needed: Option<ReinstallCallback>,
    ) -> Result<ActiveHooks, HookError> {
        let now = Instant::now();
        {
            let mut guard = RUNTIME.lock().map_err(|_| HookError::AlreadyRunning)?;
            if guard.is_some() {
                return Err(HookError::AlreadyRunning);
            }
            let mut session = Session::new(config);
            session.load_remembered_modes(remembered_modes);
            let runtime_epoch = NEXT_RUNTIME_EPOCH.fetch_add(1, Ordering::Relaxed);
            let pw_worker =
                PasswordProbeWorker::spawn(move |generation, process_name, is_password| {
                    if let Ok(mut rt_guard) = RUNTIME.lock()
                        && let Some(rt) = rt_guard.as_mut()
                        && rt.runtime_epoch == runtime_epoch
                        && let Some(ctx) =
                            rt.focus_tracker
                                .on_probe_result(generation, process_name, is_password)
                    {
                        let response = rt.session.handle_event(SessionEvent::FocusChanged(ctx));
                        if let Some(new_mode) = response.mode_changed
                            && let Some(cb) = rt.on_mode_changed.as_mut()
                        {
                            cb(new_mode);
                        }
                    }
                });

            let mut focus_tracker = FocusTracker::new();
            // Seed initial foreground window context if available.
            // SAFETY: `GetForegroundWindow` is safe to call from any UI thread.
            let fg = unsafe { GetForegroundWindow() };
            if !fg.is_invalid() {
                let process_name = process_name_for_pid(hwnd_pid(fg));
                let fast_probe = probe_hwnd_style_is_password(fg);
                let (generation, ctx) = focus_tracker.on_foreground_with_probe(
                    fg.0 as isize,
                    process_name.clone(),
                    fast_probe,
                );
                let _ = session.handle_event(SessionEvent::FocusChanged(ctx));
                pw_worker.submit(generation, fg, process_name);
            }
            *guard = Some(HookRuntime {
                session,
                on_mode_changed,
                on_reinstall_needed,
                pw_worker,
                focus_tracker,
                kb_hook_raw: 0,
                mouse_hook_raw: 0,
                last_key_event: now,
                last_reinstall: now,
                bypass_latch: BypassKeyLatch::default(),
                runtime_epoch,
            });
        }

        let (kb_hook, mouse_hook) = install_low_level_hooks().inspect_err(|_| {
            if let Ok(mut guard) = RUNTIME.lock() {
                *guard = None;
            }
        })?;

        if let Ok(mut guard) = RUNTIME.lock()
            && let Some(runtime) = guard.as_mut()
        {
            runtime.kb_hook_raw = kb_hook.0 as isize;
            runtime.mouse_hook_raw = mouse_hook.0 as isize;
        }

        // SAFETY: `win_event_proc` has the exact `WINEVENTPROC` ABI, runs out-of-context on this
        // thread's message loop, and catches all panics.
        let fg_event_hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        // SAFETY: The same out-of-context callback handles object focus on this message thread.
        let focus_event_hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_FOCUS,
                EVENT_OBJECT_FOCUS,
                None,
                Some(win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };

        Ok(ActiveHooks {
            fg_event_hook,
            focus_event_hook,
        })
    }

    /// Installs hooks, runs the Win32 message loop on the current thread until `WM_QUIT`,
    /// and automatically unhooks on exit.
    pub fn run(
        config: SessionConfig,
        on_mode_changed: Option<ModeCallback>,
    ) -> Result<(), HookError> {
        let _active = Self::install(config, HashMap::new(), on_mode_changed, None)?;

        let mut msg = MSG::default();
        // SAFETY: `msg` is a valid mutable `MSG` pointer; `GetMessageW` returns 0 on `WM_QUIT`
        // and -1 on error, both of which terminate the loop cleanly.
        while unsafe { GetMessageW(&mut msg, None, 0, 0).as_bool() } {
            // SAFETY: `msg` was populated by `GetMessageW`.
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }

        Ok(())
    }
}

/// Returns `(effective_mode, input_method, tone_style, spell_check)` of the active hook session, if running.
#[must_use]
pub fn active_state() -> Option<(InputMode, InputMethodKind, ToneStyle, bool)> {
    let guard = RUNTIME.lock().ok()?;
    let runtime = guard.as_ref()?;
    Some((
        runtime.session.effective_mode(),
        runtime.session.config().engine.input_method,
        runtime.session.config().engine.tone_style,
        runtime.session.config().engine.spell_check,
    ))
}

/// Toggles V/E mode on the active hook session and invokes `on_mode_changed` if mode changed.
pub fn toggle_active_mode() -> Option<InputMode> {
    let mut guard = RUNTIME.lock().ok()?;
    let runtime = guard.as_mut()?;
    let next = runtime.session.toggle_mode()?;
    if let Some(cb) = runtime.on_mode_changed.as_mut() {
        cb(next);
    }
    Some(next)
}

/// Returns a snapshot of remembered per-application V/E modes from the active session.
#[must_use]
pub fn snapshot_remembered_modes() -> HashMap<String, InputMode> {
    RUNTIME
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|rt| rt.session.remembered_modes().clone()))
        .unwrap_or_default()
}

/// Switches the input method (Telex / VNI) on the active hook session.
pub fn set_active_input_method(method: InputMethodKind) {
    if let Ok(mut guard) = RUNTIME.lock()
        && let Some(runtime) = guard.as_mut()
    {
        runtime.session.set_input_method(method);
    }
}

/// Switches the tone placement style (Old / New) on the active hook session.
pub fn set_active_tone_style(style: ToneStyle) {
    if let Ok(mut guard) = RUNTIME.lock()
        && let Some(runtime) = guard.as_mut()
    {
        runtime.session.set_tone_style(style);
    }
}

/// Enables or disables spell checking and invalid-word restore on the active hook session.
pub fn set_active_spell_check(enabled: bool) {
    if let Ok(mut guard) = RUNTIME.lock()
        && let Some(runtime) = guard.as_mut()
    {
        runtime.session.set_spell_check(enabled);
    }
}

/// Unhooks and reinstalls `WH_KEYBOARD_LL` and `WH_MOUSE_LL` on the current UI thread while
/// preserving all session settings and remembered per-app V/E modes.
///
/// When `respect_cooldown` is `true`, skips reinstalling if another reinstall occurred recently.
pub fn reinstall_active_hooks(respect_cooldown: bool) -> Result<bool, HookError> {
    let now = Instant::now();
    let (old_kb, old_mouse) = {
        let guard = RUNTIME.lock().map_err(|_| HookError::AlreadyRunning)?;
        let Some(runtime) = guard.as_ref() else {
            return Ok(false);
        };
        if respect_cooldown
            && !should_reinstall_on_system_event(
                now.saturating_duration_since(runtime.last_reinstall),
            )
        {
            return Ok(false);
        }
        (runtime.kb_hook_raw, runtime.mouse_hook_raw)
    };

    // Install fresh hooks before unhooking old ones to minimize any gap.
    let (new_kb, new_mouse) = install_low_level_hooks()?;

    // SAFETY: Non-zero handles were previously installed on this thread and are now replaced.
    unsafe {
        if old_kb != 0 {
            let _ = UnhookWindowsHookEx(HHOOK(old_kb as *mut core::ffi::c_void));
        }
        if old_mouse != 0 {
            let _ = UnhookWindowsHookEx(HHOOK(old_mouse as *mut core::ffi::c_void));
        }
    }

    if let Ok(mut guard) = RUNTIME.lock()
        && let Some(runtime) = guard.as_mut()
    {
        runtime.kb_hook_raw = new_kb.0 as isize;
        runtime.mouse_hook_raw = new_mouse.0 as isize;
        runtime.last_reinstall = now;
        runtime.last_key_event = now;
        let _ = runtime.session.handle_event(SessionEvent::MouseClick);
    }

    Ok(true)
}

fn install_low_level_hooks() -> Result<(HHOOK, HHOOK), HookError> {
    // SAFETY: Passing `None` queries the current executable module handle.
    let module =
        unsafe { GetModuleHandleW(None) }.map_err(|e| HookError::ModuleHandle(e.to_string()))?;
    let hinstance = HINSTANCE(module.0);

    // SAFETY: `keyboard_proc` has the exact `HOOKPROC` ABI and catches all panics.
    let kb_hook =
        unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), Some(hinstance), 0) }
            .map_err(|e| HookError::KeyboardHookInstall(e.to_string()))?;

    // SAFETY: `mouse_proc` has the exact `HOOKPROC` ABI and catches all panics.
    let mouse_hook =
        unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(hinstance), 0) }.map_err(
            |e| {
                // SAFETY: `kb_hook` was just installed above and must be cleaned up on error.
                unsafe {
                    let _ = UnhookWindowsHookEx(kb_hook);
                }
                HookError::MouseHookInstall(e.to_string())
            },
        )?;

    Ok((kb_hook, mouse_hook))
}

/// Extracts the file name (e.g. `"notepad.exe"`) from a full Windows executable path.
#[must_use]
pub fn extract_exe_name(full_path: &str) -> String {
    full_path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or("")
        .to_string()
}

/// Returns `true` when focus events for `hwnd_pid` should be ignored because they belong
/// to Typeon's own process (e.g. the tray popup flyout), keeping per-app V/E mode bound
/// to the user's active application.
#[must_use]
pub const fn should_ignore_focus_pid(hwnd_pid: u32, self_pid: u32) -> bool {
    hwnd_pid != 0 && hwnd_pid == self_pid
}

fn hwnd_pid(hwnd: HWND) -> u32 {
    let mut pid: u32 = 0;
    // SAFETY: `pid` is a valid mutable `u32` pointer for `GetWindowThreadProcessId`.
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

fn process_name_for_pid(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }

    // SAFETY: `OpenProcess` with `PROCESS_QUERY_LIMITED_INFORMATION` is read-only.
    let Ok(proc_handle) = (unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) })
    else {
        return String::new();
    };

    let mut buf = [0u16; 512];
    let mut len = u32::try_from(buf.len()).unwrap_or(0);
    // SAFETY: `buf` is a writable UTF-16 buffer of length `len`.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            proc_handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .is_ok()
    };

    // SAFETY: `proc_handle` was opened by `OpenProcess` above.
    unsafe {
        let _ = CloseHandle(proc_handle);
    }

    if !ok {
        return String::new();
    }

    let slice_len = usize::try_from(len).unwrap_or(0);
    let full = buf
        .get(..slice_len)
        .map(String::from_utf16_lossy)
        .unwrap_or_default();
    extract_exe_name(&full)
}

fn is_vk_down(vk: i32) -> bool {
    // SAFETY: `GetAsyncKeyState` is thread-safe and takes any virtual-key code.
    let state = unsafe { GetAsyncKeyState(vk) };
    (state as u16 & 0x8000) != 0
}

fn is_caps_lock_on() -> bool {
    // SAFETY: `GetKeyState` is valid inside a UI/hook thread message loop.
    let state = unsafe { GetKeyState(i32::from(VK_CAPITAL.0)) };
    (state as u16 & 0x0001) != 0
}

fn read_modifiers(vk: u32, key_state: KeyState) -> Modifiers {
    let mut mods = Modifiers {
        ctrl: is_vk_down(i32::from(VK_CONTROL.0)),
        shift: is_vk_down(i32::from(VK_SHIFT.0)),
        alt: is_vk_down(i32::from(VK_MENU.0)),
        win: is_vk_down(i32::from(VK_LWIN.0)) || is_vk_down(i32::from(VK_RWIN.0)),
    };

    // Reflect the triggering modifier key's new state immediately in case GetAsyncKeyState lags.
    let pressed = key_state == KeyState::Down;
    match vk_to_session_key(vk, false, false) {
        SessionKey::Ctrl => mods.ctrl = pressed,
        SessionKey::Shift => mods.shift = pressed,
        SessionKey::Alt => mods.alt = pressed,
        SessionKey::Win => mods.win = pressed,
        _ => {}
    }

    mods
}

fn handle_keyboard_event(w_param: WPARAM, l_param: LPARAM) -> bool {
    let key_state = match u32::try_from(w_param.0) {
        Ok(WM_KEYDOWN | WM_SYSKEYDOWN) => KeyState::Down,
        Ok(WM_KEYUP | WM_SYSKEYUP) => KeyState::Up,
        _ => return false,
    };

    let info_ptr = l_param.0 as *const KBDLLHOOKSTRUCT;
    if info_ptr.is_null() {
        return false;
    }

    // SAFETY: Windows guarantees `l_param` points to a valid `KBDLLHOOKSTRUCT` for `WH_KEYBOARD_LL`
    // when `n_code >= 0`.
    let info = unsafe { *info_ptr };

    if is_self_injected(info.dwExtraInfo) {
        return false;
    }

    let modifiers = read_modifiers(info.vkCode, key_state);
    let caps_lock = is_caps_lock_on();
    let session_key = vk_to_session_key(info.vkCode, modifiers.shift, caps_lock);

    // Never block the hook callback on a contended lock; pass the key through if busy.
    let Ok(mut guard) = RUNTIME.try_lock() else {
        return false;
    };
    let Some(runtime) = guard.as_mut() else {
        return false;
    };

    runtime.last_key_event = Instant::now();

    match runtime.bypass_latch.on_key(
        info.vkCode,
        key_state,
        modifiers,
        runtime.session.effective_mode() == InputMode::Vietnamese,
    ) {
        BypassLatchAction::Consume => return true,
        BypassLatchAction::Trigger => {
            let edit = runtime.session.bypass_current_word();
            let strategy = runtime.session.effective_output_strategy();
            let process_name = runtime.focus_tracker.current_process_name();
            if send_bypass_restore_for_process(edit.as_ref(), strategy, process_name).is_err() {
                let _ = runtime.session.handle_event(SessionEvent::MouseClick);
            }
            return true;
        }
        BypassLatchAction::PassThrough => {}
    }

    let response = runtime.session.handle_event(SessionEvent::Key {
        key: session_key,
        state: key_state,
        modifiers,
    });

    if let Some(new_mode) = response.mode_changed
        && let Some(cb) = runtime.on_mode_changed.as_mut()
    {
        cb(new_mode);
    }

    let strategy = runtime.session.effective_output_strategy();

    let process_name = runtime.focus_tracker.current_process_name();
    let (result, consume) = match response.output {
        SessionOutput::PassThrough => return false,
        SessionOutput::Consume => {
            if response.mode_changed.is_some() && modifiers.alt {
                let _ = send_alt_menu_mask();
            }
            return true;
        }
        SessionOutput::Replace(edit) => (
            send_edit_for_process(&edit, None, strategy, process_name, modifiers.shift),
            true,
        ),
        SessionOutput::CommitAndPass { edit } => {
            let trailing = match session_key {
                SessionKey::Char(ch) => Some(TrailingKey::Char(ch)),
                SessionKey::Enter => Some(TrailingKey::Enter),
                SessionKey::Tab => Some(TrailingKey::Tab),
                _ => None,
            };
            (
                send_commit_for_process(&edit, trailing, strategy, process_name, modifiers.shift),
                trailing.is_some(),
            )
        }
    };
    if result.is_err() {
        let _ = runtime.session.handle_event(SessionEvent::MouseClick);
        return false;
    }
    consume
}

unsafe extern "system" fn keyboard_proc(n_code: i32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    if n_code >= 0 {
        let swallowed = catch_unwind(AssertUnwindSafe(|| handle_keyboard_event(w_param, l_param)))
            .unwrap_or(false);
        if swallowed {
            return LRESULT(1);
        }
    }

    // SAFETY: Forwarding unhandled hook events to `CallNextHookEx` is required by Win32.
    unsafe { CallNextHookEx(None, n_code, w_param, l_param) }
}

unsafe extern "system" fn mouse_proc(n_code: i32, w_param: WPARAM, l_param: LPARAM) -> LRESULT {
    if n_code >= 0 {
        let _ = catch_unwind(AssertUnwindSafe(|| {
            if matches!(
                u32::try_from(w_param.0),
                Ok(WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN)
            ) && let Ok(mut guard) = RUNTIME.try_lock()
                && let Some(runtime) = guard.as_mut()
            {
                let _ = runtime.session.handle_event(SessionEvent::MouseClick);
            }
        }));
    }

    // SAFETY: Always forward mouse events to `CallNextHookEx`.
    unsafe { CallNextHookEx(None, n_code, w_param, l_param) }
}

unsafe extern "system" fn win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    let _ = catch_unwind(AssertUnwindSafe(|| {
        if !matches!(event, EVENT_SYSTEM_FOREGROUND | EVENT_OBJECT_FOCUS) || hwnd.is_invalid() {
            return;
        }
        let pid = hwnd_pid(hwnd);
        if should_ignore_focus_pid(pid, std::process::id()) {
            return;
        }
        let process_name = process_name_for_pid(pid);
        let fast_probe = probe_hwnd_style_is_password(hwnd);
        if let Ok(mut guard) = RUNTIME.try_lock()
            && let Some(runtime) = guard.as_mut()
        {
            let generation = if event == EVENT_SYSTEM_FOREGROUND {
                runtime.bypass_latch.reset();
                let (generation, ctx) = runtime.focus_tracker.on_foreground_with_probe(
                    hwnd.0 as isize,
                    process_name.clone(),
                    fast_probe,
                );
                let response = runtime
                    .session
                    .handle_event(SessionEvent::FocusChanged(ctx));
                if let Some(new_mode) = response.mode_changed
                    && let Some(cb) = runtime.on_mode_changed.as_mut()
                {
                    cb(new_mode);
                }

                let now = Instant::now();
                let idle = now.saturating_duration_since(runtime.last_key_event);
                let since_reinstall = now.saturating_duration_since(runtime.last_reinstall);
                if should_reinstall_on_idle_focus(idle, since_reinstall)
                    && let Some(cb) = runtime.on_reinstall_needed.as_mut()
                {
                    cb();
                }
                generation
            } else {
                let (generation, immediate_ctx) = runtime.focus_tracker.on_object_focus_with_probe(
                    hwnd.0 as isize,
                    process_name.clone(),
                    fast_probe,
                );
                if let Some(ctx) = immediate_ctx {
                    let response = runtime
                        .session
                        .handle_event(SessionEvent::FocusChanged(ctx));
                    if let Some(new_mode) = response.mode_changed
                        && let Some(cb) = runtime.on_mode_changed.as_mut()
                    {
                        cb(new_mode);
                    }
                }
                generation
            };

            // Probe password field asynchronously on the worker thread without blocking this callback.
            runtime.pw_worker.submit(generation, hwnd, process_name);
        }
    }));
}
