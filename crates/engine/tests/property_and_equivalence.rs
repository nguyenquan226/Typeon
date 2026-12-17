//! Tests for M1.9: property tests (no panic, screen/display invariant, NFC output)
//! and Telex vs VNI equivalence across generated valid Vietnamese syllables.

use ime_engine::{Engine, EngineConfig, EngineResult, InputMethodKind, KeyInput, ToneStyle};
use proptest::prelude::*;

fn apply_key_and_check(engine: &mut Engine, screen: &mut String, key: KeyInput) {
    match engine.process(key) {
        EngineResult::PassThrough => match key {
            KeyInput::Char(ch) => screen.push(ch),
            KeyInput::Backspace => {
                screen.pop();
            }
        },
        EngineResult::Replace(edit) => {
            for _ in 0..edit.backspaces {
                screen.pop();
            }
            screen.push_str(&edit.insert);
        }
    }
    assert_eq!(
        screen.as_str(),
        engine.display(),
        "screen diverged from engine.display() after {key:?}"
    );
    for ch in engine.display().chars() {
        assert!(
            !('\u{0300}'..='\u{036F}').contains(&ch),
            "found combining mark U+{:04X} in {:?}",
            ch as u32,
            engine.display()
        );
    }
}

fn type_sequence(method: InputMethodKind, tone_style: ToneStyle, input: &str) -> String {
    let mut engine = Engine::new(EngineConfig {
        input_method: method,
        tone_style,
        spell_check: false,
        restore_invalid: false,
        ..EngineConfig::default()
    });
    let mut screen = String::new();
    for ch in input.chars() {
        apply_key_and_check(&mut engine, &mut screen, KeyInput::Char(ch));
    }
    screen
}

fn key_strategy() -> impl Strategy<Value = KeyInput> {
    prop_oneof![
        // ASCII letters (lowercase and uppercase) including Telex transform keys.
        3 => prop::sample::select(vec![
            'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q',
            'r', 's', 't', 'u', 'v', 'w', 'x', 'y', 'z', 'A', 'D', 'E', 'O', 'S', 'U', 'W',
        ])
        .prop_map(KeyInput::Char),
        // Digits (VNI transform keys).
        2 => prop::sample::select(vec!['0', '1', '2', '3', '4', '5', '6', '7', '8', '9'])
            .prop_map(KeyInput::Char),
        // Backspace.
        1 => Just(KeyInput::Backspace),
    ]
}

proptest! {
    #[test]
    fn random_keystrokes_never_panic_and_keep_screen_in_sync(
        keys in prop::collection::vec(key_strategy(), 0..48),
        use_vni in any::<bool>(),
        use_new_tone in any::<bool>(),
    ) {
        let config = EngineConfig {
            input_method: if use_vni { InputMethodKind::Vni } else { InputMethodKind::Telex },
            tone_style: if use_new_tone { ToneStyle::New } else { ToneStyle::Old },
            ..EngineConfig::default()
        };
        let mut engine = Engine::new(config);
        let mut screen = String::new();

        for key in keys {
            apply_key_and_check(&mut engine, &mut screen, key);
        }

        let _ = engine.commit();
        prop_assert_eq!(engine.display(), "");
        prop_assert_eq!(engine.raw_keys(), "");
    }
}

