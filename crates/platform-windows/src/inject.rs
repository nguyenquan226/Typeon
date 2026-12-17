//! Unicode text injection via Win32 `SendInput` (`KEYEVENTF_UNICODE`).

use ime_engine::Edit;

/// Platform-independent representation of a single synthetic keyboard event to emit via `SendInput`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectEvent {
    /// Virtual Backspace key down.
    BackspaceDown,
    /// Virtual Backspace key up.
    BackspaceUp,
    /// Virtual Enter/Return key down (used for `\n` in multiline macros).
    EnterDown,
    /// Virtual Enter/Return key up.
    EnterUp,
    /// UTF-16 code unit key down (`KEYEVENTF_UNICODE`).
    UnicodeDown(u16),
    /// UTF-16 code unit key up (`KEYEVENTF_UNICODE | KEYEVENTF_KEYUP`).
    UnicodeUp(u16),
}

/// Converts an [`Edit`] (plus an optional trailing character to re-emit after committing)
/// into the flat sequence of [`InjectEvent`]s to send in a single `SendInput` batch.
#[must_use]
pub fn build_edit_events(edit: &Edit, trailing_char: Option<char>) -> Vec<InjectEvent> {
    let mut events = Vec::with_capacity(edit.backspaces * 2 + edit.insert.len() * 2 + 4);

    for _ in 0..edit.backspaces {
        events.push(InjectEvent::BackspaceDown);
        events.push(InjectEvent::BackspaceUp);
    }

    let mut utf16_buf = [0u16; 2];
    for ch in edit.insert.chars() {
        if ch == '\n' {
            events.push(InjectEvent::EnterDown);
            events.push(InjectEvent::EnterUp);
            continue;
        }
        if ch == '\r' {
            continue;
        }
        for unit in ch.encode_utf16(&mut utf16_buf).iter().copied() {
            events.push(InjectEvent::UnicodeDown(unit));
            events.push(InjectEvent::UnicodeUp(unit));
        }
    }

    if let Some(ch) = trailing_char {
        for unit in ch.encode_utf16(&mut utf16_buf).iter().copied() {
            events.push(InjectEvent::UnicodeDown(unit));
            events.push(InjectEvent::UnicodeUp(unit));
        }
    }

    events
}

#[cfg(windows)]
mod win32 {
    use core::mem::size_of;

    use ime_engine::Edit;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
        KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_BACK, VK_RETURN,
    };

    use super::{InjectEvent, build_edit_events};
    use crate::keymap::INJECTED_EXTRA_INFO;

    fn make_key_input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: INJECTED_EXTRA_INFO,
                },
            },
        }
    }

    /// Sends the given [`Edit`] (and optional trailing character) in a single Win32 `SendInput` call.
    ///
    /// Returns `Ok(())` when all events were queued, or `Err(sent)` if `SendInput` accepted fewer
    /// events than requested.
    pub fn send_edit(edit: &Edit, trailing_char: Option<char>) -> Result<(), u32> {
        let events = build_edit_events(edit, trailing_char);
        if events.is_empty() {
            return Ok(());
        }

        let inputs: Vec<INPUT> = events
            .into_iter()
            .map(|ev| match ev {
                InjectEvent::BackspaceDown => make_key_input(VK_BACK, 0, KEYBD_EVENT_FLAGS(0)),
                InjectEvent::BackspaceUp => make_key_input(VK_BACK, 0, KEYEVENTF_KEYUP),
                InjectEvent::EnterDown => make_key_input(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)),
                InjectEvent::EnterUp => make_key_input(VK_RETURN, 0, KEYEVENTF_KEYUP),
                InjectEvent::UnicodeDown(unit) => {
                    make_key_input(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE)
                }
                InjectEvent::UnicodeUp(unit) => {
                    make_key_input(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)
                }
            })
            .collect();

        let cb_size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
        if cb_size == 0 {
            return Err(0);
        }

        // SAFETY: `inputs` is a valid contiguous slice of `INPUT` structs with exact `cb_size`.
        let sent = unsafe { SendInput(&inputs, cb_size) };
        if usize::try_from(sent).ok() == Some(inputs.len()) {
            Ok(())
        } else {
            Err(sent)
        }
    }
}

#[cfg(windows)]
pub use win32::send_edit;
