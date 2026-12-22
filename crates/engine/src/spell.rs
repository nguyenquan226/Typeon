//! 3-state Vietnamese syllable spell checker (`Valid`, `Incomplete`, `Invalid`).

use crate::transform::{LetterCell, ParsedSyllable, nucleus_start_index, render_parsed};
use crate::unicode::strip_tone_lowercase;
use crate::{Tone, ToneStyle};

/// Result of checking a Vietnamese syllable against spelling rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpellStatus {
    /// Complete and valid Vietnamese syllable.
    Valid,
    /// Not yet complete, but additional keystrokes could make it valid
    /// (e.g. `viêt` awaiting tone, `đ` awaiting vowel, `thươ` awaiting coda).
    Incomplete,
    /// Cannot become a valid Vietnamese syllable regardless of further keystrokes.
    Invalid,
}

/// Returns `true` when `parsed` contains two or more disjoint vowel clusters
/// (a strong signal of a multi-syllable foreign word such as `error` or `buffer`).
pub(crate) fn has_disjoint_vowel_groups(parsed: &ParsedSyllable) -> bool {
    let cells = &parsed.cells;
    let Some(nucleus_start) = nucleus_start_index(cells) else {
        return false;
    };
    let Some(last_vowel) = cells.iter().rposition(|c| c.vowel().is_some()) else {
        return false;
    };
    cells
        .iter()
        .enumerate()
        .skip(nucleus_start)
        .take(last_vowel - nucleus_start + 1)
        .any(|(_, c)| c.vowel().is_none())
}

/// Returns `true` when `parsed` represents an intentional double-key cancellation on a
/// plausible Vietnamese onset (e.g. `ass` -> `as`, `aaa` -> `aa`, `ddd` -> `dd`, `ww` -> `w`),
/// with no stray diacritics/tones and no foreign consonant clusters like `cl` in `class`.
pub(crate) fn is_plain_cancelled_ascii(parsed: &ParsedSyllable) -> bool {
    if !parsed.has_cancelled_transform
        || parsed.tone != Tone::Level
        || has_disjoint_vowel_groups(parsed)
        || !parsed.cells.iter().all(|c| !c.has_vietnamese_mark())
    {
        return false;
    }

    let cells = &parsed.cells;
    match nucleus_start_index(cells) {
        Some(start) => {
            let onset = render_plain_lowercase(cells.get(..start).unwrap_or(&[]));
            is_valid_onset(&onset)
                || (start
                    .checked_sub(1)
                    .and_then(|idx| cells.get(idx))
                    .is_some_and(LetterCell::is_cancelled_standalone_w)
                    && onset.strip_suffix('w').is_some_and(is_valid_onset))
        }
        None => {
            // Consonant-only cancellations such as `ddd` -> `dd`, `d99` -> `d9`, or `ww` -> `w`.
            let plain = render_plain_lowercase(cells);
            matches!(plain.as_str(), "dd" | "d9" | "w")
        }
    }
}

/// Returns `true` when `parsed` is a single standalone Vietnamese letter with a diacritic
/// or stroke (e.g. `â`, `ă`, `đ`, uppercase or lowercase) and no tone mark.
pub(crate) fn is_standalone_vietnamese_letter(parsed: &ParsedSyllable) -> bool {
    parsed.cells.len() == 1
        && parsed.tone == Tone::Level
        && parsed
            .cells
            .first()
            .is_some_and(|c| c.has_vietnamese_mark())
}

/// Evaluates a parsed syllable against Vietnamese spelling rules and optional user exceptions
/// (e.g. proper names and place names such as `Đắk`, `Lắk`).
pub(crate) fn check_parsed_with_exceptions(
    parsed: &ParsedSyllable,
    tone_style: ToneStyle,
    exceptions: &[String],
) -> SpellStatus {
    if !exceptions.is_empty() && !parsed.cells.is_empty() {
        let exception_status = match_exception(parsed, tone_style, exceptions);
        if exception_status == Some(SpellStatus::Valid) {
            return SpellStatus::Valid;
        }
        let base = check_parsed(parsed);
        if base == SpellStatus::Valid {
            return SpellStatus::Valid;
        }
        if exception_status == Some(SpellStatus::Incomplete) {
            return SpellStatus::Incomplete;
        }
        return base;
    }
    check_parsed(parsed)
}

