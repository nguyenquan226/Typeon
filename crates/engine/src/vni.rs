//! Standard VNI input method.

use crate::unicode::{VowelBase, vowel_base};
use crate::{Action, InputMethod, Syllable, Tone};

/// Standard VNI input method.
#[derive(Debug, Clone, Copy, Default)]
pub struct Vni;

impl InputMethod for Vni {
    fn interpret(&self, key: char, current: &Syllable) -> Action {
        match key {
            '1' if !current.nucleus.is_empty() => Action::SetTone(Tone::Acute),
            '2' if !current.nucleus.is_empty() => Action::SetTone(Tone::Grave),
            '3' if !current.nucleus.is_empty() => Action::SetTone(Tone::Hook),
            '4' if !current.nucleus.is_empty() => Action::SetTone(Tone::Tilde),
            '5' if !current.nucleus.is_empty() => Action::SetTone(Tone::Dot),
            '0' if current.tone != Tone::Level => Action::SetTone(Tone::Level),
            '6' if nucleus_has_any(
                &current.nucleus,
                &[VowelBase::A, VowelBase::E, VowelBase::O],
            ) =>
            {
                Action::Circumflex
            }
            '7' if nucleus_has_any(&current.nucleus, &[VowelBase::O, VowelBase::U]) => Action::Horn,
            '8' if nucleus_has_any(&current.nucleus, &[VowelBase::A]) => Action::Breve,
            '9' if current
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

fn nucleus_has_any(nucleus: &str, targets: &[VowelBase]) -> bool {
    nucleus
        .chars()
        .any(|c| vowel_base(c).is_some_and(|vb| targets.contains(&vb)))
}
