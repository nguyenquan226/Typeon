//! Hotkey state machine for V/E mode toggling (`Ctrl+Shift` on release, `Alt+Z` on press).

use crate::{KeyState, Modifiers, SessionKey, ToggleHotkey};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HotkeyOutcome {
    None,
    TogglePassThrough,
    ToggleConsume,
    ConsumeOnly,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct HotkeyDetector {
    ctrl_shift_armed: bool,
    alt_z_latched: Option<char>,
}

impl HotkeyDetector {
    pub(crate) fn reset(&mut self) {
        self.ctrl_shift_armed = false;
        self.alt_z_latched = None;
    }

    pub(crate) fn on_key(
        &mut self,
        hotkey: ToggleHotkey,
        key: SessionKey,
        state: KeyState,
        modifiers: Modifiers,
    ) -> HotkeyOutcome {
        match hotkey {
            ToggleHotkey::CtrlShift => {
                self.alt_z_latched = None;
                self.handle_ctrl_shift(key, state, modifiers)
            }
            ToggleHotkey::AltZ => {
                self.ctrl_shift_armed = false;
                if state == KeyState::Down
                    && let SessionKey::Char(ch @ ('z' | 'Z')) = key
                    && modifiers.alt
                    && !modifiers.ctrl
                    && !modifiers.win
                {
                    if self.alt_z_latched == Some(ch) {
                        return HotkeyOutcome::ConsumeOnly;
                    }
                    self.alt_z_latched = Some(ch);
                    HotkeyOutcome::ToggleConsume
                } else if state == KeyState::Up && matches!(key, SessionKey::Char('z' | 'Z')) {
                    if self.alt_z_latched.take().is_some() {
                        HotkeyOutcome::ConsumeOnly
                    } else {
                        HotkeyOutcome::None
                    }
                } else {
                    if state == KeyState::Up && key == SessionKey::Alt {
                        self.alt_z_latched = None;
                    }
                    HotkeyOutcome::None
                }
            }
        }
    }

    fn handle_ctrl_shift(
        &mut self,
        key: SessionKey,
        state: KeyState,
        modifiers: Modifiers,
    ) -> HotkeyOutcome {
        match (key, state) {
            (SessionKey::Ctrl | SessionKey::Shift, KeyState::Down) => {
                if modifiers.ctrl && modifiers.shift && !modifiers.alt && !modifiers.win {
                    self.ctrl_shift_armed = true;
                } else if modifiers.alt || modifiers.win {
                    self.ctrl_shift_armed = false;
                }
                HotkeyOutcome::None
            }
            (SessionKey::Ctrl | SessionKey::Shift, KeyState::Up) => {
                if self.ctrl_shift_armed {
                    self.ctrl_shift_armed = false;
                    HotkeyOutcome::TogglePassThrough
                } else {
                    HotkeyOutcome::None
                }
            }
            (_, KeyState::Down) => {
                // Any non-Ctrl/Shift key pressed in between disarms Ctrl+Shift (e.g. Ctrl+Shift+T).
                self.ctrl_shift_armed = false;
                HotkeyOutcome::None
            }
            (_, KeyState::Up) => HotkeyOutcome::None,
        }
    }
}
