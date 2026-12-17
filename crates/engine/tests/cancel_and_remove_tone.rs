//! Tests for M1.5 (tone removal with `z`) and M1.6 (double-key cancellation with per-transform locking).

use ime_engine::{
    Action, Engine, EngineConfig, EngineResult, InputMethod, InputMethodKind, KeyInput, Syllable,
    Telex, Tone,
};

const TELEX_CANCEL_TSV: &str = include_str!("../../../tests/data/telex_cancel.tsv");

fn simulate_typing(engine: &mut Engine, input: &str) -> String {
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
    }
    screen
}

#[test]
fn telex_cancel_and_remove_tone_vectors() {
    let mut tested = 0usize;
    for (idx, line) in TELEX_CANCEL_TSV.lines().enumerate() {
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
        assert_eq!(method, "telex", "unexpected method at line {}", idx + 1);

        let mut engine = Engine::new(EngineConfig {
            input_method: InputMethodKind::Telex,
            spell_check: false,
            restore_invalid: false,
            ..EngineConfig::default()
        });
        let screen = simulate_typing(&mut engine, input);
        assert_eq!(
            screen,
            expected,
            "screen mismatch for input {:?} (line {})",
            input,
            idx + 1
        );
        assert_eq!(
            engine.display(),
            expected,
            "engine.display() mismatch for input {:?} (line {})",
            input,
            idx + 1
        );
        tested += 1;
    }
    assert!(tested >= 30, "expected at least 30 vectors, got {tested}");
}

#[test]
fn telex_z_interprets_as_level_tone_only_when_toned() {
    let telex = Telex;
    let untoned = Syllable {
        onset: String::new(),
        nucleus: "a".to_string(),
        coda: String::new(),
        tone: Tone::Level,
    };
    assert_eq!(telex.interpret('z', &untoned), Action::Letter('z'));

    let toned = Syllable {
        onset: String::new(),
        nucleus: "a".to_string(),
        coda: String::new(),
        tone: Tone::Acute,
    };
    assert_eq!(telex.interpret('z', &toned), Action::SetTone(Tone::Level));
}