fn match_exception(
    parsed: &ParsedSyllable,
    tone_style: ToneStyle,
    exceptions: &[String],
) -> Option<SpellStatus> {
    let rendered_lower: String = render_parsed(parsed, tone_style).to_lowercase();
    let rendered_no_tone: String = rendered_lower.chars().map(strip_tone_lowercase).collect();

    let mut matched_prefix = false;
    for word in exceptions {
        let trimmed = word.trim();
        if trimmed.is_empty() {
            continue;
        }
        let exc_lower = trimmed.to_lowercase();
        if exc_lower == rendered_lower {
            return Some(SpellStatus::Valid);
        }
        let exc_no_tone: String = exc_lower.chars().map(strip_tone_lowercase).collect();
        if exc_lower.starts_with(&rendered_lower) || exc_no_tone.starts_with(&rendered_no_tone) {
            matched_prefix = true;
        }
    }

    if matched_prefix {
        Some(SpellStatus::Incomplete)
    } else {
        None
    }
}

/// Evaluates a parsed syllable against Vietnamese spelling rules.
pub(crate) fn check_parsed(parsed: &ParsedSyllable) -> SpellStatus {
    let cells = &parsed.cells;
    if cells.is_empty() {
        return SpellStatus::Valid;
    }

    // Any non-Vietnamese letter (digits, f, j, w, z, punctuation) makes the syllable invalid.
    for cell in cells {
        if !is_vietnamese_base_char(cell.base) {
            return SpellStatus::Invalid;
        }
    }

    // Bare onset `qu` (awaiting a following vowel like `quá`, `quý`, `quên`) is Incomplete.
    if cells.len() == 2
        && parsed.tone == Tone::Level
        && cells.first().is_some_and(|c| c.base == 'q')
        && cells
            .get(1)
            .is_some_and(|c| c.base == 'u' && !c.has_vietnamese_mark())
    {
        return SpellStatus::Incomplete;
    }

    let Some(nucleus_start) = nucleus_start_index(cells) else {
        // No vowels yet: check whether the consonant sequence is a valid onset (or `q`).
        let onset = render_plain_lowercase(cells);
        return if is_valid_onset(&onset) || onset == "q" {
            SpellStatus::Incomplete
        } else {
            SpellStatus::Invalid
        };
    };

    let Some(last_vowel) = cells.iter().rposition(|c| c.vowel().is_some()) else {
        return SpellStatus::Invalid;
    };

    // All vowels after `nucleus_start` must be contiguous (no consonant between two vowels).
    if cells
        .iter()
        .enumerate()
        .skip(nucleus_start)
        .take(last_vowel - nucleus_start + 1)
        .any(|(_, c)| c.vowel().is_none())
    {
        return SpellStatus::Invalid;
    }

    let onset_cells = cells.get(..nucleus_start).unwrap_or(&[]);
    let nucleus_cells = cells.get(nucleus_start..=last_vowel).unwrap_or(&[]);
    let coda_cells = cells.get(last_vowel + 1..).unwrap_or(&[]);

    let onset = render_plain_lowercase(onset_cells);
    if !is_valid_onset(&onset) {
        return SpellStatus::Invalid;
    }

    let coda = render_plain_lowercase(coda_cells);
    if !is_valid_coda(&coda) {
        return SpellStatus::Invalid;
    }

    let nucleus = render_plain_lowercase(nucleus_cells);
    let Some(first_nucleus_ch) = nucleus.chars().next() else {
        return SpellStatus::Invalid;
    };

    if !onset_compatible_with_vowel(&onset, first_nucleus_ch, &nucleus) {
        return SpellStatus::Invalid;
    }

    let mut rime = String::with_capacity(nucleus.len() + coda.len());
    rime.push_str(&nucleus);
    rime.push_str(&coda);

    let rime_complete = is_complete_rime(&onset, &rime);
    let rime_incomplete = !rime_complete && is_incomplete_rime(&onset, &rime);

    if !rime_complete && !rime_incomplete {
        return SpellStatus::Invalid;
    }

    // Checked codas (`c`, `ch`, `p`, `t`) only accept Acute (sắc) or Dot (nặng).
    if is_checked_coda(&coda) {
        return match parsed.tone {
            Tone::Acute | Tone::Dot => {
                if rime_complete {
                    SpellStatus::Valid
                } else {
                    SpellStatus::Incomplete
                }
            }
            Tone::Level => SpellStatus::Incomplete,
            Tone::Grave | Tone::Hook | Tone::Tilde => SpellStatus::Invalid,
        };
    }

    if rime_complete {
        SpellStatus::Valid
    } else {
        SpellStatus::Incomplete
    }
}

