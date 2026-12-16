//! OS-independent Vietnamese syllable and input method engine.
//!
//! This crate has no OS dependencies and forbids `unsafe` code.

#![forbid(unsafe_code)]

/// Tone mark of a Vietnamese syllable.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    /// No tone mark (ngang).
    #[default]
    Level,
    /// Acute accent (sắc).
    Acute,
    /// Grave accent (huyền).
    Grave,
    /// Hook above (hỏi).
    Hook,
    /// Tilde (ngã).
    Tilde,
    /// Dot below (nặng).
    Dot,
}

/// Rule for tone placement on `oa`, `oe`, `uy` without a coda.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToneStyle {
    /// Traditional style: `òa`, `òe`, `úy`.
    #[default]
    Old,
    /// Modern style: `oà`, `oè`, `uý`.
    New,
}

/// Supported Vietnamese input methods.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InputMethodKind {
    /// Telex input method.
    #[default]
    Telex,
    /// VNI input method.
    Vni,
}

/// Configuration for [`Engine`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EngineConfig {
    /// Active input method.
    pub input_method: InputMethodKind,
    /// Tone placement rule.
    pub tone_style: ToneStyle,
}

/// Structured representation of a Vietnamese syllable.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Syllable {
    /// Initial consonant cluster (e.g. `""`, `"ng"`, `"qu"`, `"gi"`).
    pub onset: String,
    /// Vowel nucleus (e.g. `"a"`, `"iê"`, `"ươ"`).
    pub nucleus: String,
    /// Final consonant or glide (e.g. `""`, `"n"`, `"ng"`, `"ch"`, `"i"`, `"u"`).
    pub coda: String,
    /// Tone mark of the syllable.
    pub tone: Tone,
}

/// Key event fed into [`Engine::process`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyInput {
    /// A printable character key.
    Char(char),
    /// The Backspace key.
    Backspace,
}

/// Minimal text edit to transform the currently displayed word into the new one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    /// Number of Unicode scalar values (`char`s, NFC) to delete before inserting.
    pub backspaces: usize,
    /// Replacement text to insert (NFC).
    pub insert: String,
}

/// Outcome of processing a single key in [`Engine`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EngineResult {
    /// Let the original key pass through untouched.
    PassThrough,
    /// Swallow the original key and apply the given [`Edit`].
    Replace(Edit),
}

/// Computes the minimal [`Edit`] needed to turn `old` into `new` by matching
/// their longest common prefix in Unicode scalar values (`char`s).
#[must_use]
pub fn compute_edit(old: &str, new: &str) -> Edit {
    let mut old_chars = old.chars();
    let mut new_chars = new.chars();
    let mut common = 0;

    loop {
        match (old_chars.next(), new_chars.next()) {
            (Some(old_char), Some(new_char)) if old_char == new_char => common += 1,
            (Some(_), Some(_)) => break,
            _ => break,
        }
    }

    Edit {
        backspaces: old.chars().count() - common,
        insert: new.chars().skip(common).collect(),
    }
}

/// Stateful per-word Vietnamese typing engine.
#[derive(Debug, Clone)]
pub struct Engine {
    config: EngineConfig,
    raw: String,
    display: String,
}

impl Engine {
    /// Creates a new engine with the given configuration.
    #[must_use]
    pub fn new(config: EngineConfig) -> Self {
        Self {
            config,
            raw: String::new(),
            display: String::new(),
        }
    }

    /// Returns the active engine configuration.
    #[must_use]
    pub fn config(&self) -> &EngineConfig {
        &self.config
    }

    /// Returns the currently displayed text of the active syllable buffer.
    #[must_use]
    pub fn display(&self) -> &str {
        &self.display
    }

    /// Returns the raw keystroke sequence buffered for the active syllable.
    #[must_use]
    pub fn raw_keys(&self) -> &str {
        &self.raw
    }

    /// Processes a single key input and returns whether to pass it through or replace text.
    pub fn process(&mut self, key: KeyInput) -> EngineResult {
        match key {
            KeyInput::Char(ch) => {
                self.raw.push(ch);
                self.display.push(ch);
            }
            KeyInput::Backspace => {
                self.raw.pop();
                self.display.pop();
            }
        }
        EngineResult::PassThrough
    }

    /// Commits the current word on a word boundary and clears the buffer.
    ///
    /// Returns an [`Edit`] if the committed text must be updated (e.g. restoring an invalid word).
    pub fn commit(&mut self) -> Option<Edit> {
        self.raw.clear();
        self.display.clear();
        None
    }

    /// Clears the current syllable buffer (e.g. on mouse click, focus change, or arrow keys).
    pub fn reset(&mut self) {
        self.raw.clear();
        self.display.clear();
    }
}
