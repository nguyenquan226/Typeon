//! Text expansion macro table (`FR-12`) with automatic casing adaptation.

use std::collections::HashMap;

/// Character threshold above which a macro expansion prefers clipboard paste over `SendInput`.
pub const CLIPBOARD_PASTE_THRESHOLD: usize = 32;

/// Keyword-to-expansion table backed by a `HashMap` with case-insensitive lookup.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MacroTable {
    entries: HashMap<String, String>,
}

impl MacroTable {
    /// Creates an empty macro table.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Inserts or replaces a macro entry. Empty keywords are ignored.
    pub fn insert(&mut self, keyword: impl Into<String>, expansion: impl Into<String>) {
        let key = keyword.into().trim().to_lowercase();
        if !key.is_empty() {
            self.entries.insert(key, expansion.into());
        }
    }

    /// Removes a macro entry by keyword (case-insensitive).
    pub fn remove(&mut self, keyword: &str) -> Option<String> {
        self.entries.remove(&keyword.trim().to_lowercase())
    }

    /// Looks up `typed_word` (case-insensitive) and adapts the expansion's letter casing.
    #[must_use]
    pub fn expand(&self, typed_word: &str) -> Option<String> {
        if typed_word.is_empty() {
            return None;
        }
        let raw = self.entries.get(&typed_word.to_lowercase())?;
        Some(apply_macro_casing(typed_word, raw))
    }

    /// Returns an iterator over `(lowercase_keyword, expansion)` pairs.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    /// Returns the number of macro entries.
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no macros are defined.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Adapts the casing of `expansion` to match how `typed_word` was capitalized:
/// - All-uppercase keyword (`VN`) -> uppercase expansion (`VIỆT NAM`).
/// - Title-cased keyword (`Vn`) -> capitalizes the first character if lowercase.
/// - Lowercase keyword (`vn`) -> keeps `expansion` verbatim (`Việt Nam`).
#[must_use]
pub fn apply_macro_casing(typed_word: &str, expansion: &str) -> String {
    let mut alpha_count = 0usize;
    let mut all_upper = true;
    let mut first_alpha_upper = false;

    for ch in typed_word.chars() {
        if ch.is_alphabetic() {
            if alpha_count == 0 {
                first_alpha_upper = ch.is_uppercase();
            }
            if !ch.is_uppercase() {
                all_upper = false;
            }
            alpha_count += 1;
        }
    }

    if alpha_count >= 2 && all_upper {
        return expansion.to_uppercase();
    }

    if first_alpha_upper {
        let mut chars = expansion.chars();
        if let Some(first) = chars.next() {
            let mut out = String::with_capacity(expansion.len());
            for up in first.to_uppercase() {
                out.push(up);
            }
            out.push_str(chars.as_str());
            return out;
        }
    }

    expansion.to_string()
}

/// Returns `true` when `text` is multiline or long enough that clipboard paste is preferable
/// to character-by-character `SendInput`.
#[must_use]
pub fn prefers_clipboard_paste(text: &str) -> bool {
    text.contains('\n') || text.chars().count() > CLIPBOARD_PASTE_THRESHOLD
}
