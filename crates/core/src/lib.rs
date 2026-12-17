//! OS-independent typing session coordinator for Typeon.
//!
//! Manages word boundaries, reset events, mode priority rules (password fields,
//! excluded apps, per-app rules, remembered modes, global default), and V/E toggle hotkeys.

#![forbid(unsafe_code)]

mod hotkey;

use std::collections::HashMap;

use ime_engine::{Edit, Engine, EngineConfig, EngineResult, InputMethodKind, KeyInput, ToneStyle};

use crate::hotkey::{HotkeyDetector, HotkeyOutcome};

/// Active typing mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputMode {
    /// Vietnamese typing enabled.
    #[default]
    Vietnamese,
    /// Direct English passthrough.
    English,
}

/// Hotkey used to toggle between Vietnamese and English modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToggleHotkey {
    /// `Ctrl+Shift` triggered on key release only when no other key was pressed in between.
    #[default]
    CtrlShift,
    /// `Alt+Z` triggered on key press.
    AltZ,
}

/// Modifier key state accompanying a key event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Modifiers {
    /// Control key is held.
    pub ctrl: bool,
    /// Shift key is held.
    pub shift: bool,
    /// Alt key is held.
    pub alt: bool,
    /// Windows / Super key is held.
    pub win: bool,
}

/// Logical key identifier fed into [`Session::handle_event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionKey {
    /// A printable character (letter, digit, space, or punctuation).
    Char(char),
    /// Backspace key.
    Backspace,
    /// Enter / Return key.
    Enter,
    /// Tab key.
    Tab,
    /// Cursor navigation or non-character editing key (arrows, Home, End, Delete, Escape, etc.).
    Navigation,
    /// Left or right Control key.
    Ctrl,
    /// Left or right Shift key.
    Shift,
    /// Left or right Alt key.
    Alt,
    /// Left or right Windows / Super key.
    Win,
    /// Any other non-printable key (function keys, CapsLock, etc.).
    Other,
}

/// Key transition direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyState {
    /// Key pressed down.
    Down,
    /// Key released.
    Up,
}

/// Context describing the currently focused window/control.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct WindowContext {
    /// Executable name of the focused process (e.g. `"Code.exe"`), matched case-insensitively.
    pub process_name: String,
    /// Whether the focused control is a password input field.
    pub is_password: bool,
}

/// Per-application typing rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppRule {
    /// Target executable name (matched case-insensitively).
    pub process_name: String,
    /// If true, Vietnamese typing is always disabled for this application.
    pub excluded: bool,
    /// Explicit mode override for this application when not excluded.
    pub mode: Option<InputMode>,
}

/// Configuration for [`Session`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionConfig {
    /// Underlying syllable engine configuration.
    pub engine: EngineConfig,
    /// Global default typing mode.
    pub default_mode: InputMode,
    /// Hotkey to toggle between Vietnamese and English modes.
    pub toggle_hotkey: ToggleHotkey,
    /// Per-application rules (exclusion list and mode overrides).
    pub app_rules: Vec<AppRule>,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            engine: EngineConfig::default(),
            default_mode: InputMode::Vietnamese,
            toggle_hotkey: ToggleHotkey::CtrlShift,
            app_rules: Vec::new(),
        }
    }
}

/// Input event delivered from a platform adapter into [`Session`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionEvent {
    /// Keyboard key press or release.
    Key {
        /// Key involved in the event.
        key: SessionKey,
        /// Whether the key was pressed or released.
        state: KeyState,
        /// Active modifier keys during this event.
        modifiers: Modifiers,
    },
    /// Any mouse button click (resets the active syllable buffer).
    MouseClick,
    /// Foreground window or focused control changed.
    FocusChanged(WindowContext),
}