fn is_vietnamese_base_char(base: char) -> bool {
    matches!(
        base,
        'a' | 'b'
            | 'c'
            | 'd'
            | 'e'
            | 'g'
            | 'h'
            | 'i'
            | 'k'
            | 'l'
            | 'm'
            | 'n'
            | 'o'
            | 'p'
            | 'q'
            | 'r'
            | 's'
            | 't'
            | 'u'
            | 'v'
            | 'x'
            | 'y'
    )
}

fn render_plain_lowercase(cells: &[LetterCell]) -> String {
    let mut out = String::with_capacity(cells.len() * 2);
    for cell in cells {
        out.push(cell.render_lowercase_level());
    }
    out
}

fn is_valid_onset(onset: &str) -> bool {
    matches!(
        onset,
        "" | "b"
            | "c"
            | "ch"
            | "d"
            | "đ"
            | "g"
            | "gh"
            | "gi"
            | "h"
            | "k"
            | "kh"
            | "l"
            | "m"
            | "n"
            | "ng"
            | "ngh"
            | "nh"
            | "p"
            | "ph"
            | "qu"
            | "r"
            | "s"
            | "t"
            | "th"
            | "tr"
            | "v"
            | "x"
    )
}

fn is_valid_coda(coda: &str) -> bool {
    matches!(coda, "" | "c" | "ch" | "m" | "n" | "ng" | "nh" | "p" | "t")
}

fn is_checked_coda(coda: &str) -> bool {
    matches!(coda, "c" | "ch" | "p" | "t")
}

fn onset_compatible_with_vowel(onset: &str, first_vowel: char, nucleus: &str) -> bool {
    match onset {
        // `k` precedes `e`, `ê`, `i`, `y`.
        "k" => matches!(first_vowel, 'e' | 'ê' | 'i' | 'y'),
        // `gh` and `ngh` precede `e`, `ê`, `i`.
        "gh" | "ngh" => matches!(first_vowel, 'e' | 'ê' | 'i'),
        // `c` and `ng` precede back/low vowels (`a`, `ă`, `â`, `o`, `ô`, `ơ`, `u`, `ư`).
        "c" | "ng" => !matches!(first_vowel, 'e' | 'ê' | 'i' | 'y'),
        // `g` precedes back/low vowels, or lone `i` (e.g. `gì`, `gìn`).
        "g" => !matches!(first_vowel, 'e' | 'ê' | 'y') && (first_vowel != 'i' || nucleus == "i"),
        // `qu` already includes glide `u`, so it does not combine with `u`/`ư` nuclei.
        "qu" => !matches!(first_vowel, 'u' | 'ư'),
        _ => true,
    }
}

