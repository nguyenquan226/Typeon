//! Tests for M1.8: VNI input method (diacritics 6/7/8/9, tones 1-5, removal 0,
//! old/new tone placement, double-key cancellation, and Backspace).

use ime_engine::{
    Action, Edit, Engine, EngineConfig, EngineResult, InputMethod, InputMethodKind, KeyInput,
    Syllable, Tone, ToneStyle, Vni,
};

const VNI_TSV: &str = include_str!("../../../tests/data/vni.tsv");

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

fn simulate_typing(engine: &mut Engine, input: &str) -> String {
    let mut screen = String::new();
    for ch in input.chars() {
        apply_key(engine, &mut screen, KeyInput::Char(ch));
    }
    screen
}

#[test]
fn vni_vectors_old_style() {
    let mut tested = 0usize;
    for (idx, line) in VNI_TSV.lines().enumerate() {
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
        assert_eq!(method, "vni", "unexpected method at line {}", idx + 1);

        let mut engine = Engine::new(EngineConfig {
            input_method: InputMethodKind::Vni,
            tone_style: ToneStyle::Old,
            spell_check: false,
            restore_invalid: false,
            ..EngineConfig::default()
        });
        let screen = simulate_typing(&mut engine, input);
        assert_eq!(
            screen,
            expected,
            "screen mismatch for VNI input {:?} (line {})",
            input,
            idx + 1
        );
        tested += 1;
    }
    assert!(
        tested >= 50,
        "expected at least 50 VNI vectors, got {tested}"
    );
}

#[test]
fn vni_supports_new_tone_style() {
    for (input, expected) in [("hoa2", "hoà"), ("hoe2", "hoè"), ("thuy1", "thuý")] {
        let mut engine = Engine::new(EngineConfig {
            input_method: InputMethodKind::Vni,
            tone_style: ToneStyle::New,
            ..EngineConfig::default()
        });
        let screen = simulate_typing(&mut engine, input);
        assert_eq!(screen, expected, "mismatch for {input:?}");
    }
}

#[test]
fn vni_backspace_works_identically_to_telex() {
    let mut engine = Engine::new(EngineConfig {
        input_method: InputMethodKind::Vni,
        tone_style: ToneStyle::Old,
        ..EngineConfig::default()
    });
    let mut screen = String::new();
    for ch in "tie61ng".chars() {
        apply_key(&mut engine, &mut screen, KeyInput::Char(ch));
    }
    assert_eq!(screen, "tiếng");

    assert_eq!(
        apply_key(&mut engine, &mut screen, KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(screen, "tiến");

    assert_eq!(
        apply_key(&mut engine, &mut screen, KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(screen, "tiế");

    assert_eq!(
        apply_key(&mut engine, &mut screen, KeyInput::Backspace),
        EngineResult::Replace(Edit {
            backspaces: 2,
            insert: "í".to_string(),
        })
    );
    assert_eq!(screen, "tí");

    assert_eq!(
        apply_key(&mut engine, &mut screen, KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(screen, "t");
}

#[test]
fn vni_input_method_trait_interprets_digits() {
    let vni = Vni;
    let empty = Syllable::default();
    assert_eq!(vni.interpret('1', &empty), Action::Letter('1'));
    assert_eq!(vni.interpret('7', &empty), Action::Letter('7'));

    let with_a = Syllable {
        onset: String::new(),
        nucleus: "a".to_string(),
        coda: String::new(),
        tone: Tone::Level,
    };
    assert_eq!(vni.interpret('1', &with_a), Action::SetTone(Tone::Acute));
    assert_eq!(vni.interpret('6', &with_a), Action::Circumflex);
    assert_eq!(vni.interpret('8', &with_a), Action::Breve);
    assert_eq!(vni.interpret('0', &with_a), Action::Letter('0'));

    let with_d = Syllable {
        onset: "d".to_string(),
        nucleus: String::new(),
        coda: String::new(),
        tone: Tone::Level,
    };
    assert_eq!(vni.interpret('9', &with_d), Action::Stroke);
}
