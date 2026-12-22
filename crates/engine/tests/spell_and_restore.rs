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

#[test]
fn telex_oa_breve_words_work_and_preserve_ua_horn() {
    for (input, expected) in [
        ("hoawcj", "hoặc"),
        ("hoacwj", "hoặc"),
        ("xoawn", "xoăn"),
        ("xoanw", "xoăn"),
        ("xoawns", "xoắn"),
        ("thoawts", "thoắt"),
        ("ngoawtj", "ngoặt"),
        ("ngoawcj", "ngoặc"),
        ("hoawngf", "hoằng"),
        ("loawts", "loắt"),
        ("HOAWCJ", "HOẶC"),
        // Preserve `ua` + `w` -> `ưa` horn typing.
        ("muaw", "mưa"),
        ("cuwar", "cửa"),
        ("giuawx", "giữa"),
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
            "unexpected Telex result for {input:?}"
        );
    }
}

#[test]
fn qu_horn_words_work_in_telex_and_vni() {
    for (input, expected) in [
        ("quow", "quơ"),
        ("quowr", "quở"),
        ("quows", "quớ"),
        ("quowf", "quờ"),
        ("quowj", "quợ"),
        ("QUOWR", "QUỞ"),
        ("quoww", "quow"),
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
            "unexpected Telex qu+horn result for {input:?}"
        );
    }

    for (input, expected) in [
        ("quo7", "quơ"),
        ("quo73", "quở"),
        ("quo71", "quớ"),
        ("QUO73", "QUỞ"),
        ("quo77", "quo7"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: InputMethodKind::Vni,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, input),
            expected,
            "unexpected VNI qu+horn result for {input:?}"
        );
    }
}

#[test]
fn qu_gi_and_oon_rimes_validate_without_widening_other_onsets() {
    for (method, input, expected) in [
        (InputMethodKind::Telex, "quynhf", "quỳnh"),
        (InputMethodKind::Telex, "quynhs", "quýnh"),
        (InputMethodKind::Telex, "quyts", "quýt"),
        (InputMethodKind::Telex, "quytj", "quỵt"),
        (InputMethodKind::Telex, "quychj", "quỵch"),
        (InputMethodKind::Telex, "quyur", "quỷu"),
        (InputMethodKind::Telex, "gieengs", "giếng"),
        (InputMethodKind::Telex, "gieeng", "giêng"),
        (InputMethodKind::Telex, "gieengf", "giềng"),
        (InputMethodKind::Telex, "gieecs", "giếc"),
        (InputMethodKind::Telex, "giengse", "giếng"),
        (InputMethodKind::Telex, "gooonfg", "goòng"),
        (InputMethodKind::Telex, "booongs", "boóng"),
        (InputMethodKind::Vni, "quynh2", "quỳnh"),
        (InputMethodKind::Vni, "quyt1", "quýt"),
        (InputMethodKind::Vni, "quyt5", "quỵt"),
        (InputMethodKind::Vni, "quych5", "quỵch"),
        (InputMethodKind::Vni, "gie61ng", "giếng"),
        (InputMethodKind::Vni, "gie6ng", "giêng"),
        (InputMethodKind::Vni, "gie61c", "giếc"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, input),
            expected,
            "expected valid Vietnamese word for ({method:?}, {input:?})"
        );
    }

    // Ensure onset-scoped rimes do NOT accept invalid non-qu/non-gi words.
    for invalid in ["bynhf", "lyts", "beengs", "meecs"] {
        let mut engine = Engine::new(EngineConfig {
            input_method: InputMethodKind::Telex,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, invalid),
            invalid,
            "invalid syllable {invalid:?} should still restore to raw keystrokes"
        );
    }
}

