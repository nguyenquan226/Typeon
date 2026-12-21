//! Tests for 1.0.4 (FR-12 text expansion macros) and 1.0.5 (FR-16 single-word temporary bypass).

use ime_core::{
    InputMode, KeyState, MacroTable, Modifiers, Session, SessionConfig, SessionEvent, SessionKey,
    SessionOutput, WindowContext, prefers_clipboard_paste,
};

fn key_down(key: SessionKey) -> SessionEvent {
    SessionEvent::Key {
        key,
        state: KeyState::Down,
        modifiers: Modifiers::default(),
    }
}

fn type_into_screen(session: &mut Session, screen: &mut String, text: &str) {
    for ch in text.chars() {
        let resp = session.handle_event(key_down(SessionKey::Char(ch)));
        match resp.output {
            SessionOutput::PassThrough => screen.push(ch),
            SessionOutput::Replace(edit) => {
                for _ in 0..edit.backspaces {
                    screen.pop();
                }
                screen.push_str(&edit.insert);
            }
            SessionOutput::CommitAndPass { edit } => {
                for _ in 0..edit.backspaces {
                    screen.pop();
                }
                screen.push_str(&edit.insert);
                screen.push(ch);
            }
            SessionOutput::Consume => {}
        }
    }
}

#[test]
fn macros_expand_on_word_break_with_casing_and_multiline_support() {
    let mut macros = MacroTable::new();
    macros.insert("vn", "Việt Nam");
    macros.insert("hc", "hành chính");
    macros.insert("sig", "Trân trọng,\nTypeon");

    let mut session = Session::new(SessionConfig {
        macro_enabled: true,
        macros,
        ..SessionConfig::default()
    });
    let mut screen = String::new();

    // Lowercase keyword preserves configured casing.
    type_into_screen(&mut session, &mut screen, "vn ");
    assert_eq!(screen, "Việt Nam ");

    // All-uppercase keyword uppercases entire expansion.
    screen.clear();
    type_into_screen(&mut session, &mut screen, "VN ");
    assert_eq!(screen, "VIỆT NAM ");

    // Title-cased keyword capitalizes first character of lowercase expansion.
    screen.clear();
    type_into_screen(&mut session, &mut screen, "Hc ");
    assert_eq!(screen, "Hành chính ");

    // Multiline expansion works and signals clipboard paste preference.
    screen.clear();
    type_into_screen(&mut session, &mut screen, "sig ");
    assert_eq!(screen, "Trân trọng,\nTypeon ");
    assert!(prefers_clipboard_paste("Trân trọng,\nTypeon"));
    assert!(!prefers_clipboard_paste("Việt Nam"));
}

#[test]
fn macros_in_english_mode_respect_flag_and_never_run_in_password_fields() {
    let mut macros = MacroTable::new();
    macros.insert("vn", "Việt Nam");

    // Disabled in English mode by default.
    let mut disabled = Session::new(SessionConfig {
        default_mode: InputMode::English,
        macro_enabled: true,
        macro_in_english_mode: false,
        macros: macros.clone(),
        ..SessionConfig::default()
    });
    let mut screen = String::new();
    type_into_screen(&mut disabled, &mut screen, "vn ");
    assert_eq!(screen, "vn ");

    // Enabled in English mode.
    let mut enabled = Session::new(SessionConfig {
        default_mode: InputMode::English,
        macro_enabled: true,
        macro_in_english_mode: true,
        macros,
        ..SessionConfig::default()
    });
    screen.clear();
    type_into_screen(&mut enabled, &mut screen, "vn ");
    assert_eq!(screen, "Việt Nam ");

    // Never expands in password fields even when macro_in_english_mode is true.
    enabled.handle_event(SessionEvent::FocusChanged(WindowContext {
        process_name: "chrome.exe".to_string(),
        is_password: true,
    }));
    screen.clear();
    type_into_screen(&mut enabled, &mut screen, "vn ");
    assert_eq!(screen, "vn ");
}

#[test]
fn single_word_bypass_restores_current_word_and_resumes_after_word_break() {
    let mut session = Session::new(SessionConfig::default());
    let mut screen = String::new();

    // Start typing a word that transforms: "tiee" -> "tiê".
    type_into_screen(&mut session, &mut screen, "tiee");
    assert_eq!(screen, "tiê");

    // Trigger 1-word bypass: immediately restores "tiee" and keeps passing through.
    let restore = session.bypass_current_word();
    assert!(session.is_word_bypassed());
    assert!(restore.is_some());
    if let Some(edit) = restore {
        for _ in 0..edit.backspaces {
            screen.pop();
        }
        screen.push_str(&edit.insert);
    }
    assert_eq!(screen, "tiee");

    // Further letters in the same word must not transform.
    type_into_screen(&mut session, &mut screen, "ngs");
    assert_eq!(screen, "tieengs");
    assert!(session.is_word_bypassed());

    // Word boundary ends bypass; the next word types Vietnamese normally.
    type_into_screen(&mut session, &mut screen, " Vieetj");
    assert!(!session.is_word_bypassed());
    assert_eq!(screen, "tieengs Việt");
}

#[test]
fn macros_fall_back_to_raw_keys_when_telex_or_vni_transformed_keyword() {
    use ime_engine::{EngineConfig, InputMethodKind};

    // Telex: typing "as" transforms on screen to "á", yet macro "as" still expands cleanly.
    let mut telex_macros = MacroTable::new();
    telex_macros.insert("as", "application server");
    let mut telex = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Telex,
            ..EngineConfig::default()
        },
        macro_enabled: true,
        macros: telex_macros,
        ..SessionConfig::default()
    });
    let mut screen = String::new();
    type_into_screen(&mut telex, &mut screen, "as ");
    assert_eq!(screen, "application server ");

    screen.clear();
    type_into_screen(&mut telex, &mut screen, "AS ");
    assert_eq!(screen, "APPLICATION SERVER ");

    // VNI: typing "a1" transforms on screen to "á", yet macro "a1" still expands cleanly.
    let mut vni_macros = MacroTable::new();
    vni_macros.insert("a1", "Section A1");
    let mut vni = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        macro_enabled: true,
        macros: vni_macros,
        ..SessionConfig::default()
    });
    screen.clear();
    type_into_screen(&mut vni, &mut screen, "a1 ");
    assert_eq!(screen, "Section A1 ");
}
