//! Precomposed Unicode (NFC) character composition and classification helpers
//! for Vietnamese vowels and stroked `d`.

use crate::Tone;

/// Unmarked Latin base vowel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VowelBase {
    A,
    E,
    I,
    O,
    U,
    Y,
}

/// Diacritic attached to a Vietnamese vowel (excluding tone mark).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Diacritic {
    None,
    Circumflex,
    Horn,
    Breve,
}

/// Classifies an ASCII or precomposed Vietnamese vowel into its [`VowelBase`].
pub(crate) fn vowel_base(ch: char) -> Option<VowelBase> {
    match ch {
        'a' | 'A' | 'á' | 'Á' | 'à' | 'À' | 'ả' | 'Ả' | 'ã' | 'Ã' | 'ạ' | 'Ạ' | 'ă' | 'Ă' | 'ắ'
        | 'Ắ' | 'ằ' | 'Ằ' | 'ẳ' | 'Ẳ' | 'ẵ' | 'Ẵ' | 'ặ' | 'Ặ' | 'â' | 'Â' | 'ấ' | 'Ấ' | 'ầ'
        | 'Ầ' | 'ẩ' | 'Ẩ' | 'ẫ' | 'Ẫ' | 'ậ' | 'Ậ' => Some(VowelBase::A),

        'e' | 'E' | 'é' | 'É' | 'è' | 'È' | 'ẻ' | 'Ẻ' | 'ẽ' | 'Ẽ' | 'ẹ' | 'Ẹ' | 'ê' | 'Ê' | 'ế'
        | 'Ế' | 'ề' | 'Ề' | 'ể' | 'Ể' | 'ễ' | 'Ễ' | 'ệ' | 'Ệ' => {
            Some(VowelBase::E)
        }

        'i' | 'I' | 'í' | 'Í' | 'ì' | 'Ì' | 'ỉ' | 'Ỉ' | 'ĩ' | 'Ĩ' | 'ị' | 'Ị' => {
            Some(VowelBase::I)
        }

        'o' | 'O' | 'ó' | 'Ó' | 'ò' | 'Ò' | 'ỏ' | 'Ỏ' | 'õ' | 'Õ' | 'ọ' | 'Ọ' | 'ô' | 'Ô' | 'ố'
        | 'Ố' | 'ồ' | 'Ồ' | 'ổ' | 'Ổ' | 'ỗ' | 'Ỗ' | 'ộ' | 'Ộ' | 'ơ' | 'Ơ' | 'ớ' | 'Ớ' | 'ờ'
        | 'Ờ' | 'ở' | 'Ở' | 'ỡ' | 'Ỡ' | 'ợ' | 'Ợ' => Some(VowelBase::O),

        'u' | 'U' | 'ú' | 'Ú' | 'ù' | 'Ù' | 'ủ' | 'Ủ' | 'ũ' | 'Ũ' | 'ụ' | 'Ụ' | 'ư' | 'Ư' | 'ứ'
        | 'Ứ' | 'ừ' | 'Ừ' | 'ử' | 'Ử' | 'ữ' | 'Ữ' | 'ự' | 'Ự' => {
            Some(VowelBase::U)
        }

        'y' | 'Y' | 'ý' | 'Ý' | 'ỳ' | 'Ỳ' | 'ỷ' | 'Ỷ' | 'ỹ' | 'Ỹ' | 'ỵ' | 'Ỵ' => {
            Some(VowelBase::Y)
        }

        _ => None,
    }
}

