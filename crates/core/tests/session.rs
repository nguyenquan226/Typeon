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

/// Simple cursor-aware text buffer simulator for testing 4A/4B re-editing flows.
struct SimulatedEditor {
    chars: Vec<char>,
    caret: usize,
}

impl SimulatedEditor {
    fn new() -> Self {
        Self {
            chars: Vec::new(),
            caret: 0,
        }
    }

    fn text(&self) -> String {
        self.chars.iter().collect()
    }

    fn insert_str(&mut self, s: &str) {
        for ch in s.chars() {
            self.chars.insert(self.caret, ch);
            self.caret += 1;
        }
    }

    fn backspace(&mut self, count: usize) {
        for _ in 0..count {
            if self.caret > 0 {
                self.caret -= 1;
                self.chars.remove(self.caret);
            }
        }
    }

    fn send_key(&mut self, session: &mut Session, key: SessionKey, modifiers: Modifiers) {
        let resp = session.handle_event(key_down(key, modifiers));
        match resp.output {
            SessionOutput::PassThrough => match key {
                SessionKey::Char(ch) => {
                    if !modifiers.ctrl && !modifiers.alt && !modifiers.win {
                        self.insert_str(&ch.to_string());
                    }
                }
                SessionKey::Backspace => self.backspace(1),
                SessionKey::Left => {
                    if self.caret > 0 {
                        self.caret -= 1;
                    }
                }
                SessionKey::Right => {
                    if self.caret < self.chars.len() {
                        self.caret += 1;
                    }
                }
                SessionKey::Enter => self.insert_str("\n"),
                SessionKey::Tab => self.insert_str("\t"),
                _ => {}
            },
            SessionOutput::Replace(edit) => {
                self.backspace(edit.backspaces);
                self.insert_str(&edit.insert);
            }
            SessionOutput::CommitAndPass { edit } => {
                self.backspace(edit.backspaces);
                self.insert_str(&edit.insert);
                match key {
                    SessionKey::Char(ch) => self.insert_str(&ch.to_string()),
                    SessionKey::Enter => self.insert_str("\n"),
                    SessionKey::Tab => self.insert_str("\t"),
                    _ => {}
                }
            }
            SessionOutput::Consume => {}
        }
    }

    fn type_text(&mut self, session: &mut Session, s: &str) {
        for ch in s.chars() {
            self.send_key(session, SessionKey::Char(ch), Modifiers::default());
        }
    }
}

#[test]
fn reedit_committed_word_via_backspace_works_in_both_vni_and_telex() {
    // VNI: `a2` ("à") + Space + Backspace + `1` -> "á"
    let mut vni = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut ed = SimulatedEditor::new();
    ed.type_text(&mut vni, "a2 ");
    assert_eq!(ed.text(), "à ");
    ed.send_key(&mut vni, SessionKey::Backspace, Modifiers::default());
    assert_eq!(ed.text(), "à");
    ed.type_text(&mut vni, "1");
    assert_eq!(ed.text(), "á");

    // VNI: multiple spaces + punctuation + matching Backspaces -> restores word cleanly.
    let mut vni2 = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut ed2 = SimulatedEditor::new();
    ed2.type_text(&mut vni2, "tie62ng, ");
    assert_eq!(ed2.text(), "tiềng, ");
    ed2.send_key(&mut vni2, SessionKey::Backspace, Modifiers::default());
    ed2.send_key(&mut vni2, SessionKey::Backspace, Modifiers::default());
    assert_eq!(ed2.text(), "tiềng");
    ed2.type_text(&mut vni2, "1");
    assert_eq!(ed2.text(), "tiếng");

    // Telex: `af` ("à") + Space + Backspace + `s` -> "á", and `z` removes tone -> "a".
    let mut telex = Session::new(SessionConfig::default());
    let mut ed3 = SimulatedEditor::new();
    ed3.type_text(&mut telex, "af ");
    assert_eq!(ed3.text(), "à ");
    ed3.send_key(&mut telex, SessionKey::Backspace, Modifiers::default());
    ed3.type_text(&mut telex, "s");
    assert_eq!(ed3.text(), "á");
    ed3.type_text(&mut telex, " ");
    ed3.send_key(&mut telex, SessionKey::Backspace, Modifiers::default());
    ed3.type_text(&mut telex, "z");
    assert_eq!(ed3.text(), "a");
}

