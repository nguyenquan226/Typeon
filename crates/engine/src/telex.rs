//! Telex input method interpretation and raw-key syllable rendering.

use crate::unicode::{Diacritic, VowelBase, compose_d, compose_vowel, vowel_base};
use crate::{Action, InputMethod, Syllable, Tone};

/// Standard Telex input method.
#[derive(Debug, Clone, Copy, Default)]
pub struct Telex;

impl InputMethod for Telex {
    fn interpret(&self, key: char, current: &Syllable) -> Action {
        let lower = key.to_ascii_lowercase();
        match lower {
            's' if !current.nucleus.is_empty() => Action::SetTone(Tone::Acute),
            'f' if !current.nucleus.is_empty() => Action::SetTone(Tone::Grave),
            'r' if !current.nucleus.is_empty() => Action::SetTone(Tone::Hook),
            'x' if !current.nucleus.is_empty() => Action::SetTone(Tone::Tilde),
            'j' if !current.nucleus.is_empty() => Action::SetTone(Tone::Dot),
            'a' if nucleus_has_base(&current.nucleus, VowelBase::A) => Action::Circumflex,
            'e' if nucleus_has_base(&current.nucleus, VowelBase::E) => Action::Circumflex,
            'o' if nucleus_has_base(&current.nucleus, VowelBase::O) => Action::Circumflex,
            'w' if nucleus_has_base(&current.nucleus, VowelBase::O)
                || nucleus_has_base(&current.nucleus, VowelBase::U) =>
            {
                Action::Horn
            }
            'w' if nucleus_has_base(&current.nucleus, VowelBase::A) => Action::Breve,
            'w' => Action::Horn,
            'd' if current.onset.chars().any(|c| matches!(c, 'd' | 'D')) => Action::Stroke,
            _ => Action::Letter(key),
        }
    }
}

fn nucleus_has_base(nucleus: &str, target: VowelBase) -> bool {
    nucleus.chars().any(|c| vowel_base(c) == Some(target))
}

#[derive(Debug, Clone, Copy)]
struct LetterCell {
    base: char,
    is_upper: bool,
    diacritic: Diacritic,
    stroked: bool,
}

impl LetterCell {
    fn from_char(ch: char) -> Self {
        Self {
            base: ch.to_ascii_lowercase(),
            is_upper: ch.is_uppercase(),
            diacritic: Diacritic::None,
            stroked: false,
        }
    }

    fn vowel(&self) -> Option<VowelBase> {
        vowel_base(self.base)
    }

    fn render(&self, tone: Tone) -> char {
        if let Some(vb) = self.vowel() {
            compose_vowel(vb, self.diacritic, tone, self.is_upper)
        } else if self.base == 'd' {
            compose_d(self.stroked, self.is_upper)
        } else if self.is_upper {
            self.base.to_ascii_uppercase()
        } else {
            self.base
        }
    }
}

/// Builds a [`Syllable`] snapshot from the current letter buffer so [`InputMethod::interpret`]
/// can inspect onset, nucleus, coda, and tone.
fn build_syllable(cells: &[LetterCell], tone: Tone) -> Syllable {
    let first_vowel = cells.iter().position(|c| c.vowel().is_some());
    let last_vowel = cells.iter().rposition(|c| c.vowel().is_some());

    let mut onset = String::new();
    let mut nucleus = String::new();
    let mut coda = String::new();

    match (first_vowel, last_vowel) {
        (Some(start), Some(end)) => {
            for (idx, cell) in cells.iter().enumerate() {
                let ch = cell.render(Tone::Level);
                if idx < start {
                    onset.push(ch);
                } else if idx <= end {
                    nucleus.push(ch);
                } else {
                    coda.push(ch);
                }
            }
        }
        _ => {
            for cell in cells {
                onset.push(cell.render(Tone::Level));
            }
        }
    }

    Syllable {
        onset,
        nucleus,
        coda,
        tone,
    }
}

