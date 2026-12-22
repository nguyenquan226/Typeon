//! Unicode text injection via Win32 `SendInput` (`KEYEVENTF_UNICODE`), supporting multiple
//! replacement strategies (`Backspace`, `AutocompleteFix`, `ShiftLeft`) and clipboard paste
//! with restoration for long or multiline macro expansions.

use ime_core::OutputStrategy;
use ime_engine::Edit;

/// Platform-independent representation of a single synthetic keyboard event to emit via `SendInput`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectEvent {
    /// Virtual Backspace key down.
    BackspaceDown,
    /// Virtual Backspace key up.
    BackspaceUp,
    /// Virtual Enter/Return key down (used for `\n` in multiline macros and commit trailing Enter).
    EnterDown,
    /// Virtual Enter/Return key up.
    EnterUp,
    /// Virtual Tab key down (used for commit trailing Tab).
    TabDown,
    /// Virtual Tab key up.
    TabUp,
    /// Virtual Shift key down (used by `ShiftLeft` strategy).
    ShiftDown,
    /// Virtual Shift key up.
    ShiftUp,
    /// Virtual Left Arrow key down (used by `ShiftLeft` strategy).
    LeftDown,
    /// Virtual Left Arrow key up.
    LeftUp,
    /// Virtual Control key down (used for clipboard paste `Ctrl+V`).
    CtrlDown,
    /// Virtual Control key up.
    CtrlUp,
    /// Virtual left Alt key up, releasing logical Alt state.
    AltLeftUp,
    /// Virtual right Alt key up, releasing logical Alt state.
    AltRightUp,
    /// Virtual `V` key down (used for clipboard paste `Ctrl+V`).
    KeyVDown,
    /// Virtual `V` key up.
    KeyVUp,
    /// UTF-16 code unit key down (`KEYEVENTF_UNICODE`).
    UnicodeDown(u16),
    /// UTF-16 code unit key up (`KEYEVENTF_UNICODE | KEYEVENTF_KEYUP`).
    UnicodeUp(u16),
}

/// Returns `true` when `event` represents a Win32 extended virtual key (such as navigation
/// arrows) that must carry `KEYEVENTF_EXTENDEDKEY` so `Shift+Left` selects text reliably
/// even while Num Lock is enabled.
#[must_use]
pub const fn is_extended_inject_event(event: InjectEvent) -> bool {
    matches!(event, InjectEvent::LeftDown | InjectEvent::LeftUp)
}

/// Normalizes bare `\n` line endings to Windows `\r\n` (CRLF) without doubling existing `\r\n`
/// sequences, ensuring `CF_UNICODETEXT` clipboard pastes break lines in classic Win32 `Edit`
/// controls as well as modern editors.
#[must_use]
pub fn normalize_clipboard_newlines(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut prev_cr = false;
    for ch in text.chars() {
        if ch == '\n' && !prev_cr {
            out.push('\r');
        }
        out.push(ch);
        prev_cr = ch == '\r';
    }
    out
}

/// Word-boundary key re-emitted at the end of a `CommitAndPass` edit so it never races
/// ahead of or interleaves with injected Backspaces and replacement characters.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrailingKey {
    /// A printable character (e.g. Space or punctuation).
    Char(char),
    /// The Enter / Return key.
    Enter,
    /// The Tab key.
    Tab,
}

/// Builds a Ctrl tap to suppress Alt menu activation.
#[must_use]
pub fn build_alt_menu_mask_events() -> Vec<InjectEvent> {
    vec![InjectEvent::CtrlDown, InjectEvent::CtrlUp]
}

/// Converts an [`Edit`] (plus an optional trailing character to re-emit after committing)
/// into [`InjectEvent`]s using the default [`OutputStrategy::Backspace`].
#[must_use]
pub fn build_edit_events(edit: &Edit, trailing_char: Option<char>) -> Vec<InjectEvent> {
    build_edit_events_with_strategy(edit, trailing_char, OutputStrategy::Backspace)
}