#[test]
fn reedit_committed_word_via_left_and_right_arrows_in_both_vni_and_telex() {
    // VNI user-reported repro: `a2` ("à") + Space + Left + `1` -> "á "
    let mut vni = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut ed = SimulatedEditor::new();
    ed.type_text(&mut vni, "a2 ");
    assert_eq!(ed.text(), "à ");
    ed.send_key(&mut vni, SessionKey::Left, Modifiers::default());
    ed.type_text(&mut vni, "1");
    assert_eq!(ed.text(), "á ");
    // Moving Right back across the space keeps caret and buffer synchronized.
    ed.send_key(&mut vni, SessionKey::Right, Modifiers::default());
    ed.type_text(&mut vni, "ban1");
    assert_eq!(ed.text(), "á bán");

    // VNI: `a2` -> Left -> Right -> `1` -> "á"
    let mut vni2 = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut ed2 = SimulatedEditor::new();
    ed2.type_text(&mut vni2, "a2");
    ed2.send_key(&mut vni2, SessionKey::Left, Modifiers::default());
    ed2.send_key(&mut vni2, SessionKey::Right, Modifiers::default());
    ed2.type_text(&mut vni2, "1");
    assert_eq!(ed2.text(), "á");

    // Telex: `af` ("à") + Space + Left + `s` -> "á "
    let mut telex = Session::new(SessionConfig::default());
    let mut ed3 = SimulatedEditor::new();
    ed3.type_text(&mut telex, "af ");
    ed3.send_key(&mut telex, SessionKey::Left, Modifiers::default());
    ed3.type_text(&mut telex, "s");
    assert_eq!(ed3.text(), "á ");

    // Multi-word backward traversal in Telex: "tôi à " -> Left x3 to end of "tôi" -> `s` -> "tối à "
    let mut telex2 = Session::new(SessionConfig::default());
    let mut ed4 = SimulatedEditor::new();
    ed4.type_text(&mut telex2, "tooi af ");
    assert_eq!(ed4.text(), "tôi à ");
    ed4.send_key(&mut telex2, SessionKey::Left, Modifiers::default()); // "tôi à| "
    ed4.send_key(&mut telex2, SessionKey::Left, Modifiers::default()); // "tôi |à "
    ed4.send_key(&mut telex2, SessionKey::Left, Modifiers::default()); // "tôi| à "
    ed4.type_text(&mut telex2, "s");
    assert_eq!(ed4.text(), "tối à ");
}

#[test]
fn reedit_history_invalidates_conservatively_on_unsafe_or_unknown_boundaries() {
    let shift = Modifiers {
        shift: true,
        ..Modifiers::default()
    };

    // Shift+Left selects text and must invalidate history (no accidental replacement).
    let mut s1 = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut ed1 = SimulatedEditor::new();
    ed1.type_text(&mut s1, "a2 ");
    ed1.send_key(&mut s1, SessionKey::Left, shift);
    ed1.type_text(&mut s1, "1");
    assert_eq!(ed1.text(), "à1 ");

    // MouseClick invalidates history.
    let mut s2 = Session::new(SessionConfig::default());
    let mut ed2 = SimulatedEditor::new();
    ed2.type_text(&mut s2, "af ");
    s2.handle_event(SessionEvent::MouseClick);
    ed2.send_key(&mut s2, SessionKey::Backspace, Modifiers::default());
    ed2.type_text(&mut s2, "s");
    assert_eq!(ed2.text(), "às");

    // Stepping Left past the start of tracked history invalidates history so Right does not drift.
    let mut s3 = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut ed3 = SimulatedEditor::new();
    ed3.type_text(&mut s3, "a2");
    ed3.send_key(&mut s3, SessionKey::Left, Modifiers::default()); // |à
    ed3.send_key(&mut s3, SessionKey::Left, Modifiers::default()); // past start -> clears history
    ed3.send_key(&mut s3, SessionKey::Right, Modifiers::default());
    ed3.type_text(&mut s3, "1");
    assert_eq!(ed3.text(), "à1");

    // Restored English word ("data ") must NOT be re-edited as Vietnamese "dât" on Left/Backspace.
    let mut s4 = Session::new(SessionConfig::default());
    let mut ed4 = SimulatedEditor::new();
    ed4.type_text(&mut s4, "data ");
    assert_eq!(ed4.text(), "data ");
    ed4.send_key(&mut s4, SessionKey::Backspace, Modifiers::default());
    ed4.type_text(&mut s4, "s");
    assert_eq!(ed4.text(), "datas");

    // Password fields must NEVER record history.
    let mut s5 = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    s5.handle_event(SessionEvent::FocusChanged(WindowContext {
        process_name: "login.exe".to_string(),
        is_password: true,
    }));
    let mut ed5 = SimulatedEditor::new();
    ed5.type_text(&mut s5, "a2 ");
    ed5.send_key(&mut s5, SessionKey::Backspace, Modifiers::default());
    ed5.type_text(&mut s5, "1");
    assert_eq!(ed5.text(), "a21");
}

