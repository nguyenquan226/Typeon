//! Tests for M1.2: basic Telex input method (diacritics, tones, casing, and incremental edits).

use ime_engine::{
    Action, Edit, Engine, EngineConfig, EngineResult, InputMethod, InputMethodKind, KeyInput,
    Syllable, Telex, Tone,
};

const TELEX_BASIC_TSV: &str = include_str!("../../../tests/data/telex_basic.tsv");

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
fn telex_basic_vectors() {
    let mut tested = 0usize;
    for (idx, line) in TELEX_BASIC_TSV.lines().enumerate() {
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
fn telex_process_returns_minimal_edits_and_passthrough() {
    let mut engine = Engine::new(EngineConfig::default());

    // "t", "i", "e" do not transform anything -> PassThrough.
    assert_eq!(
        engine.process(KeyInput::Char('t')),
        EngineResult::PassThrough
    );
    assert_eq!(
        engine.process(KeyInput::Char('i')),
        EngineResult::PassThrough
    );
    assert_eq!(
        engine.process(KeyInput::Char('e')),
        EngineResult::PassThrough
    );

    // Second 'e' turns "tie" -> "tiê": delete 1 ('e'), insert "ê".
    assert_eq!(
        engine.process(KeyInput::Char('e')),
        EngineResult::Replace(Edit {
            backspaces: 1,
            insert: "ê".to_string(),
        })
    );

    // 'n', 'g' just append -> PassThrough.
    assert_eq!(
        engine.process(KeyInput::Char('n')),
        EngineResult::PassThrough
    );
    assert_eq!(
        engine.process(KeyInput::Char('g')),
        EngineResult::PassThrough
    );

    // 's' turns "tiêng" -> "tiếng": delete 3 ("êng"), insert "ếng".
    assert_eq!(
        engine.process(KeyInput::Char('s')),
        EngineResult::Replace(Edit {
            backspaces: 3,
            insert: "ếng".to_string(),
        })
    );
    assert_eq!(engine.display(), "tiếng");
}

#[test]
fn telex_input_method_trait_interprets_basic_keys() {
    let telex = Telex;
    let empty = Syllable::default();
    assert_eq!(telex.interpret('s', &empty), Action::Letter('s'));

    let with_a = Syllable {
        onset: String::new(),
        nucleus: "a".to_string(),
        coda: String::new(),
        tone: Tone::Level,
    };
    assert_eq!(telex.interpret('s', &with_a), Action::SetTone(Tone::Acute));
    assert_eq!(telex.interpret('a', &with_a), Action::Circumflex);
    assert_eq!(telex.interpret('w', &with_a), Action::Breve);

    let with_d = Syllable {
        onset: "d".to_string(),
        nucleus: String::new(),
        coda: String::new(),
        tone: Tone::Level,
    };
    assert_eq!(telex.interpret('d', &with_d), Action::Stroke);
}
