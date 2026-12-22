//! Tests for M2.2: VK keymap translation, self-injected event filtering,
//! UTF-16 `SendInput` batch generation, and end-to-end simulated Windows keystroke flow.

use ime_core::{
    InputMode, KeyState, Modifiers, OutputStrategy, Session, SessionConfig, SessionEvent,
    SessionKey, SessionOutput, WindowContext,
};
use ime_engine::{Edit, EngineConfig, InputMethodKind};
use ime_platform_windows::inject::{
    InjectEvent, TrailingKey, build_alt_menu_mask_events, build_bypass_restore_events,
    build_clipboard_paste_events, build_clipboard_paste_events_with_shift,
    build_commit_events_with_shift, build_commit_events_with_strategy, build_edit_events,
    build_edit_events_with_strategy, can_preserve_clipboard_formats, is_extended_inject_event,
    normalize_clipboard_newlines, prefers_split_injection, should_restore_clipboard,
    split_bypass_restore_events, split_commit_events, split_commit_events_with_shift,
};
use ime_platform_windows::keymap::{
    BypassKeyLatch, BypassLatchAction, INJECTED_EXTRA_INFO, VK_OEM_3, is_self_injected,
    is_word_bypass_hotkey, vk_to_session_key,
};
use ime_platform_windows::password::{
    ES_PASSWORD_STYLE, FastPasswordProbe, FocusTracker, is_edit_control_class,
    style_has_password_flag,
};

#[test]
fn self_injected_extra_info_tag_is_detected() {
    assert!(is_self_injected(INJECTED_EXTRA_INFO));
    assert!(!is_self_injected(0));
    assert!(!is_self_injected(INJECTED_EXTRA_INFO.wrapping_add(1)));
}

#[test]
fn vk_to_session_key_maps_letters_with_shift_and_caps_lock() {
    // 'A' = 0x41, 'Z' = 0x5A
    assert_eq!(vk_to_session_key(0x41, false, false), SessionKey::Char('a'));
    assert_eq!(vk_to_session_key(0x41, true, false), SessionKey::Char('A'));
    assert_eq!(vk_to_session_key(0x41, false, true), SessionKey::Char('A'));
    assert_eq!(vk_to_session_key(0x41, true, true), SessionKey::Char('a'));
    assert_eq!(vk_to_session_key(0x5A, false, false), SessionKey::Char('z'));
}

#[test]
fn vk_to_session_key_maps_digits_control_navigation_and_modifiers() {
    // Digits 0-9 (0x30..=0x39)
    assert_eq!(vk_to_session_key(0x31, false, false), SessionKey::Char('1'));
    assert_eq!(vk_to_session_key(0x31, true, false), SessionKey::Char('!'));

    // Backspace, Tab, Enter, Space
    assert_eq!(vk_to_session_key(0x08, false, false), SessionKey::Backspace);
    assert_eq!(vk_to_session_key(0x09, false, false), SessionKey::Tab);
    assert_eq!(vk_to_session_key(0x0D, false, false), SessionKey::Enter);
    assert_eq!(vk_to_session_key(0x20, false, false), SessionKey::Char(' '));

    // Directional arrows: Left (0x25), Right (0x27)
    assert_eq!(vk_to_session_key(0x25, false, false), SessionKey::Left);
    assert_eq!(vk_to_session_key(0x27, false, false), SessionKey::Right);

    // Other Navigation: Up (0x26), Home (0x24), Delete (0x2E)
    assert_eq!(
        vk_to_session_key(0x26, false, false),
        SessionKey::Navigation
    );
    assert_eq!(
        vk_to_session_key(0x24, false, false),
        SessionKey::Navigation
    );
    assert_eq!(
        vk_to_session_key(0x2E, false, false),
        SessionKey::Navigation
    );

    // Modifiers: LCONTROL (0xA2), LSHIFT (0xA0), LMENU (0xA4), LWIN (0x5B)
    assert_eq!(vk_to_session_key(0xA2, false, false), SessionKey::Ctrl);
    assert_eq!(vk_to_session_key(0xA0, false, false), SessionKey::Shift);
    assert_eq!(vk_to_session_key(0xA4, false, false), SessionKey::Alt);
    assert_eq!(vk_to_session_key(0x5B, false, false), SessionKey::Win);
}

#[test]
fn build_edit_events_emits_backspaces_and_utf16_unicode_pairs() {
    let edit = Edit {
        backspaces: 2,
        insert: "óa".to_string(),
    };
    let events = build_edit_events(&edit, None);
    let expected = vec![
        InjectEvent::BackspaceDown,
        InjectEvent::BackspaceUp,
        InjectEvent::BackspaceDown,
        InjectEvent::BackspaceUp,
        InjectEvent::UnicodeDown('ó' as u16),
        InjectEvent::UnicodeUp('ó' as u16),
        InjectEvent::UnicodeDown('a' as u16),
        InjectEvent::UnicodeUp('a' as u16),
    ];
    assert_eq!(events, expected);
}