#[test]
fn alt_z_hotkey_ignores_autorepeat_and_consumes_matching_keyup() {
    let mut session = Session::new(SessionConfig {
        toggle_hotkey: ToggleHotkey::AltZ,
        ..SessionConfig::default()
    });
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };

    // First Alt+Z press toggles Vietnamese -> English and consumes keydown.
    let down1 = session.handle_event(key_down(SessionKey::Char('z'), alt));
    assert_eq!(down1.output, SessionOutput::Consume);
    assert_eq!(down1.mode_changed, Some(InputMode::English));
    assert_eq!(session.effective_mode(), InputMode::English);

    // Repeated Alt+Z keydown while held must be consumed WITHOUT toggling back.
    let repeat = session.handle_event(key_down(SessionKey::Char('z'), alt));
    assert_eq!(repeat.output, SessionOutput::Consume);
    assert_eq!(repeat.mode_changed, None);
    assert_eq!(session.effective_mode(), InputMode::English);

    // Matching 'z' keyup is consumed cleanly and unlatches the hotkey.
    let up = session.handle_event(key_up(SessionKey::Char('z'), alt));
    assert_eq!(up.output, SessionOutput::Consume);
    assert_eq!(up.mode_changed, None);

    // Next fresh Alt+Z press toggles English -> Vietnamese once.
    let down2 = session.handle_event(key_down(SessionKey::Char('z'), alt));
    assert_eq!(down2.output, SessionOutput::Consume);
    assert_eq!(down2.mode_changed, Some(InputMode::Vietnamese));
    assert_eq!(session.effective_mode(), InputMode::Vietnamese);
}

#[test]
fn long_uninterrupted_words_are_capped_safely_in_telex_and_vni() {
    for (method, word_after, expected_after) in [
        (InputMethodKind::Telex, "Vieetj", "Việt"),
        (InputMethodKind::Vni, "Vie65t", "Việt"),
    ] {
        let mut session = Session::new(SessionConfig {
            engine: EngineConfig {
                input_method: method,
                ..EngineConfig::default()
            },
            ..SessionConfig::default()
        });
        let mut screen = String::new();
        let long_token: String = "b".repeat(120);
        type_into_screen(&mut session, &mut screen, &long_token);
        assert_eq!(screen, long_token);
        assert!(
            session.display().chars().count() <= 64,
            "active engine buffer should stay bounded on long uninterrupted tokens"
        );

        // After a word break, normal Vietnamese typing resumes immediately.
        type_into_screen(&mut session, &mut screen, " ");
        type_into_screen(&mut session, &mut screen, word_after);
        assert_eq!(screen, format!("{long_token} {expected_after}"));
    }
}

#[test]
fn long_word_buffer_cap_preserves_transformed_prefix_and_resumes_after_boundary() {
    for (method, prefix, expected_prefix, word_after, expected_after) in [
        (InputMethodKind::Telex, "aa", "â", "Vieetj", "Việt"),
        (InputMethodKind::Vni, "a6", "â", "Vie65t", "Việt"),
    ] {
        let mut session = Session::new(SessionConfig {
            engine: EngineConfig {
                input_method: method,
                spell_check: false,
                restore_invalid: false,
                ..EngineConfig::default()
            },
            ..SessionConfig::default()
        });
        let mut screen = String::new();

        // Fill up to exactly 64 raw keystrokes starting with a transformed Vietnamese prefix.
        let filler: String = "b".repeat(62);
        type_into_screen(&mut session, &mut screen, prefix);
        type_into_screen(&mut session, &mut screen, &filler);
        assert_eq!(screen, format!("{expected_prefix}{filler}"));

        // The 65th raw keystroke must pass through WITHOUT rewriting the transformed prefix.
        let overflow_resp =
            session.handle_event(key_down(SessionKey::Char('x'), Modifiers::default()));
        assert_eq!(overflow_resp.output, SessionOutput::PassThrough);
        assert!(session.is_word_bypassed());
        screen.push('x');
        assert_eq!(screen, format!("{expected_prefix}{filler}x"));

        // Backspace during overflow bypass also passes through cleanly.
        let bs_resp = session.handle_event(key_down(SessionKey::Backspace, Modifiers::default()));
        assert_eq!(bs_resp.output, SessionOutput::PassThrough);
        screen.pop();
        assert_eq!(screen, format!("{expected_prefix}{filler}"));

        // Space, Enter, Tab, and Navigation all clear bypass so Vietnamese typing resumes.
        for boundary in [
            SessionKey::Char(' '),
            SessionKey::Enter,
            SessionKey::Tab,
            SessionKey::Navigation,
        ] {
            let mut s = session.clone();
            let _ = s.handle_event(key_down(boundary, Modifiers::default()));
            assert!(
                !s.is_word_bypassed(),
                "boundary {boundary:?} should clear overflow bypass"
            );
            let mut resumed = String::new();
            type_into_screen(&mut s, &mut resumed, word_after);
            assert_eq!(resumed, expected_after);
        }
    }
}