#[test]
fn uu_horn_targets_first_u_in_both_vni_and_telex() {
    for (method, input, expected) in [
        // VNI free-order `uu` + `7`
        (InputMethodKind::Vni, "uu7", "ưu"),
        (InputMethodKind::Vni, "UU7", "ƯU"),
        (InputMethodKind::Vni, "Uu7", "Ưu"),
        (InputMethodKind::Vni, "luu7", "lưu"),
        (InputMethodKind::Vni, "cuu17", "cứu"),
        (InputMethodKind::Vni, "cuu71", "cứu"),
        (InputMethodKind::Vni, "huu47", "hữu"),
        (InputMethodKind::Vni, "huu74", "hữu"),
        (InputMethodKind::Vni, "luu57", "lựu"),
        (InputMethodKind::Vni, "truu27", "trừu"),
        (InputMethodKind::Vni, "cuu37", "cửu"),
        (InputMethodKind::Vni, "uu77", "uu7"),
        (InputMethodKind::Vni, "u7u7", "uu7"),
        // Telex free-order `uu` + `w`
        (InputMethodKind::Telex, "uuw", "ưu"),
        (InputMethodKind::Telex, "UUW", "ƯU"),
        (InputMethodKind::Telex, "Uuw", "Ưu"),
        (InputMethodKind::Telex, "luuw", "lưu"),
        (InputMethodKind::Telex, "cuusw", "cứu"),
        (InputMethodKind::Telex, "cuuws", "cứu"),
        (InputMethodKind::Telex, "huuxw", "hữu"),
        (InputMethodKind::Telex, "huuwx", "hữu"),
        (InputMethodKind::Telex, "luujw", "lựu"),
        (InputMethodKind::Telex, "truufw", "trừu"),
        (InputMethodKind::Telex, "uuww", "uuw"),
        (InputMethodKind::Telex, "uwuw", "uuw"),
        (InputMethodKind::Telex, "lwuw", "lwu"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, input),
            expected,
            "unexpected result for ({method:?}, {input:?})"
        );
    }
}

#[test]
fn free_order_tone_before_diacritic_stays_incomplete_for_uu_ech_enh_eu() {
    for (method, prefix, expected_mid, suffix, expected_final) in [
        (InputMethodKind::Vni, "cuu1", "cúu", "7", "cứu"),
        (InputMethodKind::Telex, "cuus", "cúu", "w", "cứu"),
        (InputMethodKind::Vni, "lech5", "lẹch", "6", "lệch"),
        (InputMethodKind::Telex, "lechj", "lẹch", "e", "lệch"),
        (InputMethodKind::Vni, "benh5", "bẹnh", "6", "bệnh"),
        (InputMethodKind::Telex, "benhj", "bẹnh", "e", "bệnh"),
        (InputMethodKind::Vni, "neu1", "néu", "6", "nếu"),
        (InputMethodKind::Telex, "neus", "néu", "e", "nếu"),
        (InputMethodKind::Vni, "gieu4", "giẽu", "6", "giễu"),
        (InputMethodKind::Telex, "gieux", "giẽu", "e", "giễu"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        let mid = type_only(&mut engine, prefix);
        assert_eq!(
            mid, expected_mid,
            "mid-word flashed raw for ({method:?}, {prefix:?})"
        );
        assert_eq!(engine.spell_status(), SpellStatus::Incomplete);

        // Finishing the diacritic makes it Valid.
        let mut screen = mid;
        for ch in suffix.chars() {
            match engine.process(KeyInput::Char(ch)) {
                EngineResult::PassThrough => screen.push(ch),
                EngineResult::Replace(edit) => {
                    for _ in 0..edit.backspaces {
                        screen.pop();
                    }
                    screen.push_str(&edit.insert);
                }
            }
        }
        assert_eq!(screen, expected_final);
        assert_eq!(engine.spell_status(), SpellStatus::Valid);
        assert_eq!(engine.commit(), None);

        // Committing the incomplete prefix without the diacritic still restores raw.
        let mut raw_check = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(type_and_commit(&mut raw_check, prefix), prefix);
    }
}

#[test]
fn switching_uo_horn_to_uo_circumflex_clears_u_horn_in_vni_and_telex() {
    for (method, input, expected) in [
        (InputMethodKind::Vni, "d9uo76ng", "đuông"),
        (InputMethodKind::Vni, "muo76n1", "muốn"),
        (InputMethodKind::Telex, "dduowong", "đuông"),
        (InputMethodKind::Telex, "muowons", "muốn"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, input),
            expected,
            "switching ươ -> uô failed for ({method:?}, {input:?})"
        );
    }
}

