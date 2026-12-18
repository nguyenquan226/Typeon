//! Tests for M2.2: VK keymap translation, self-injected event filtering,
//! UTF-16 `SendInput` batch generation, and end-to-end simulated Windows keystroke flow.

use ime_core::{
    KeyState, Modifiers, OutputStrategy, Session, SessionConfig, SessionEvent, SessionKey,
    SessionOutput,
};
use ime_engine::Edit;
use ime_platform_windows::inject::{
    InjectEvent, TrailingKey, build_bypass_restore_events, build_clipboard_paste_events,
    build_commit_events_with_strategy, build_edit_events, build_edit_events_with_strategy,
    is_extended_inject_event, normalize_clipboard_newlines, split_commit_events,
};
use ime_platform_windows::keymap::{
    INJECTED_EXTRA_INFO, VK_OEM_3, is_self_injected, is_word_bypass_hotkey, vk_to_session_key,
};
use ime_platform_windows::password::{ES_PASSWORD_STYLE, style_has_password_flag};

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

    // Navigation: Left (0x25), Home (0x24), Delete (0x2E)
    assert_eq!(
        vk_to_session_key(0x25, false, false),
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