/// Generates a broad set of valid Vietnamese syllables (onset x rime x tone) and verifies that
/// typing each syllable in Telex and in VNI produces the exact same Unicode NFC string under
/// both `ToneStyle::Old` and `ToneStyle::New`.
#[test]
fn telex_and_vni_produce_identical_output_on_valid_vietnamese_syllables() {
    // (telex_onset, vni_onset, first_vowel_restriction)
    // Restriction: 0 = any, 1 = only e/ê/i (k, gh, ngh), 2 = not e/ê/i (c, g, ng)
    let onsets: &[(&str, &str, u8)] = &[
        ("", "", 0),
        ("b", "b", 0),
        ("c", "c", 2),
        ("ch", "ch", 0),
        ("d", "d", 0),
        ("dd", "d9", 0),
        ("g", "g", 2),
        ("gh", "gh", 1),
        ("gi", "gi", 0),
        ("h", "h", 0),
        ("k", "k", 1),
        ("kh", "kh", 0),
        ("l", "l", 0),
        ("m", "m", 0),
        ("n", "n", 0),
        ("ng", "ng", 2),
        ("ngh", "ngh", 1),
        ("nh", "nh", 0),
        ("ph", "ph", 0),
        ("qu", "qu", 0),
        ("r", "r", 0),
        ("s", "s", 0),
        ("t", "t", 0),
        ("th", "th", 0),
        ("tr", "tr", 0),
        ("v", "v", 0),
        ("x", "x", 0),
    ];

    // (telex_rime, vni_rime, starts_with_e_i, is_checked_coda)
    let rimes: &[(&str, &str, bool, bool)] = &[
        ("a", "a", false, false),
        ("an", "an", false, false),
        ("ang", "ang", false, false),
        ("ac", "ac", false, true),
        ("ach", "ach", false, true),
        ("ai", "ai", false, false),
        ("ao", "ao", false, false),
        ("au", "au", false, false),
        ("ay", "ay", false, false),
        ("awn", "a8n", false, false),
        ("awng", "a8ng", false, false),
        ("awc", "a8c", false, true),
        ("aan", "a6n", false, false),
        ("aang", "a6ng", false, false),
        ("aat", "a6t", false, true),
        ("aay", "a6y", false, false),
        ("e", "e", true, false),
        ("en", "en", true, false),
        ("et", "et", true, true),
        ("eo", "eo", true, false),
        ("ee", "e6", true, false),
        ("een", "e6n", true, false),
        ("eet", "e6t", true, true),
        ("i", "i", true, false),
        ("in", "in", true, false),
        ("ich", "ich", true, true),
        ("ia", "ia", true, false),
        ("ieen", "ie6n", true, false),
        ("ieeng", "ie6ng", true, false),
        ("ieet", "ie6t", true, true),
        ("o", "o", false, false),
        ("on", "on", false, false),
        ("ong", "ong", false, false),
        ("oc", "oc", false, true),
        ("oi", "oi", false, false),
        ("oa", "oa", false, false),
        ("oan", "oan", false, false),
        ("oang", "oang", false, false),
        ("oai", "oai", false, false),
        ("oe", "oe", false, false),
        ("oet", "oet", false, true),
        ("oo", "o6", false, false),
        ("oon", "o6n", false, false),
        ("oong", "o6ng", false, false),
        ("oot", "o6t", false, true),
        ("ooi", "o6i", false, false),
        ("ow", "o7", false, false),
        ("own", "o7n", false, false),
        ("owi", "o7i", false, false),
        ("u", "u", false, false),
        ("un", "un", false, false),
        ("ung", "ung", false, false),
        ("uc", "uc", false, true),
        ("ua", "ua", false, false),
        ("ui", "ui", false, false),
        ("uy", "uy", false, false),
        ("uyu", "uyu", false, false),
        ("uych", "uych", false, true),
        ("uw", "u7", false, false),
        ("uwa", "u7a", false, false),
        ("uow", "uo7", false, false),
        ("uowc", "uo7c", false, true),
        ("uowng", "uo7ng", false, false),
        ("uowi", "uo7i", false, false),
        ("uowu", "uo7u", false, false),
        ("y", "y", true, false),
    ];

    // (telex_tone, vni_tone, allowed_on_checked_coda)
    let tones: &[(&str, &str, bool)] = &[
        ("", "", false),
        ("s", "1", true),
        ("f", "2", false),
        ("r", "3", false),
        ("x", "4", false),
        ("j", "5", true),
    ];

    let mut compared = 0usize;
    for &(telex_on, vni_on, restriction) in onsets {
        for &(telex_rime, vni_rime, starts_e_i, checked) in rimes {
            if restriction == 1 && !starts_e_i {
                continue;
            }
            if restriction == 2 && starts_e_i {
                continue;
            }
            // Skip invalid/ambiguous onset+rime pairs like `qu` + `u*` or `gi` + `i*`.
            if telex_on == "qu" && telex_rime.starts_with('u') {
                continue;
            }
            if telex_on == "gi" && telex_rime.starts_with('i') {
                continue;
            }
            // Skip `q` + `w` or `d` + rime starting with `d` (none in rimes).
            for &(telex_tone, vni_tone, ok_checked) in tones {
                if checked && !ok_checked {
                    continue;
                }
                let telex_in = format!("{telex_on}{telex_rime}{telex_tone}");
                let vni_in = format!("{vni_on}{vni_rime}{vni_tone}");

                for style in [ToneStyle::Old, ToneStyle::New] {
                    let telex_out = type_sequence(InputMethodKind::Telex, style, &telex_in);
                    let vni_out = type_sequence(InputMethodKind::Vni, style, &vni_in);
                    assert_eq!(
                        telex_out, vni_out,
                        "Telex ({telex_in:?}) != VNI ({vni_in:?}) under {style:?}"
                    );
                    compared += 1;
                }
            }
        }
    }

    assert!(
        compared >= 10_000,
        "expected at least 10,000 syllable comparisons, got {compared}"
    );
}