/// Action the platform adapter should take for the triggering key event.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionOutput {
    /// Let the original key pass through to the target application.
    PassThrough,
    /// Swallow the original key and apply the given [`Edit`].
    Replace(Edit),
    /// Swallow the word-break key, apply `edit` first, and then re-emit the word-break key.
    CommitAndPass {
        /// Pending edit produced by committing the current syllable.
        edit: Edit,
    },
    /// Swallow the key without emitting any text (e.g. `Alt+Z` toggle hotkey).
    Consume,
}

/// Result of handling a [`SessionEvent`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionResponse {
    /// How the platform adapter should handle the event.
    pub output: SessionOutput,
    /// Present when this event caused the effective V/E mode to change.
    pub mode_changed: Option<InputMode>,
}

/// Stateful typing session coordinating [`Engine`], hotkeys, and per-app mode rules.
#[derive(Debug, Clone)]
pub struct Session {
    config: SessionConfig,
    engine: Engine,
    global_mode: InputMode,
    current_window: WindowContext,
    remembered_modes: HashMap<String, InputMode>,
    hotkey: HotkeyDetector,
}

impl Session {
    /// Creates a new typing session with the given configuration.
    #[must_use]
    pub fn new(config: SessionConfig) -> Self {
        let engine = Engine::new(config.engine.clone());
        let global_mode = config.default_mode;
        Self {
            config,
            engine,
            global_mode,
            current_window: WindowContext::default(),
            remembered_modes: HashMap::new(),
            hotkey: HotkeyDetector::default(),
        }
    }

    /// Returns the active session configuration.
    #[must_use]
    pub fn config(&self) -> &SessionConfig {
        &self.config
    }

    /// Returns the currently displayed syllable text from the underlying engine.
    #[must_use]
    pub fn display(&self) -> &str {
        self.engine.display()
    }

    /// Returns the effective V/E mode for the current window context according to priority rules:
    /// 1. Password field -> always English.
    /// 2. Excluded app -> always English.
    /// 3. Explicit app rule -> rule's mode.
    /// 4. Remembered mode for the app.
    /// 5. Global default mode.
    #[must_use]
    pub fn effective_mode(&self) -> InputMode {
        if self.current_window.is_password {
            return InputMode::English;
        }

        if let Some(rule) = self.matching_rule() {
            if rule.excluded {
                return InputMode::English;
            }
            if let Some(mode) = rule.mode {
                return mode;
            }
        }

        if !self.current_window.process_name.is_empty() {
            let key = self.current_window.process_name.to_ascii_lowercase();
            if let Some(&mode) = self.remembered_modes.get(&key) {
                return mode;
            }
        }

        self.global_mode
    }

    /// Handles a keyboard, mouse, or focus event and returns the platform action.
    pub fn handle_event(&mut self, event: SessionEvent) -> SessionResponse {
        match event {
            SessionEvent::MouseClick => {
                self.engine.reset();
                SessionResponse {
                    output: SessionOutput::PassThrough,
                    mode_changed: None,
                }
            }
            SessionEvent::FocusChanged(window) => {
                let prev = self.effective_mode();
                self.engine.reset();
                self.hotkey.reset();
                self.current_window = window;
                let next = self.effective_mode();
                SessionResponse {
                    output: SessionOutput::PassThrough,
                    mode_changed: (next != prev).then_some(next),
                }
            }
            SessionEvent::Key {
                key,
                state,
                modifiers,
            } => self.handle_key(key, state, modifiers),
        }
    }

