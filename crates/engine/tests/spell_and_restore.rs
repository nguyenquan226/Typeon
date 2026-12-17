//! Tests for 1.0.1 (3-state Vietnamese spell checker) and 1.0.2 (raw keystroke restoration).

use ime_engine::{Engine, EngineConfig, EngineResult, InputMethodKind, KeyInput, SpellStatus};

const RESTORE_TSV: &str = include_str!("../../../tests/data/telex_restore.tsv");

fn type_and_commit(engine: &mut Engine, input: &str) -> String {
    let mut screen = String::new();
    for ch in input.chars() {
        match engine.process(KeyInput::Char(ch)) {
            EngineResult::PassThrough => screen.push(ch),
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
            "screen diverged from engine.display() while typing {input:?}"
        );
    }
    if let Some(edit) = engine.commit() {
        for _ in 0..edit.backspaces {
            screen.pop();
        }
        screen.push_str(&edit.insert);
    }
    screen
}

fn type_only(engine: &mut Engine, input: &str) -> String {
    let mut screen = String::new();
    for ch in input.chars() {
        match engine.process(KeyInput::Char(ch)) {
            EngineResult::PassThrough => screen.push(ch),
            EngineResult::Replace(edit) => {
                for _ in 0..edit.backspaces {
                    screen.pop();
                }
                screen.push_str(&edit.insert);
            }
        }
        assert_eq!(screen.as_str(), engine.display());
    }
    screen
}

