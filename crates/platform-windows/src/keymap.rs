//! Virtual-key to [`ime_core::SessionKey`] mapping and self-injected event tagging.

use ime_core::{KeyState, Modifiers, SessionKey};

/// Virtual-key code for the US keyboard grave/tilde key (`VK_OEM_3`).
pub const VK_OEM_3: u32 = 0xC0;

/// Returns whether the event is the Alt+grave single-word bypass hotkey.
#[must_use]
pub const fn is_word_bypass_hotkey(vk: u32, key_state: KeyState, modifiers: Modifiers) -> bool {
    vk == VK_OEM_3
        && matches!(key_state, KeyState::Down)
        && modifiers.alt
        && !modifiers.ctrl
        && !modifiers.shift
        && !modifiers.win
}

/// Magic tag placed in `dwExtraInfo` on synthetic `SendInput` events so the keyboard hook
/// recognizes and ignores its own injected keystrokes.
pub const INJECTED_EXTRA_INFO: usize = 0x5459_5045;

/// Returns `true` when `dw_extra_info` matches [`INJECTED_EXTRA_INFO`].
#[must_use]
pub const fn is_self_injected(dw_extra_info: usize) -> bool {
    dw_extra_info == INJECTED_EXTRA_INFO
}

/// Translates a Windows virtual-key code (`VK_*`) and Shift/CapsLock state into a [`SessionKey`].
#[must_use]
pub const fn vk_to_session_key(vk: u32, shift: bool, caps_lock: bool) -> SessionKey {
    match vk {
        // ASCII letters 'A'..'Z' (0x41..=0x5A)
        0x41..=0x5A => {
            let uppercase = shift ^ caps_lock;
            let offset = (vk - 0x41) as u8;
            let byte = if uppercase {
                b'A' + offset
            } else {
                b'a' + offset
            };
            SessionKey::Char(byte as char)
        }
        // Top-row digits '0'..'9' (0x30..=0x39)
        0x30 => SessionKey::Char(if shift { ')' } else { '0' }),
        0x31 => SessionKey::Char(if shift { '!' } else { '1' }),
        0x32 => SessionKey::Char(if shift { '@' } else { '2' }),
        0x33 => SessionKey::Char(if shift { '#' } else { '3' }),
        0x34 => SessionKey::Char(if shift { '$' } else { '4' }),
        0x35 => SessionKey::Char(if shift { '%' } else { '5' }),
        0x36 => SessionKey::Char(if shift { '^' } else { '6' }),
        0x37 => SessionKey::Char(if shift { '&' } else { '7' }),
        0x38 => SessionKey::Char(if shift { '*' } else { '8' }),
        0x39 => SessionKey::Char(if shift { '(' } else { '9' }),

        // Numpad digits and operators
        0x60..=0x69 => SessionKey::Char((b'0' + (vk - 0x60) as u8) as char),
        0x6A => SessionKey::Char('*'),
        0x6B => SessionKey::Char('+'),
        0x6C => SessionKey::Char(','),
        0x6D => SessionKey::Char('-'),
        0x6E => SessionKey::Char('.'),
        0x6F => SessionKey::Char('/'),

        // Control & whitespace keys
        0x08 => SessionKey::Backspace, // VK_BACK
        0x09 => SessionKey::Tab,       // VK_TAB
        0x0D => SessionKey::Enter,     // VK_RETURN
        0x20 => SessionKey::Char(' '), // VK_SPACE

        // Navigation & cursor-moving keys
        0x25 => SessionKey::Left, // VK_LEFT
        0x27 => SessionKey::Right, // VK_RIGHT
        0x1B // VK_ESCAPE
        | 0x21..=0x24 // PageUp, PageDown, End, Home
        | 0x26 // VK_UP
        | 0x28 // VK_DOWN
        | 0x2D // VK_INSERT
        | 0x2E // VK_DELETE
        => SessionKey::Navigation,

        // Modifier keys
        0x10 | 0xA0 | 0xA1 => SessionKey::Shift, // VK_SHIFT / LSHIFT / RSHIFT
        0x11 | 0xA2 | 0xA3 => SessionKey::Ctrl,  // VK_CONTROL / LCONTROL / RCONTROL
        0x12 | 0xA4 | 0xA5 => SessionKey::Alt,   // VK_MENU / LMENU / RMENU
        0x5B | 0x5C => SessionKey::Win,          // VK_LWIN / VK_RWIN

        // Common US OEM punctuation keys
        0xBA => SessionKey::Char(if shift { ':' } else { ';' }),  // VK_OEM_1
        0xBB => SessionKey::Char(if shift { '+' } else { '=' }),  // VK_OEM_PLUS
        0xBC => SessionKey::Char(if shift { '<' } else { ',' }),  // VK_OEM_COMMA
        0xBD => SessionKey::Char(if shift { '_' } else { '-' }),  // VK_OEM_MINUS
        0xBE => SessionKey::Char(if shift { '>' } else { '.' }),  // VK_OEM_PERIOD
        0xBF => SessionKey::Char(if shift { '?' } else { '/' }),  // VK_OEM_2
        VK_OEM_3 => SessionKey::Char(if shift { '~' } else { '`' }),
        0xDB => SessionKey::Char(if shift { '{' } else { '[' }),  // VK_OEM_4
        0xDC => SessionKey::Char(if shift { '|' } else { '\\' }), // VK_OEM_5
        0xDD => SessionKey::Char(if shift { '}' } else { ']' }),  // VK_OEM_6
        0xDE => SessionKey::Char(if shift { '"' } else { '\'' }), // VK_OEM_7

        0xE2 => SessionKey::Char(if shift { '|' } else { '\\' }), // VK_OEM_102

        _ => SessionKey::Other,
    }
}

/// Action returned by the Alt+grave bypass latch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BypassLatchAction {
    /// Trigger the bypass restore and consume the key.
    Trigger,
    /// Consume a repeated keydown or matching keyup.
    Consume,
    /// Continue normal key processing.
    PassThrough,
}

/// Latches the grave key until release or focus reset.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BypassKeyLatch {
    latched: bool,
}

impl BypassKeyLatch {
    /// Handles a key event, consuming repeats and release even after Alt is released.
    pub fn on_key(
        &mut self,
        vk: u32,
        key_state: KeyState,
        modifiers: Modifiers,
        is_vietnamese: bool,
    ) -> BypassLatchAction {
        if self.latched && vk == VK_OEM_3 {
            if key_state == KeyState::Up {
                self.latched = false;
            }
            return BypassLatchAction::Consume;
        }
        if !self.latched && is_vietnamese && is_word_bypass_hotkey(vk, key_state, modifiers) {
            self.latched = true;
            return BypassLatchAction::Trigger;
        }
        BypassLatchAction::PassThrough
    }

    /// Clears the latch after a foreground window change.
    pub fn reset(&mut self) {
        self.latched = false;
    }
}