#[test]
fn build_edit_events_handles_trailing_char_and_surrogate_pairs() {
    let edit = Edit {
        backspaces: 1,
        insert: "😀".to_string(),
    };
    let mut buf = [0u16; 2];
    let units = '😀'.encode_utf16(&mut buf);
    let hi = *units.first().unwrap_or(&0);
    let lo = *units.get(1).unwrap_or(&0);

    let events = build_edit_events(&edit, Some(' '));
    let expected = vec![
        InjectEvent::BackspaceDown,
        InjectEvent::BackspaceUp,
        InjectEvent::UnicodeDown(hi),
        InjectEvent::UnicodeUp(hi),
        InjectEvent::UnicodeDown(lo),
        InjectEvent::UnicodeUp(lo),
        InjectEvent::UnicodeDown(' ' as u16),
        InjectEvent::UnicodeUp(' ' as u16),
    ];
    assert_eq!(events, expected);
}

#[test]
fn simulated_vk_stream_types_tieng_viet_through_session_and_injector() {
    let mut session = Session::new(SessionConfig::default());
    let mut screen = String::new();

    // Virtual key sequence for "tieengs"
    let vks: &[u32] = &[0x54, 0x49, 0x45, 0x45, 0x4E, 0x47, 0x53];
    for &vk in vks {
        let key = vk_to_session_key(vk, false, false);
        let resp = session.handle_event(SessionEvent::Key {
            key,
            state: KeyState::Down,
            modifiers: Modifiers::default(),
        });
        match resp.output {
            SessionOutput::PassThrough => {
                if let SessionKey::Char(ch) = key {
                    screen.push(ch);
                }
            }
            SessionOutput::Replace(edit) => {
                let events = build_edit_events(&edit, None);
                for ev in events {
                    match ev {
                        InjectEvent::BackspaceDown => {
                            screen.pop();
                        }
                        InjectEvent::UnicodeDown(u) => {
                            if let Some(ch) = char::from_u32(u32::from(u)) {
                                screen.push(ch);
                            }
                        }
                        InjectEvent::BackspaceUp
                        | InjectEvent::EnterDown
                        | InjectEvent::EnterUp
                        | InjectEvent::TabDown
                        | InjectEvent::TabUp
                        | InjectEvent::ShiftDown
                        | InjectEvent::ShiftUp
                        | InjectEvent::LeftDown
                        | InjectEvent::LeftUp
                        | InjectEvent::CtrlDown
                        | InjectEvent::CtrlUp
                        | InjectEvent::AltLeftUp
                        | InjectEvent::AltRightUp
                        | InjectEvent::KeyVDown
                        | InjectEvent::KeyVUp
                        | InjectEvent::UnicodeUp(_) => {}
                    }
                }
            }
            SessionOutput::CommitAndPass { .. } | SessionOutput::Consume => {}
        }
    }

    assert_eq!(screen, "tiếng");
}

#[test]
fn output_strategies_autocomplete_fix_shift_left_and_clipboard_paste() {
    let edit = Edit {
        backspaces: 2,
        insert: "óa".to_string(),
    };

    // AutocompleteFix inserts a space sentinel first, then deletes backspaces + 1 = 3 chars.
    let auto = build_edit_events_with_strategy(&edit, None, OutputStrategy::AutocompleteFix);
    assert_eq!(
        auto.get(0..8),
        Some(
            &[
                InjectEvent::UnicodeDown(u16::from(b' ')),
                InjectEvent::UnicodeUp(u16::from(b' ')),
                InjectEvent::BackspaceDown,
                InjectEvent::BackspaceUp,
                InjectEvent::BackspaceDown,
                InjectEvent::BackspaceUp,
                InjectEvent::BackspaceDown,
                InjectEvent::BackspaceUp,
            ][..]
        )
    );

    // ShiftLeft selects 2 chars with Shift+Left, releases Shift, then types "óa".
    let shift_left = build_edit_events_with_strategy(&edit, None, OutputStrategy::ShiftLeft);
    assert_eq!(
        shift_left.get(0..6),
        Some(
            &[
                InjectEvent::ShiftDown,
                InjectEvent::LeftDown,
                InjectEvent::LeftUp,
                InjectEvent::LeftDown,
                InjectEvent::LeftUp,
                InjectEvent::ShiftUp,
            ][..]
        )
    );

    // Clipboard paste emits delete prefix, Ctrl+V, and optional trailing space.
    let paste = build_clipboard_paste_events(2, Some(' '), OutputStrategy::Backspace);
    assert_eq!(
        paste,
        vec![
            InjectEvent::BackspaceDown,
            InjectEvent::BackspaceUp,
            InjectEvent::BackspaceDown,
            InjectEvent::BackspaceUp,
            InjectEvent::CtrlDown,
            InjectEvent::KeyVDown,
            InjectEvent::KeyVUp,
            InjectEvent::CtrlUp,
            InjectEvent::UnicodeDown(u16::from(b' ')),
            InjectEvent::UnicodeUp(u16::from(b' ')),
        ]
    );
}

#[test]
fn password_style_flag_helper_detects_es_password() {
    assert!(style_has_password_flag(ES_PASSWORD_STYLE));
    assert!(style_has_password_flag(0x5001_0000 | ES_PASSWORD_STYLE));
    assert!(!style_has_password_flag(0x5001_0000));
    assert!(!style_has_password_flag(0));
}

