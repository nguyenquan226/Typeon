//! Tests for M1.1: core data types, Unicode char-based edit calculation, and Engine lifecycle.

use ime_engine::{
    Edit, Engine, EngineConfig, EngineResult, InputMethodKind, KeyInput, Syllable, Tone, ToneStyle,
    compute_edit,
};

#[test]
fn compute_edit_design_example_toa_to_toa_acute() {
    assert_eq!(
        compute_edit("toa", "tóa"),
        Edit {
            backspaces: 2,
            insert: "óa".to_string(),
        }
    );
}

#[test]
fn compute_edit_counts_unicode_chars_not_bytes() {
    // "tiêng" has 5 chars (6 UTF-8 bytes because 'ê' is 2 bytes).
    // Common prefix with "tiếng" is "ti" (2 chars), so 3 chars ("êng") must be deleted.
    assert_eq!(
        compute_edit("tiêng", "tiếng"),
        Edit {
            backspaces: 3,
            insert: "ếng".to_string(),
        }
    );

    // "việt" (4 chars) -> "viết" (4 chars): common prefix "vi", delete 2 ("ệt"), insert "ết".
    assert_eq!(
        compute_edit("việt", "viết"),
        Edit {
            backspaces: 2,
            insert: "ết".to_string(),
        }
    );

    // Complete replacement of multi-byte Vietnamese word.
    assert_eq!(
        compute_edit("được", "khác"),
        Edit {
            backspaces: 4,
            insert: "khác".to_string(),
        }
    );
}

#[test]
fn compute_edit_handles_append_identical_and_empty_strings() {
    assert_eq!(
        compute_edit("a", "ab"),
        Edit {
            backspaces: 0,
            insert: "b".to_string(),
        }
    );

    assert_eq!(
        compute_edit("tiếng", "tiếng"),
        Edit {
            backspaces: 0,
            insert: String::new(),
        }
    );

    assert_eq!(
        compute_edit("", "ă"),
        Edit {
            backspaces: 0,
            insert: "ă".to_string(),
        }
    );

    assert_eq!(
        compute_edit("đ", ""),
        Edit {
            backspaces: 1,
            insert: String::new(),
        }
    );

    assert_eq!(
        compute_edit("", ""),
        Edit {
            backspaces: 0,
            insert: String::new(),
        }
    );
}

#[test]
fn default_config_and_syllable_values() {
    let config = EngineConfig::default();
    assert_eq!(config.input_method, InputMethodKind::Telex);
    assert_eq!(config.tone_style, ToneStyle::Old);

    let syllable = Syllable::default();
    assert!(syllable.onset.is_empty());
    assert!(syllable.nucleus.is_empty());
    assert!(syllable.coda.is_empty());
    assert_eq!(syllable.tone, Tone::Level);
}

#[test]
fn engine_buffers_chars_and_passes_through_without_transform() {
    let mut engine = Engine::new(EngineConfig::default());
    assert_eq!(engine.display(), "");
    assert_eq!(engine.raw_keys(), "");

    assert_eq!(
        engine.process(KeyInput::Char('a')),
        EngineResult::PassThrough
    );
    assert_eq!(
        engine.process(KeyInput::Char('b')),
        EngineResult::PassThrough
    );
    assert_eq!(engine.display(), "ab");
    assert_eq!(engine.raw_keys(), "ab");
}

#[test]
fn engine_handles_backspace_on_empty_and_non_empty_buffer() {
    let mut engine = Engine::new(EngineConfig::default());
    assert_eq!(
        engine.process(KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(engine.display(), "");

    engine.process(KeyInput::Char('v'));
    engine.process(KeyInput::Char('i'));
    assert_eq!(
        engine.process(KeyInput::Backspace),
        EngineResult::PassThrough
    );
    assert_eq!(engine.display(), "v");
    assert_eq!(engine.raw_keys(), "v");
}

#[test]
fn engine_commit_and_reset_clear_buffers() {
    let mut engine = Engine::new(EngineConfig::default());
    engine.process(KeyInput::Char('x'));
    engine.process(KeyInput::Char('y'));
    assert_eq!(engine.commit(), None);
    assert_eq!(engine.display(), "");
    assert_eq!(engine.raw_keys(), "");

    engine.process(KeyInput::Char('z'));
    engine.reset();
    assert_eq!(engine.display(), "");
    assert_eq!(engine.raw_keys(), "");
}
