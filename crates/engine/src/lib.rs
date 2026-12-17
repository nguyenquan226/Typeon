//! OS-independent Vietnamese syllable and input method engine.
//!
//! This crate has no OS dependencies and forbids `unsafe` code.

#![forbid(unsafe_code)]

mod spell;
mod telex;
mod transform;
mod unicode;
mod vni;

pub use spell::SpellStatus;
pub use telex::Telex;
pub use vni::Vni;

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
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineConfig {
    /// Active input method.
    pub input_method: InputMethodKind,
    /// Tone placement rule.
    pub tone_style: ToneStyle,
    /// Whether to validate syllables against Vietnamese spelling rules.
    pub spell_check: bool,
    /// Whether to restore raw keystrokes when a syllable is invalid (or incomplete at commit).
    pub restore_invalid: bool,
    /// Extra words accepted as valid despite Vietnamese spelling rules (e.g. `Đắk`, `Lắk`).
    pub exceptions: Vec<String>,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            input_method: InputMethodKind::Telex,
            tone_style: ToneStyle::Old,
            spell_check: true,
            restore_invalid: true,
            exceptions: Vec::new(),
        }
    }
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

/// Action produced by an [`InputMethod`] for a keystroke.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    /// Insert the character as a literal letter.
    Letter(char),
    /// Set or change the syllable's tone mark.
    SetTone(Tone),
    /// Add a circumflex mark (`â`, `ê`, `ô`).
    Circumflex,
    /// Add a horn mark (`ơ`, `ư`).
    Horn,
    /// Add a breve mark (`ă`).
    Breve,
    /// Add a stroke mark (`đ`).
    Stroke,
}

/// Strategy trait translating a raw keystroke into an engine [`Action`].
pub trait InputMethod {
    /// Interprets `key` in the context of the `current` syllable.
    fn interpret(&self, key: char, current: &Syllable) -> Action;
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
            _ => break,
        }
    }

    Edit {
        backspaces: old.chars().count().saturating_sub(common),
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

    /// Evaluates the current syllable against Vietnamese spelling rules (including user exceptions).
    #[must_use]
    pub fn spell_status(&self) -> SpellStatus {
        let parsed = self.parse_current();
        spell::check_parsed_with_exceptions(
            &parsed,
            self.config.tone_style,
            &self.config.exceptions,
        )
    }

    /// Processes a single key input and returns whether to pass it through or replace text.
    pub fn process(&mut self, key: KeyInput) -> EngineResult {
        match key {
            KeyInput::Char(ch) => {
                let old = self.display.clone();
                self.raw.push(ch);
                self.display = self.compute_display();

                let mut unchanged = old.clone();
                unchanged.push(ch);
                if self.display == unchanged {
                    EngineResult::PassThrough
                } else {
                    EngineResult::Replace(compute_edit(&old, &self.display))
                }
            }
            KeyInput::Backspace => {
                if self.display.is_empty() {
                    return EngineResult::PassThrough;
                }
                let old = self.display.clone();
                let parsed = self.parse_current();
                let restored_mode = self.should_restore_immediately(&parsed);
                if restored_mode {
                    self.raw.pop();
                } else {
                    self.raw = self.backspace_raw();
                }
                self.display = self.compute_display();

                let mut old_minus_last = old.clone();
                old_minus_last.pop();
                if self.display == old_minus_last {
                    EngineResult::PassThrough
                } else {
                    EngineResult::Replace(compute_edit(&old, &self.display))
                }
            }
        }
    }

    /// Commits the current word on a word boundary and clears the buffer.
    ///
    /// Returns an [`Edit`] if the committed text must be restored to raw keystrokes
    /// (e.g. an incomplete or invalid syllable when `spell_check` and `restore_invalid` are enabled).
    pub fn commit(&mut self) -> Option<Edit> {
        let parsed = self.parse_current();
        let status = spell::check_parsed_with_exceptions(
            &parsed,
            self.config.tone_style,
            &self.config.exceptions,
        );
        let should_restore = self.config.spell_check
            && self.config.restore_invalid
            && self.display != self.raw
            && status != SpellStatus::Valid
            && !spell::is_plain_cancelled_ascii(&parsed)
            && !spell::is_standalone_vietnamese_letter(&parsed)
            && !(status == SpellStatus::Incomplete && parsed.tone_explicitly_removed);

        let edit = if should_restore {
            Some(compute_edit(&self.display, &self.raw))
        } else {
            None
        };

        self.raw.clear();
        self.display.clear();
        edit
    }

    /// Clears the current syllable buffer (e.g. on mouse click, focus change, or arrow keys).
    pub fn reset(&mut self) {
        self.raw.clear();
        self.display.clear();
    }

    fn active_method(&self) -> &dyn InputMethod {
        match self.config.input_method {
            InputMethodKind::Telex => &Telex,
            InputMethodKind::Vni => &Vni,
        }
    }

    fn parse_current(&self) -> transform::ParsedSyllable {
        transform::parse_raw(&self.raw, self.active_method())
    }

    fn should_restore_immediately(&self, parsed: &transform::ParsedSyllable) -> bool {
        self.config.spell_check
            && self.config.restore_invalid
            && spell::check_parsed_with_exceptions(
                parsed,
                self.config.tone_style,
                &self.config.exceptions,
            ) == SpellStatus::Invalid
            && !spell::is_plain_cancelled_ascii(parsed)
    }

    fn compute_display(&self) -> String {
        let parsed = self.parse_current();
        if self.should_restore_immediately(&parsed) {
            return self.raw.clone();
        }
        transform::render_parsed(&parsed, self.config.tone_style)
    }

    fn backspace_raw(&self) -> String {
        transform::backspace_raw(&self.raw, self.active_method())
    }
}
