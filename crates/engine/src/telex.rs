//! Standard Telex input method.

use crate::unicode::{VowelBase, vowel_base};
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
            'z' if current.tone != Tone::Level => Action::SetTone(Tone::Level),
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
            'd' if current
                .onset
                .chars()
                .any(|c| matches!(c, 'd' | 'D' | 'đ' | 'Đ')) =>
            {
                Action::Stroke
            }
            _ => Action::Letter(key),
        }
    }
}

fn nucleus_has_base(nucleus: &str, target: VowelBase) -> bool {
    nucleus.chars().any(|c| vowel_base(c) == Some(target))
}