fn is_complete_rime(onset: &str, rime: &str) -> bool {
    // The onset already includes the initial vowel of these rimes.
    if matches!(
        (onset, rime),
        ("qu", "ych" | "yn" | "ynh" | "yp" | "yt" | "yu") | ("gi", "êc" | "êng")
    ) {
        return true;
    }

    if onset == "qu" && rime == "êu" {
        return false;
    }

    if rime == "uơ" {
        return matches!(onset, "th" | "h" | "kh");
    }

    matches!(
        rime,
        // a
        "a" | "ac" | "ach" | "ai" | "am" | "an" | "ang" | "anh" | "ao" | "ap" | "at" | "au" | "ay"
        // ă
        | "ăc" | "ăm" | "ăn" | "ăng" | "ăp" | "ăt"
        // â
        | "âc" | "âm" | "ân" | "âng" | "âp" | "ât" | "âu" | "ây"
        // e
        | "e" | "ec" | "em" | "en" | "eng" | "eo" | "ep" | "et"
        // ê
        | "ê" | "êch" | "êm" | "ên" | "ênh" | "êp" | "êt" | "êu"
        // i / iê
        | "i" | "ia" | "ich" | "im" | "in" | "inh" | "ip" | "it" | "iu"
        | "iêc" | "iêm" | "iên" | "iêng" | "iêp" | "iêt" | "iêu"
        // o / oo / oa / oă / oe
        | "o" | "oc" | "oi" | "om" | "on" | "ong" | "op" | "ot" | "ooc" | "oong"
        | "oa" | "oac" | "oach" | "oai" | "oam" | "oan" | "oang" | "oanh" | "oao" | "oap" | "oat" | "oay"
        | "oăc" | "oăm" | "oăn" | "oăng" | "oăt"
        | "oe" | "oen" | "oeo" | "oet"
        // ô
        | "ô" | "ôc" | "ôi" | "ôm" | "ôn" | "ông" | "ôp" | "ôt"
        // ơ
        | "ơ" | "ơi" | "ơm" | "ơn" | "ơp" | "ơt"
        // u / uy / uê / uâ / uă / uô
        | "u" | "ua" | "uc" | "ui" | "um" | "un" | "ung" | "up" | "ut"
        | "uy" | "uya" | "uych" | "uyn" | "uynh" | "uyp" | "uyt" | "uyu" | "uyên" | "uyêt"
        | "uê" | "uêch" | "uên" | "uênh" | "uêt"
        | "uân" | "uâng" | "uât" | "uây"
        | "uăc" | "uăm" | "uăn" | "uăng" | "uăt"
        | "uôc" | "uôi" | "uôm" | "uôn" | "uông" | "uôp" | "uôt"
        // ư / ươ
        | "ư" | "ưa" | "ưc" | "ưi" | "ưm" | "ưn" | "ưng" | "ưp" | "ưt" | "ưu"
        | "ươc" | "ươi" | "ươm" | "ươn" | "ương" | "ươp" | "ươt" | "ươu"
        // y / yê
        | "y" | "ya" | "yêm" | "yên" | "yêng" | "yêt" | "yêu"
    )
}

fn is_incomplete_rime(onset: &str, rime: &str) -> bool {
    if onset == "qu" && rime == "yc" {
        return true;
    }
    matches!(
        rime,
        // Diacritic nuclei waiting for a mandatory coda
        "ă" | "â" | "iê" | "yê" | "uô" | "ươ" | "uâ" | "uă" | "oă" | "uyê" | "oo" | "oon" | "uơ"
        // Unmarked nuclei/rimes waiting for circumflex/horn/breve (free diacritic typing)
        | "uu" | "ech" | "enh" | "eu"
        | "ie" | "iec" | "iem" | "ien" | "ieng" | "iep" | "iet" | "ieu"
        | "ye" | "yem" | "yen" | "yeng" | "yet" | "yeu"
        | "uye" | "uyen" | "uyet"
        | "ue" | "uech" | "uen" | "uenh" | "uet"
        | "uo" | "uoc" | "uoi" | "uom" | "uon" | "uong" | "uop" | "uot" | "uou"
        | "ưo" | "ưoc" | "ưoi" | "ưom" | "ưon" | "ưong" | "ưop" | "ưot" | "ưou"
        | "uơc" | "uơi" | "uơm" | "uơn" | "uơng" | "uơp" | "uơt" | "uơu"
        | "uan" | "uang" | "uat" | "uay" | "uac" | "uam"
        | "ic" | "êc" | "uêc" | "uyc" | "uec"
    )
}