/// Composes a Vietnamese vowel in precomposed Unicode (NFC).
pub(crate) fn compose_vowel(
    base: VowelBase,
    diacritic: Diacritic,
    tone: Tone,
    is_upper: bool,
) -> char {
    match (base, diacritic, tone, is_upper) {
        // a
        (VowelBase::A, Diacritic::None, Tone::Level, false) => 'a',
        (VowelBase::A, Diacritic::None, Tone::Acute, false) => 'á',
        (VowelBase::A, Diacritic::None, Tone::Grave, false) => 'à',
        (VowelBase::A, Diacritic::None, Tone::Hook, false) => 'ả',
        (VowelBase::A, Diacritic::None, Tone::Tilde, false) => 'ã',
        (VowelBase::A, Diacritic::None, Tone::Dot, false) => 'ạ',
        (VowelBase::A, Diacritic::None, Tone::Level, true) => 'A',
        (VowelBase::A, Diacritic::None, Tone::Acute, true) => 'Á',
        (VowelBase::A, Diacritic::None, Tone::Grave, true) => 'À',
        (VowelBase::A, Diacritic::None, Tone::Hook, true) => 'Ả',
        (VowelBase::A, Diacritic::None, Tone::Tilde, true) => 'Ã',
        (VowelBase::A, Diacritic::None, Tone::Dot, true) => 'Ạ',

        // ă
        (VowelBase::A, Diacritic::Breve, Tone::Level, false) => 'ă',
        (VowelBase::A, Diacritic::Breve, Tone::Acute, false) => 'ắ',
        (VowelBase::A, Diacritic::Breve, Tone::Grave, false) => 'ằ',
        (VowelBase::A, Diacritic::Breve, Tone::Hook, false) => 'ẳ',
        (VowelBase::A, Diacritic::Breve, Tone::Tilde, false) => 'ẵ',
        (VowelBase::A, Diacritic::Breve, Tone::Dot, false) => 'ặ',
        (VowelBase::A, Diacritic::Breve, Tone::Level, true) => 'Ă',
        (VowelBase::A, Diacritic::Breve, Tone::Acute, true) => 'Ắ',
        (VowelBase::A, Diacritic::Breve, Tone::Grave, true) => 'Ằ',
        (VowelBase::A, Diacritic::Breve, Tone::Hook, true) => 'Ẳ',
        (VowelBase::A, Diacritic::Breve, Tone::Tilde, true) => 'Ẵ',
        (VowelBase::A, Diacritic::Breve, Tone::Dot, true) => 'Ặ',

        // â
        (VowelBase::A, Diacritic::Circumflex, Tone::Level, false) => 'â',
        (VowelBase::A, Diacritic::Circumflex, Tone::Acute, false) => 'ấ',
        (VowelBase::A, Diacritic::Circumflex, Tone::Grave, false) => 'ầ',
        (VowelBase::A, Diacritic::Circumflex, Tone::Hook, false) => 'ẩ',
        (VowelBase::A, Diacritic::Circumflex, Tone::Tilde, false) => 'ẫ',
        (VowelBase::A, Diacritic::Circumflex, Tone::Dot, false) => 'ậ',
        (VowelBase::A, Diacritic::Circumflex, Tone::Level, true) => 'Â',
        (VowelBase::A, Diacritic::Circumflex, Tone::Acute, true) => 'Ấ',
        (VowelBase::A, Diacritic::Circumflex, Tone::Grave, true) => 'Ầ',
        (VowelBase::A, Diacritic::Circumflex, Tone::Hook, true) => 'Ẩ',
        (VowelBase::A, Diacritic::Circumflex, Tone::Tilde, true) => 'Ẫ',
        (VowelBase::A, Diacritic::Circumflex, Tone::Dot, true) => 'Ậ',

        // e
        (VowelBase::E, Diacritic::None, Tone::Level, false) => 'e',
        (VowelBase::E, Diacritic::None, Tone::Acute, false) => 'é',
        (VowelBase::E, Diacritic::None, Tone::Grave, false) => 'è',
        (VowelBase::E, Diacritic::None, Tone::Hook, false) => 'ẻ',
        (VowelBase::E, Diacritic::None, Tone::Tilde, false) => 'ẽ',
        (VowelBase::E, Diacritic::None, Tone::Dot, false) => 'ẹ',
        (VowelBase::E, Diacritic::None, Tone::Level, true) => 'E',
        (VowelBase::E, Diacritic::None, Tone::Acute, true) => 'É',
        (VowelBase::E, Diacritic::None, Tone::Grave, true) => 'È',
        (VowelBase::E, Diacritic::None, Tone::Hook, true) => 'Ẻ',
        (VowelBase::E, Diacritic::None, Tone::Tilde, true) => 'Ẽ',
        (VowelBase::E, Diacritic::None, Tone::Dot, true) => 'Ẹ',

        // ê
        (VowelBase::E, Diacritic::Circumflex, Tone::Level, false) => 'ê',
        (VowelBase::E, Diacritic::Circumflex, Tone::Acute, false) => 'ế',
        (VowelBase::E, Diacritic::Circumflex, Tone::Grave, false) => 'ề',
        (VowelBase::E, Diacritic::Circumflex, Tone::Hook, false) => 'ể',
        (VowelBase::E, Diacritic::Circumflex, Tone::Tilde, false) => 'ễ',
        (VowelBase::E, Diacritic::Circumflex, Tone::Dot, false) => 'ệ',
        (VowelBase::E, Diacritic::Circumflex, Tone::Level, true) => 'Ê',
        (VowelBase::E, Diacritic::Circumflex, Tone::Acute, true) => 'Ế',
        (VowelBase::E, Diacritic::Circumflex, Tone::Grave, true) => 'Ề',
        (VowelBase::E, Diacritic::Circumflex, Tone::Hook, true) => 'Ể',
        (VowelBase::E, Diacritic::Circumflex, Tone::Tilde, true) => 'Ễ',
        (VowelBase::E, Diacritic::Circumflex, Tone::Dot, true) => 'Ệ',

        // i
        (VowelBase::I, _, Tone::Level, false) => 'i',
        (VowelBase::I, _, Tone::Acute, false) => 'í',
        (VowelBase::I, _, Tone::Grave, false) => 'ì',
        (VowelBase::I, _, Tone::Hook, false) => 'ỉ',
        (VowelBase::I, _, Tone::Tilde, false) => 'ĩ',
        (VowelBase::I, _, Tone::Dot, false) => 'ị',
        (VowelBase::I, _, Tone::Level, true) => 'I',
        (VowelBase::I, _, Tone::Acute, true) => 'Í',
        (VowelBase::I, _, Tone::Grave, true) => 'Ì',
        (VowelBase::I, _, Tone::Hook, true) => 'Ỉ',
        (VowelBase::I, _, Tone::Tilde, true) => 'Ĩ',
        (VowelBase::I, _, Tone::Dot, true) => 'Ị',

        // o
        (VowelBase::O, Diacritic::None, Tone::Level, false) => 'o',
        (VowelBase::O, Diacritic::None, Tone::Acute, false) => 'ó',
        (VowelBase::O, Diacritic::None, Tone::Grave, false) => 'ò',
        (VowelBase::O, Diacritic::None, Tone::Hook, false) => 'ỏ',
        (VowelBase::O, Diacritic::None, Tone::Tilde, false) => 'õ',
        (VowelBase::O, Diacritic::None, Tone::Dot, false) => 'ọ',
        (VowelBase::O, Diacritic::None, Tone::Level, true) => 'O',
        (VowelBase::O, Diacritic::None, Tone::Acute, true) => 'Ó',
        (VowelBase::O, Diacritic::None, Tone::Grave, true) => 'Ò',
        (VowelBase::O, Diacritic::None, Tone::Hook, true) => 'Ỏ',
        (VowelBase::O, Diacritic::None, Tone::Tilde, true) => 'Õ',
        (VowelBase::O, Diacritic::None, Tone::Dot, true) => 'Ọ',

        // ô
        (VowelBase::O, Diacritic::Circumflex, Tone::Level, false) => 'ô',
        (VowelBase::O, Diacritic::Circumflex, Tone::Acute, false) => 'ố',
        (VowelBase::O, Diacritic::Circumflex, Tone::Grave, false) => 'ồ',
        (VowelBase::O, Diacritic::Circumflex, Tone::Hook, false) => 'ổ',
        (VowelBase::O, Diacritic::Circumflex, Tone::Tilde, false) => 'ỗ',
        (VowelBase::O, Diacritic::Circumflex, Tone::Dot, false) => 'ộ',
        (VowelBase::O, Diacritic::Circumflex, Tone::Level, true) => 'Ô',
        (VowelBase::O, Diacritic::Circumflex, Tone::Acute, true) => 'Ố',
        (VowelBase::O, Diacritic::Circumflex, Tone::Grave, true) => 'Ồ',
        (VowelBase::O, Diacritic::Circumflex, Tone::Hook, true) => 'Ổ',
        (VowelBase::O, Diacritic::Circumflex, Tone::Tilde, true) => 'Ỗ',
        (VowelBase::O, Diacritic::Circumflex, Tone::Dot, true) => 'Ộ',

        // ơ
        (VowelBase::O, Diacritic::Horn, Tone::Level, false) => 'ơ',
        (VowelBase::O, Diacritic::Horn, Tone::Acute, false) => 'ớ',
        (VowelBase::O, Diacritic::Horn, Tone::Grave, false) => 'ờ',
        (VowelBase::O, Diacritic::Horn, Tone::Hook, false) => 'ở',
        (VowelBase::O, Diacritic::Horn, Tone::Tilde, false) => 'ỡ',
        (VowelBase::O, Diacritic::Horn, Tone::Dot, false) => 'ợ',
        (VowelBase::O, Diacritic::Horn, Tone::Level, true) => 'Ơ',
        (VowelBase::O, Diacritic::Horn, Tone::Acute, true) => 'Ớ',
        (VowelBase::O, Diacritic::Horn, Tone::Grave, true) => 'Ờ',
        (VowelBase::O, Diacritic::Horn, Tone::Hook, true) => 'Ở',
        (VowelBase::O, Diacritic::Horn, Tone::Tilde, true) => 'Ỡ',
        (VowelBase::O, Diacritic::Horn, Tone::Dot, true) => 'Ợ',

        // u
        (VowelBase::U, Diacritic::None, Tone::Level, false) => 'u',
        (VowelBase::U, Diacritic::None, Tone::Acute, false) => 'ú',
        (VowelBase::U, Diacritic::None, Tone::Grave, false) => 'ù',
        (VowelBase::U, Diacritic::None, Tone::Hook, false) => 'ủ',
        (VowelBase::U, Diacritic::None, Tone::Tilde, false) => 'ũ',
        (VowelBase::U, Diacritic::None, Tone::Dot, false) => 'ụ',
        (VowelBase::U, Diacritic::None, Tone::Level, true) => 'U',
        (VowelBase::U, Diacritic::None, Tone::Acute, true) => 'Ú',
        (VowelBase::U, Diacritic::None, Tone::Grave, true) => 'Ù',
        (VowelBase::U, Diacritic::None, Tone::Hook, true) => 'Ủ',
        (VowelBase::U, Diacritic::None, Tone::Tilde, true) => 'Ũ',
        (VowelBase::U, Diacritic::None, Tone::Dot, true) => 'Ụ',

        // ư
        (VowelBase::U, Diacritic::Horn, Tone::Level, false) => 'ư',
        (VowelBase::U, Diacritic::Horn, Tone::Acute, false) => 'ứ',
        (VowelBase::U, Diacritic::Horn, Tone::Grave, false) => 'ừ',
        (VowelBase::U, Diacritic::Horn, Tone::Hook, false) => 'ử',
        (VowelBase::U, Diacritic::Horn, Tone::Tilde, false) => 'ữ',
        (VowelBase::U, Diacritic::Horn, Tone::Dot, false) => 'ự',
        (VowelBase::U, Diacritic::Horn, Tone::Level, true) => 'Ư',
        (VowelBase::U, Diacritic::Horn, Tone::Acute, true) => 'Ứ',
        (VowelBase::U, Diacritic::Horn, Tone::Grave, true) => 'Ừ',
        (VowelBase::U, Diacritic::Horn, Tone::Hook, true) => 'Ử',
        (VowelBase::U, Diacritic::Horn, Tone::Tilde, true) => 'Ữ',
        (VowelBase::U, Diacritic::Horn, Tone::Dot, true) => 'Ự',

        // y
        (VowelBase::Y, _, Tone::Level, false) => 'y',
        (VowelBase::Y, _, Tone::Acute, false) => 'ý',
        (VowelBase::Y, _, Tone::Grave, false) => 'ỳ',
        (VowelBase::Y, _, Tone::Hook, false) => 'ỷ',
        (VowelBase::Y, _, Tone::Tilde, false) => 'ỹ',
        (VowelBase::Y, _, Tone::Dot, false) => 'ỵ',
        (VowelBase::Y, _, Tone::Level, true) => 'Y',
        (VowelBase::Y, _, Tone::Acute, true) => 'Ý',
        (VowelBase::Y, _, Tone::Grave, true) => 'Ỳ',
        (VowelBase::Y, _, Tone::Hook, true) => 'Ỷ',
        (VowelBase::Y, _, Tone::Tilde, true) => 'Ỹ',
        (VowelBase::Y, _, Tone::Dot, true) => 'Ỵ',

        // Fallback for invalid base+diacritic combinations (e.g. a+Horn): ignore diacritic.
        (base, _, tone, is_upper) => compose_vowel(base, Diacritic::None, tone, is_upper),
    }
}

