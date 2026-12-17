//! Tests for M2.2: VK keymap translation, self-injected event filtering,
//! UTF-16 `SendInput` batch generation, and end-to-end simulated Windows keystroke flow.

use ime_core::{
    KeyState, Modifiers, OutputStrategy, Session, SessionConfig, SessionEvent, SessionKey,
    SessionOutput,
};
use ime_engine::Edit;
use ime_platform_windows::inject::{
    InjectEvent, build_clipboard_paste_events, build_edit_events, build_edit_events_with_strategy,
};
use ime_platform_windows::keymap::{INJECTED_EXTRA_INFO, is_self_injected, vk_to_session_key};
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
                        | InjectEvent::ShiftDown
                        | InjectEvent::ShiftUp
                        | InjectEvent::LeftDown
                        | InjectEvent::LeftUp
                        | InjectEvent::CtrlDown
                        | InjectEvent::CtrlUp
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