/// Converts an [`Edit`] (plus an optional trailing character) into [`InjectEvent`]s
/// using the selected [`OutputStrategy`].
#[must_use]
pub fn build_edit_events_with_strategy(
    edit: &Edit,
    trailing_char: Option<char>,
    strategy: OutputStrategy,
) -> Vec<InjectEvent> {
    build_commit_events_with_strategy(edit, trailing_char.map(TrailingKey::Char), strategy)
}

/// Only Notepad needs separate deletion and insertion batches (BUG-04).
#[must_use]
pub fn prefers_split_injection(process_name: &str) -> bool {
    process_name.eq_ignore_ascii_case("notepad.exe")
}

/// Splits an [`Edit`] and optional [`TrailingKey`] into `(delete_events, insert_events)` so
/// callers on Windows 11 Notepad (WinUI 3 / RichEdit) can separate deletion from Unicode
/// insertion and avoid dropped leading characters.
#[must_use]
pub fn split_commit_events(
    edit: &Edit,
    trailing: Option<TrailingKey>,
    strategy: OutputStrategy,
) -> (Vec<InjectEvent>, Vec<InjectEvent>) {
    split_commit_events_with_shift(edit, trailing, strategy, false)
}
/// Builds commit events while preserving a physically held Shift key.
#[must_use]
pub fn split_commit_events_with_shift(
    edit: &Edit,
    trailing: Option<TrailingKey>,
    strategy: OutputStrategy,
    physical_shift_down: bool,
) -> (Vec<InjectEvent>, Vec<InjectEvent>) {
    let mut delete_events = Vec::with_capacity(edit.backspaces * 2 + 4);
    append_delete_prefix(
        &mut delete_events,
        edit.backspaces,
        !edit.insert.is_empty(),
        strategy,
        physical_shift_down,
    );

    let mut insert_events = Vec::with_capacity(edit.insert.len() * 2 + 4);
    append_text_events(&mut insert_events, &edit.insert);
    if let Some(key) = trailing {
        append_trailing_key(&mut insert_events, key);
    }

    (delete_events, insert_events)
}

/// Converts an [`Edit`] and optional [`TrailingKey`] into a single [`InjectEvent`] sequence
/// with the trailing key placed after all deletions and replacement text.
#[must_use]
pub fn build_commit_events_with_strategy(
    edit: &Edit,
    trailing: Option<TrailingKey>,
    strategy: OutputStrategy,
) -> Vec<InjectEvent> {
    build_commit_events_with_shift(edit, trailing, strategy, false)
}
/// Builds commit events while preserving a physically held Shift key.
#[must_use]
pub fn build_commit_events_with_shift(
    edit: &Edit,
    trailing: Option<TrailingKey>,
    strategy: OutputStrategy,
    physical_shift_down: bool,
) -> Vec<InjectEvent> {
    let (mut delete_events, insert_events) =
        split_commit_events_with_shift(edit, trailing, strategy, physical_shift_down);
    delete_events.extend(insert_events);
    delete_events
}

/// Builds the Alt-mask/release prefix followed by an optional restore [`Edit`] for `FR-16`
/// (`Alt+\`` single-word bypass). Emitting `CtrlDown/CtrlUp` prevents Windows from focusing
/// the target window's menu bar when `Alt` is released, and releasing `Alt` before any
/// Backspace/Left events avoids triggering `Alt+Backspace` (Undo) or `Alt+Left` (Back).
#[must_use]
pub fn build_bypass_restore_events(
    edit: Option<&Edit>,
    strategy: OutputStrategy,
) -> Vec<InjectEvent> {
    let (mut phase1, phase2) = split_bypass_restore_events(edit, strategy);
    phase1.extend(phase2);
    phase1
}