#[test]
fn word_bypass_hotkey_matches_alt_backtick_only() {
    let alt_only = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    assert!(is_word_bypass_hotkey(VK_OEM_3, KeyState::Down, alt_only));
    assert!(!is_word_bypass_hotkey(VK_OEM_3, KeyState::Up, alt_only));
    assert!(!is_word_bypass_hotkey(
        VK_OEM_3,
        KeyState::Down,
        Modifiers::default()
    ));
    assert!(!is_word_bypass_hotkey(
        VK_OEM_3,
        KeyState::Down,
        Modifiers {
            alt: true,
            ctrl: true,
            ..Modifiers::default()
        }
    ));
    assert!(!is_word_bypass_hotkey(
        VK_OEM_3,
        KeyState::Down,
        Modifiers {
            alt: true,
            shift: true,
            ..Modifiers::default()
        }
    ));
    assert!(!is_word_bypass_hotkey(
        VK_OEM_3,
        KeyState::Down,
        Modifiers {
            alt: true,
            win: true,
            ..Modifiers::default()
        }
    ));
    // Alt+Z is a toggle hotkey, not word bypass.
    assert!(!is_word_bypass_hotkey(0x5A, KeyState::Down, alt_only));
}

#[test]
fn build_bypass_restore_events_masks_alt_and_releases_before_edit() {
    // Pre-word bypass (no edit yet) still masks and releases Alt so releasing Alt
    // does not focus the target window's menu bar.
    let pre_word = build_bypass_restore_events(None, OutputStrategy::Backspace);
    assert_eq!(
        pre_word,
        vec![
            InjectEvent::CtrlDown,
            InjectEvent::CtrlUp,
            InjectEvent::AltLeftUp,
            InjectEvent::AltRightUp,
        ]
    );

    // Mid-word restore emits the Alt mask/release prefix BEFORE any Backspace events
    // so target controls never see Alt+Backspace (Undo).
    let edit = Edit {
        backspaces: 1,
        insert: "ee".to_string(),
    };
    let mid_word = build_bypass_restore_events(Some(&edit), OutputStrategy::Backspace);
    assert_eq!(
        mid_word,
        vec![
            InjectEvent::CtrlDown,
            InjectEvent::CtrlUp,
            InjectEvent::AltLeftUp,
            InjectEvent::AltRightUp,
            InjectEvent::BackspaceDown,
            InjectEvent::BackspaceUp,
            InjectEvent::UnicodeDown(u16::from(b'e')),
            InjectEvent::UnicodeUp(u16::from(b'e')),
            InjectEvent::UnicodeDown(u16::from(b'e')),
            InjectEvent::UnicodeUp(u16::from(b'e')),
        ]
    );
}

#[test]
fn simulated_vk_stream_supports_alt_backtick_mid_word_and_pre_word_bypass() {
    let mut session = Session::new(SessionConfig::default());
    let mut screen = String::new();

    let apply_events = |screen: &mut String, events: Vec<InjectEvent>| {
        for ev in events {
            match ev {
                InjectEvent::BackspaceDown => {
                    screen.pop();
                }
                InjectEvent::UnicodeDown(u) => {
                    if let Some(ch) = char::from_u32(u32::from(u)) {
                        screen.push(ch);
                    }
                }
                InjectEvent::BackspaceUp
                | InjectEvent::EnterDown
                | InjectEvent::EnterUp
                | InjectEvent::TabDown
                | InjectEvent::TabUp
                | InjectEvent::ShiftDown
                | InjectEvent::ShiftUp
                | InjectEvent::LeftDown
                | InjectEvent::LeftUp
                | InjectEvent::CtrlDown
                | InjectEvent::CtrlUp
                | InjectEvent::AltLeftUp
                | InjectEvent::AltRightUp
                | InjectEvent::KeyVDown
                | InjectEvent::KeyVUp
                | InjectEvent::UnicodeUp(_) => {}
            }
        }
    };

    let feed_vk = |session: &mut Session, screen: &mut String, vk: u32, modifiers: Modifiers| {
        if is_word_bypass_hotkey(vk, KeyState::Down, modifiers)
            && session.effective_mode() == ime_core::InputMode::Vietnamese
        {
            let edit = session.bypass_current_word();
            let strategy = session.effective_output_strategy();
            apply_events(screen, build_bypass_restore_events(edit.as_ref(), strategy));
            return;
        }
        let key = vk_to_session_key(vk, modifiers.shift, false);
        let resp = session.handle_event(SessionEvent::Key {
            key,
            state: KeyState::Down,
            modifiers,
        });
        match resp.output {
            SessionOutput::PassThrough => {
                if let SessionKey::Char(ch) = key {
                    screen.push(ch);
                }
            }
            SessionOutput::Replace(edit) => {
                apply_events(screen, build_edit_events(&edit, None));
            }
            SessionOutput::CommitAndPass { edit } => {
                let trailing = match key {
                    SessionKey::Char(ch) => Some(ch),
                    _ => None,
                };
                apply_events(screen, build_edit_events(&edit, trailing));
            }
            SessionOutput::Consume => {}
        }
    };

    let none = Modifiers::default();
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };

    // Mid-word bypass: "tiee" -> "tiê", then Alt+` restores "tiee", then "ngs " -> "tieengs ".
    for &vk in &[0x54u32, 0x49, 0x45, 0x45] {
        feed_vk(&mut session, &mut screen, vk, none);
    }
    assert_eq!(screen, "tiê");

    feed_vk(&mut session, &mut screen, VK_OEM_3, alt);
    assert_eq!(screen, "tiee");
    assert!(session.is_word_bypassed());

    for &vk in &[0x4Eu32, 0x47, 0x53, 0x20] {
        feed_vk(&mut session, &mut screen, vk, none);
    }
    assert_eq!(screen, "tieengs ");
    assert!(!session.is_word_bypassed());

    // Pre-word bypass: Alt+` before typing "vieetj " keeps it untransformed.
    feed_vk(&mut session, &mut screen, VK_OEM_3, alt);
    for &vk in &[0x56u32, 0x49, 0x45, 0x45, 0x54, 0x4A, 0x20] {
        feed_vk(&mut session, &mut screen, vk, none);
    }
    assert_eq!(screen, "tieengs vieetj ");

    // Next word resumes normal Vietnamese transformation.
    for &vk in &[0x56u32, 0x49, 0x45, 0x45, 0x54, 0x4A] {
        feed_vk(&mut session, &mut screen, vk, none);
    }
    assert_eq!(screen, "tieengs vieetj việt");
}