#[test]
fn toggling_diacritic_or_stroke_on_toned_syllable_removes_it_cleanly() {
    for (method, input, expected) in [
        // VNI: toggle breve, circumflex, horn, stroke off on already-toned syllables
        (InputMethodKind::Vni, "hoac858", "hoạc"),
        (InputMethodKind::Vni, "hoac588", "hoạc"),
        (InputMethodKind::Vni, "hoa8c58", "hoạc"),
        (InputMethodKind::Vni, "hoac8588", "hoặc"),
        (InputMethodKind::Vni, "hoac8580", "hoac"),
        (InputMethodKind::Vni, "ban818", "bán"),
        (InputMethodKind::Vni, "ba8n18", "bán"),
        (InputMethodKind::Vni, "toi616", "tói"),
        (InputMethodKind::Vni, "to6i16", "tói"),
        (InputMethodKind::Vni, "moi717", "mói"),
        (InputMethodKind::Vni, "mo7i17", "mói"),
        (InputMethodKind::Vni, "d9u7o7c59", "dược"),
        (InputMethodKind::Vni, "d9u7o7c576", "đuộc"),
        (InputMethodKind::Vni, "quo737", "quỏ"),
        (InputMethodKind::Vni, "a858", "ạ"),
        (InputMethodKind::Vni, "a616", "á"),
        (InputMethodKind::Vni, "tu717", "tú"),
        // Telex: toggle breve, circumflex, horn, stroke off on already-toned syllables
        (InputMethodKind::Telex, "hoawcjw", "hoạc"),
        (InputMethodKind::Telex, "hoacjww", "hoạc"),
        (InputMethodKind::Telex, "hoawcjww", "hoặc"),
        (InputMethodKind::Telex, "bawnsw", "bán"),
        (InputMethodKind::Telex, "bansww", "bán"),
        (InputMethodKind::Telex, "tooiso", "tói"),
        (InputMethodKind::Telex, "mowisw", "mói"),
        (InputMethodKind::Telex, "dduowcjd", "dược"),
        (InputMethodKind::Telex, "dduowcjwo", "đuộc"),
        (InputMethodKind::Telex, "quowrw", "quỏ"),
        (InputMethodKind::Telex, "awjw", "ạ"),
        (InputMethodKind::Telex, "aasa", "á"),
        // Untoned FR-06 ASCII escapes must remain unchanged
        (InputMethodKind::Vni, "a88", "a8"),
        (InputMethodKind::Vni, "ban88", "ban8"),
        (InputMethodKind::Vni, "a66", "a6"),
        (InputMethodKind::Vni, "d99", "d9"),
        (InputMethodKind::Telex, "ddd", "dd"),
        (InputMethodKind::Vni, "u7u7", "uu7"),
        (InputMethodKind::Telex, "sooocs", "soóc"),
        (InputMethodKind::Telex, "xooong", "xoong"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, input),
            expected,
            "unexpected toggle-diacritic result for ({method:?}, {input:?})"
        );
    }
}