    fn handle_key(
        &mut self,
        key: SessionKey,
        state: KeyState,
        modifiers: Modifiers,
    ) -> SessionResponse {
        match self
            .hotkey
            .on_key(self.config.toggle_hotkey, key, state, modifiers)
        {
            HotkeyOutcome::ToggleConsume => {
                let mode_changed = self.toggle_mode();
                return SessionResponse {
                    output: SessionOutput::Consume,
                    mode_changed,
                };
            }
            HotkeyOutcome::TogglePassThrough => {
                let mode_changed = self.toggle_mode();
                return SessionResponse {
                    output: SessionOutput::PassThrough,
                    mode_changed,
                };
            }
            HotkeyOutcome::None => {}
        }

        if state == KeyState::Up {
            return SessionResponse {
                output: SessionOutput::PassThrough,
                mode_changed: None,
            };
        }

        // Modifier shortcuts (Ctrl/Alt/Win) reset the syllable buffer and pass through.
        if modifiers.ctrl || modifiers.alt || modifiers.win {
            if !matches!(
                key,
                SessionKey::Ctrl | SessionKey::Shift | SessionKey::Alt | SessionKey::Win
            ) {
                self.engine.reset();
            }
            return SessionResponse {
                output: SessionOutput::PassThrough,
                mode_changed: None,
            };
        }

        // In English mode (including password fields and excluded apps), never buffer or transform.
        if self.effective_mode() == InputMode::English {
            self.engine.reset();
            return SessionResponse {
                output: SessionOutput::PassThrough,
                mode_changed: None,
            };
        }

        let output = match key {
            SessionKey::Backspace => map_engine_result(self.engine.process(KeyInput::Backspace)),
            SessionKey::Enter | SessionKey::Tab => match self.engine.commit() {
                Some(edit) => SessionOutput::CommitAndPass { edit },
                None => SessionOutput::PassThrough,
            },
            SessionKey::Navigation => {
                self.engine.reset();
                SessionOutput::PassThrough
            }
            SessionKey::Ctrl
            | SessionKey::Shift
            | SessionKey::Alt
            | SessionKey::Win
            | SessionKey::Other => SessionOutput::PassThrough,
            SessionKey::Char(ch) => {
                if self.is_word_char(ch) {
                    map_engine_result(self.engine.process(KeyInput::Char(ch)))
                } else {
                    match self.engine.commit() {
                        Some(edit) => SessionOutput::CommitAndPass { edit },
                        None => SessionOutput::PassThrough,
                    }
                }
            }
        };

        SessionResponse {
            output,
            mode_changed: None,
        }
    }

    fn is_word_char(&self, ch: char) -> bool {
        if ch.is_alphabetic() {
            true
        } else if ch.is_ascii_digit() {
            self.config.engine.input_method == InputMethodKind::Vni
        } else {
            false
        }
    }

    fn matching_rule(&self) -> Option<&AppRule> {
        if self.current_window.process_name.is_empty() {
            return None;
        }
        self.config.app_rules.iter().find(|r| {
            r.process_name
                .eq_ignore_ascii_case(&self.current_window.process_name)
        })
    }

    fn is_mode_locked(&self) -> bool {
        if self.current_window.is_password {
            return true;
        }
        self.matching_rule().is_some_and(|r| r.excluded)
    }

    /// Toggles the active mode between Vietnamese and English for the current window/global
    /// state, unless locked by a password field or excluded app rule.
    pub fn toggle_mode(&mut self) -> Option<InputMode> {
        if self.is_mode_locked() {
            return None;
        }
        let next = match self.effective_mode() {
            InputMode::Vietnamese => InputMode::English,
            InputMode::English => InputMode::Vietnamese,
        };
        self.engine.reset();
        if !self.current_window.process_name.is_empty() {
            let key = self.current_window.process_name.to_ascii_lowercase();
            self.remembered_modes.insert(key, next);
        } else {
            self.global_mode = next;
        }
        Some(next)
    }

    /// Switches the active input method (Telex or VNI) and resets the current syllable buffer.
    pub fn set_input_method(&mut self, method: InputMethodKind) {
        self.config.engine.input_method = method;
        self.engine = Engine::new(self.config.engine.clone());
    }

    /// Switches the active tone placement rule (Old or New) and resets the current syllable buffer.
    pub fn set_tone_style(&mut self, style: ToneStyle) {
        self.config.engine.tone_style = style;
        self.engine = Engine::new(self.config.engine.clone());
    }
}

fn map_engine_result(res: EngineResult) -> SessionOutput {
    match res {
        EngineResult::PassThrough => SessionOutput::PassThrough,
        EngineResult::Replace(edit) => SessionOutput::Replace(edit),
    }
}
