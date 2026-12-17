//! Tests for M1.3 (Unicode NFC output) and M1.4 (tone placement rules: qu/gi, old/new style,
//! uơ exception for th/h/kh without coda, and free tone placement).

use ime_engine::{Engine, EngineConfig, EngineResult, InputMethodKind, KeyInput, ToneStyle};

const TONE_OLD_TSV: &str = include_str!("../../../tests/data/telex_tone_old.tsv");
const TONE_NEW_TSV: &str = include_str!("../../../tests/data/telex_tone_new.tsv");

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

fn assert_nfc_precomposed(s: &str, context: &str) {
    for ch in s.chars() {
        assert!(
            !('\u{0300}'..='\u{036F}').contains(&ch),
            "found combining mark U+{:04X} in {:?} ({context}); output must be NFC",
            ch as u32,
            s
        );
    }
}

fn run_tsv(tsv: &str, tone_style: ToneStyle) {
    let mut tested = 0usize;
    for (idx, line) in tsv.lines().enumerate() {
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
            tone_style,
            ..EngineConfig::default()
        });
        let screen = simulate_typing(&mut engine, input);
        assert_eq!(
            screen,
            expected,
            "screen mismatch for input {:?} ({tone_style:?}, line {})",
            input,
            idx + 1
        );
        assert_eq!(
            engine.display(),
            expected,
            "engine.display() mismatch for input {:?} ({tone_style:?}, line {})",
            input,
            idx + 1
        );
        assert_nfc_precomposed(&screen, input);
        tested += 1;
    }
    assert!(tested >= 20, "expected at least 20 vectors, got {tested}");
}

#[test]
fn tone_placement_old_style_vectors() {
    run_tsv(TONE_OLD_TSV, ToneStyle::Old);
}

#[test]
fn tone_placement_new_style_vectors() {
    run_tsv(TONE_NEW_TSV, ToneStyle::New);
}

#[test]
fn uo_horn_transitions_from_uo_horn_to_both_horns_when_coda_added() {
    let mut engine = Engine::new(EngineConfig::default());
    let mut screen = String::new();

    for ch in "thuow".chars() {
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
    assert_eq!(screen, "thuơ");
    assert_eq!(engine.display(), "thuơ");

    // Adding coda 'n' + 'g' recomputes from raw keys and upgrades `uơ` to `ươ`.
    for ch in "ng".chars() {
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
    assert_eq!(screen, "thương");
    assert_eq!(engine.display(), "thương");
    assert_nfc_precomposed(&screen, "thuowng");
}