#[test]
fn restore_vectors_english_and_valid_vietnamese() {
    let mut tested = 0usize;
    for (idx, line) in RESTORE_TSV.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let cols: Vec<&str> = line.split('\t').collect();
        let [input, expected, method] = cols.as_slice() else {
            assert_eq!(
                cols.len(),
                3,
                "invalid TSV format at line {}: {:?}",
                idx + 1,
                line
            );
            continue;
        };
        let (input, expected, method) = (*input, *expected, *method);
        assert_eq!(method, "telex");

        let mut engine = Engine::new(EngineConfig {
            input_method: InputMethodKind::Telex,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        let screen = type_and_commit(&mut engine, input);
        assert_eq!(
            screen,
            expected,
            "mismatch after commit for input {:?} (line {})",
            input,
            idx + 1
        );
        tested += 1;
    }
    assert!(tested >= 40, "expected at least 40 vectors, got {tested}");
}

#[test]
fn spell_status_classifies_valid_incomplete_and_invalid() {
    let check = |raw: &str| {
        let mut engine = Engine::new(EngineConfig::default());
        for ch in raw.chars() {
            engine.process(KeyInput::Char(ch));
        }
        engine.spell_status()
    };

    // Valid Vietnamese syllables
    for word in [
        "tieengs", "Vieetj", "dduowcj", "xooong", "sooocs", "thuowr", "hoaf", "khuyur", "quas",
        "gif", "giaf", "kyx", "ghees", "ngheef", "cas", "gaf", "ngaf",
    ] {
        assert_eq!(
            check(word),
            SpellStatus::Valid,
            "expected {word:?} to be Valid"
        );
    }

    // Incomplete syllables (awaiting tone, vowel, or coda)
    for word in ["vieet", "dd", "dduow", "dduowc", "dat", "data", "qu"] {
        assert_eq!(
            check(word),
            SpellStatus::Incomplete,
            "expected {word:?} to be Incomplete"
        );
    }

    // Invalid syllables (spelling rule violations or foreign clusters)
    for word in [
        "text", "ka", "gha", "ngha", "ce", "ge", "nge", "struct", "window", "feature",
    ] {
        assert_eq!(
            check(word),
            SpellStatus::Invalid,
            "expected {word:?} to be Invalid"
        );
    }
}

#[test]
fn incomplete_data_stays_composed_while_typing_and_restores_on_commit() {
    let mut engine = Engine::new(EngineConfig::default());
    let mid = type_only(&mut engine, "data");
    assert_eq!(mid, "dât");
    assert_eq!(engine.spell_status(), SpellStatus::Incomplete);

    let edit = engine.commit();
    assert!(
        edit.is_some(),
        "committing incomplete 'dât' must return an Edit restoring 'data'"
    );
    let mut screen = mid;
    if let Some(e) = edit {
        for _ in 0..e.backspaces {
            screen.pop();
        }
        screen.push_str(&e.insert);
    }
    assert_eq!(screen, "data");
}

#[test]
fn invalid_text_restores_immediately_before_commit() {
    let mut engine = Engine::new(EngineConfig::default());
    let mid = type_only(&mut engine, "text");
    assert_eq!(mid, "text");
    assert_eq!(engine.spell_status(), SpellStatus::Invalid);
    assert_eq!(engine.commit(), None);
}

#[test]
fn disabling_spell_check_keeps_incomplete_syllables_without_restore() {
    let mut engine = Engine::new(EngineConfig {
        spell_check: false,
        restore_invalid: false,
        ..EngineConfig::default()
    });
    let screen = type_and_commit(&mut engine, "vieet");
    assert_eq!(screen, "viêt");
}

#[test]
fn exception_dictionary_allows_dak_lak_and_restores_incomplete_prefix() {
    let config = EngineConfig {
        exceptions: vec!["Đắk".to_string(), "Lắk".to_string()],
        ..EngineConfig::default()
    };

    let mut engine = Engine::new(config.clone());
    assert_eq!(type_and_commit(&mut engine, "Ddawks"), "Đắk");
    assert_eq!(type_and_commit(&mut engine, "Lawks"), "Lắk");
    assert_eq!(type_and_commit(&mut engine, "ddawks"), "đắk");

    // Incomplete prefix without required acute tone restores on commit.
    let mut incomplete = Engine::new(config);
    assert_eq!(type_only(&mut incomplete, "Ddawk"), "Đăk");
    assert_eq!(incomplete.spell_status(), SpellStatus::Incomplete);
    let mut screen = "Đăk".to_string();
    if let Some(edit) = incomplete.commit() {
        for _ in 0..edit.backspaces {
            screen.pop();
        }
        screen.push_str(&edit.insert);
    }
    assert_eq!(screen, "Ddawk");
}

#[test]
fn standalone_vietnamese_letters_are_not_restored_on_commit() {
    // Telex standalone â, ă, đ (including uppercase variants)
    for (input, expected) in [
        ("aa", "â"),
        ("AA", "Â"),
        ("Aa", "Â"),
        ("aw", "ă"),
        ("AW", "Ă"),
        ("Aw", "Ă"),
        ("dd", "đ"),
        ("DD", "Đ"),
        ("Dd", "Đ"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: InputMethodKind::Telex,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, input),
            expected,
            "standalone Telex letter {input:?} should not be restored on commit"
        );
    }

    // VNI standalone â, ă, đ
    for (input, expected) in [("a6", "â"), ("a8", "ă"), ("d9", "đ"), ("D9", "Đ")] {
        let mut engine = Engine::new(EngineConfig {
            input_method: InputMethodKind::Vni,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, input),
            expected,
            "standalone VNI letter {input:?} should not be restored on commit"
        );
    }
}

#[test]
fn explicit_tone_removal_keeps_untoned_checked_syllable_on_commit() {
    // Telex: user explicitly pressed `z` to strip tone from `được` -> keep `đươc`.
    let mut telex = Engine::new(EngineConfig {
        input_method: InputMethodKind::Telex,
        spell_check: true,
        restore_invalid: true,
        ..EngineConfig::default()
    });
    assert_eq!(type_and_commit(&mut telex, "dduowcjz"), "đươc");

    // VNI: user explicitly pressed `0` to strip tone from `được` -> keep `đươc`.
    let mut vni = Engine::new(EngineConfig {
        input_method: InputMethodKind::Vni,
        spell_check: true,
        restore_invalid: true,
        ..EngineConfig::default()
    });
    assert_eq!(type_and_commit(&mut vni, "d9u7o7c50"), "đươc");

    // Without explicit tone removal, incomplete checked syllable still restores.
    let mut plain = Engine::new(EngineConfig::default());
    assert_eq!(type_and_commit(&mut plain, "dduowc"), "dduowc");
}