#[test]
fn commit_events_place_enter_and_tab_after_delete_and_insert() {
    let edit = Edit {
        backspaces: 2,
        insert: "ab".to_string(),
    };

    let with_enter = build_commit_events_with_strategy(
        &edit,
        Some(TrailingKey::Enter),
        OutputStrategy::Backspace,
    );
    assert_eq!(
        with_enter,
        vec![
            InjectEvent::BackspaceDown,
            InjectEvent::BackspaceUp,
            InjectEvent::BackspaceDown,
            InjectEvent::BackspaceUp,
            InjectEvent::UnicodeDown(u16::from(b'a')),
            InjectEvent::UnicodeUp(u16::from(b'a')),
            InjectEvent::UnicodeDown(u16::from(b'b')),
            InjectEvent::UnicodeUp(u16::from(b'b')),
            InjectEvent::EnterDown,
            InjectEvent::EnterUp,
        ]
    );

    let with_tab =
        build_commit_events_with_strategy(&edit, Some(TrailingKey::Tab), OutputStrategy::Backspace);
    assert_eq!(
        with_tab.get(with_tab.len().saturating_sub(2)..),
        Some(&[InjectEvent::TabDown, InjectEvent::TabUp][..])
    );
}

#[test]
fn split_commit_events_separates_delete_phase_from_insert_and_trailing() {
    let edit = Edit {
        backspaces: 2,
        insert: "đ".to_string(),
    };
    let (delete_phase, insert_phase) =
        split_commit_events(&edit, Some(TrailingKey::Enter), OutputStrategy::Backspace);

    assert_eq!(
        delete_phase,
        vec![
            InjectEvent::BackspaceDown,
            InjectEvent::BackspaceUp,
            InjectEvent::BackspaceDown,
            InjectEvent::BackspaceUp,
        ]
    );
    assert_eq!(
        insert_phase,
        vec![
            InjectEvent::UnicodeDown('đ' as u16),
            InjectEvent::UnicodeUp('đ' as u16),
            InjectEvent::EnterDown,
            InjectEvent::EnterUp,
        ]
    );
}

#[test]
fn left_arrow_events_require_extended_key_flag_for_shift_selection() {
    assert!(is_extended_inject_event(InjectEvent::LeftDown));
    assert!(is_extended_inject_event(InjectEvent::LeftUp));
    assert!(!is_extended_inject_event(InjectEvent::BackspaceDown));
    assert!(!is_extended_inject_event(InjectEvent::ShiftDown));
    assert!(!is_extended_inject_event(InjectEvent::UnicodeDown(
        u16::from(b'a')
    )));
}

#[test]
fn clipboard_newlines_normalize_lf_to_crlf_without_doubling() {
    assert_eq!(normalize_clipboard_newlines(""), "");
    assert_eq!(normalize_clipboard_newlines("Việt Nam"), "Việt Nam");
    assert_eq!(
        normalize_clipboard_newlines("Số 1 Đường A\nPhường B\nQuận C"),
        "Số 1 Đường A\r\nPhường B\r\nQuận C"
    );
    assert_eq!(
        normalize_clipboard_newlines("Line 1\r\nLine 2\nLine 3"),
        "Line 1\r\nLine 2\r\nLine 3"
    );
}

#[test]
fn prefers_split_injection_isolates_notepad_only() {
    assert!(prefers_split_injection("notepad.exe"));
    assert!(prefers_split_injection("Notepad.EXE"));
    assert!(!prefers_split_injection("chrome.exe"));
    assert!(!prefers_split_injection("msedge.exe"));
    assert!(!prefers_split_injection("Code.exe"));
    assert!(!prefers_split_injection("WINWORD.EXE"));
    assert!(!prefers_split_injection("WindowsTerminal.exe"));
    assert!(!prefers_split_injection(""));
}