/// Strips only the tone mark from a Vietnamese character while preserving base letter,
/// diacritic (`ă`, `â`, `ê`, `ô`, `ơ`, `ư`, `đ`), and lowercasing it.
pub(crate) fn strip_tone_lowercase(ch: char) -> char {
    match ch {
        'a' | 'A' | 'á' | 'Á' | 'à' | 'À' | 'ả' | 'Ả' | 'ã' | 'Ã' | 'ạ' | 'Ạ' => 'a',
        'ă' | 'Ă' | 'ắ' | 'Ắ' | 'ằ' | 'Ằ' | 'ẳ' | 'Ẳ' | 'ẵ' | 'Ẵ' | 'ặ' | 'Ặ' => {
            'ă'
        }
        'â' | 'Â' | 'ấ' | 'Ấ' | 'ầ' | 'Ầ' | 'ẩ' | 'Ẩ' | 'ẫ' | 'Ẫ' | 'ậ' | 'Ậ' => {
            'â'
        }
        'e' | 'E' | 'é' | 'É' | 'è' | 'È' | 'ẻ' | 'Ẻ' | 'ẽ' | 'Ẽ' | 'ẹ' | 'Ẹ' => {
            'e'
        }
        'ê' | 'Ê' | 'ế' | 'Ế' | 'ề' | 'Ề' | 'ể' | 'Ể' | 'ễ' | 'Ễ' | 'ệ' | 'Ệ' => {
            'ê'
        }
        'i' | 'I' | 'í' | 'Í' | 'ì' | 'Ì' | 'ỉ' | 'Ỉ' | 'ĩ' | 'Ĩ' | 'ị' | 'Ị' => 'i',
        'o' | 'O' | 'ó' | 'Ó' | 'ò' | 'Ò' | 'ỏ' | 'Ỏ' | 'õ' | 'Õ' | 'ọ' | 'Ọ' => 'o',
        'ô' | 'Ô' | 'ố' | 'Ố' | 'ồ' | 'Ồ' | 'ổ' | 'Ổ' | 'ỗ' | 'Ỗ' | 'ộ' | 'Ộ' => {
            'ô'
        }
        'ơ' | 'Ơ' | 'ớ' | 'Ớ' | 'ờ' | 'Ờ' | 'ở' | 'Ở' | 'ỡ' | 'Ỡ' | 'ợ' | 'Ợ' => {
            'ơ'
        }
        'u' | 'U' | 'ú' | 'Ú' | 'ù' | 'Ù' | 'ủ' | 'Ủ' | 'ũ' | 'Ũ' | 'ụ' | 'Ụ' => 'u',
        'ư' | 'Ư' | 'ứ' | 'Ứ' | 'ừ' | 'Ừ' | 'ử' | 'Ử' | 'ữ' | 'Ữ' | 'ự' | 'Ự' => {
            'ư'
        }
        'y' | 'Y' | 'ý' | 'Ý' | 'ỳ' | 'Ỳ' | 'ỷ' | 'Ỷ' | 'ỹ' | 'Ỹ' | 'ỵ' | 'Ỵ' => {
            'y'
        }
        'đ' | 'Đ' => 'đ',
        other => other.to_lowercase().next().unwrap_or(other),
    }
}

/// Composes `d`/`đ` with the given stroke flag and letter case.
pub(crate) fn compose_d(stroked: bool, is_upper: bool) -> char {
    match (stroked, is_upper) {
        (true, false) => 'đ',
        (true, true) => 'Đ',
        (false, false) => 'd',
        (false, true) => 'D',
    }
}
