//! OS-independent typing session coordinator for Typeon.
//!
//! Manages word boundaries, reset events, mode priority rules (password fields,
//! excluded apps, per-app rules, remembered modes, global default), V/E toggle hotkeys,
//! text-expansion macros (`FR-12`), and per-word temporary bypass (`FR-16`).

#![forbid(unsafe_code)]

mod hotkey;
pub mod macros;

use std::collections::{HashMap, VecDeque};

use ime_engine::{
    Edit, Engine, EngineConfig, EngineResult, InputMethodKind, KeyInput, ToneStyle, compute_edit,
};

use crate::hotkey::{HotkeyDetector, HotkeyOutcome};
pub use crate::macros::{MacroTable, apply_macro_casing, prefers_clipboard_paste};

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
    /// Left arrow key (moves caret one character leftward when unmodified).
    Left,
    /// Right arrow key (moves caret one character rightward when unmodified).
    Right,
    /// Other navigation/editing keys (Up, Down, Home, End, PageUp, PageDown, Insert, Delete, Escape).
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

/// Strategy used by a platform adapter to replace characters on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OutputStrategy {
    /// Default: send Backspace N times then type the replacement string.
    #[default]
    Backspace,
    /// Insert a neutral sentinel character first to dismiss inline autocomplete selection
    /// (e.g. Chrome/Edge address bar, Excel), then send `backspaces + 1` Backspaces.
    AutocompleteFix,
    /// Select N characters leftward via `Shift+Left` then overwrite them directly.
    ShiftLeft,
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
    /// Optional per-application text output strategy override.
    pub output_strategy: Option<OutputStrategy>,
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
    /// Whether text-expansion macros are enabled.
    pub macro_enabled: bool,
    /// Whether macros also expand while in English mode (never in password fields).
    pub macro_in_english_mode: bool,
    /// Active macro expansion table.
    pub macros: MacroTable,
}

