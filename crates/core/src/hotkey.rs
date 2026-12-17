//! Hotkey state machine for V/E mode toggling (`Ctrl+Shift` on release, `Alt+Z` on press).

use crate::{KeyState, Modifiers, SessionKey, ToggleHotkey};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum HotkeyOutcome {
    None,
    TogglePassThrough,
    ToggleConsume,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct HotkeyDetector {
    ctrl_shift_armed: bool,
}

impl HotkeyDetector {
    pub(crate) fn reset(&mut self) {
        self.ctrl_shift_armed = false;
    }

    pub(crate) fn on_key(
        &mut self,
        hotkey: ToggleHotkey,
        key: SessionKey,
        state: KeyState,
        modifiers: Modifiers,
    ) -> HotkeyOutcome {
        match hotkey {
            ToggleHotkey::CtrlShift => self.handle_ctrl_shift(key, state, modifiers),
            ToggleHotkey::AltZ => {
                self.ctrl_shift_armed = false;
                if state == KeyState::Down
                    && matches!(key, SessionKey::Char('z' | 'Z'))
                    && modifiers.alt
                    && !modifiers.ctrl
                    && !modifiers.win
                {
                    HotkeyOutcome::ToggleConsume
                } else {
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