/// Splits modifier release and deletion from word insertion for bypass restore.
#[must_use]
pub fn split_bypass_restore_events(
    edit: Option<&Edit>,
    strategy: OutputStrategy,
) -> (Vec<InjectEvent>, Vec<InjectEvent>) {
    let mut phase1 = vec![
        InjectEvent::CtrlDown,
        InjectEvent::CtrlUp,
        InjectEvent::AltLeftUp,
        InjectEvent::AltRightUp,
    ];
    if let Some(edit) = edit {
        let (delete_events, insert_events) =
            split_commit_events_with_shift(edit, None, strategy, false);
        phase1.extend(delete_events);
        (phase1, insert_events)
    } else {
        (phase1, Vec::new())
    }
}

/// Builds the delete prefix plus `Ctrl+V` (and optional trailing character) for clipboard paste.
#[must_use]
pub fn build_clipboard_paste_events(
    backspaces: usize,
    trailing_char: Option<char>,
    strategy: OutputStrategy,
) -> Vec<InjectEvent> {
    build_clipboard_paste_events_with_shift(
        backspaces,
        trailing_char.map(TrailingKey::Char),
        strategy,
        false,
    )
}

/// Temporarily releases held Shift around Ctrl+V and restores it before the trailing key.
#[must_use]
pub fn build_clipboard_paste_events_with_shift(
    backspaces: usize,
    trailing: Option<TrailingKey>,
    strategy: OutputStrategy,
    physical_shift_down: bool,
) -> Vec<InjectEvent> {
    let mut events = Vec::with_capacity(backspaces * 2 + 10);
    append_delete_prefix(&mut events, backspaces, true, strategy, physical_shift_down);
    if physical_shift_down {
        events.push(InjectEvent::ShiftUp);
    }
    events.push(InjectEvent::CtrlDown);
    events.push(InjectEvent::KeyVDown);
    events.push(InjectEvent::KeyVUp);
    events.push(InjectEvent::CtrlUp);
    if physical_shift_down {
        events.push(InjectEvent::ShiftDown);
    }
    if let Some(key) = trailing {
        append_trailing_key(&mut events, key);
    }
    events
}

fn append_trailing_key(events: &mut Vec<InjectEvent>, key: TrailingKey) {
    match key {
        TrailingKey::Char(ch) => append_char_events(events, ch),
        TrailingKey::Enter => {
            events.push(InjectEvent::EnterDown);
            events.push(InjectEvent::EnterUp);
        }
        TrailingKey::Tab => {
            events.push(InjectEvent::TabDown);
            events.push(InjectEvent::TabUp);
        }
    }
}

fn append_delete_prefix(
    events: &mut Vec<InjectEvent>,
    backspaces: usize,
    will_insert: bool,
    strategy: OutputStrategy,
    physical_shift_down: bool,
) {
    if backspaces == 0 {
        return;
    }

    match strategy {
        OutputStrategy::Backspace => {
            for _ in 0..backspaces {
                events.push(InjectEvent::BackspaceDown);
                events.push(InjectEvent::BackspaceUp);
            }
        }
        OutputStrategy::AutocompleteFix => {
            // Insert a neutral space sentinel first to clear any highlighted autocomplete tail
            // (Chrome/Edge address bar, Excel), then delete the sentinel plus `backspaces` chars.
            events.push(InjectEvent::UnicodeDown(u16::from(b' ')));
            events.push(InjectEvent::UnicodeUp(u16::from(b' ')));
            for _ in 0..=backspaces {
                events.push(InjectEvent::BackspaceDown);
                events.push(InjectEvent::BackspaceUp);
            }
        }
        OutputStrategy::ShiftLeft => {
            if !physical_shift_down {
                events.push(InjectEvent::ShiftDown);
            }
            for _ in 0..backspaces {
                events.push(InjectEvent::LeftDown);
                events.push(InjectEvent::LeftUp);
            }
            if !physical_shift_down {
                events.push(InjectEvent::ShiftUp);
            }
            // If nothing will overwrite the selection, press Backspace once to clear it.
            if !will_insert {
                events.push(InjectEvent::BackspaceDown);
                events.push(InjectEvent::BackspaceUp);
            }
        }
    }
}