impl Default for SessionConfig {
    fn default() -> Self {
        Self {
            engine: EngineConfig::default(),
            default_mode: InputMode::Vietnamese,
            toggle_hotkey: ToggleHotkey::CtrlShift,
            app_rules: Vec::new(),
            macro_enabled: true,
            macro_in_english_mode: false,
            macros: MacroTable::new(),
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
        /// Pending edit produced by committing the current syllable or expanding a macro.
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

const MAX_HISTORY_ENTRIES: usize = 32;
const MAX_ACTIVE_WORD_CHARS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
enum HistoryEntry {
    Word { raw: String, display: String },
    Literal(char),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SplitWord {
    raw: String,
    display: String,
    /// Number of displayed characters to the left of the caret (`0..display.chars().count()`).
    left_len: usize,
}

/// Stateful typing session coordinating [`Engine`], hotkeys, macros, per-word bypass,
/// and per-app mode rules.
#[derive(Debug, Clone)]
pub struct Session {
    config: SessionConfig,
    engine: Engine,
    global_mode: InputMode,
    current_window: WindowContext,
    remembered_modes: HashMap<String, InputMode>,
    hotkey: HotkeyDetector,
    english_word: String,
    english_word_overflow: bool,
    bypass_word: bool,
    before_caret: VecDeque<HistoryEntry>,
    after_caret: Vec<HistoryEntry>,
    split_word: Option<SplitWord>,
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
            english_word: String::new(),
            english_word_overflow: false,
            bypass_word: false,
            before_caret: VecDeque::new(),
            after_caret: Vec::new(),
            split_word: None,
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

    /// Returns `true` while Vietnamese typing is temporarily bypassed for the current word (`FR-16`).
    #[must_use]
    pub fn is_word_bypassed(&self) -> bool {
        self.bypass_word
    }

    /// Temporarily disables Vietnamese transformation for the remainder of the current word
    /// (automatically re-enabled on the next word boundary, click, or focus change).
    ///
    /// If the current word has already been transformed, returns an [`Edit`] restoring it to
    /// its raw keystrokes immediately.
    pub fn bypass_current_word(&mut self) -> Option<Edit> {
        self.clear_history();
        self.bypass_word = true;
        self.english_word.clear();
        self.english_word_overflow = false;
        let edit = if self.engine.display() != self.engine.raw_keys() {
            Some(compute_edit(self.engine.display(), self.engine.raw_keys()))
        } else {
            None
        };
        self.engine.reset();
        edit
    }

    /// Loads previously persisted per-application V/E modes (keys normalized to lowercase).
    pub fn load_remembered_modes(&mut self, modes: HashMap<String, InputMode>) {
        self.remembered_modes.clear();
        for (proc_name, mode) in modes {
            let trimmed = proc_name.trim();
            if !trimmed.is_empty() {
                self.remembered_modes
                    .insert(trimmed.to_ascii_lowercase(), mode);
            }
        }
    }

    /// Returns the map of remembered per-application V/E modes (lowercase process name -> mode).
    #[must_use]
    pub fn remembered_modes(&self) -> &HashMap<String, InputMode> {
        &self.remembered_modes
    }

    /// Returns the active [`OutputStrategy`] for the currently focused application.
    #[must_use]
    pub fn effective_output_strategy(&self) -> OutputStrategy {
        self.matching_rule()
            .and_then(|r| r.output_strategy)
            .unwrap_or(OutputStrategy::Backspace)
    }

    /// Returns the effective V/E mode for the current window context according to priority rules:
    /// 1. Password field -> always English.
    /// 2. Excluded app -> always English.
    /// 3. Remembered manual mode for the app.
    /// 4. Explicit app rule -> configured default mode.
    /// 5. Global default mode.
    #[must_use]
    pub fn effective_mode(&self) -> InputMode {
        if self.current_window.is_password {
            return InputMode::English;
        }

        if self.matching_rule().is_some_and(|r| r.excluded) {
            return InputMode::English;
        }

        if !self.current_window.process_name.is_empty() {
            let key = self.current_window.process_name.to_ascii_lowercase();
            if let Some(&mode) = self.remembered_modes.get(&key) {
                return mode;
            }
        }

        if let Some(mode) = self.matching_rule().and_then(|rule| rule.mode) {
            return mode;
        }

        self.global_mode
    }

    /// Handles a keyboard, mouse, or focus event and returns the platform action.
    pub fn handle_event(&mut self, event: SessionEvent) -> SessionResponse {
        match event {
            SessionEvent::MouseClick => {
                self.reset_word_state();
                SessionResponse {
                    output: SessionOutput::PassThrough,
                    mode_changed: None,
                }
            }
            SessionEvent::FocusChanged(window) => {
                let prev = self.effective_mode();
                self.reset_word_state();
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

    fn reset_word_state(&mut self) {
        self.clear_history();
        self.engine.reset();
        self.english_word.clear();
        self.english_word_overflow = false;
        self.bypass_word = false;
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
            HotkeyOutcome::ConsumeOnly => {
                return SessionResponse {
                    output: SessionOutput::Consume,
                    mode_changed: None,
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
                self.reset_word_state();
            }
            return SessionResponse {
                output: SessionOutput::PassThrough,
                mode_changed: None,
            };
        }

        // Never buffer or expand anything inside password fields (NFR-05).
        if self.current_window.is_password {
            self.reset_word_state();
            return SessionResponse {
                output: SessionOutput::PassThrough,
                mode_changed: None,
            };
        }

        // Handle English mode (optional macro expansion when enabled and not excluded).
        if self.effective_mode() == InputMode::English {
            self.clear_history();
            self.engine.reset();
            self.bypass_word = false;
            let output = self.handle_english_mode_key(key);
            return SessionResponse {
                output,
                mode_changed: None,
            };
        }

        // Handle temporary 1-word bypass (FR-16).
        if self.bypass_word {
            match key {
                SessionKey::Enter
                | SessionKey::Tab
                | SessionKey::Navigation
                | SessionKey::Left
                | SessionKey::Right => {
                    self.bypass_word = false;
                }
                SessionKey::Char(ch) if !self.is_word_char(ch) => {
                    self.bypass_word = false;
                }
                _ => {}
            }
            return SessionResponse {
                output: SessionOutput::PassThrough,
                mode_changed: None,
            };
        }

        let output = match key {
            SessionKey::Backspace => self.backspace(),
            SessionKey::Left | SessionKey::Right if modifiers.shift => {
                self.reset_word_state();
                SessionOutput::PassThrough
            }
            SessionKey::Left => {
                self.move_left();
                SessionOutput::PassThrough
            }
            SessionKey::Right => {
                self.move_right();
                SessionOutput::PassThrough
            }
            SessionKey::Enter | SessionKey::Tab => {
                let output = self.commit_vietnamese_word(None);
                self.clear_history();
                output
            }
            SessionKey::Navigation => {
                self.reset_word_state();
                SessionOutput::PassThrough
            }
            SessionKey::Ctrl
            | SessionKey::Shift
            | SessionKey::Alt
            | SessionKey::Win
            | SessionKey::Other => SessionOutput::PassThrough,
            SessionKey::Char(ch) => {
                if self.is_word_char(ch) {
                    if self.split_word.is_some() {
                        self.clear_history();
                    }
                    if self.engine.raw_keys().chars().count() >= MAX_ACTIVE_WORD_CHARS {
                        if let Some(mut edit) = self.bypass_current_word() {
                            edit.insert.push(ch);
                            SessionOutput::Replace(edit)
                        } else {
                            SessionOutput::PassThrough
                        }
                    } else {
                        map_engine_result(self.engine.process(KeyInput::Char(ch)))
                    }
                } else {
                    self.commit_vietnamese_word(Some(ch))
                }
            }
        };

        SessionResponse {
            output,
            mode_changed: None,
        }
    }

    fn clear_history(&mut self) {
        self.before_caret.clear();
        self.after_caret.clear();
        self.split_word = None;
    }

    fn push_before(&mut self, entry: HistoryEntry) {
        while self.before_caret.len() >= MAX_HISTORY_ENTRIES {
            self.before_caret.pop_front();
        }
        self.before_caret.push_back(entry);
    }

    fn try_restore_word(&mut self, raw: &str, expected_display: &str) -> bool {
        let mut restored = Engine::new(self.config.engine.clone());
        for ch in raw.chars() {
            restored.process(KeyInput::Char(ch));
        }
        if restored.display() == expected_display {
            self.engine = restored;
            true
        } else {
            false
        }
    }

    fn try_activate_word_at_caret(&mut self) {
        if self.engine.display().is_empty()
            && self.split_word.is_none()
            && matches!(self.before_caret.back(), Some(HistoryEntry::Word { .. }))
            && let Some(HistoryEntry::Word { raw, display }) = self.before_caret.pop_back()
            && !self.try_restore_word(&raw, &display)
        {
            self.clear_history();
        }
    }

    fn backspace(&mut self) -> SessionOutput {
        if self.split_word.is_some() {
            self.clear_history();
            return SessionOutput::PassThrough;
        }
        if !self.engine.display().is_empty() {
            return map_engine_result(self.engine.process(KeyInput::Backspace));
        }
        match self.before_caret.pop_back() {
            Some(HistoryEntry::Literal(_)) => self.try_activate_word_at_caret(),
            Some(HistoryEntry::Word { raw, display }) => {
                if self.try_restore_word(&raw, &display) {
                    return map_engine_result(self.engine.process(KeyInput::Backspace));
                }
                self.clear_history();
            }
            None => self.clear_history(),
        }
        SessionOutput::PassThrough
    }

    fn move_left(&mut self) {
        if !self.engine.display().is_empty() {
            let raw = self.engine.raw_keys().to_string();
            let display = self.engine.display().to_string();
            let left_len = display.chars().count().saturating_sub(1);
            self.engine.reset();
            self.split_word = Some(SplitWord {
                raw,
                display,
                left_len,
            });
            return;
        }
        if let Some(mut sw) = self.split_word.take() {
            if sw.left_len > 0 {
                sw.left_len -= 1;
                self.split_word = Some(sw);
                return;
            }
            self.after_caret.push(HistoryEntry::Word {
                raw: sw.raw,
                display: sw.display,
            });
        }
        match self.before_caret.pop_back() {
            Some(HistoryEntry::Literal(c)) => {
                self.after_caret.push(HistoryEntry::Literal(c));
                self.try_activate_word_at_caret();
            }
            Some(HistoryEntry::Word { raw, display }) => {
                let left_len = display.chars().count().saturating_sub(1);
                self.split_word = Some(SplitWord {
                    raw,
                    display,
                    left_len,
                });
            }
            None => self.clear_history(),
        }
    }

    fn move_right(&mut self) {
        if let Some(mut sw) = self.split_word.take() {
            sw.left_len += 1;
            if sw.left_len >= sw.display.chars().count() {
                if !self.try_restore_word(&sw.raw, &sw.display) {
                    self.clear_history();
                }
            } else {
                self.split_word = Some(sw);
            }
            return;
        }
        if !self.engine.display().is_empty() {
            let raw = self.engine.raw_keys().to_string();
            let display = self.engine.display().to_string();
            self.engine.reset();
            self.push_before(HistoryEntry::Word { raw, display });
        }
        match self.after_caret.pop() {
            Some(HistoryEntry::Literal(c)) => self.push_before(HistoryEntry::Literal(c)),
            Some(HistoryEntry::Word { raw, display }) => {
                if display.chars().count() <= 1 {
                    if !self.try_restore_word(&raw, &display) {
                        self.clear_history();
                    }
                } else {
                    self.split_word = Some(SplitWord {
                        raw,
                        display,
                        left_len: 1,
                    });
                }
            }
            None => self.clear_history(),
        }
    }

    fn commit_vietnamese_word(&mut self, boundary: Option<char>) -> SessionOutput {
        if self.split_word.is_some() {
            self.clear_history();
            return SessionOutput::PassThrough;
        }
        let raw = self.engine.raw_keys().to_string();
        let display = self.engine.display().to_string();
        if self.config.macro_enabled
            && !display.is_empty()
            && let Some(expanded) = self.config.macros.expand(&display).or_else(|| {
                if raw != display {
                    self.config.macros.expand(&raw)
                } else {
                    None
                }
            })
        {
            let edit = compute_edit(&display, &expanded);
            self.engine.reset();
            if let Some(ch) = boundary {
                if expanded.contains('\n') || expanded.chars().count() > MAX_HISTORY_ENTRIES {
                    self.clear_history();
                } else {
                    for c in expanded.chars() {
                        self.push_before(HistoryEntry::Literal(c));
                    }
                    self.push_before(HistoryEntry::Literal(ch));
                }
            }
            return SessionOutput::CommitAndPass { edit };
        }

        let edit = self.engine.commit();
        if let Some(ch) = boundary {
            if edit.is_some() {
                for c in raw.chars() {
                    self.push_before(HistoryEntry::Literal(c));
                }
            } else if !display.is_empty() {
                self.push_before(HistoryEntry::Word { raw, display });
            }
            self.push_before(HistoryEntry::Literal(ch));
        }
        match edit {
            Some(edit) => SessionOutput::CommitAndPass { edit },
            None => SessionOutput::PassThrough,
        }
    }

    fn handle_english_mode_key(&mut self, key: SessionKey) -> SessionOutput {
        let allow_macro = self.config.macro_enabled
            && self.config.macro_in_english_mode
            && !self.is_mode_locked()
            && !self.config.macros.is_empty();

        if !allow_macro {
            self.english_word.clear();
            self.english_word_overflow = false;
            return SessionOutput::PassThrough;
        }

        match key {
            SessionKey::Char(ch) if ch.is_alphanumeric() => {
                if !self.english_word_overflow {
                    if self.english_word.chars().count() < MAX_ACTIVE_WORD_CHARS {
                        self.english_word.push(ch);
                    } else {
                        self.english_word.clear();
                        self.english_word_overflow = true;
                    }
                }
                SessionOutput::PassThrough
            }
            SessionKey::Backspace => {
                self.english_word.pop();
                SessionOutput::PassThrough
            }
            SessionKey::Enter | SessionKey::Tab | SessionKey::Char(_) => {
                let output = if let Some(expanded) = self.config.macros.expand(&self.english_word) {
                    let edit = compute_edit(&self.english_word, &expanded);
                    SessionOutput::CommitAndPass { edit }
                } else {
                    SessionOutput::PassThrough
                };
                self.english_word.clear();
                self.english_word_overflow = false;
                output
            }
            SessionKey::Navigation | SessionKey::Left | SessionKey::Right => {
                self.english_word.clear();
                self.english_word_overflow = false;
                SessionOutput::PassThrough
            }
            SessionKey::Ctrl
            | SessionKey::Shift
            | SessionKey::Alt
            | SessionKey::Win
            | SessionKey::Other => SessionOutput::PassThrough,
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
        self.clear_history();
        if self.is_mode_locked() {
            return None;
        }
        let next = match self.effective_mode() {
            InputMode::Vietnamese => InputMode::English,
            InputMode::English => InputMode::Vietnamese,
        };
        self.reset_word_state();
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
        self.clear_history();
        self.config.engine.input_method = method;
        self.engine = Engine::new(self.config.engine.clone());
        self.bypass_word = false;
    }

    /// Switches the active tone placement rule (Old or New) and resets the current syllable buffer.
    pub fn set_tone_style(&mut self, style: ToneStyle) {
        self.clear_history();
        self.config.engine.tone_style = style;
        self.engine = Engine::new(self.config.engine.clone());
        self.bypass_word = false;
    }

    /// Enables or disables Vietnamese spell checking and invalid-word restoration.
    pub fn set_spell_check(&mut self, enabled: bool) {
        self.clear_history();
        self.config.engine.spell_check = enabled;
        self.config.engine.restore_invalid = enabled;
        self.engine = Engine::new(self.config.engine.clone());
        self.bypass_word = false;
    }
}

fn map_engine_result(res: EngineResult) -> SessionOutput {
    match res {
        EngineResult::PassThrough => SessionOutput::PassThrough,
        EngineResult::Replace(edit) => SessionOutput::Replace(edit),
    }
}