#[test]
fn unified_mark_toggle_cleanly_removes_tone_diacritic_or_stroke_when_other_marks_exist() {
    for (method, input, expected) in [
        // VNI: repeating tone key when syllable has diacritic or stroke
        (InputMethodKind::Vni, "thu733", "thư"),
        (InputMethodKind::Vni, "thu7333", "thử"),
        (InputMethodKind::Vni, "a611", "â"),
        (InputMethodKind::Vni, "d9a11", "đa"),
        (InputMethodKind::Vni, "hoac855", "hoăc"),
        (InputMethodKind::Vni, "tie61ng1", "tiêng"),
        (InputMethodKind::Vni, "luu711", "lưu"),
        // Telex: repeating tone key when syllable has diacritic or stroke
        (InputMethodKind::Telex, "thuwrr", "thư"),
        (InputMethodKind::Telex, "thuwrrr", "thử"),
        (InputMethodKind::Telex, "aass", "â"),
        (InputMethodKind::Telex, "ddass", "đa"),
        (InputMethodKind::Telex, "hoawcjj", "hoăc"),
        (InputMethodKind::Telex, "tieengss", "tiêng"),
        (InputMethodKind::Telex, "luuwss", "lưu"),
        // VNI: repeating diacritic/stroke when another Vietnamese mark exists or after tone removal
        (InputMethodKind::Vni, "d9a88", "đa"),
        (InputMethodKind::Vni, "d9a8ng8", "đang"),
        (InputMethodKind::Vni, "d9e6n6", "đen"),
        (InputMethodKind::Vni, "d9u7a7", "đua"),
        (InputMethodKind::Vni, "d9u7o7ng9", "dương"),
        (InputMethodKind::Vni, "hoac8508", "hoac"),
        (InputMethodKind::Vni, "hoac8558", "hoac"),
        (InputMethodKind::Vni, "hoac85588", "hoăc"),
        (InputMethodKind::Vni, "thu7307", "thu"),
        // Telex: repeating diacritic/stroke when another Vietnamese mark exists or after tone removal
        (InputMethodKind::Telex, "ddaww", "đa"),
        (InputMethodKind::Telex, "ddawngw", "đang"),
        (InputMethodKind::Telex, "ddeene", "đen"),
        (InputMethodKind::Telex, "dduaww", "đua"),
        (InputMethodKind::Telex, "dduowngd", "dương"),
        (InputMethodKind::Telex, "hoawcjzw", "hoac"),
        (InputMethodKind::Telex, "hoawcjjw", "hoac"),
        (InputMethodKind::Telex, "hoawcjjww", "hoăc"),
        (InputMethodKind::Telex, "thuwrzw", "thu"),
        // Pure-ASCII FR-06 escapes (no other Vietnamese mark) must stay unchanged
        (InputMethodKind::Vni, "thu33", "thu3"),
        (InputMethodKind::Vni, "a11", "a1"),
        (InputMethodKind::Vni, "ban11", "ban1"),
        (InputMethodKind::Vni, "uo77", "uo7"),
        (InputMethodKind::Telex, "uoww", "uow"),
        (InputMethodKind::Telex, "quoww", "quow"),
        (InputMethodKind::Telex, "ww", "w"),
        (InputMethodKind::Telex, "ass", "as"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, input),
            expected,
            "unexpected unified toggle result for ({method:?}, {input:?})"
        );
    }

    // Mid-word horn toggle-off stays incomplete (no raw flash) and can switch or re-enable cleanly.
    for (method, prefix, expected_mid, suffix, expected_final) in [
        (InputMethodKind::Vni, "d9u7o7ng7", "đuong", "6", "đuông"),
        (InputMethodKind::Telex, "dduowngw", "đuong", "o", "đuông"),
        (InputMethodKind::Vni, "d9u7o7c57", "đuọc", "6", "đuộc"),
        (InputMethodKind::Vni, "thu7o737", "thủo", "7", "thuở"),
        (InputMethodKind::Telex, "thuwowrw", "thủo", "w", "thuở"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        let mid = type_only(&mut engine, prefix);
        assert_eq!(
            mid, expected_mid,
            "unexpected mid-word display for ({method:?}, {prefix:?})"
        );
        let mut screen = mid;
        for ch in suffix.chars() {
            match engine.process(KeyInput::Char(ch)) {
                EngineResult::PassThrough => screen.push(ch),
                EngineResult::Replace(edit) => {
                    for _ in 0..edit.backspaces {
                        screen.pop();
                    }
                    screen.push_str(&edit.insert);
                }
            }
        }
        assert_eq!(screen, expected_final);
        assert_eq!(engine.commit(), None);
    }
}

#[test]
fn exception_prefix_never_downgrades_valid_vietnamese_words() {
    let exceptions = vec![
        "bàn".to_string(),
        "Hải".to_string(),
        "Đắk".to_string(),
        "Lắk".to_string(),
    ];

    for (method, input, expected) in [
        (InputMethodKind::Vni, "ban1", "bán"),
        (InputMethodKind::Vni, "ban2", "bàn"),
        (InputMethodKind::Vni, "ban", "ban"),
        (InputMethodKind::Vni, "hai1", "hái"),
        (InputMethodKind::Vni, "HAI1", "HÁI"),
        (InputMethodKind::Vni, "hai", "hai"),
        (InputMethodKind::Vni, "D9a81k", "Đắk"),
        (InputMethodKind::Vni, "La81k", "Lắk"),
        (InputMethodKind::Telex, "bans", "bán"),
        (InputMethodKind::Telex, "banf", "bàn"),
        (InputMethodKind::Telex, "hais", "hái"),
        (InputMethodKind::Telex, "Hais", "Hái"),
        (InputMethodKind::Telex, "Ddawks", "Đắk"),
        (InputMethodKind::Telex, "Lawks", "Lắk"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            exceptions: exceptions.clone(),
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, input),
            expected,
            "exception list should not downgrade valid word ({method:?}, {input:?})"
        );
    }

    // Incomplete non-standard exception prefixes still stay Incomplete mid-word and restore on commit.
    for (method, input, expected_mid) in [
        (InputMethodKind::Vni, "D9a8k", "Đăk"),
        (InputMethodKind::Telex, "Ddawk", "Đăk"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            exceptions: exceptions.clone(),
            ..EngineConfig::default()
        });
        assert_eq!(type_only(&mut engine, input), expected_mid);
        assert_eq!(engine.spell_status(), SpellStatus::Incomplete);
        let mut screen = expected_mid.to_string();
        if let Some(edit) = engine.commit() {
            for _ in 0..edit.backspaces {
                screen.pop();
            }
            screen.push_str(&edit.insert);
        }
        assert_eq!(screen, input);
    }
}

