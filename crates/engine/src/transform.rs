//! Shared raw-key syllable parser, renderer, and Backspace handler
//! driven by any [`InputMethod`] implementation.

use crate::unicode::{Diacritic, VowelBase, compose_d, compose_vowel, vowel_base};
use crate::{Action, InputMethod, Syllable, Tone, ToneStyle};

#[derive(Debug, Clone)]
pub(crate) struct LetterCell {
    pub(crate) base: char,
    is_upper: bool,
    diacritic: Diacritic,
    stroked: bool,
    from_standalone_w: bool,
    raw_indices: Vec<usize>,
    diacritic_raw_indices: Vec<usize>,
    stroke_raw_indices: Vec<usize>,
}

impl LetterCell {
    fn from_char(ch: char, raw_idx: usize) -> Self {
        Self {
            base: ch.to_ascii_lowercase(),
            is_upper: ch.is_uppercase(),
            diacritic: Diacritic::None,
            stroked: false,
            from_standalone_w: false,
            raw_indices: vec![raw_idx],
            diacritic_raw_indices: Vec::new(),
            stroke_raw_indices: Vec::new(),
        }
    }

    pub(crate) fn vowel(&self) -> Option<VowelBase> {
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

    pub(crate) fn render_lowercase_level(&self) -> char {
        if let Some(vb) = self.vowel() {
            compose_vowel(vb, self.diacritic, Tone::Level, false)
        } else if self.base == 'd' {
            compose_d(self.stroked, false)
        } else {
            self.base
        }
    }

    pub(crate) fn is_cancelled_standalone_w(&self) -> bool {
        self.base == 'w' && self.raw_indices.len() > 1
    }

    pub(crate) fn has_vietnamese_mark(&self) -> bool {
        self.diacritic != Diacritic::None || self.stroked
    }
}

/// Per-transform locks activated when a user repeats a transform key to cancel it.
/// Locking one transform category keeps the other categories working for the rest of the word
/// (e.g. `sooocs` -> `soóc`, `d99o61` -> `d9ố`).
#[derive(Debug, Clone, Copy, Default)]
struct TransformLocks {
    tone: bool,
    circumflex: bool,
    horn: bool,
    breve: bool,
    stroke: bool,
}

impl TransformLocks {
    const fn any(&self) -> bool {
        self.tone || self.circumflex || self.horn || self.breve || self.stroke
    }
}

pub(crate) struct ParsedSyllable {
    pub(crate) cells: Vec<LetterCell>,
    pub(crate) tone: Tone,
    pub(crate) has_cancelled_transform: bool,
    pub(crate) tone_explicitly_removed: bool,
    tone_raw_indices: Vec<usize>,
    dead_toggle_indices: Vec<usize>,
}

/// Returns the index where the vowel nucleus starts, folding `u` in `qu` and `i` in `gi`
/// into the onset whenever another vowel follows them.
pub(crate) fn nucleus_start_index(cells: &[LetterCell]) -> Option<usize> {
    let first_vowel = cells.iter().position(|c| c.vowel().is_some())?;
    let has_following_vowel = cells
        .iter()
        .skip(first_vowel + 1)
        .any(|c| c.vowel().is_some());

    if has_following_vowel && first_vowel == 1 {
        let c0 = cells.first().map(|c| c.base);
        let c1 = cells.get(1);
        let is_qu =
            c0 == Some('q') && c1.is_some_and(|c| c.base == 'u' && c.diacritic == Diacritic::None);
        let is_gi =
            c0 == Some('g') && c1.is_some_and(|c| c.base == 'i' && c.diacritic == Diacritic::None);
        if is_qu || is_gi {
            return cells
                .iter()
                .enumerate()
                .skip(2)
                .find_map(|(idx, c)| c.vowel().map(|_| idx));
        }
    }

    Some(first_vowel)
}

/// Builds a [`Syllable`] snapshot from the current letter buffer so [`InputMethod::interpret`]
/// can inspect onset, nucleus, coda, and tone.
fn build_syllable(cells: &[LetterCell], tone: Tone) -> Syllable {
    let first_vowel = nucleus_start_index(cells);
    let last_vowel = cells.iter().rposition(|c| c.vowel().is_some());

    let mut onset = String::new();
    let mut nucleus = String::new();
    let mut coda = String::new();

    match (first_vowel, last_vowel) {
        (Some(start), Some(end)) if start <= end => {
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

pub(crate) fn parse_raw(raw: &str, method: &dyn InputMethod) -> ParsedSyllable {
    let mut cells: Vec<LetterCell> = Vec::new();
    let mut tone = Tone::Level;
    let mut tone_raw_indices: Vec<usize> = Vec::new();
    let mut dead_toggle_indices = Vec::new();
    let mut locks = TransformLocks::default();
    let mut tone_explicitly_removed = false;

    for (raw_idx, key) in raw.chars().enumerate() {
        let current = build_syllable(&cells, tone);
        let has_tone_context = tone != Tone::Level || tone_explicitly_removed;
        match method.interpret(key, &current) {
            Action::Letter(ch) => cells.push(LetterCell::from_char(ch, raw_idx)),
            Action::SetTone(Tone::Level) => {
                tone = Tone::Level;
                tone_raw_indices.push(raw_idx);
                tone_explicitly_removed = true;
            }
            Action::SetTone(new_tone) => {
                if locks.tone {
                    cells.push(LetterCell::from_char(key, raw_idx));
                } else if tone == new_tone {
                    tone = Tone::Level;
                    if cells.iter().any(LetterCell::has_vietnamese_mark) {
                        dead_toggle_indices.append(&mut tone_raw_indices);
                        dead_toggle_indices.push(raw_idx);
                        tone_explicitly_removed = true;
                    } else {
                        let mut cell = LetterCell::from_char(key, raw_idx);
                        cell.raw_indices.append(&mut tone_raw_indices);
                        cells.push(cell);
                        locks.tone = true;
                    }
                } else {
                    tone = new_tone;
                    tone_raw_indices.push(raw_idx);
                    tone_explicitly_removed = false;
                }
            }
            Action::Stroke => apply_stroke(
                &mut cells,
                key,
                raw_idx,
                has_tone_context,
                &mut locks,
                &mut dead_toggle_indices,
            ),
            Action::Circumflex => apply_circumflex(
                &mut cells,
                key,
                raw_idx,
                has_tone_context,
                &mut locks,
                &mut dead_toggle_indices,
            ),
            Action::Breve => apply_breve(
                &mut cells,
                key,
                raw_idx,
                has_tone_context,
                &mut locks,
                &mut dead_toggle_indices,
            ),
            Action::Horn => apply_horn(
                &mut cells,
                key,
                raw_idx,
                has_tone_context,
                &mut locks,
                &mut dead_toggle_indices,
            ),
        }
    }

    apply_uo_horn_exception(&mut cells);

    ParsedSyllable {
        cells,
        tone,
        has_cancelled_transform: locks.any(),
        tone_explicitly_removed,
        tone_raw_indices,
        dead_toggle_indices,
    }
}

/// Renders a previously parsed syllable using `tone_style`.
pub(crate) fn render_parsed(parsed: &ParsedSyllable, tone_style: ToneStyle) -> String {
    let tone_idx = if parsed.tone == Tone::Level {
        None
    } else {
        select_tone_index(&parsed.cells, tone_style)
    };

    let mut out = String::with_capacity(parsed.cells.len());
    for (idx, cell) in parsed.cells.iter().enumerate() {
        let cell_tone = if tone_idx == Some(idx) {
            parsed.tone
        } else {
            Tone::Level
        };
        out.push(cell.render(cell_tone));
    }
    out
}

/// Removes the raw keystrokes belonging to the last displayed character.
/// If no vowels remain afterwards, also removes any buffered tone keystrokes.
pub(crate) fn backspace_raw(raw: &str, method: &dyn InputMethod) -> String {
    let mut parsed = parse_raw(raw, method);
    let Some(removed_cell) = parsed.cells.pop() else {
        return String::new();
    };

    let mut drop_indices = removed_cell.raw_indices;
    drop_indices.extend(removed_cell.diacritic_raw_indices);
    drop_indices.extend(removed_cell.stroke_raw_indices);
    drop_indices.extend(parsed.dead_toggle_indices);
    let bare_qu = matches!(parsed.cells.as_slice(), [q, u]
        if q.base == 'q' && u.base == 'u' && !u.has_vietnamese_mark());
    let has_remaining_vowel = !bare_qu && parsed.cells.iter().any(|c| c.vowel().is_some());
    if !has_remaining_vowel {
        drop_indices.extend(parsed.tone_raw_indices);
    }

    raw.chars()
        .enumerate()
        .filter(|(idx, _)| !drop_indices.contains(idx))
        .map(|(_, ch)| ch)
        .collect()
}

fn has_other_vietnamese_mark(
    cells: &[LetterCell],
    skip_start: usize,
    skip_end_inclusive: usize,
) -> bool {
    cells.iter().enumerate().any(|(idx, cell)| {
        !(skip_start..=skip_end_inclusive).contains(&idx) && cell.has_vietnamese_mark()
    })
}

fn apply_stroke(
    cells: &mut Vec<LetterCell>,
    key: char,
    raw_idx: usize,
    has_tone_context: bool,
    locks: &mut TransformLocks,
    dead_toggle_indices: &mut Vec<usize>,
) {
    if locks.stroke {
        cells.push(LetterCell::from_char(key, raw_idx));
        return;
    }

    let first_vowel = cells
        .iter()
        .position(|c| c.vowel().is_some())
        .unwrap_or(cells.len());

    let mut cancelled = false;
    if let Some(idx) = cells
        .iter()
        .take(first_vowel)
        .position(|cell| cell.base == 'd')
    {
        let toggle_cleanly = has_tone_context || has_other_vietnamese_mark(cells, idx, idx);
        if let Some(cell) = cells.get_mut(idx) {
            if cell.stroked {
                cell.stroked = false;
                if toggle_cleanly {
                    dead_toggle_indices.append(&mut cell.stroke_raw_indices);
                    dead_toggle_indices.push(raw_idx);
                } else {
                    cell.raw_indices.append(&mut cell.stroke_raw_indices);
                    cancelled = true;
                }
            } else {
                cell.stroked = true;
                cell.stroke_raw_indices.push(raw_idx);
            }
        }
    }

    if cancelled {
        cells.push(LetterCell::from_char(key, raw_idx));
        locks.stroke = true;
    }
}

fn apply_circumflex(
    cells: &mut Vec<LetterCell>,
    key: char,
    raw_idx: usize,
    has_tone_context: bool,
    locks: &mut TransformLocks,
    dead_toggle_indices: &mut Vec<usize>,
) {
    if locks.circumflex {
        cells.push(LetterCell::from_char(key, raw_idx));
        return;
    }

    let lower = key.to_ascii_lowercase();
    let specific_target = matches!(lower, 'a' | 'e' | 'o').then_some(lower);

    let mut cancelled = false;
    let mut applied = false;
    if let Some(idx) = cells.iter().rposition(|cell| match specific_target {
        Some(target) => cell.base == target,
        None => matches!(cell.base, 'a' | 'e' | 'o'),
    }) {
        let toggle_cleanly = has_tone_context || has_other_vietnamese_mark(cells, idx, idx);
        if let Some(cell) = cells.get_mut(idx) {
            if cell.diacritic == Diacritic::Circumflex {
                cell.diacritic = Diacritic::None;
                if toggle_cleanly {
                    dead_toggle_indices.append(&mut cell.diacritic_raw_indices);
                    dead_toggle_indices.push(raw_idx);
                    applied = true;
                } else {
                    cell.raw_indices.append(&mut cell.diacritic_raw_indices);
                    cancelled = true;
                }
            } else {
                cell.diacritic = Diacritic::Circumflex;
                cell.diacritic_raw_indices.push(raw_idx);
                applied = true;
                if cell.base == 'o'
                    && let Some(previous) = idx.checked_sub(1).and_then(|i| cells.get_mut(i))
                    && previous.vowel() == Some(VowelBase::U)
                    && previous.diacritic == Diacritic::Horn
                {
                    previous.diacritic = Diacritic::None;
                    previous.from_standalone_w = false;
                    dead_toggle_indices.append(&mut previous.diacritic_raw_indices);
                }
            }
        }
    }

    if cancelled {
        cells.push(LetterCell::from_char(key, raw_idx));
        locks.circumflex = true;
    } else if !applied {
        cells.push(LetterCell::from_char(key, raw_idx));
    }
}

fn apply_breve(
    cells: &mut Vec<LetterCell>,
    key: char,
    raw_idx: usize,
    has_tone_context: bool,
    locks: &mut TransformLocks,
    dead_toggle_indices: &mut Vec<usize>,
) {
    if locks.breve {
        cells.push(LetterCell::from_char(key, raw_idx));
        return;
    }

    let mut cancelled = false;
    let mut applied = false;
    if let Some(idx) = cells.iter().rposition(|cell| cell.base == 'a') {
        let toggle_cleanly = has_tone_context || has_other_vietnamese_mark(cells, idx, idx);
        if let Some(cell) = cells.get_mut(idx) {
            if cell.diacritic == Diacritic::Breve {
                cell.diacritic = Diacritic::None;
                if toggle_cleanly {
                    dead_toggle_indices.append(&mut cell.diacritic_raw_indices);
                    dead_toggle_indices.push(raw_idx);
                    applied = true;
                } else {
                    cell.raw_indices.append(&mut cell.diacritic_raw_indices);
                    cancelled = true;
                }
            } else {
                cell.diacritic = Diacritic::Breve;
                cell.diacritic_raw_indices.push(raw_idx);
                applied = true;
            }
        }
    }

    if cancelled {
        cells.push(LetterCell::from_char(key, raw_idx));
        locks.breve = true;
    } else if !applied {
        cells.push(LetterCell::from_char(key, raw_idx));
    }
}

fn apply_horn(
    cells: &mut Vec<LetterCell>,
    key: char,
    raw_idx: usize,
    has_tone_context: bool,
    locks: &mut TransformLocks,
    dead_toggle_indices: &mut Vec<usize>,
) {
    if locks.horn {
        cells.push(LetterCell::from_char(key, raw_idx));
        return;
    }

    // Check for an adjacent `u` + `o` vowel pair first (`uo` + horn -> `ươ`).
    let mut pair_start = None;
    for (idx, pair) in cells.windows(2).enumerate() {
        if idx == 1 && cells.first().is_some_and(|c| c.base == 'q') {
            continue;
        }
        let first = pair.first().and_then(LetterCell::vowel);
        let second = pair.get(1).and_then(LetterCell::vowel);
        if first == Some(VowelBase::U) && second == Some(VowelBase::O) {
            pair_start = Some(idx);
            break;
        }
    }

    if let Some(idx) = pair_start {
        let both_horned = cells
            .get(idx)
            .is_some_and(|c| c.diacritic == Diacritic::Horn)
            && cells
                .get(idx + 1)
                .is_some_and(|c| c.diacritic == Diacritic::Horn);

        if both_horned {
            let toggle_cleanly = has_tone_context || has_other_vietnamese_mark(cells, idx, idx + 1);
            if let Some(u_cell) = cells.get_mut(idx) {
                u_cell.diacritic = Diacritic::None;
                u_cell.from_standalone_w = false;
                if toggle_cleanly {
                    dead_toggle_indices.append(&mut u_cell.diacritic_raw_indices);
                } else {
                    u_cell.raw_indices.append(&mut u_cell.diacritic_raw_indices);
                }
            }
            if let Some(o_cell) = cells.get_mut(idx + 1) {
                o_cell.diacritic = Diacritic::None;
                if toggle_cleanly {
                    dead_toggle_indices.append(&mut o_cell.diacritic_raw_indices);
                } else {
                    o_cell.raw_indices.append(&mut o_cell.diacritic_raw_indices);
                }
            }
            if toggle_cleanly {
                dead_toggle_indices.push(raw_idx);
            } else {
                cells.push(LetterCell::from_char(key, raw_idx));
                locks.horn = true;
            }
        } else {
            if let Some(u_cell) = cells.get_mut(idx) {
                u_cell.diacritic = Diacritic::Horn;
            }
            if let Some(o_cell) = cells.get_mut(idx + 1) {
                o_cell.diacritic = Diacritic::Horn;
                o_cell.diacritic_raw_indices.push(raw_idx);
            }
        }
        return;
    }

    // Prefer the first u in an adjacent uu pair.
    let target_idx = cells
        .windows(2)
        .position(|pair| {
            pair.first().and_then(LetterCell::vowel) == Some(VowelBase::U)
                && pair.get(1).and_then(LetterCell::vowel) == Some(VowelBase::U)
        })
        .or_else(|| {
            cells
                .iter()
                .rposition(|c| matches!(c.vowel(), Some(VowelBase::O | VowelBase::U)))
        });

    if let Some(idx) = target_idx {
        let (already_horned, standalone_w, orig_upper) = cells
            .get(idx)
            .map(|c| {
                (
                    c.diacritic == Diacritic::Horn,
                    c.from_standalone_w,
                    c.is_upper,
                )
            })
            .unwrap_or((false, false, false));

        if already_horned {
            if standalone_w {
                // `ww` -> `w` (or `WW` -> `W`), preserving the first `w`'s case.
                if let Some(cell) = cells.get_mut(idx) {
                    cell.base = 'w';
                    cell.is_upper = orig_upper;
                    cell.diacritic = Diacritic::None;
                    cell.from_standalone_w = false;
                    cell.raw_indices.push(raw_idx);
                }
                locks.horn = true;
            } else if has_tone_context || has_other_vietnamese_mark(cells, idx, idx) {
                if let Some(cell) = cells.get_mut(idx) {
                    cell.diacritic = Diacritic::None;
                    dead_toggle_indices.append(&mut cell.diacritic_raw_indices);
                    dead_toggle_indices.push(raw_idx);
                }
            } else {
                if let Some(cell) = cells.get_mut(idx) {
                    cell.diacritic = Diacritic::None;
                    cell.raw_indices.append(&mut cell.diacritic_raw_indices);
                }
                cells.push(LetterCell::from_char(key, raw_idx));
                locks.horn = true;
            }
        } else if let Some(cell) = cells.get_mut(idx) {
            cell.diacritic = Diacritic::Horn;
            cell.diacritic_raw_indices.push(raw_idx);
        }
        return;
    }

    // Standalone `w` / `W` in Telex produces `ư` / `Ư`; other keys (like VNI `7`) stay literal.
    if key.eq_ignore_ascii_case(&'w') {
        cells.push(LetterCell {
            base: 'u',
            is_upper: key.is_uppercase(),
            diacritic: Diacritic::Horn,
            stroked: false,
            from_standalone_w: true,
            raw_indices: vec![raw_idx],
            diacritic_raw_indices: Vec::new(),
            stroke_raw_indices: Vec::new(),
        });
    } else {
        cells.push(LetterCell::from_char(key, raw_idx));
    }
}

/// When `uo` + horn has no coda (nothing after `o`) and the onset is `th`, `h`, or `kh`,
/// Vietnamese writes `uơ` (`thuở`, `huơ`, `khuơ`) instead of `ươ`.
fn apply_uo_horn_exception(cells: &mut [LetterCell]) {
    if cells.len() < 3 {
        return;
    }
    let u_idx = cells.len() - 2;
    let o_idx = cells.len() - 1;

    let is_uo_horn = cells
        .get(u_idx)
        .is_some_and(|c| c.vowel() == Some(VowelBase::U) && c.diacritic == Diacritic::Horn)
        && cells
            .get(o_idx)
            .is_some_and(|c| c.vowel() == Some(VowelBase::O) && c.diacritic == Diacritic::Horn);

    if !is_uo_horn {
        return;
    }

    let onset_matches = match u_idx {
        1 => cells.first().is_some_and(|c| c.base == 'h'),
        2 => {
            let c0 = cells.first().map(|c| c.base);
            let c1 = cells.get(1).map(|c| c.base);
            matches!((c0, c1), (Some('t' | 'k'), Some('h')))
        }
        _ => false,
    };

    if onset_matches && let Some(u_cell) = cells.get_mut(u_idx) {
        u_cell.diacritic = Diacritic::None;
    }
}

/// Selects the index in `cells` that should carry the syllable's tone mark
/// according to the 5-step rule (after folding `qu`/`gi` into the onset).
fn select_tone_index(cells: &[LetterCell], tone_style: ToneStyle) -> Option<usize> {
    let nucleus_start = nucleus_start_index(cells)?;
    let vowel_indices: Vec<usize> = cells
        .iter()
        .enumerate()
        .skip(nucleus_start)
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

    // 3. If the nucleus has 3 vowels, place on the middle vowel (`ngoài`, `khuỷu`).
    if vowel_indices.len() >= 3 {
        return vowel_indices.get(1).copied();
    }

    // 4. For `oa`, `oe`, `uy` without a coda, obey old (`hòa`) vs new (`hoà`) style.
    if vowel_indices.len() == 2 {
        let second_vowel = *vowel_indices.get(1)?;
        let v0 = cells.get(first_vowel).and_then(LetterCell::vowel);
        let v1 = cells.get(second_vowel).and_then(LetterCell::vowel);
        let is_oa_oe_uy = matches!(
            (v0, v1),
            (Some(VowelBase::O), Some(VowelBase::A | VowelBase::E))
                | (Some(VowelBase::U), Some(VowelBase::Y))
        );
        if is_oa_oe_uy {
            return match tone_style {
                ToneStyle::Old => Some(first_vowel),
                ToneStyle::New => Some(second_vowel),
            };
        }
    }

    // 5. Otherwise place on the first vowel (`mái`, `mùa`, `mía`).
    Some(first_vowel)
}
