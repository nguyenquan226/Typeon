//! Tests for M2.1: typing session coordination, word boundaries, reset triggers,
//! 5-level mode priority, and Ctrl+Shift / Alt+Z toggle hotkeys.

use ime_core::{
    AppRule, InputMode, KeyState, Modifiers, Session, SessionConfig, SessionEvent, SessionKey,
    SessionOutput, ToggleHotkey, WindowContext,
};
use ime_engine::{EngineConfig, InputMethodKind, ToneStyle};

fn key_down(key: SessionKey, modifiers: Modifiers) -> SessionEvent {
    SessionEvent::Key {
        key,
        state: KeyState::Down,
        modifiers,
    }
}

fn key_up(key: SessionKey, modifiers: Modifiers) -> SessionEvent {
    SessionEvent::Key {
        key,
        state: KeyState::Up,
        modifiers,
    }
}

fn type_into_screen(session: &mut Session, screen: &mut String, text: &str) {
    for ch in text.chars() {
        let resp = session.handle_event(key_down(SessionKey::Char(ch), Modifiers::default()));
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
fn session_types_vietnamese_words_and_commits_on_word_breaks() {
    let mut session = Session::new(SessionConfig::default());
    let mut screen = String::new();

    type_into_screen(&mut session, &mut screen, "tieengs Vieetj!");
    assert_eq!(screen, "tiếng Việt!");
    assert_eq!(session.display(), "");
}

#[test]
fn session_digits_do_not_break_words_in_vni_but_do_in_telex() {
    // VNI: digits are part of the syllable.
    let mut vni_session = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut vni_screen = String::new();
    type_into_screen(&mut vni_session, &mut vni_screen, "tie61ng ");
    assert_eq!(vni_screen, "tiếng ");

    // Telex: digits break the word so the next letter starts fresh.
    let mut telex_session = Session::new(SessionConfig::default());
    let mut telex_screen = String::new();
    type_into_screen(&mut telex_session, &mut telex_screen, "tieengs1as");
    assert_eq!(telex_screen, "tiếng1á");
}

#[test]
fn session_resets_buffer_on_navigation_shortcuts_mouse_and_focus() {
    let mut session = Session::new(SessionConfig::default());
    let mut screen = String::new();

    // Navigation key resets buffer.
    type_into_screen(&mut session, &mut screen, "to");
    assert_eq!(session.display(), "to");
    session.handle_event(key_down(SessionKey::Navigation, Modifiers::default()));
    assert_eq!(session.display(), "");

    // Ctrl+C resets buffer and passes through.
    type_into_screen(&mut session, &mut screen, "vi");
    assert_eq!(session.display(), "vi");
    let resp = session.handle_event(key_down(
        SessionKey::Char('c'),
        Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    ));
    assert_eq!(resp.output, SessionOutput::PassThrough);
    assert_eq!(session.display(), "");

    // Mouse click resets buffer.
    type_into_screen(&mut session, &mut screen, "an");
    assert_eq!(session.display(), "an");
    session.handle_event(SessionEvent::MouseClick);
    assert_eq!(session.display(), "");

    // Focus change resets buffer.
    type_into_screen(&mut session, &mut screen, "em");
    assert_eq!(session.display(), "em");
    session.handle_event(SessionEvent::FocusChanged(WindowContext {
        process_name: "notepad.exe".to_string(),
        is_password: false,
    }));
    assert_eq!(session.display(), "");
}

#[test]
fn session_mode_priority_password_excluded_rule_remembered_global() {
    let config = SessionConfig {
        default_mode: InputMode::Vietnamese,
        app_rules: vec![
            AppRule {
                process_name: "Game.exe".to_string(),
                excluded: true,
                mode: Some(InputMode::Vietnamese),
                output_strategy: None,
            },
            AppRule {
                process_name: "Code.exe".to_string(),
                excluded: false,
                mode: Some(InputMode::English),
                output_strategy: None,
            },
        ],
        ..SessionConfig::default()
    };
    let mut session = Session::new(config);

    // 5. Global default: Vietnamese.
    assert_eq!(session.effective_mode(), InputMode::Vietnamese);

    // 3. Per-app rule (case-insensitive): Code.exe -> English.
    let resp = session.handle_event(SessionEvent::FocusChanged(WindowContext {
        process_name: "code.exe".to_string(),
        is_password: false,
    }));
    assert_eq!(session.effective_mode(), InputMode::English);
    assert_eq!(resp.mode_changed, Some(InputMode::English));

    // In English mode, typing "aa" must pass through untouched.
    let mut screen = String::new();
    type_into_screen(&mut session, &mut screen, "aa");
    assert_eq!(screen, "aa");

    // 2. Excluded app: Game.exe -> always English even if rule has mode = Some(Vietnamese).
    session.handle_event(SessionEvent::FocusChanged(WindowContext {
        process_name: "game.exe".to_string(),
        is_password: false,
    }));
    assert_eq!(session.effective_mode(), InputMode::English);

    // 1. Password field: always English even in a normal app (Zalo.exe).
    session.handle_event(SessionEvent::FocusChanged(WindowContext {
        process_name: "Zalo.exe".to_string(),
        is_password: true,
    }));
    assert_eq!(session.effective_mode(), InputMode::English);
    let mut pw_screen = String::new();
    type_into_screen(&mut session, &mut pw_screen, "aa");
    assert_eq!(pw_screen, "aa");
    assert_eq!(session.display(), "");

    // Leaving password field in Zalo.exe -> back to global default Vietnamese.
    session.handle_event(SessionEvent::FocusChanged(WindowContext {
        process_name: "Zalo.exe".to_string(),
        is_password: false,
    }));
    assert_eq!(session.effective_mode(), InputMode::Vietnamese);

    // 4. Remembered mode per app: switch to Notepad, toggle to English, switch away and back.
    session.handle_event(SessionEvent::FocusChanged(WindowContext {
        process_name: "Notepad.exe".to_string(),
        is_password: false,
    }));
    assert_eq!(session.effective_mode(), InputMode::Vietnamese);

    // Trigger Ctrl+Shift toggle on Notepad -> English.
    let ctrl_shift = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::default()
    };
    session.handle_event(key_down(
        SessionKey::Ctrl,
        Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    ));
    session.handle_event(key_down(SessionKey::Shift, ctrl_shift));
    let toggle_resp = session.handle_event(key_up(
        SessionKey::Shift,
        Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    ));
    assert_eq!(toggle_resp.mode_changed, Some(InputMode::English));
    assert_eq!(session.effective_mode(), InputMode::English);
    session.handle_event(key_up(SessionKey::Ctrl, Modifiers::default()));

    // Switch back to Zalo -> still Vietnamese.
    session.handle_event(SessionEvent::FocusChanged(WindowContext {
        process_name: "Zalo.exe".to_string(),
        is_password: false,
    }));
    assert_eq!(session.effective_mode(), InputMode::Vietnamese);

    // Switch back to Notepad -> remembers English.
    let back_notepad = session.handle_event(SessionEvent::FocusChanged(WindowContext {
        process_name: "notepad.exe".to_string(),
        is_password: false,
    }));
    assert_eq!(session.effective_mode(), InputMode::English);
    assert_eq!(back_notepad.mode_changed, Some(InputMode::English));
}

#[test]
fn ctrl_shift_t_does_not_toggle_mode() {
    let mut session = Session::new(SessionConfig::default());
    assert_eq!(session.effective_mode(), InputMode::Vietnamese);

    let ctrl_only = Modifiers {
        ctrl: true,
        ..Modifiers::default()
    };
    let ctrl_shift = Modifiers {
        ctrl: true,
        shift: true,
        ..Modifiers::default()
    };

    session.handle_event(key_down(SessionKey::Ctrl, ctrl_only));
    session.handle_event(key_down(SessionKey::Shift, ctrl_shift));
    // Pressing 't' in between must disarm the Ctrl+Shift toggle.
    let t_resp = session.handle_event(key_down(SessionKey::Char('t'), ctrl_shift));
    assert_eq!(t_resp.output, SessionOutput::PassThrough);
    assert_eq!(t_resp.mode_changed, None);

    session.handle_event(key_up(SessionKey::Char('t'), ctrl_shift));
    let shift_up = session.handle_event(key_up(SessionKey::Shift, ctrl_only));
    let ctrl_up = session.handle_event(key_up(SessionKey::Ctrl, Modifiers::default()));

    assert_eq!(shift_up.mode_changed, None);
    assert_eq!(ctrl_up.mode_changed, None);
    assert_eq!(session.effective_mode(), InputMode::Vietnamese);
}

#[test]
fn alt_z_hotkey_toggles_mode_and_consumes_key() {
    let mut session = Session::new(SessionConfig {
        toggle_hotkey: ToggleHotkey::AltZ,
        ..SessionConfig::default()
    });
    assert_eq!(session.effective_mode(), InputMode::Vietnamese);

    let alt_only = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    let resp = session.handle_event(key_down(SessionKey::Char('z'), alt_only));
    assert_eq!(resp.output, SessionOutput::Consume);
    assert_eq!(resp.mode_changed, Some(InputMode::English));
    assert_eq!(session.effective_mode(), InputMode::English);

    let resp2 = session.handle_event(key_down(SessionKey::Char('Z'), alt_only));
    assert_eq!(resp2.output, SessionOutput::Consume);
    assert_eq!(resp2.mode_changed, Some(InputMode::Vietnamese));
    assert_eq!(session.effective_mode(), InputMode::Vietnamese);
}

#[test]
fn session_runtime_config_switchers_reset_and_take_effect_immediately() {
    let mut session = Session::new(SessionConfig::default());
    let mut screen = String::new();

    type_into_screen(&mut session, &mut screen, "hoaf");
    assert_eq!(screen, "hòa");

    session.set_tone_style(ToneStyle::New);
    assert_eq!(session.display(), "");
    screen.clear();
    type_into_screen(&mut session, &mut screen, "hoaf");
    assert_eq!(screen, "hoà");

    session.set_input_method(InputMethodKind::Vni);
    assert_eq!(session.display(), "");
    screen.clear();
    type_into_screen(&mut session, &mut screen, "tie61ng");
    assert_eq!(screen, "tiếng");

    assert_eq!(session.toggle_mode(), Some(InputMode::English));
    assert_eq!(session.effective_mode(), InputMode::English);
}

#[test]
fn manual_toggle_overrides_app_rule_default_mode_for_both_telex_and_vni() {
    for (method, sample, expected_vn) in [
        (InputMethodKind::Telex, "tieengs", "tiếng"),
        (InputMethodKind::Vni, "tie61ng", "tiếng"),
    ] {
        let config = SessionConfig {
            engine: EngineConfig {
                input_method: method,
                ..EngineConfig::default()
            },
            default_mode: InputMode::Vietnamese,
            app_rules: vec![
                AppRule {
                    process_name: "Code.exe".to_string(),
                    excluded: false,
                    mode: Some(InputMode::English),
                    output_strategy: None,
                },
                AppRule {
                    process_name: "Game.exe".to_string(),
                    excluded: true,
                    mode: Some(InputMode::Vietnamese),
                    output_strategy: None,
                },
            ],
            ..SessionConfig::default()
        };
        let mut session = Session::new(config);

        // Initial focus on Code.exe follows the configured default rule (English).
        session.handle_event(SessionEvent::FocusChanged(WindowContext {
            process_name: "Code.exe".to_string(),
            is_password: false,
        }));
        assert_eq!(session.effective_mode(), InputMode::English);
        let mut screen = String::new();
        type_into_screen(&mut session, &mut screen, sample);
        assert_eq!(screen, sample);

        // Manual toggle in Code.exe must switch effective_mode() to Vietnamese and stay active.
        assert_eq!(session.toggle_mode(), Some(InputMode::Vietnamese));
        assert_eq!(session.effective_mode(), InputMode::Vietnamese);
        screen.clear();
        type_into_screen(&mut session, &mut screen, sample);
        assert_eq!(screen, expected_vn);

        // Switching away and returning to Code.exe remembers the manual override.
        session.handle_event(SessionEvent::FocusChanged(WindowContext {
            process_name: "Notepad.exe".to_string(),
            is_password: false,
        }));
        assert_eq!(session.effective_mode(), InputMode::Vietnamese);
        session.handle_event(SessionEvent::FocusChanged(WindowContext {
            process_name: "code.exe".to_string(),
            is_password: false,
        }));
        assert_eq!(session.effective_mode(), InputMode::Vietnamese);

        // Toggling back returns Code.exe to English cleanly.
        assert_eq!(session.toggle_mode(), Some(InputMode::English));
        assert_eq!(session.effective_mode(), InputMode::English);

        // Excluded apps remain locked to English and cannot be toggled.
        session.handle_event(SessionEvent::FocusChanged(WindowContext {
            process_name: "Game.exe".to_string(),
            is_password: false,
        }));
        assert_eq!(session.effective_mode(), InputMode::English);
        assert_eq!(session.toggle_mode(), None);
        assert_eq!(session.effective_mode(), InputMode::English);
    }
}