fn append_text_events(events: &mut Vec<InjectEvent>, text: &str) {
    for ch in text.chars() {
        if ch == '\n' {
            events.push(InjectEvent::EnterDown);
            events.push(InjectEvent::EnterUp);
            continue;
        }
        if ch == '\r' {
            continue;
        }
        append_char_events(events, ch);
    }
}

fn append_char_events(events: &mut Vec<InjectEvent>, ch: char) {
    let mut utf16_buf = [0u16; 2];
    for unit in ch.encode_utf16(&mut utf16_buf).iter().copied() {
        events.push(InjectEvent::UnicodeDown(unit));
        events.push(InjectEvent::UnicodeUp(unit));
    }
}

/// Returns whether all clipboard formats can be preserved as plain text.
#[must_use]
pub fn can_preserve_clipboard_formats(formats: &[u32]) -> bool {
    formats
        .iter()
        .all(|format| matches!(format, 1 | 7 | 13 | 16))
}

/// Returns whether the clipboard still contains the data written by Typeon.
#[must_use]
pub fn should_restore_clipboard(written_seq: u32, current_seq: u32) -> bool {
    written_seq != 0 && written_seq == current_seq
}

#[cfg(windows)]
mod win32 {
    use core::mem::size_of;
    use core::ptr::copy_nonoverlapping;
    use std::sync::Mutex;
    use std::time::Duration;

