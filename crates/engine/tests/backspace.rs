//! Tests for M1.7: Backspace deletes one displayed character along with its raw keys,
//! keeps the tone while vowels remain, repositions tone/diacritics when needed,
//! and passes through when the buffer is empty.

use ime_engine::{Edit, Engine, EngineConfig, EngineResult, KeyInput, ToneStyle};

fn apply_key(engine: &mut Engine, screen: &mut String, key: KeyInput) -> EngineResult {
    let result = engine.process(key);
    match &result {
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
    result
}

fn type_str(engine: &mut Engine, screen: &mut String, s: &str) {
    for ch in s.chars() {
        apply_key(engine, screen, KeyInput::Char(ch));
    }
}

#[test]
fn backspace_on_empty_buffer_passes_through() {
    let mut engine = Engine::new(EngineConfig::default());
    assert_eq!(
        engine.process(KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(engine.display(), "");
    assert_eq!(engine.raw_keys(), "");
}

#[test]
fn backspace_on_tieng_deletes_displayed_chars_and_preserves_tone_until_no_vowels() {
    let mut engine = Engine::new(EngineConfig::default());
    let mut screen = String::new();

    type_str(&mut engine, &mut screen, "tieengs");
    assert_eq!(screen, "tiếng");

    // Delete 'g' -> "tiến" (tone stays on 'ê', PassThrough).
    let r1 = apply_key(&mut engine, &mut screen, KeyInput::Backspace);
    assert_eq!(r1, EngineResult::PassThrough);
    assert_eq!(screen, "tiến");

    // Delete 'n' -> "tiế" (PassThrough).
    let r2 = apply_key(&mut engine, &mut screen, KeyInput::Backspace);
    assert_eq!(r2, EngineResult::PassThrough);
    assert_eq!(screen, "tiế");

    // Delete 'ế' (removes both raw 'e' keys) -> remaining 'i' inherits the acute tone -> "tí".
    let r3 = apply_key(&mut engine, &mut screen, KeyInput::Backspace);
    assert_eq!(
        r3,
        EngineResult::Replace(Edit {
            backspaces: 2,
            insert: "í".to_string(),
        })
    );
    assert_eq!(screen, "tí");

    // Delete 'í' -> no vowels remain, tone is cleared -> "t" (PassThrough).
    let r4 = apply_key(&mut engine, &mut screen, KeyInput::Backspace);
    assert_eq!(r4, EngineResult::PassThrough);
    assert_eq!(screen, "t");

    // Typing 'a' afterwards must NOT inherit the old acute tone.
    apply_key(&mut engine, &mut screen, KeyInput::Char('a'));
    assert_eq!(screen, "ta");
}

#[test]
fn backspace_repositions_tone_in_old_style_and_passes_through_in_new_style() {
    // Old style: "toán" -> Backspace -> "tóa" (tone shifts from 'a' to 'o', requires Replace).
    let mut old_engine = Engine::new(EngineConfig {
        tone_style: ToneStyle::Old,
        ..EngineConfig::default()
    });
    let mut old_screen = String::new();
    type_str(&mut old_engine, &mut old_screen, "toans");
    assert_eq!(old_screen, "toán");

    let res_old = apply_key(&mut old_engine, &mut old_screen, KeyInput::Backspace);
    assert_eq!(
        res_old,
        EngineResult::Replace(Edit {
            backspaces: 3,
            insert: "óa".to_string(),
        })
    );
    assert_eq!(old_screen, "tóa");

    // New style: "toán" -> Backspace -> "toá" (tone stays on 'a', PassThrough).
    let mut new_engine = Engine::new(EngineConfig {
        tone_style: ToneStyle::New,
        ..EngineConfig::default()
    });
    let mut new_screen = String::new();
    type_str(&mut new_engine, &mut new_screen, "toans");
    assert_eq!(new_screen, "toán");

    let res_new = apply_key(&mut new_engine, &mut new_screen, KeyInput::Backspace);
    assert_eq!(res_new, EngineResult::PassThrough);
    assert_eq!(new_screen, "toá");
}

#[test]
fn backspace_reverts_uo_horn_back_to_uo_exception_when_coda_removed() {
    let mut engine = Engine::new(EngineConfig::default());
    let mut screen = String::new();

    type_str(&mut engine, &mut screen, "thuowng");
    assert_eq!(screen, "thương");

    // Delete 'g' -> "thươn" (still has coda 'n').
    let r1 = apply_key(&mut engine, &mut screen, KeyInput::Backspace);
    assert_eq!(r1, EngineResult::PassThrough);
    assert_eq!(screen, "thươn");

    // Delete 'n' -> no coda left on onset "th" -> reverts to "thuơ" (Replace).
    let r2 = apply_key(&mut engine, &mut screen, KeyInput::Backspace);
    assert_eq!(
        r2,
        EngineResult::Replace(Edit {
            backspaces: 3,
            insert: "uơ".to_string(),
        })
    );
    assert_eq!(screen, "thuơ");
}

#[test]
fn backspace_handles_stroked_d_and_cancelled_tone() {
    let mut engine = Engine::new(EngineConfig::default());
    let mut screen = String::new();

    type_str(&mut engine, &mut screen, "dd");
    assert_eq!(screen, "đ");

    // Backspace deletes 'đ' completely (both 'd' raw keys), leaving empty buffer.
    let r1 = apply_key(&mut engine, &mut screen, KeyInput::Backspace);
    assert_eq!(r1, EngineResult::PassThrough);
    assert_eq!(screen, "");
    assert_eq!(engine.raw_keys(), "");

    // Typing 'd' afterwards produces literal 'd', not 'đ'.
    apply_key(&mut engine, &mut screen, KeyInput::Char('d'));
    assert_eq!(screen, "d");

    // Cancelled tone: "ass" -> "as", then Backspace deletes 's' -> "a" (not "á").
    engine.reset();
    screen.clear();
    type_str(&mut engine, &mut screen, "ass");
    assert_eq!(screen, "as");
    let r2 = apply_key(&mut engine, &mut screen, KeyInput::Backspace);
    assert_eq!(r2, EngineResult::PassThrough);
    assert_eq!(screen, "a");
}

#[test]
fn backspace_on_qu_syllable_drops_orphaned_tone_instead_of_restoring_raw() {
    // Telex: "quas" -> "quá", Backspace should yield "qu" (not restore raw "qus").
    let mut telex = Engine::new(EngineConfig::default());
    let mut screen = String::new();
    type_str(&mut telex, &mut screen, "quas");
    assert_eq!(screen, "quá");

    let r1 = apply_key(&mut telex, &mut screen, KeyInput::Backspace);
    assert_eq!(r1, EngineResult::PassThrough);
    assert_eq!(screen, "qu");

    type_str(&mut telex, &mut screen, "af");
    assert_eq!(screen, "quà");

    // Telex: "quowr" -> "quở", Backspace should yield "qu" cleanly.
    telex.reset();
    screen.clear();
    type_str(&mut telex, &mut screen, "quowr");
    assert_eq!(screen, "quở");

    let r2 = apply_key(&mut telex, &mut screen, KeyInput::Backspace);
    assert_eq!(r2, EngineResult::PassThrough);
    assert_eq!(screen, "qu");

    // VNI: "qua1" -> "quá", Backspace should yield "qu" (not "qu1").
    let mut vni = Engine::new(EngineConfig {
        input_method: ime_engine::InputMethodKind::Vni,
        ..EngineConfig::default()
    });
    screen.clear();
    type_str(&mut vni, &mut screen, "qua1");
    assert_eq!(screen, "quá");

    let r3 = apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(r3, EngineResult::PassThrough);
    assert_eq!(screen, "qu");

    type_str(&mut vni, &mut screen, "a2");
    assert_eq!(screen, "quà");
}

#[test]
fn backspace_on_uu_horn_preserves_first_u_horn_and_tone() {
    // VNI: `uu7` ("ưu") -> Backspace -> "ư" (PassThrough).
    let mut vni = Engine::new(EngineConfig {
        input_method: ime_engine::InputMethodKind::Vni,
        ..EngineConfig::default()
    });
    let mut screen = String::new();
    type_str(&mut vni, &mut screen, "uu7");
    assert_eq!(screen, "ưu");
    assert_eq!(
        apply_key(&mut vni, &mut screen, KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(screen, "ư");

    // VNI: `cuu17` ("cứu") -> Backspace -> "cứ" -> Backspace -> "c".
    vni.reset();
    screen.clear();
    type_str(&mut vni, &mut screen, "cuu17");
    assert_eq!(screen, "cứu");
    assert_eq!(
        apply_key(&mut vni, &mut screen, KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(screen, "cứ");
    assert_eq!(
        apply_key(&mut vni, &mut screen, KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(screen, "c");

    // Telex: `cuusw` ("cứu") -> Backspace -> "cứ" -> Backspace -> "c".
    let mut telex = Engine::new(EngineConfig::default());
    screen.clear();
    type_str(&mut telex, &mut screen, "cuusw");
    assert_eq!(screen, "cứu");
    assert_eq!(
        apply_key(&mut telex, &mut screen, KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(screen, "cứ");
    assert_eq!(
        apply_key(&mut telex, &mut screen, KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(screen, "c");
}

#[test]
fn backspace_after_toggling_off_diacritic_on_toned_syllable_stays_in_sync() {
    // VNI: `hoac858` ("hoạc") -> Backspace -> "họa" (Old style) -> Backspace -> "họ".
    let mut vni = Engine::new(EngineConfig {
        input_method: ime_engine::InputMethodKind::Vni,
        tone_style: ToneStyle::Old,
        ..EngineConfig::default()
    });
    let mut screen = String::new();
    type_str(&mut vni, &mut screen, "hoac858");
    assert_eq!(screen, "hoạc");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "họa");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "họ");

    // Telex: `hoawcjw` ("hoạc") -> Backspace -> "họa" -> Backspace -> "họ".
    let mut telex = Engine::new(EngineConfig {
        input_method: ime_engine::InputMethodKind::Telex,
        tone_style: ToneStyle::Old,
        ..EngineConfig::default()
    });
    screen.clear();
    type_str(&mut telex, &mut screen, "hoawcjw");
    assert_eq!(screen, "hoạc");
    apply_key(&mut telex, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "họa");
    apply_key(&mut telex, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "họ");
}

#[test]
fn backspace_after_unified_mark_toggle_and_interleaving_stays_in_sync() {
    // VNI & Telex: `thu733` / `thuwrr` ("thư") -> Backspace -> "th".
    for (method, input) in [
        (ime_engine::InputMethodKind::Vni, "thu733"),
        (ime_engine::InputMethodKind::Telex, "thuwrr"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            ..EngineConfig::default()
        });
        let mut screen = String::new();
        type_str(&mut engine, &mut screen, input);
        assert_eq!(screen, "thư");
        apply_key(&mut engine, &mut screen, KeyInput::Backspace);
        assert_eq!(screen, "th");
    }

    // VNI & Telex: `tie61ng1` / `tieengss` ("tiêng") -> Backspace x3 -> "ti" (no phantom `1`/`s`).
    for (method, input) in [
        (ime_engine::InputMethodKind::Vni, "tie61ng1"),
        (ime_engine::InputMethodKind::Telex, "tieengss"),
    ] {
        let mut engine = Engine::new(EngineConfig {
            input_method: method,
            ..EngineConfig::default()
        });
        let mut screen = String::new();
        type_str(&mut engine, &mut screen, input);
        assert_eq!(screen, "tiêng");
        apply_key(&mut engine, &mut screen, KeyInput::Backspace);
        assert_eq!(screen, "tiên");
        apply_key(&mut engine, &mut screen, KeyInput::Backspace);
        assert_eq!(screen, "tiê");
        apply_key(&mut engine, &mut screen, KeyInput::Backspace);
        assert_eq!(screen, "ti");
    }

    // Interleaved toggles: `hoac8558` ("hoac") and `hoac8508` ("hoac") -> Backspace -> "hoa" (no `hoa8`).
    for input in ["hoac8558", "hoac8508"] {
        let mut vni = Engine::new(EngineConfig {
            input_method: ime_engine::InputMethodKind::Vni,
            ..EngineConfig::default()
        });
        let mut screen = String::new();
        type_str(&mut vni, &mut screen, input);
        assert_eq!(screen, "hoac");
        apply_key(&mut vni, &mut screen, KeyInput::Backspace);
        assert_eq!(screen, "hoa");
        apply_key(&mut vni, &mut screen, KeyInput::Backspace);
        assert_eq!(screen, "ho");
    }

    // Re-enabled breve after toggle-off: `hoac85588` ("hoăc") -> Backspace -> "hoă" -> Backspace -> "ho".
    let mut vni = Engine::new(EngineConfig {
        input_method: ime_engine::InputMethodKind::Vni,
        ..EngineConfig::default()
    });
    let mut screen = String::new();
    type_str(&mut vni, &mut screen, "hoac85588");
    assert_eq!(screen, "hoăc");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "hoă");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "ho");

    // Explicit tone removal `0` preserves `tone_explicitly_removed` on commit after Backspace.
    vni.reset();
    screen.clear();
    type_str(&mut vni, &mut screen, "d9u7o7c50");
    assert_eq!(screen, "đươc");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "đươ");
    assert_eq!(vni.commit(), None);

    // Explicit `0` on `tie61ng0` also backspaces cleanly to "ti".
    vni.reset();
    screen.clear();
    type_str(&mut vni, &mut screen, "tie61ng0");
    assert_eq!(screen, "tiêng");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "ti");

    // Stroke toggle-off: `d9u7o7ng9` ("dương") -> Backspace x4 -> "d" (no phantom `d9`).
    vni.reset();
    screen.clear();
    type_str(&mut vni, &mut screen, "d9u7o7ng9");
    assert_eq!(screen, "dương");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "dươn");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "dươ");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "dư");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "d");

    // Switching ươ -> uô via circumflex does not resurrect ư on Backspace (`d9u7o76ng`).
    vni.reset();
    screen.clear();
    type_str(&mut vni, &mut screen, "d9u7o76ng");
    assert_eq!(screen, "đuông");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "đuôn");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "đuô");
    apply_key(&mut vni, &mut screen, KeyInput::Backspace);
    assert_eq!(screen, "đu");
}