#[test]
fn reedit_committed_word_can_toggle_off_diacritic_in_vni_and_telex() {
    // VNI: `hoac85 ` ("hoặc ") + Left + `8` -> "hoạc "
    let mut vni_left = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut ed1 = SimulatedEditor::new();
    ed1.type_text(&mut vni_left, "hoac85 ");
    assert_eq!(ed1.text(), "hoặc ");
    ed1.send_key(&mut vni_left, SessionKey::Left, Modifiers::default());
    ed1.type_text(&mut vni_left, "8");
    assert_eq!(ed1.text(), "hoạc ");

    // VNI: `hoac85 ` ("hoặc ") + Backspace + `8` -> "hoạc"
    let mut vni_bs = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut ed2 = SimulatedEditor::new();
    ed2.type_text(&mut vni_bs, "hoac85 ");
    assert_eq!(ed2.text(), "hoặc ");
    ed2.send_key(&mut vni_bs, SessionKey::Backspace, Modifiers::default());
    ed2.type_text(&mut vni_bs, "8");
    assert_eq!(ed2.text(), "hoạc");

    // Telex: `hoawcj ` ("hoặc ") + Left + `w` -> "hoạc "
    let mut telex_left = Session::new(SessionConfig::default());
    let mut ed3 = SimulatedEditor::new();
    ed3.type_text(&mut telex_left, "hoawcj ");
    assert_eq!(ed3.text(), "hoặc ");
    ed3.send_key(&mut telex_left, SessionKey::Left, Modifiers::default());
    ed3.type_text(&mut telex_left, "w");
    assert_eq!(ed3.text(), "hoạc ");

    // VNI: `thu73 ` ("thử ") + Left + `3` -> "thư ", and Backspace + `3` -> "thư"
    let mut vni_tone_left = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut ed4 = SimulatedEditor::new();
    ed4.type_text(&mut vni_tone_left, "thu73 ");
    assert_eq!(ed4.text(), "thử ");
    ed4.send_key(&mut vni_tone_left, SessionKey::Left, Modifiers::default());
    ed4.type_text(&mut vni_tone_left, "3");
    assert_eq!(ed4.text(), "thư ");

    let mut vni_tone_bs = Session::new(SessionConfig {
        engine: EngineConfig {
            input_method: InputMethodKind::Vni,
            ..EngineConfig::default()
        },
        ..SessionConfig::default()
    });
    let mut ed5 = SimulatedEditor::new();
    ed5.type_text(&mut vni_tone_bs, "thu73 ");
    ed5.send_key(
        &mut vni_tone_bs,
        SessionKey::Backspace,
        Modifiers::default(),
    );
    ed5.type_text(&mut vni_tone_bs, "3");
    assert_eq!(ed5.text(), "thư");

    // Telex: `thuwr ` ("thử ") + Left + `r` -> "thư "
    let mut telex_tone_left = Session::new(SessionConfig::default());
    let mut ed6 = SimulatedEditor::new();
    ed6.type_text(&mut telex_tone_left, "thuwr ");
    assert_eq!(ed6.text(), "thử ");
    ed6.send_key(&mut telex_tone_left, SessionKey::Left, Modifiers::default());
    ed6.type_text(&mut telex_tone_left, "r");
    assert_eq!(ed6.text(), "thư ");
}