#[test]
fn mid_word_ch_rimes_do_not_flash_raw_and_preserve_english_restore() {
    for (method, prefix, expected_mid, suffix, expected_final) in [
        (InputMethodKind::Vni, "ti1c", "tíc", "h", "tích"),
        (InputMethodKind::Telex, "tisc", "tíc", "h", "tích"),
        (InputMethodKind::Vni, "le65c", "lệc", "h", "lệch"),
        (InputMethodKind::Telex, "leejc", "lệc", "h", "lệch"),
        (InputMethodKind::Vni, "le6c", "lêc", "h5", "lệch"),
        (InputMethodKind::Telex, "leec", "lêc", "hj", "lệch"),
        (InputMethodKind::Vni, "hue65c", "huệc", "h", "huệch"),
        (InputMethodKind::Telex, "hueejc", "huệc", "h", "huệch"),
        (InputMethodKind::Vni, "huy5c", "huỵc", "h", "huỵch"),
        (InputMethodKind::Telex, "huyjc", "huỵc", "h", "huỵch"),
        (InputMethodKind::Vni, "quy5c", "quỵc", "h", "quỵch"),
        (InputMethodKind::Telex, "quyjc", "quỵc", "h", "quỵch"),
        (InputMethodKind::Vni, "hue5c", "huẹc", "h6", "huệch"),
        (InputMethodKind::Telex, "huejc", "huẹc", "he", "huệch"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        let mid = type_only(&mut engine, prefix);
        assert_eq!(
            mid, expected_mid,
            "mid-word flashed raw for ({method:?}, {prefix:?})"
        );
        assert_eq!(engine.spell_status(), SpellStatus::Incomplete);

        let mut screen = mid;
        for ch in suffix.chars() {
            match engine.process(KeyInput::Char(ch)) {
                EngineResult::PassThrough => screen.push(ch),
                EngineResult::Replace(edit) => {
                    for _ in 0..edit.backspaces {
                        screen.pop();
                    }
                    screen.push_str(&edit.insert);
                }
            }
        }
        assert_eq!(screen, expected_final);
        assert_eq!(engine.spell_status(), SpellStatus::Valid);
        assert_eq!(engine.commit(), None);

        // Committing the incomplete prefix without 'h' still restores raw keystrokes.
        let mut commit_check = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(type_and_commit(&mut commit_check, prefix), prefix);
    }

    // Non-`qu` onset must not accept `yc` as incomplete.
    for (method, invalid) in [
        (InputMethodKind::Vni, "by5c"),
        (InputMethodKind::Telex, "byjc"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(type_only(&mut engine, invalid), invalid);
        assert_eq!(engine.spell_status(), SpellStatus::Invalid);
    }

    // Explicit tone removal on new incomplete rime preserves the untoned display on commit.
    for (method, input, expected) in [
        (InputMethodKind::Vni, "ti1c0", "tic"),
        (InputMethodKind::Telex, "tiscz", "tic"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(type_and_commit(&mut engine, input), expected);
    }

    // Common English words must still restore cleanly on commit.
    for word in [
        "pic", "mic", "static", "music", "basic", "public", "nice", "price", "twice", "voice",
        "device", "slice", "service", "logic", "topic", "panic", "epic", "click", "quick", "check",
        "tech", "spec", "sec", "rec", "vec", "dec", "exec", "queue", "pisc",
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: InputMethodKind::Telex,
            spell_check: true,
            restore_invalid: true,
            ..EngineConfig::default()
        });
        assert_eq!(
            type_and_commit(&mut engine, word),
            word,
            "English word {word:?} must restore cleanly on commit"
        );
    }
}
