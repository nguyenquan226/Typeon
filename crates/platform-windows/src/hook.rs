//! Low-level Win32 keyboard (`WH_KEYBOARD_LL`) and mouse (`WH_MOUSE_LL`) hook runtime.

use core::fmt;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Mutex;

use ime_core::{
    InputMode, KeyState, Modifiers, Session, SessionConfig, SessionEvent, SessionKey, SessionOutput,
};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, VK_CAPITAL, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, MSG, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_KEYUP,
    WM_LBUTTONDOWN, WM_MBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::inject::send_edit;
use crate::keymap::{is_self_injected, vk_to_session_key};

type ModeCallback = Box<dyn FnMut(InputMode) + Send>;

struct HookRuntime {
    session: Session,
    on_mode_changed: Option<ModeCallback>,
}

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

struct HookGuard {
    kb_hook: HHOOK,
    mouse_hook: HHOOK,
}

impl Drop for HookGuard {
    fn drop(&mut self) {
        // SAFETY: Both hook handles were successfully returned by `SetWindowsHookExW`
        // on this thread and have not yet been unhooked.
        unsafe {
            let _ = UnhookWindowsHookEx(self.kb_hook);
            let _ = UnhookWindowsHookEx(self.mouse_hook);
        }
        if let Ok(mut guard) = RUNTIME.lock() {
            *guard = None;
        }
    }
}

/// Low-level Windows keyboard and mouse hook runner.
pub struct WindowsHook;

impl WindowsHook {
    /// Installs `WH_KEYBOARD_LL` and `WH_MOUSE_LL`, runs the Win32 message loop on the
    /// current thread until `WM_QUIT`, and automatically unhooks on exit.
    pub fn run(
        config: SessionConfig,
        on_mode_changed: Option<ModeCallback>,
    ) -> Result<(), HookError> {
        {
            let mut guard = RUNTIME.lock().map_err(|_| HookError::AlreadyRunning)?;
            if guard.is_some() {
                return Err(HookError::AlreadyRunning);
            }
            *guard = Some(HookRuntime {
                session: Session::new(config),
                on_mode_changed,
            });
        }

        // SAFETY: Passing `None` queries the current executable module handle.
        let module = unsafe { GetModuleHandleW(None) }
            .map_err(|e| HookError::ModuleHandle(e.to_string()))?;
        let hinstance = HINSTANCE(module.0);

        // SAFETY: `keyboard_proc` has the exact `HOOKPROC` ABI and catches all panics.
        let kb_hook =
            unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), Some(hinstance), 0) }
                .map_err(|e| {
                if let Ok(mut guard) = RUNTIME.lock() {
                    *guard = None;
                }
                HookError::KeyboardHookInstall(e.to_string())
            })?;

        // SAFETY: `mouse_proc` has the exact `HOOKPROC` ABI and catches all panics.
        let mouse_hook =
            unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), Some(hinstance), 0) }
                .map_err(|e| {
                    // SAFETY: `kb_hook` was just installed above and must be cleaned up on error.
                    unsafe {
                        let _ = UnhookWindowsHookEx(kb_hook);
                    }
                    if let Ok(mut guard) = RUNTIME.lock() {
                        *guard = None;
                    }
                    HookError::MouseHookInstall(e.to_string())
                })?;

        let _guard = HookGuard {
            kb_hook,
            mouse_hook,
        };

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

    match response.output {
        SessionOutput::PassThrough => false,
        SessionOutput::Consume => true,
        SessionOutput::Replace(edit) => send_edit(&edit, None).is_ok(),
        SessionOutput::CommitAndPass { edit } => {
            let trailing = match session_key {
                SessionKey::Char(ch) => Some(ch),
                _ => None,
            };
            if trailing.is_some() {
                send_edit(&edit, trailing).is_ok()
            } else {
                let _ = send_edit(&edit, None);
                false
            }
        }
    }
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