#[test]
fn shift_left_and_clipboard_paste_respect_physical_shift_state() {
    let edit = Edit {
        backspaces: 2,
        insert: "ÓA".to_string(),
    };

    // When physical Shift is already held, ShiftLeft must NOT emit ShiftDown or ShiftUp
    // (which would release the user's held Shift key mid-word).
    let held = build_commit_events_with_shift(&edit, None, OutputStrategy::ShiftLeft, true);
    assert!(
        !held.contains(&InjectEvent::ShiftDown) && !held.contains(&InjectEvent::ShiftUp),
        "ShiftLeft must preserve already-held physical Shift: {held:?}"
    );
    assert_eq!(
        held.get(0..4),
        Some(
            &[
                InjectEvent::LeftDown,
                InjectEvent::LeftUp,
                InjectEvent::LeftDown,
                InjectEvent::LeftUp,
            ][..]
        )
    );

    let (del_held, ins_held) =
        split_commit_events_with_shift(&edit, None, OutputStrategy::ShiftLeft, true);
    assert_eq!(
        del_held,
        vec![
            InjectEvent::LeftDown,
            InjectEvent::LeftUp,
            InjectEvent::LeftDown,
            InjectEvent::LeftUp,
        ]
    );
    assert_eq!(
        ins_held,
        vec![
            InjectEvent::UnicodeDown('Ó' as u16),
            InjectEvent::UnicodeUp('Ó' as u16),
            InjectEvent::UnicodeDown('A' as u16),
            InjectEvent::UnicodeUp('A' as u16),
        ]
    );

    // When physical Shift is NOT held, ShiftLeft behaves identically to before.
    assert_eq!(
        build_commit_events_with_shift(&edit, None, OutputStrategy::ShiftLeft, false),
        build_commit_events_with_strategy(&edit, None, OutputStrategy::ShiftLeft)
    );

    // Clipboard paste while physical Shift is held must temporarily release Shift around Ctrl+V
    // so target apps do not receive Ctrl+Shift+V, then restore ShiftDown afterwards.
    let paste_held = build_clipboard_paste_events_with_shift(
        2,
        Some(TrailingKey::Char(' ')),
        OutputStrategy::Backspace,
        true,
    );
    assert_eq!(
        paste_held,
        vec![
            InjectEvent::BackspaceDown,
            InjectEvent::BackspaceUp,
            InjectEvent::BackspaceDown,
            InjectEvent::BackspaceUp,
            InjectEvent::ShiftUp,
            InjectEvent::CtrlDown,
            InjectEvent::KeyVDown,
            InjectEvent::KeyVUp,
            InjectEvent::CtrlUp,
            InjectEvent::ShiftDown,
            InjectEvent::UnicodeDown(u16::from(b' ')),
            InjectEvent::UnicodeUp(u16::from(b' ')),
        ]
    );

    let paste_unheld = build_clipboard_paste_events_with_shift(
        2,
        Some(TrailingKey::Char(' ')),
        OutputStrategy::Backspace,
        false,
    );
    assert_eq!(
        paste_unheld,
        build_clipboard_paste_events(2, Some(' '), OutputStrategy::Backspace)
    );
}

#[test]
fn focus_tracker_preserves_typing_on_unchanged_probe_and_rejects_stale_probes() {
    let mut tracker = FocusTracker::new();
    let (gen1, ctx1) = tracker.on_foreground(100, "chrome.exe".to_string());
    assert_eq!(
        ctx1,
        WindowContext {
            process_name: "chrome.exe".to_string(),
            is_password: false,
        }
    );
    assert_eq!(tracker.current_process_name(), "chrome.exe");

    // Simulate typing in both Telex and VNI while an asynchronous password probe completes
    // with unchanged (chrome.exe, false): tracker returns None so Session is NOT reset.
    for (method, first_half, second_half, expected) in [
        (InputMethodKind::Telex, "viee", "tj", "việt"),
        (InputMethodKind::Vni, "tie6", "1ng", "tiếng"),
    ] {
        let mut session = Session::new(SessionConfig {
            engine: EngineConfig {
                input_method: method,
                ..EngineConfig::default()
            },
            ..SessionConfig::default()
        });
        let _ = session.handle_event(SessionEvent::FocusChanged(ctx1.clone()));
        let mut screen = String::new();

        for ch in first_half.chars() {
            let resp = session.handle_event(SessionEvent::Key {
                key: SessionKey::Char(ch),
                state: KeyState::Down,
                modifiers: Modifiers::default(),
            });
            match resp.output {
                SessionOutput::PassThrough => screen.push(ch),
                SessionOutput::Replace(edit) => {
                    for _ in 0..edit.backspaces {
                        screen.pop();
                    }
                    screen.push_str(&edit.insert);
                }
                _ => {}
            }
        }

        // Redundant probe completion for the same non-password window must NOT emit FocusChanged.
        assert_eq!(
            tracker.on_probe_result(gen1, "chrome.exe".to_string(), false),
            None
        );

        // Object focus inside the same non-password process returning is_password=false also must NOT reset.
        let gen_obj = tracker.on_object_focus(101, "chrome.exe".to_string());
        assert_eq!(
            tracker.on_probe_result(gen_obj, "chrome.exe".to_string(), false),
            None
        );

        for ch in second_half.chars() {
            let resp = session.handle_event(SessionEvent::Key {
                key: SessionKey::Char(ch),
                state: KeyState::Down,
                modifiers: Modifiers::default(),
            });
            match resp.output {
                SessionOutput::PassThrough => screen.push(ch),
                SessionOutput::Replace(edit) => {
                    for _ in 0..edit.backspaces {
                        screen.pop();
                    }
                    screen.push_str(&edit.insert);
                }
                _ => {}
            }
        }
        assert_eq!(screen, expected, "active word lost for {method:?}");
    }

    // Genuine transition to a password control MUST emit FocusChanged(is_password=true).
    let gen_pw = tracker.on_object_focus(200, "login.exe".to_string());
    assert_eq!(
        tracker.on_probe_result(gen_pw, "login.exe".to_string(), true),
        Some(WindowContext {
            process_name: "login.exe".to_string(),
            is_password: true,
        })
    );

    // Switching to another foreground window advances generation; a late probe for the old
    // password dialog must be ignored so it cannot lock the new window into English mode.
    let (gen_new, ctx_new) = tracker.on_foreground(300, "notepad.exe".to_string());
    assert_eq!(ctx_new.process_name, "notepad.exe");
    assert_eq!(
        tracker.on_probe_result(gen_pw, "login.exe".to_string(), true),
        None
    );
    assert_eq!(tracker.current_generation(), gen_new);
    assert_eq!(tracker.current_process_name(), "notepad.exe");

    // Leaving a password field inside the same app must emit FocusChanged(is_password=false).
    let gen_pw2 = tracker.on_object_focus(301, "notepad.exe".to_string());
    assert!(
        tracker
            .on_probe_result(gen_pw2, "notepad.exe".to_string(), true)
            .is_some()
    );
    let gen_plain = tracker.on_object_focus(302, "notepad.exe".to_string());
    assert_eq!(
        tracker.on_probe_result(gen_plain, "notepad.exe".to_string(), false),
        Some(WindowContext {
            process_name: "notepad.exe".to_string(),
            is_password: false,
        })
    );
}