/// Recomputes the displayed Vietnamese syllable from raw Telex keystrokes.
pub(crate) fn render_telex(raw: &str) -> String {
    let telex = Telex;
    let mut cells: Vec<LetterCell> = Vec::new();
    let mut tone = Tone::Level;

    for key in raw.chars() {
        let current = build_syllable(&cells, tone);
        match telex.interpret(key, &current) {
            Action::Letter(ch) => cells.push(LetterCell::from_char(ch)),
            Action::SetTone(new_tone) => tone = new_tone,
            Action::Stroke => apply_stroke(&mut cells),
            Action::Circumflex => apply_circumflex(&mut cells, key.to_ascii_lowercase()),
            Action::Breve => apply_breve(&mut cells),
            Action::Horn => apply_horn(&mut cells, key.is_uppercase()),
        }
    }

    let tone_idx = if tone == Tone::Level {
        None
    } else {
        select_tone_index(&cells)
    };

    let mut out = String::with_capacity(cells.len());
    for (idx, cell) in cells.iter().enumerate() {
        let cell_tone = if tone_idx == Some(idx) {
            tone
        } else {
            Tone::Level
        };
        out.push(cell.render(cell_tone));
    }
    out
}

fn apply_stroke(cells: &mut [LetterCell]) {
    let first_vowel = cells
        .iter()
        .position(|c| c.vowel().is_some())
        .unwrap_or(cells.len());
    for cell in cells.iter_mut().take(first_vowel) {
        if cell.base == 'd' {
            cell.stroked = true;
            break;
        }
    }
}

fn apply_circumflex(cells: &mut [LetterCell], target: char) {
    for cell in cells.iter_mut().rev() {
        if cell.base == target {
            cell.diacritic = Diacritic::Circumflex;
            break;
        }
    }
}

fn apply_breve(cells: &mut [LetterCell]) {
    for cell in cells.iter_mut().rev() {
        if cell.base == 'a' {
            cell.diacritic = Diacritic::Breve;
            break;
        }
    }
}

fn apply_horn(cells: &mut Vec<LetterCell>, is_upper: bool) {
    // Check for an adjacent `u` + `o` vowel pair first (`uo` + horn -> `ươ`).
    let mut pair_start = None;
    for (idx, pair) in cells.windows(2).enumerate() {
        let first = pair.first().and_then(LetterCell::vowel);
        let second = pair.get(1).and_then(LetterCell::vowel);
        if first == Some(VowelBase::U) && second == Some(VowelBase::O) {
            pair_start = Some(idx);
            break;
        }
    }

    if let Some(idx) = pair_start {
        if let Some(u_cell) = cells.get_mut(idx) {
            u_cell.diacritic = Diacritic::Horn;
        }
        if let Some(o_cell) = cells.get_mut(idx + 1) {
            o_cell.diacritic = Diacritic::Horn;
        }
        return;
    }

    // Otherwise apply horn to the last `o` or `u`.
    for cell in cells.iter_mut().rev() {
        if matches!(cell.vowel(), Some(VowelBase::O | VowelBase::U)) {
            cell.diacritic = Diacritic::Horn;
            return;
        }
    }

    // Standalone `w` / `W` -> `ư` / `Ư`.
    cells.push(LetterCell {
        base: 'u',
        is_upper,
        diacritic: Diacritic::Horn,
        stroked: false,
    });
}

/// Selects the index in `cells` that should carry the syllable's tone mark.
fn select_tone_index(cells: &[LetterCell]) -> Option<usize> {
    let vowel_indices: Vec<usize> = cells
        .iter()
        .enumerate()
        .filter_map(|(idx, c)| c.vowel().map(|_| idx))
        .collect();

    let first_vowel = *vowel_indices.first()?;
    let last_vowel = *vowel_indices.last()?;

    // 1. If any vowel carries a diacritic (`ă`, `â`, `ê`, `ô`, `ơ`, `ư`), place tone on the last one
    //    (so `ươ` receives tone on `ơ`).
    if let Some(&idx) = vowel_indices
        .iter()
        .rev()
        .find(|&&i| cells.get(i).is_some_and(|c| c.diacritic != Diacritic::None))
    {
        return Some(idx);
    }

    // 2. If there is a coda consonant after the vowel cluster, place on the last vowel.
    if last_vowel + 1 < cells.len() {
        return Some(last_vowel);
    }

    // 3. If the nucleus has 3 vowels, place on the middle vowel.
    if vowel_indices.len() >= 3 {
        return vowel_indices.get(1).copied();
    }

    // 4. Otherwise place on the first vowel.
    Some(first_vowel)
}