    use ime_core::{OutputStrategy, prefers_clipboard_paste};
    use ime_engine::Edit;
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{
        CloseClipboard, EmptyClipboard, EnumClipboardFormats, GetClipboardData,
        GetClipboardSequenceNumber, OpenClipboard, SetClipboardData,
    };
    use windows::Win32::System::Memory::{
        GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
    };
    use windows::Win32::System::Ole::CF_UNICODETEXT;
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
        KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, SendInput, VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_LEFT,
        VK_LMENU, VK_RETURN, VK_RMENU, VK_SHIFT, VK_TAB, VK_V,
    };

    use super::{
        InjectEvent, TrailingKey, build_alt_menu_mask_events, build_bypass_restore_events,
        build_clipboard_paste_events_with_shift, build_commit_events_with_shift,
        can_preserve_clipboard_formats, is_extended_inject_event, normalize_clipboard_newlines,
        prefers_split_injection, should_restore_clipboard, split_bypass_restore_events,
        split_commit_events_with_shift,
    };
    use crate::keymap::INJECTED_EXTRA_INFO;

    static CLIPBOARD_LOCK: Mutex<()> = Mutex::new(());

    fn make_key_input(vk: VIRTUAL_KEY, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: INJECTED_EXTRA_INFO,
                },
            },
        }
    }

    fn send_events(events: Vec<InjectEvent>) -> Result<(), u32> {
        if events.is_empty() {
            return Ok(());
        }

        let inputs: Vec<INPUT> = events
            .into_iter()
            .map(|ev| match ev {
                InjectEvent::BackspaceDown => make_key_input(VK_BACK, 0, KEYBD_EVENT_FLAGS(0)),
                InjectEvent::BackspaceUp => make_key_input(VK_BACK, 0, KEYEVENTF_KEYUP),
                InjectEvent::EnterDown => make_key_input(VK_RETURN, 0, KEYBD_EVENT_FLAGS(0)),
                InjectEvent::EnterUp => make_key_input(VK_RETURN, 0, KEYEVENTF_KEYUP),
                InjectEvent::TabDown => make_key_input(VK_TAB, 0, KEYBD_EVENT_FLAGS(0)),
                InjectEvent::TabUp => make_key_input(VK_TAB, 0, KEYEVENTF_KEYUP),
                InjectEvent::ShiftDown => make_key_input(VK_SHIFT, 0, KEYBD_EVENT_FLAGS(0)),
                InjectEvent::ShiftUp => make_key_input(VK_SHIFT, 0, KEYEVENTF_KEYUP),
                InjectEvent::LeftDown => make_key_input(
                    VK_LEFT,
                    0,
                    if is_extended_inject_event(ev) {
                        KEYEVENTF_EXTENDEDKEY
                    } else {
                        KEYBD_EVENT_FLAGS(0)
                    },
                ),
                InjectEvent::LeftUp => make_key_input(
                    VK_LEFT,
                    0,
                    if is_extended_inject_event(ev) {
                        KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
                    } else {
                        KEYEVENTF_KEYUP
                    },
                ),
                InjectEvent::CtrlDown => make_key_input(VK_CONTROL, 0, KEYBD_EVENT_FLAGS(0)),
                InjectEvent::CtrlUp => make_key_input(VK_CONTROL, 0, KEYEVENTF_KEYUP),
                InjectEvent::AltLeftUp => make_key_input(VK_LMENU, 0, KEYEVENTF_KEYUP),
                InjectEvent::AltRightUp => make_key_input(VK_RMENU, 0, KEYEVENTF_KEYUP),
                InjectEvent::KeyVDown => make_key_input(VK_V, 0, KEYBD_EVENT_FLAGS(0)),
                InjectEvent::KeyVUp => make_key_input(VK_V, 0, KEYEVENTF_KEYUP),
                InjectEvent::UnicodeDown(unit) => {
                    make_key_input(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE)
                }
                InjectEvent::UnicodeUp(unit) => {
                    make_key_input(VIRTUAL_KEY(0), unit, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP)
                }
            })
            .collect();

        let cb_size = i32::try_from(size_of::<INPUT>()).unwrap_or(0);
        if cb_size == 0 {
            return Err(0);
        }

        // SAFETY: `inputs` is a valid contiguous slice of `INPUT` structs with exact `cb_size`.
        let sent = unsafe { SendInput(&inputs, cb_size) };
        if usize::try_from(sent).ok() == Some(inputs.len()) {
            Ok(())
        } else {
            Err(sent)
        }
    }

    /// Sends a Ctrl tap to suppress Alt menu activation.
    pub fn send_alt_menu_mask() -> Result<(), u32> {
        send_events(build_alt_menu_mask_events())
    }

    /// Sends the given [`Edit`] using the default [`OutputStrategy::Backspace`].
    pub fn send_edit(edit: &Edit, trailing_char: Option<char>) -> Result<(), u32> {
        send_edit_with_strategy(edit, trailing_char, OutputStrategy::Backspace)
    }

    /// Sends the Alt-mask/release prefix and optional word-restore [`Edit`] for `FR-16`.
    pub fn send_bypass_restore(edit: Option<&Edit>, strategy: OutputStrategy) -> Result<(), u32> {
        let events = build_bypass_restore_events(edit, strategy);
        send_events(events)
    }

    /// Sends a bypass restore using split injection for processes that require it.
    pub fn send_bypass_restore_for_process(
        edit: Option<&Edit>,
        strategy: OutputStrategy,
        process_name: &str,
    ) -> Result<(), u32> {
        if edit.is_none() || !prefers_split_injection(process_name) {
            return send_events(build_bypass_restore_events(edit, strategy));
        }
        let (phase1, phase2) = split_bypass_restore_events(edit, strategy);
        send_events(phase1)?;
        if !phase2.is_empty() {
            std::thread::sleep(Duration::from_millis(2));
            send_events(phase2)?;
        }
        Ok(())
    }

    /// Sends the given [`Edit`] using `strategy`, automatically switching to clipboard paste
    /// (with restoration of prior text clipboard contents) for long or multiline macro expansions.
    pub fn send_edit_with_strategy(
        edit: &Edit,
        trailing_char: Option<char>,
        strategy: OutputStrategy,
    ) -> Result<(), u32> {
        send_commit_with_strategy(edit, trailing_char.map(TrailingKey::Char), strategy)
    }

    /// Sends the given [`Edit`] and optional [`TrailingKey`] (`Char`, `Enter`, or `Tab`) using
    /// `strategy`, separating the deletion phase from insertion by a brief pause so Windows 11
    /// Notepad finishes applying Backspaces before receiving Unicode characters.
    pub fn send_commit_with_strategy(
        edit: &Edit,
        trailing: Option<TrailingKey>,
        strategy: OutputStrategy,
    ) -> Result<(), u32> {
        send_commit_for_process(edit, trailing, strategy, "notepad.exe", false)
    }
    /// Sends an edit with the foreground application's injection policy.
    pub fn send_edit_for_process(
        edit: &Edit,
        trailing_char: Option<char>,
        strategy: OutputStrategy,
        process_name: &str,
        physical_shift_down: bool,
    ) -> Result<(), u32> {
        send_commit_for_process(
            edit,
            trailing_char.map(TrailingKey::Char),
            strategy,
            process_name,
            physical_shift_down,
        )
    }
    /// Sends a single batch unless the target needs the Notepad workaround.
    pub fn send_commit_for_process(
        edit: &Edit,
        trailing: Option<TrailingKey>,
        strategy: OutputStrategy,
        process_name: &str,
        physical_shift_down: bool,
    ) -> Result<(), u32> {
        if prefers_clipboard_paste(&edit.insert)
            && paste_via_clipboard(edit, trailing, strategy, physical_shift_down).is_ok()
        {
            return Ok(());
        }

        if !prefers_split_injection(process_name) {
            return send_events(build_commit_events_with_shift(
                edit,
                trailing,
                strategy,
                physical_shift_down,
            ));
        }
        let (delete_events, insert_events) =
            split_commit_events_with_shift(edit, trailing, strategy, physical_shift_down);
        if !delete_events.is_empty() && !insert_events.is_empty() {
            send_events(delete_events)?;
            std::thread::sleep(Duration::from_millis(2));
            send_events(insert_events)
        } else if !delete_events.is_empty() {
            send_events(delete_events)
        } else {
            send_events(insert_events)
        }
    }

    fn snapshot_plain_text_clipboard() -> Result<Option<Vec<u16>>, ()> {
        // SAFETY: Opens the clipboard without claiming ownership of any window.
        if unsafe { OpenClipboard(None) }.is_err() {
            return Err(());
        }

        let result = (|| {
            let mut formats = Vec::new();
            let mut format = 0;
            for _ in 0..256 {
                // SAFETY: The clipboard is open on this thread.
                format = unsafe { EnumClipboardFormats(format) };
                if format == 0 {
                    break;
                }
                formats.push(format);
            }
            if format != 0 || !can_preserve_clipboard_formats(&formats) {
                return Err(());
            }
            if formats.is_empty() {
                return Ok(None);
            }

            // SAFETY: Clipboard is open on this thread; `CF_UNICODETEXT` yields an `HGLOBAL`.
            let handle =
                unsafe { GetClipboardData(u32::from(CF_UNICODETEXT.0)) }.map_err(|_| ())?;
            let hglobal = HGLOBAL(handle.0);
            // SAFETY: `hglobal` is a valid clipboard memory handle while the clipboard is open.
            let byte_len = unsafe { GlobalSize(hglobal) };
            if byte_len < 2 {
                return Err(());
            }
            // SAFETY: Locking `hglobal` returns a pointer valid until `GlobalUnlock`.
            let ptr = unsafe { GlobalLock(hglobal) };
            if ptr.is_null() {
                return Err(());
            }
            let u16_len = byte_len / 2;
            let mut copy = vec![0u16; u16_len];
            // SAFETY: `ptr` has at least `u16_len` `u16` elements; `copy` is non-overlapping.
            unsafe {
                copy_nonoverlapping(ptr.cast::<u16>(), copy.as_mut_ptr(), u16_len);
                let _ = GlobalUnlock(hglobal);
            }
            Ok(Some(copy))
        })();

        // SAFETY: Always close the clipboard after opening it.
        unsafe {
            let _ = CloseClipboard();
        }
        result
    }

    fn write_clipboard_utf16(units: &[u16]) -> Result<(), ()> {
        let mut with_nul = Vec::with_capacity(units.len() + 1);
        with_nul.extend_from_slice(units);
        if with_nul.last().copied() != Some(0) {
            with_nul.push(0);
        }

        let byte_len = with_nul.len().saturating_mul(size_of::<u16>());
        // SAFETY: Allocates moveable global memory as required by `SetClipboardData`.
        let hglobal = unsafe { GlobalAlloc(GMEM_MOVEABLE, byte_len) }.map_err(|_| ())?;
        // SAFETY: `hglobal` was just allocated with `byte_len` bytes.
        let ptr = unsafe { GlobalLock(hglobal) };
        if ptr.is_null() {
            // SAFETY: `hglobal` was not handed off to the clipboard and must be freed on error.
            let _ = unsafe { GlobalFree(Some(hglobal)) };
            return Err(());
        }
        // SAFETY: Non-overlapping copy into freshly allocated `hglobal`.
        unsafe {
            copy_nonoverlapping(with_nul.as_ptr(), ptr.cast::<u16>(), with_nul.len());
            let _ = GlobalUnlock(hglobal);
        }

        // SAFETY: Opens clipboard without claiming ownership of any window.
        if unsafe { OpenClipboard(None) }.is_err() {
            // SAFETY: `hglobal` was not handed off to the clipboard and must be freed on error.
            let _ = unsafe { GlobalFree(Some(hglobal)) };
            return Err(());
        }
        // SAFETY: Clipboard is open on this thread; `SetClipboardData` takes ownership of `hglobal` on success.
        let ok = unsafe {
            let _ = EmptyClipboard();
            SetClipboardData(u32::from(CF_UNICODETEXT.0), Some(HANDLE(hglobal.0))).is_ok()
        };
        // SAFETY: Always close clipboard after opening.
        unsafe {
            let _ = CloseClipboard();
        }
        if ok {
            Ok(())
        } else {
            // SAFETY: `SetClipboardData` failed, so we still own `hglobal` and must free it.
            let _ = unsafe { GlobalFree(Some(hglobal)) };
            Err(())
        }
    }

    fn paste_via_clipboard(
        edit: &Edit,
        trailing: Option<TrailingKey>,
        strategy: OutputStrategy,
        physical_shift_down: bool,
    ) -> Result<(), ()> {
        let _guard = CLIPBOARD_LOCK.try_lock().map_err(|_| ())?;
        let previous = snapshot_plain_text_clipboard()?;
        let normalized = normalize_clipboard_newlines(&edit.insert);
        let units: Vec<u16> = normalized.encode_utf16().collect();
        write_clipboard_utf16(&units)?;
        // SAFETY: Queries the clipboard sequence number without accessing memory.
        let written_seq = unsafe { GetClipboardSequenceNumber() };

        let events = build_clipboard_paste_events_with_shift(
            edit.backspaces,
            trailing,
            strategy,
            physical_shift_down,
        );
        let send_res = send_events(events).map_err(|_| ());

        // Restore previous clipboard text asynchronously after the target app processes Ctrl+V.
        let _ = std::thread::Builder::new()
            .name("typeon-clip-restore".to_string())
            .spawn(move || {
                std::thread::sleep(Duration::from_millis(80));
                let Ok(_guard) = CLIPBOARD_LOCK.lock() else {
                    return;
                };
                // SAFETY: Queries the clipboard sequence number without accessing memory.
                let current_seq = unsafe { GetClipboardSequenceNumber() };
                if should_restore_clipboard(written_seq, current_seq) {
                    if let Some(prev_units) = previous {
                        let _ = write_clipboard_utf16(&prev_units);
                    } else {
                        // SAFETY: Empty and close only after successfully opening the clipboard.
                        unsafe {
                            if OpenClipboard(None).is_ok() {
                                let _ = EmptyClipboard();
                                let _ = CloseClipboard();
                            }
                        }
                    }
                }
            });

        send_res
    }
}

#[cfg(windows)]
pub use win32::{
    send_alt_menu_mask, send_bypass_restore, send_bypass_restore_for_process,
    send_commit_for_process, send_commit_with_strategy, send_edit, send_edit_for_process,
    send_edit_with_strategy,
};