#[test]
fn simulated_vk_stream_covers_both_telex_and_vni_with_shift_and_capslock() {
    let run_stream = |method: InputMethodKind,
                      strategy: OutputStrategy,
                      keys: &[(u32, bool, bool)]|
     -> (String, bool) {
        let mut session = Session::new(SessionConfig {
            engine: EngineConfig {
                input_method: method,
                ..EngineConfig::default()
            },
            default_mode: InputMode::Vietnamese,
            ..SessionConfig::default()
        });
        let mut screen = String::new();
        let mut saw_shift_up_while_held = false;

        for &(vk, shift, caps_lock) in keys {
            let key = vk_to_session_key(vk, shift, caps_lock);
            let resp = session.handle_event(SessionEvent::Key {
                key,
                state: KeyState::Down,
                modifiers: Modifiers {
                    shift,
                    ..Modifiers::default()
                },
            });
            match resp.output {
                SessionOutput::PassThrough => {
                    if let SessionKey::Char(ch) = key {
                        screen.push(ch);
                    }
                }
                SessionOutput::Replace(edit) => {
                    let events = build_commit_events_with_shift(&edit, None, strategy, shift);
                    if shift && events.contains(&InjectEvent::ShiftUp) {
                        saw_shift_up_while_held = true;
                    }
                    let mut selected = 0usize;
                    for ev in events {
                        match ev {
                            InjectEvent::BackspaceDown => {
                                if selected > 0 {
                                    for _ in 0..selected {
                                        screen.pop();
                                    }
                                    selected = 0;
                                } else {
                                    screen.pop();
                                }
                            }
                            InjectEvent::LeftDown => {
                                selected += 1;
                            }
                            InjectEvent::UnicodeDown(u) => {
                                if selected > 0 {
                                    for _ in 0..selected {
                                        screen.pop();
                                    }
                                    selected = 0;
                                }
                                if let Some(ch) = char::from_u32(u32::from(u)) {
                                    screen.push(ch);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                SessionOutput::CommitAndPass { edit } => {
                    let trailing = match key {
                        SessionKey::Char(ch) => Some(TrailingKey::Char(ch)),
                        _ => None,
                    };
                    let events = build_commit_events_with_shift(&edit, trailing, strategy, shift);
                    for ev in events {
                        match ev {
                            InjectEvent::BackspaceDown => {
                                screen.pop();
                            }
                            InjectEvent::UnicodeDown(u) => {
                                if let Some(ch) = char::from_u32(u32::from(u)) {
                                    screen.push(ch);
                                }
                            }
                            _ => {}
                        }
                    }
                }
                SessionOutput::Consume => {}
            }
        }
        (screen, saw_shift_up_while_held)
    };

    // Telex with physical Shift held throughout + ShiftLeft strategy: "HOAWCJ " -> "HOẶC ".
    let telex_keys: Vec<(u32, bool, bool)> = [0x48u32, 0x4F, 0x41, 0x57, 0x43, 0x4A, 0x20]
        .into_iter()
        .map(|vk| (vk, vk != 0x20, false))
        .collect();
    let (telex_out, released_shift) = run_stream(
        InputMethodKind::Telex,
        OutputStrategy::ShiftLeft,
        &telex_keys,
    );
    assert_eq!(telex_out, "HOẶC ");
    assert!(
        !released_shift,
        "ShiftLeft must not release physically held Shift while typing uppercase Telex"
    );

    // VNI with CapsLock ON: "QUYNH2 " -> "QUỲNH ", "GIE61NG " -> "GIẾNG ".
    let vni_keys: Vec<(u32, bool, bool)> = [
        0x51u32, 0x55, 0x59, 0x4E, 0x48, 0x32, 0x20, 0x47, 0x49, 0x45, 0x36, 0x31, 0x4E, 0x47, 0x20,
    ]
    .into_iter()
    .map(|vk| (vk, false, true))
    .collect();
    let (vni_out, _) = run_stream(InputMethodKind::Vni, OutputStrategy::Backspace, &vni_keys);
    assert_eq!(vni_out, "QUỲNH GIẾNG ");
}

#[test]
fn vk_to_session_key_maps_numpad_digits_operators_and_oem_102() {
    for d in 0u32..=9 {
        let expected = char::from_digit(d, 10).unwrap_or('0');
        assert_eq!(
            vk_to_session_key(0x60 + d, false, false),
            SessionKey::Char(expected),
            "VK_NUMPAD{d} should map to Char({expected:?})"
        );
    }
    assert_eq!(vk_to_session_key(0x6A, false, false), SessionKey::Char('*'));
    assert_eq!(vk_to_session_key(0x6B, false, false), SessionKey::Char('+'));
    assert_eq!(vk_to_session_key(0x6C, false, false), SessionKey::Char(','));
    assert_eq!(vk_to_session_key(0x6D, false, false), SessionKey::Char('-'));
    assert_eq!(vk_to_session_key(0x6E, false, false), SessionKey::Char('.'));
    assert_eq!(vk_to_session_key(0x6F, false, false), SessionKey::Char('/'));
    assert_eq!(
        vk_to_session_key(0xE2, false, false),
        SessionKey::Char('\\')
    );
    assert_eq!(vk_to_session_key(0xE2, true, false), SessionKey::Char('|'));
}

#[test]
fn simulated_vk_stream_handles_numpad_without_corrupting_telex_or_vni() {
    let run_vks = |method: InputMethodKind, vks: &[u32]| -> String {
        let mut session = Session::new(SessionConfig {
            engine: EngineConfig {
                input_method: method,
                ..EngineConfig::default()
            },
            ..SessionConfig::default()
        });
        let mut screen = String::new();
        for &vk in vks {
            let key = vk_to_session_key(vk, false, false);
            let resp = session.handle_event(SessionEvent::Key {
                key,
                state: KeyState::Down,
                modifiers: Modifiers::default(),
            });
            match resp.output {
                SessionOutput::PassThrough => {
                    if let SessionKey::Char(ch) = key {
                        screen.push(ch);
                    }
                }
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
                    if let SessionKey::Char(ch) = key {
                        screen.push(ch);
                    }
                }
                SessionOutput::Consume => {}
            }
        }
        screen
    };

    // Telex: `a` + Numpad 1 + `s` -> "a1s" (never deletes '1' to make "aá").
    assert_eq!(run_vks(InputMethodKind::Telex, &[0x41, 0x61, 0x53]), "a1s");
    // Telex: `a` + Numpad '+' + `s` -> "a+s".
    assert_eq!(run_vks(InputMethodKind::Telex, &[0x41, 0x6B, 0x53]), "a+s");
    // Telex: incomplete `viee` + Numpad 1 -> restores "viee" then appends '1'.
    assert_eq!(
        run_vks(InputMethodKind::Telex, &[0x56, 0x49, 0x45, 0x45, 0x61]),
        "viee1"
    );

    // VNI: `a` + Numpad 1 + top-row 2 -> "à" (stays synchronized; never leaves "aà").
    assert_eq!(run_vks(InputMethodKind::Vni, &[0x41, 0x61, 0x32]), "à");
    // VNI: `a` + Numpad '+' + top-row 1 -> "a+1" (operator breaks word cleanly).
    assert_eq!(run_vks(InputMethodKind::Vni, &[0x41, 0x6B, 0x31]), "a+1");
    // VNI: `a` + Numpad '.' + top-row 1 -> "a.1".
    assert_eq!(run_vks(InputMethodKind::Vni, &[0x41, 0x6E, 0x31]), "a.1");
}

#[test]
fn clipboard_format_and_sequence_guards_protect_user_clipboard() {
    // Empty or plain-text-only formats can be safely saved and restored.
    assert!(can_preserve_clipboard_formats(&[]));
    assert!(can_preserve_clipboard_formats(&[13])); // CF_UNICODETEXT
    assert!(can_preserve_clipboard_formats(&[1, 7, 13, 16])); // CF_TEXT, CF_OEMTEXT, CF_UNICODETEXT, CF_LOCALE

    // Non-text formats (screenshots, DIBs, copied files, HTML/RTF) must NOT be destroyed.
    assert!(!can_preserve_clipboard_formats(&[2])); // CF_BITMAP
    assert!(!can_preserve_clipboard_formats(&[13, 8])); // CF_UNICODETEXT + CF_DIB
    assert!(!can_preserve_clipboard_formats(&[17])); // CF_DIBV5
    assert!(!can_preserve_clipboard_formats(&[15])); // CF_HDROP (files)
    assert!(!can_preserve_clipboard_formats(&[13, 0xC001])); // registered HTML/RTF format

    // Delayed restoration only proceeds when clipboard sequence number is unchanged and non-zero.
    assert!(should_restore_clipboard(42, 42));
    assert!(!should_restore_clipboard(42, 43));
    assert!(!should_restore_clipboard(0, 0));
}

#[test]
fn build_alt_menu_mask_events_emits_ctrl_tap() {
    assert_eq!(
        build_alt_menu_mask_events(),
        vec![InjectEvent::CtrlDown, InjectEvent::CtrlUp]
    );
}

#[test]
fn is_edit_control_class_filters_es_password_to_edit_and_richedit_only() {
    for cls in [
        "Edit",
        "EDIT",
        "edit",
        "RichEdit",
        "RichEdit20A",
        "RichEdit20W",
        "RICHEDIT50W",
        "RichEditD2DPT",
    ] {
        assert!(
            is_edit_control_class(cls),
            "class {cls:?} should be recognized as Edit/RichEdit"
        );
    }

    for cls in [
        "",
        "Button",
        "ComboBox",
        "ListBox",
        "Static",
        "Chrome_WidgetWin_1",
        "MyEditBox",
        "RichText",
    ] {
        assert!(
            !is_edit_control_class(cls),
            "class {cls:?} must NOT be treated as an Edit/RichEdit control"
        );
    }
}

#[test]
fn focus_tracker_fast_password_probe_and_generation_updates() {
    let mut tracker = FocusTracker::new();

    // Foreground with confirmed Edit ES_PASSWORD seeds is_password=true immediately.
    let (gen1, ctx1) =
        tracker.on_foreground_with_probe(100, "login.exe".to_string(), FastPasswordProbe::Password);
    assert_eq!(
        ctx1,
        WindowContext {
            process_name: "login.exe".to_string(),
            is_password: true,
        }
    );

    // Same-HWND object focus MUST still advance generation so stale probes are rejected.
    let (gen2, ctx2) = tracker.on_object_focus_with_probe(
        100,
        "login.exe".to_string(),
        FastPasswordProbe::Unknown,
    );
    assert_ne!(gen2, gen1);
    // Unknown fast probe must NOT prematurely clear is_password before worker checks EM_GETPASSWORDCHAR.
    assert_eq!(ctx2, None);
    // Stale probe from gen1 is rejected.
    assert_eq!(
        tracker.on_probe_result(gen1, "login.exe".to_string(), false),
        None
    );
    // Worker confirming non-password on gen2 transitions cleanly to is_password=false.
    assert_eq!(
        tracker.on_probe_result(gen2, "login.exe".to_string(), false),
        Some(WindowContext {
            process_name: "login.exe".to_string(),
            is_password: false,
        })
    );

    // Fast-path Password detection on object focus immediately emits FocusChanged(is_password=true).
    let (gen3, ctx3) = tracker.on_object_focus_with_probe(
        101,
        "login.exe".to_string(),
        FastPasswordProbe::Password,
    );
    assert_ne!(gen3, gen2);
    assert_eq!(
        ctx3,
        Some(WindowContext {
            process_name: "login.exe".to_string(),
            is_password: true,
        })
    );
    // Redundant worker confirmation with is_password=true does not emit duplicate FocusChanged.
    assert_eq!(
        tracker.on_probe_result(gen3, "login.exe".to_string(), true),
        None
    );
}

#[test]
fn bypass_key_latch_consumes_repeats_even_after_alt_released_and_resets_on_focus() {
    let mut latch = BypassKeyLatch::default();
    let alt = Modifiers {
        alt: true,
        ..Modifiers::default()
    };
    let none = Modifiers::default();

    // First Alt+` in Vietnamese mode triggers bypass once.
    assert_eq!(
        latch.on_key(VK_OEM_3, KeyState::Down, alt, true),
        BypassLatchAction::Trigger
    );
    // Autorepeat while Alt+` held is consumed without re-triggering.
    assert_eq!(
        latch.on_key(VK_OEM_3, KeyState::Down, alt, true),
        BypassLatchAction::Consume
    );
    // Even if user releases Alt first while still holding backtick, repeats stay consumed.
    assert_eq!(
        latch.on_key(VK_OEM_3, KeyState::Down, none, false),
        BypassLatchAction::Consume
    );
    // Matching KeyUp consumes once and clears the latch.
    assert_eq!(
        latch.on_key(VK_OEM_3, KeyState::Up, none, false),
        BypassLatchAction::Consume
    );
    // Subsequent plain backtick passes through normally.
    assert_eq!(
        latch.on_key(VK_OEM_3, KeyState::Down, none, true),
        BypassLatchAction::PassThrough
    );

    // Focus reset clears a wedged latch if KeyUp was lost.
    assert_eq!(
        latch.on_key(VK_OEM_3, KeyState::Down, alt, true),
        BypassLatchAction::Trigger
    );
    latch.reset();
    assert_eq!(
        latch.on_key(VK_OEM_3, KeyState::Down, none, true),
        BypassLatchAction::PassThrough
    );
}

#[test]
fn split_bypass_restore_events_preserves_alt_release_and_splits_notepad_edit() {
    let (pre_del, pre_ins) = split_bypass_restore_events(None, OutputStrategy::Backspace);
    assert_eq!(
        pre_del,
        vec![
            InjectEvent::CtrlDown,
            InjectEvent::CtrlUp,
            InjectEvent::AltLeftUp,
            InjectEvent::AltRightUp,
        ]
    );
    assert!(pre_ins.is_empty());

    let edit = Edit {
        backspaces: 1,
        insert: "ee".to_string(),
    };
    let (del_phase, ins_phase) =
        split_bypass_restore_events(Some(&edit), OutputStrategy::Backspace);
    assert_eq!(
        del_phase,
        vec![
            InjectEvent::CtrlDown,
            InjectEvent::CtrlUp,
            InjectEvent::AltLeftUp,
            InjectEvent::AltRightUp,
            InjectEvent::BackspaceDown,
            InjectEvent::BackspaceUp,
        ]
    );
    assert_eq!(
        ins_phase,
        vec![
            InjectEvent::UnicodeDown(u16::from(b'e')),
            InjectEvent::UnicodeUp(u16::from(b'e')),
            InjectEvent::UnicodeDown(u16::from(b'e')),
            InjectEvent::UnicodeUp(u16::from(b'e')),
        ]
    );
}
