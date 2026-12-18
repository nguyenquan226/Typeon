//! Win32 system tray icon (dynamic V/E badge), context menu, and single-instance app runner.

/// Width and height (in pixels) of the generated tray badge icon.
pub const BADGE_SIZE: usize = 16;

/// Tray menu command ID: toggle Vietnamese / English mode.
pub const CMD_TOGGLE_MODE: usize = 1001;
/// Tray menu command ID: switch input method to Telex.
pub const CMD_METHOD_TELEX: usize = 1002;
/// Tray menu command ID: switch input method to VNI.
pub const CMD_METHOD_VNI: usize = 1003;
/// Tray menu command ID: switch tone placement to Old style.
pub const CMD_TONE_OLD: usize = 1004;
/// Tray menu command ID: switch tone placement to New style.
pub const CMD_TONE_NEW: usize = 1005;
/// Tray menu command ID: toggle Start with Windows autostart.
pub const CMD_TOGGLE_AUTOSTART: usize = 1006;
/// Tray menu command ID: manually reinstall keyboard/mouse hooks.
pub const CMD_REINSTALL_HOOKS: usize = 1007;
/// Tray menu command ID: toggle spell checking and English auto-restore.
pub const CMD_TOGGLE_SPELL_CHECK: usize = 1008;
/// Tray menu command ID: exit Typeon cleanly.
pub const CMD_EXIT: usize = 1099;

/// Returns `true` when selecting `cmd` from the tray menu should keep the menu open
/// at the same position with updated checkmarks so the user can toggle multiple settings
/// in one visit (dismissed by clicking outside, pressing Escape, Reinstall hooks, or Exit).
#[must_use]
pub const fn should_reopen_tray_menu(cmd: usize) -> bool {
    matches!(
        cmd,
        CMD_TOGGLE_MODE
            | CMD_METHOD_TELEX
            | CMD_METHOD_VNI
            | CMD_TONE_OLD
            | CMD_TONE_NEW
            | CMD_TOGGLE_AUTOSTART
            | CMD_TOGGLE_SPELL_CHECK
    )
}

/// Builds a 16x16 BGRA pixel buffer for the system tray badge (`V` on red, `E` on slate-blue).
/// Pure Rust helper so the icon rendering can be unit-tested without Win32 GDI.
#[must_use]
pub fn build_badge_bgra(is_vietnamese: bool) -> [u8; BADGE_SIZE * BADGE_SIZE * 4] {
    // BGRA bytes: Red (#D32F2F) for Vietnamese, Slate (#455A64) for English.
    let bg: [u8; 4] = if is_vietnamese {
        [0x2F, 0x2F, 0xD3, 0xFF]
    } else {
        [0x64, 0x5A, 0x45, 0xFF]
    };
    let fg: [u8; 4] = [0xFF, 0xFF, 0xFF, 0xFF];

    // 16x16 bitmap glyph rows (1 = white letter pixel, 0 = background).
    let glyph: [&str; BADGE_SIZE] = if is_vietnamese {
        [
            "................",
            "................",
            "...##......##...",
            "...##......##...",
            "...##......##...",
            "....##....##....",
            "....##....##....",
            ".....##..##.....",
            ".....##..##.....",
            "......####......",
            "......####......",
            ".......##.......",
            ".......##.......",
            "................",
            "................",
            "................",
        ]
    } else {
        [
            "................",
            "................",
            "....########....",
            "....########....",
            "....##..........",
            "....##..........",
            "....#######.....",
            "....#######.....",
            "....##..........",
            "....##..........",
            "....##..........",
            "....########....",
            "....########....",
            "................",
            "................",
            "................",
        ]
    };

    let mut pixels = [0u8; BADGE_SIZE * BADGE_SIZE * 4];
    for (y, row) in glyph.iter().enumerate() {
        for (x, ch) in row.chars().enumerate().take(BADGE_SIZE) {
            let color = if ch == '#' { fg } else { bg };
            let offset = (y * BADGE_SIZE + x) * 4;
            if let Some(slot) = pixels.get_mut(offset..offset + 4) {
                slot.copy_from_slice(&color);
            }
        }
    }
    pixels
}

/// Presentation and interaction of a flyout row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowKind {
    /// A setting with a check mark.
    Toggle,
    /// A choice in a mutually exclusive group.
    Radio,
    /// A non-interactive divider.
    Separator,
    /// A command without a check mark.
    Action,
}

/// Vertical bounds of a single row in client pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MenuItemLayout {
    /// Command to invoke, absent for separators.
    pub command: Option<usize>,
    /// How to render the row.
    pub kind: RowKind,
    /// Inclusive top edge.
    pub top: i32,
    /// Exclusive bottom edge.
    pub bottom: i32,
}

/// Shared geometry for painting, pointer input and keyboard navigation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuLayout {
    /// Rows in display order.
    pub items: Vec<MenuItemLayout>,
    /// Client height including both margins.
    pub total_height: i32,
}

/// Flyout dimensions in client pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupMetrics {
    /// Height of each selectable row.
    pub row_height: i32,
    /// Space reserved for a divider.
    pub separator_height: i32,
    /// Margin above and below the list.
    pub vertical_padding: i32,
    /// Margin on each side of the content.
    pub horizontal_padding: i32,
    /// Space reserved for check marks and radio dots.
    pub indicator_width: i32,
    /// Minimum client width.
    pub min_width: i32,
}

impl PopupMetrics {
    /// Scales the baseline layout from 96 DPI.
    #[must_use]
    pub const fn for_dpi(dpi: u32) -> Self {
        Self {
            row_height: scale_px(28, dpi),
            separator_height: scale_px(9, dpi),
            vertical_padding: scale_px(4, dpi),
            horizontal_padding: scale_px(12, dpi),
            indicator_width: scale_px(24, dpi),
            min_width: scale_px(260, dpi),
        }
    }
}

/// Available monitor bounds in screen coordinates, excluding the taskbar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorkArea {
    /// Left edge.
    pub left: i32,
    /// Top edge.
    pub top: i32,
    /// Exclusive right edge.
    pub right: i32,
    /// Exclusive bottom edge.
    pub bottom: i32,
}

/// Outer window bounds in screen pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupRect {
    /// Left edge.
    pub x: i32,
    /// Top edge.
    pub y: i32,
    /// Width including the border.
    pub width: i32,
    /// Height including the border.
    pub height: i32,
}

/// Settings displayed together in a single frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrayMenuState {
    /// Effective V/E mode for the active application.
    pub mode: ime_core::InputMode,
    /// Current input method.
    pub input_method: ime_engine::InputMethodKind,
    /// Current tone placement.
    pub tone_style: ime_engine::ToneStyle,
    /// Whether spell checking is enabled.
    pub spell_check: bool,
    /// Whether Typeon starts at Windows login.
    pub autostart: bool,
}

/// Scales a 96-DPI measurement, keeping its original value for unknown DPI.
#[must_use]
pub const fn scale_px(value: i32, dpi: u32) -> i32 {
    if dpi == 0 {
        return value;
    }
    let scaled = (value as i64 * dpi as i64 + 48) / 96;
    if scaled > i32::MAX as i64 {
        i32::MAX
    } else if scaled < i32::MIN as i64 {
        i32::MIN
    } else {
        scaled as i32
    }
}

const MENU_ROWS: &[(Option<usize>, RowKind)] = {
    use RowKind::{Action, Radio, Separator, Toggle};
    &[
        (Some(CMD_TOGGLE_MODE), Action),
        (None, Separator),
        (Some(CMD_METHOD_TELEX), Radio),
        (Some(CMD_METHOD_VNI), Radio),
        (None, Separator),
        (Some(CMD_TONE_OLD), Radio),
        (Some(CMD_TONE_NEW), Radio),
        (None, Separator),
        (Some(CMD_TOGGLE_SPELL_CHECK), Toggle),
        (Some(CMD_TOGGLE_AUTOSTART), Toggle),
        (Some(CMD_REINSTALL_HOOKS), Action),
        (None, Separator),
        (Some(CMD_EXIT), Action),
    ]
};

/// Builds the tray's ordered command list with half-open vertical bounds.
#[must_use]
pub fn build_menu_layout(metrics: PopupMetrics) -> MenuLayout {
    let mut bottom = metrics.vertical_padding;
    let mut items = Vec::with_capacity(MENU_ROWS.len());
    for &(command, kind) in MENU_ROWS {
        let top = bottom;
        bottom = top.saturating_add(if kind == RowKind::Separator {
            metrics.separator_height
        } else {
            metrics.row_height
        });
        items.push(MenuItemLayout {
            command,
            kind,
            top,
            bottom,
        });
    }
    MenuLayout {
        items,
        total_height: bottom.saturating_add(metrics.vertical_padding),
    }
}

/// Anchors the window above or below the cursor and confines it to the monitor's work area.
#[must_use]
pub fn compute_popup_rect(
    anchor_x: i32,
    anchor_y: i32,
    width: i32,
    height: i32,
    work_area: WorkArea,
) -> PopupRect {
    let WorkArea {
        left,
        top,
        right,
        bottom,
    } = work_area;
    let above = anchor_y.saturating_sub(height);
    let y = if above >= top || anchor_y >= top.midpoint(bottom) {
        above
    } else {
        anchor_y
    };
    PopupRect {
        x: anchor_x.clamp(left, right.saturating_sub(width).max(left)),
        y: y.clamp(top, bottom.saturating_sub(height).max(top)),
        width,
        height,
    }
}

/// Returns the command under a client point, excluding margins and separators.
#[must_use]
pub fn hit_test_popup_row(layout: &MenuLayout, width: i32, x: i32, y: i32) -> Option<usize> {
    if !(0..width).contains(&x) || !(0..layout.total_height).contains(&y) {
        return None;
    }
    layout
        .items
        .iter()
        .find(|item| (item.top..item.bottom).contains(&y))?
        .command
}

/// Steps one selectable row backward for a negative delta, forward otherwise, with wraparound.
#[must_use]
pub fn next_selectable_row(
    layout: &MenuLayout,
    current: Option<usize>,
    delta: i32,
) -> Option<usize> {
    let mut selectable = layout
        .items
        .iter()
        .enumerate()
        .filter_map(|(i, item)| item.command.map(|_| i));
    if delta < 0 {
        let last = selectable.clone().next_back();
        selectable
            .rfind(|&i| current.is_none_or(|row| i < row))
            .or(last)
    } else {
        let first = selectable.clone().next();
        selectable
            .find(|&i| current.is_none_or(|row| i > row))
            .or(first)
    }
}

/// Whether to draw the command's radio dot or check mark in this frame.
#[must_use]
pub const fn is_command_checked(cmd: usize, state: TrayMenuState) -> bool {
    use ime_engine::{InputMethodKind, ToneStyle};
    match cmd {
        CMD_METHOD_TELEX => matches!(state.input_method, InputMethodKind::Telex),
        CMD_METHOD_VNI => matches!(state.input_method, InputMethodKind::Vni),
        CMD_TONE_OLD => matches!(state.tone_style, ToneStyle::Old),
        CMD_TONE_NEW => matches!(state.tone_style, ToneStyle::New),
        CMD_TOGGLE_SPELL_CHECK => state.spell_check,
        CMD_TOGGLE_AUTOSTART => state.autostart,
        _ => false,
    }
}

#[cfg(windows)]
mod win32 {
    use core::fmt;
    use core::mem::size_of;
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::rc::Rc;

    use ime_core::{InputMode, SessionConfig};
    use ime_engine::{InputMethodKind, ToneStyle};
    use windows::Win32::Foundation::{
        COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM,
    };
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, COLOR_3DSHADOW, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_MENU,
        COLOR_MENUTEXT, CreateBitmap, CreateCompatibleBitmap, CreateCompatibleDC,
        CreateFontIndirectW, DEFAULT_GUI_FONT, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER,
        DeleteDC, DrawTextW, EndPaint, FillRect, GetDeviceCaps, GetMonitorInfoW, GetStockObject,
        GetSysColor, GetSysColorBrush, GetTextExtentPoint32W, HBRUSH, HDC, HFONT, HGDIOBJ,
        InvalidateRect, LOGPIXELSY, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
        PAINTSTRUCT, SRCCOPY, SelectObject, SetBkMode, SetTextColor, TRANSPARENT,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::RemoteDesktop::{
        NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VIRTUAL_KEY, VK_DOWN,
        VK_ESCAPE, VK_RBUTTON, VK_RETURN, VK_SPACE, VK_UP,
    };
    use windows::Win32::UI::Shell::{
        NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
        NOTIFYICONIDENTIFIER, Shell_NotifyIconGetRect, Shell_NotifyIconW,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        AdjustWindowRectEx, CreateIconIndirect, CreateWindowExW, DefWindowProcW, DestroyWindow,
        DispatchMessageW, GetClientRect, GetCursorPos, GetForegroundWindow, GetMessageW, HICON,
        HWND_TOPMOST, ICONINFO, IDC_ARROW, IsWindowVisible, LoadCursorW, MSG, NONCLIENTMETRICSW,
        PBT_APMRESUMEAUTOMATIC, PBT_APMRESUMESUSPEND, PostMessageW, PostQuitMessage,
        RegisterClassW, RegisterWindowMessageW, SPI_GETNONCLIENTMETRICS, SW_HIDE, SW_SHOW,
        SWP_NOACTIVATE, SetForegroundWindow, SetWindowPos, ShowWindow, SystemParametersInfoW,
        TranslateMessage, WA_INACTIVE, WINDOW_EX_STYLE, WINDOW_STYLE, WM_ACTIVATE, WM_APP,
        WM_CANCELMODE, WM_CLOSE, WM_COMMAND, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
        WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_POWERBROADCAST, WM_RBUTTONDOWN, WM_RBUTTONUP,
        WM_WTSSESSION_CHANGE, WNDCLASSW, WS_BORDER, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
        WTS_SESSION_UNLOCK,
    };
    use windows::core::{Owned, w};

    use super::{
        BADGE_SIZE, CMD_EXIT, CMD_METHOD_TELEX, CMD_METHOD_VNI, CMD_REINSTALL_HOOKS,
        CMD_TOGGLE_AUTOSTART, CMD_TOGGLE_MODE, CMD_TOGGLE_SPELL_CHECK, CMD_TONE_NEW, CMD_TONE_OLD,
        MenuLayout, PopupMetrics, RowKind, TrayMenuState, WorkArea, build_badge_bgra,
        build_menu_layout, compute_popup_rect, hit_test_popup_row, is_command_checked,
        next_selectable_row, should_reopen_tray_menu,
    };
    use crate::hook::{
        HookError, WindowsHook, active_state, reinstall_active_hooks, set_active_input_method,
        set_active_spell_check, set_active_tone_style, snapshot_remembered_modes,
        toggle_active_mode,
    };
    use crate::single_instance::{DEFAULT_MUTEX_NAME, SingleInstanceError, SingleInstanceGuard};

    const WM_TRAY_ICON: u32 = WM_APP + 1;
    const WM_MODE_SYNC: u32 = WM_APP + 2;
    const WM_REINSTALL_HOOKS: u32 = WM_APP + 3;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const TRAY_UID: u32 = 1;
    const POPUP_STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_POPUP.0 | WS_BORDER.0);
    const POPUP_EX_STYLE: WINDOW_EX_STYLE = WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0);

    /// Snapshot of user-changeable preferences controlled from the tray menu.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub struct TrayPreferences {
        /// Active input method (Telex or VNI).
        pub input_method: InputMethodKind,
        /// Active tone placement style (Old or New).
        pub tone_style: ToneStyle,
        /// Whether spell checking and invalid-word restoration are enabled.
        pub spell_check: bool,
        /// Whether autostart on Windows login is enabled.
        pub autostart: bool,
    }

    type PrefsCallback = Box<dyn FnMut(TrayPreferences) + Send>;

    struct TrayState {
        hwnd: HWND,
        icon_v: Owned<HICON>,
        icon_e: Owned<HICON>,
        autostart: Cell<bool>,
        taskbar_created_msg: u32,
        on_prefs_changed: Cell<Option<PrefsCallback>>,
        popup: Popup,
    }

    // Both windows run on the message thread. Clone the handle before dispatch so
    // synchronous Win32 messages and preference callbacks can safely re-enter.
    thread_local! {
        static TRAY_STATE: RefCell<Option<Rc<TrayState>>> = const { RefCell::new(None) };
    }

    fn tray_state() -> Option<Rc<TrayState>> {
        TRAY_STATE.with_borrow(Clone::clone)
    }

    /// Errors returned by [`run_tray_app`].
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum TrayAppError {
        /// Another Typeon instance is already running.
        SingleInstance(SingleInstanceError),
        /// Failed to install keyboard/mouse hooks.
        Hook(HookError),
        /// Failed to create the hidden tray window or icon.
        Win32(String),
    }

    impl fmt::Display for TrayAppError {
        fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            match self {
                Self::SingleInstance(e) => write!(f, "{e}"),
                Self::Hook(e) => write!(f, "{e}"),
                Self::Win32(msg) => write!(f, "Win32 tray error: {msg}"),
            }
        }
    }

    impl std::error::Error for TrayAppError {}

    fn create_badge_icon(is_vietnamese: bool) -> Result<Owned<HICON>, TrayAppError> {
        let pixels = build_badge_bgra(is_vietnamese);
        let mask_bits = [0u8; BADGE_SIZE * BADGE_SIZE / 8];
        let size = BADGE_SIZE as i32;

        // SAFETY: The buffers hold a 32-bit color bitmap and a 1-bit mask of the given size.
        // CreateIconIndirect copies both, so their owned handles can drop on return.
        unsafe {
            let color = Owned::new(CreateBitmap(
                size,
                size,
                1,
                32,
                Some(pixels.as_ptr().cast()),
            ));
            let mask = Owned::new(CreateBitmap(
                size,
                size,
                1,
                1,
                Some(mask_bits.as_ptr().cast()),
            ));
            if color.is_invalid() || mask.is_invalid() {
                return Err(TrayAppError::Win32("CreateBitmap failed".into()));
            }
            let icon = CreateIconIndirect(&ICONINFO {
                fIcon: true.into(),
                hbmMask: *mask,
                hbmColor: *color,
                ..Default::default()
            })
            .map_err(|e| TrayAppError::Win32(format!("CreateIconIndirect failed: {e}")))?;
            Ok(Owned::new(icon))
        }
    }

    fn write_tooltip(buf: &mut [u16; 128], text: &str) {
        buf.fill(0);
        for (dst, src) in buf.iter_mut().zip(text.encode_utf16()).take(127) {
            *dst = src;
        }
    }

    fn update_tray_icon(hwnd: HWND, icon: HICON, mode: InputMode, add: bool) {
        let mut nid = NOTIFYICONDATAW {
            cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).unwrap_or(0),
            hWnd: hwnd,
            uID: TRAY_UID,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_TRAY_ICON,
            hIcon: icon,
            ..NOTIFYICONDATAW::default()
        };
        let tip = match mode {
            InputMode::Vietnamese => "Typeon — Vietnamese (V)",
            InputMode::English => "Typeon — English (E)",
        };
        write_tooltip(&mut nid.szTip, tip);

        let action = if add { NIM_ADD } else { NIM_MODIFY };
        // SAFETY: `nid` is a properly initialized `NOTIFYICONDATAW` with matching `cbSize`.
        unsafe {
            let _ = Shell_NotifyIconW(action, &nid);
        }
    }

    fn remove_tray_icon(hwnd: HWND) {
        let nid = NOTIFYICONDATAW {
            cbSize: u32::try_from(size_of::<NOTIFYICONDATAW>()).unwrap_or(0),
            hWnd: hwnd,
            uID: TRAY_UID,
            ..NOTIFYICONDATAW::default()
        };
        // SAFETY: `nid` identifies the tray icon previously registered with `TRAY_UID`.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
        }
    }

    impl TrayState {
        fn sync_icon(&self, mode: InputMode, add: bool) {
            let icon = match mode {
                InputMode::Vietnamese => *self.icon_v,
                InputMode::English => *self.icon_e,
            };
            update_tray_icon(self.hwnd, icon, mode, add);
        }

        fn snapshot(&self) -> TrayMenuState {
            let (mode, input_method, tone_style, spell_check) = active_state().unwrap_or((
                InputMode::Vietnamese,
                InputMethodKind::Telex,
                ToneStyle::Old,
                true,
            ));
            TrayMenuState {
                mode,
                input_method,
                tone_style,
                spell_check,
                autostart: self.autostart.get(),
            }
        }

        fn notify_prefs_changed(&self) {
            if let Some(mut callback) = self.on_prefs_changed.take() {
                let state = self.snapshot();
                callback(TrayPreferences {
                    input_method: state.input_method,
                    tone_style: state.tone_style,
                    spell_check: state.spell_check,
                    autostart: state.autostart,
                });
                self.on_prefs_changed.set(Some(callback));
            }
        }

        fn handle_tray_command(&self, cmd: usize) {
            match cmd {
                CMD_TOGGLE_MODE => {
                    // The mode callback posts WM_MODE_SYNC for the badge.
                    let _ = toggle_active_mode();
                    return;
                }
                CMD_METHOD_TELEX => set_active_input_method(InputMethodKind::Telex),
                CMD_METHOD_VNI => set_active_input_method(InputMethodKind::Vni),
                CMD_TONE_OLD => set_active_tone_style(ToneStyle::Old),
                CMD_TONE_NEW => set_active_tone_style(ToneStyle::New),
                CMD_TOGGLE_SPELL_CHECK => set_active_spell_check(!self.snapshot().spell_check),
                CMD_TOGGLE_AUTOSTART => self.autostart.set(!self.autostart.get()),
                CMD_REINSTALL_HOOKS => {
                    let _ = reinstall_active_hooks(false);
                    return;
                }
                CMD_EXIT => {
                    // SAFETY: Signals the UI thread message loop to exit cleanly.
                    unsafe { PostQuitMessage(0) };
                    return;
                }
                _ => return,
            }
            self.notify_prefs_changed();
        }

        fn invoke(&self, cmd: usize) {
            if should_reopen_tray_menu(cmd) {
                self.handle_tray_command(cmd);
                self.popup.invalidate_if_visible();
            } else {
                self.popup.hide();
                self.handle_tray_command(cmd);
            }
        }
    }

    fn label(cmd: usize, mode: InputMode) -> Vec<u16> {
        let text = match cmd {
            CMD_TOGGLE_MODE => match mode {
                InputMode::Vietnamese => "Mode: Vietnamese (V) — Switch to E",
                InputMode::English => "Mode: English (E) — Switch to V",
            },
            CMD_METHOD_TELEX => "Telex",
            CMD_METHOD_VNI => "VNI",
            CMD_TONE_OLD => "Old tone style (hòa, thúy)",
            CMD_TONE_NEW => "New tone style (hoà, thuý)",
            CMD_TOGGLE_SPELL_CHECK => "Spell check & restore English",
            CMD_TOGGLE_AUTOSTART => "Start with Windows",
            CMD_REINSTALL_HOOKS => "Reinstall hooks",
            CMD_EXIT => "Exit Typeon",
            _ => "",
        };
        text.encode_utf16().collect()
    }

    struct MemoryDc(HDC);

    impl MemoryDc {
        fn new(source: Option<HDC>) -> Option<Self> {
            // SAFETY: The source is either a live paint DC or None for the screen.
            let dc = unsafe { CreateCompatibleDC(source) };
            (!dc.is_invalid()).then(|| Self(dc))
        }
    }

    impl Drop for MemoryDc {
        fn drop(&mut self) {
            // SAFETY: Each compatible DC is owned only by this guard.
            unsafe {
                let _ = DeleteDC(self.0);
            }
        }
    }

    struct Selection(HDC, HGDIOBJ);

    impl Selection {
        fn new(dc: HDC, object: HGDIOBJ) -> Option<Self> {
            // SAFETY: Callers keep the DC and selected bitmap or font alive until restoration.
            let previous = unsafe { SelectObject(dc, object) };
            (!previous.is_invalid()).then(|| Self(dc, previous))
        }
    }

    impl Drop for Selection {
        fn drop(&mut self) {
            // SAFETY: Restore before the selected object or the memory DC is dropped.
            unsafe {
                let _ = SelectObject(self.0, self.1);
            }
        }
    }

    struct Paint(HWND, PAINTSTRUCT);

    impl Drop for Paint {
        fn drop(&mut self) {
            // SAFETY: This structure belongs to the matching BeginPaint call on the UI thread.
            unsafe {
                let _ = EndPaint(self.0, &self.1);
            }
        }
    }

    fn menu_font() -> Option<Owned<HFONT>> {
        let mut metrics = NONCLIENTMETRICSW {
            cbSize: size_of::<NONCLIENTMETRICSW>() as u32,
            ..Default::default()
        };
        // SAFETY: The output buffer has the advertised size. Only a newly created font is owned.
        unsafe {
            SystemParametersInfoW(
                SPI_GETNONCLIENTMETRICS,
                metrics.cbSize,
                Some((&raw mut metrics).cast()),
                Default::default(),
            )
            .ok()?;
            let font = CreateFontIndirectW(&metrics.lfMenuFont);
            (!font.is_invalid()).then(|| Owned::new(font))
        }
    }

    struct Popup {
        hwnd: HWND,
        font: Option<Owned<HFONT>>,
        metrics: PopupMetrics,
        layout: MenuLayout,
        width: i32,
        hovered_row: Cell<Option<usize>>,
        pressed_cmd: Cell<Option<usize>>,
        tracking_mouse: Cell<bool>,
        suppress_next_rbuttonup: Cell<bool>,
        prev_foreground_hwnd: Cell<HWND>,
    }

    impl Popup {
        fn font_handle(font: Option<&HFONT>) -> HGDIOBJ {
            match font {
                Some(font) => (*font).into(),
                // SAFETY: The stock font is borrowed from Windows and never deleted.
                None => unsafe { GetStockObject(DEFAULT_GUI_FONT) },
            }
        }

        fn new(hwnd: HWND) -> Result<Self, TrayAppError> {
            let font = menu_font();
            let dc = MemoryDc::new(None)
                .ok_or_else(|| TrayAppError::Win32("CreateCompatibleDC failed".into()))?;
            let _selection = Selection::new(dc.0, Self::font_handle(font.as_deref()))
                .ok_or_else(|| TrayAppError::Win32("Cannot select menu font".into()))?;
            // SAFETY: This screen-compatible DC uses the same logical units as the system menu font.
            let dpi = unsafe { GetDeviceCaps(Some(dc.0), LOGPIXELSY) };
            let mut metrics = PopupMetrics::for_dpi(dpi.max(0) as u32);
            let mut width = metrics.min_width;
            let labels = super::MENU_ROWS
                .iter()
                .filter_map(|&(command, _)| command)
                .map(|cmd| label(cmd, InputMode::Vietnamese))
                .chain([label(CMD_TOGGLE_MODE, InputMode::English)]);
            for text in labels {
                let mut size = SIZE::default();
                // SAFETY: The text slice and output size are valid for the duration of the call.
                if unsafe { GetTextExtentPoint32W(dc.0, &text, &mut size) }.as_bool() {
                    width = width
                        .max(size.cx + metrics.indicator_width + 2 * metrics.horizontal_padding);
                    metrics.row_height = metrics
                        .row_height
                        .max(size.cy + 2 * metrics.vertical_padding);
                }
            }
            Ok(Self {
                hwnd,
                font,
                metrics,
                layout: build_menu_layout(metrics),
                width,
                hovered_row: Cell::default(),
                pressed_cmd: Cell::default(),
                tracking_mouse: Cell::default(),
                suppress_next_rbuttonup: Cell::default(),
                prev_foreground_hwnd: Cell::default(),
            })
        }

        fn paint(&self, state: TrayMenuState) {
            let mut paint = Paint(self.hwnd, PAINTSTRUCT::default());
            let mut client = RECT::default();
            // SAFETY: The window is handling WM_PAINT and both output structures are writable.
            let paint_dc = unsafe { BeginPaint(self.hwnd, &mut paint.1) };
            // SAFETY: The popup is live and client points to a local RECT.
            if paint_dc.is_invalid() || unsafe { GetClientRect(self.hwnd, &mut client) }.is_err() {
                return;
            }
            let (w, h) = (client.right, client.bottom);
            if w <= 0 || h <= 0 {
                return;
            }
            let Some(memory) = MemoryDc::new(Some(paint_dc)) else {
                return;
            };
            // SAFETY: Match the display format, not the memory DC's default monochrome bitmap.
            let bitmap = unsafe { Owned::new(CreateCompatibleBitmap(paint_dc, w, h)) };
            if bitmap.is_invalid() {
                return;
            }
            let dc = memory.0;
            let Some(_bitmap) = Selection::new(dc, (*bitmap).into()) else {
                return;
            };
            let Some(_font) = Selection::new(dc, Self::font_handle(self.font.as_deref())) else {
                return;
            };
            self.draw(dc, client, state);
            // SAFETY: Both DCs are live, and the selected bitmap covers the full client area.
            unsafe {
                let _ = BitBlt(paint_dc, 0, 0, w, h, Some(dc), 0, 0, SRCCOPY);
            }
        }

        fn draw(&self, dc: HDC, client: RECT, state: TrayMenuState) {
            let padding = self.metrics.horizontal_padding;
            let text_left = padding + self.metrics.indicator_width;
            let flags = DT_SINGLELINE | DT_VCENTER | DT_LEFT | DT_NOPREFIX;
            // SAFETY: The offscreen DC has a selected bitmap and font. System brushes are
            // borrowed, and DrawTextW receives writable UTF-16 slices without DT_MODIFYSTRING.
            unsafe {
                FillRect(dc, &client, GetSysColorBrush(COLOR_MENU));
                SetBkMode(dc, TRANSPARENT);
                for (index, item) in self.layout.items.iter().enumerate() {
                    let Some(cmd) = item.command else {
                        let y = item.top.midpoint(item.bottom);
                        let line = RECT {
                            left: padding,
                            top: y,
                            right: client.right - padding,
                            bottom: y + 1,
                        };
                        FillRect(dc, &line, GetSysColorBrush(COLOR_3DSHADOW));
                        continue;
                    };
                    let mut row = RECT {
                        left: 0,
                        right: client.right,
                        top: item.top,
                        bottom: item.bottom,
                    };
                    let color = if self.hovered_row.get() == Some(index) {
                        FillRect(dc, &row, GetSysColorBrush(COLOR_HIGHLIGHT));
                        COLOR_HIGHLIGHTTEXT
                    } else {
                        COLOR_MENUTEXT
                    };
                    SetTextColor(dc, COLORREF(GetSysColor(color)));
                    if is_command_checked(cmd, state) {
                        let mut mark = [if item.kind == RowKind::Radio {
                            '●'
                        } else {
                            '✓'
                        } as u16];
                        let mut indicator = RECT {
                            left: padding,
                            right: text_left,
                            ..row
                        };
                        DrawTextW(dc, &mut mark, &mut indicator, flags);
                    }
                    row.left = text_left;
                    row.right -= padding;
                    DrawTextW(dc, &mut label(cmd, state.mode), &mut row, flags);
                }
            }
        }

        fn visible(&self) -> bool {
            // SAFETY: The popup belongs to the UI thread.
            unsafe { IsWindowVisible(self.hwnd).as_bool() }
        }

        fn invalidate(&self) {
            // SAFETY: Request a full client repaint without a separate background erase.
            unsafe {
                let _ = InvalidateRect(Some(self.hwnd), None, false);
            }
        }

        fn invalidate_if_visible(&self) {
            if self.visible() {
                self.invalidate();
            }
        }

        fn show(&self) {
            let mut point = POINT::default();
            let mut monitor = MONITORINFO {
                cbSize: size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            let mut bounds = RECT {
                right: self.width,
                bottom: self.layout.total_height,
                ..Default::default()
            };
            // SAFETY: The output structures are initialized and the styles match CreateWindowExW.
            unsafe {
                self.prev_foreground_hwnd.set(GetForegroundWindow());
                if GetCursorPos(&mut point).is_err()
                    || !GetMonitorInfoW(
                        MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST),
                        &mut monitor,
                    )
                    .as_bool()
                    || AdjustWindowRectEx(&mut bounds, POPUP_STYLE, false, POPUP_EX_STYLE).is_err()
                {
                    return;
                }
            }
            let RECT {
                left,
                top,
                right,
                bottom,
            } = monitor.rcWork;
            let rect = compute_popup_rect(
                point.x,
                point.y,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                WorkArea {
                    left,
                    top,
                    right,
                    bottom,
                },
            );
            // SAFETY: No state borrow is held while positioning and activating the live popup.
            unsafe {
                if SetWindowPos(
                    self.hwnd,
                    Some(HWND_TOPMOST),
                    rect.x,
                    rect.y,
                    rect.width,
                    rect.height,
                    SWP_NOACTIVATE,
                )
                .is_err()
                {
                    return;
                }
                let _ = ShowWindow(self.hwnd, SW_SHOW);
                let _ = SetForegroundWindow(self.hwnd);
            }
            self.invalidate();
        }

        fn reset_input(&self) {
            self.hovered_row.set(None);
            self.pressed_cmd.set(None);
            self.tracking_mouse.set(false);
        }

        fn hide(&self) {
            self.reset_input();
            if self.visible() {
                // SAFETY: Hiding this UI-thread window retains its handle for the next opening.
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
            }
        }

        fn on_tray_mouse(&self, msg: u32) {
            match msg {
                WM_RBUTTONDOWN if self.visible() => {
                    self.suppress_next_rbuttonup.set(true);
                    self.hide();
                }
                WM_RBUTTONUP if !self.suppress_next_rbuttonup.replace(false) => {
                    if self.visible() {
                        self.hide();
                    } else {
                        self.show();
                    }
                }
                WM_LBUTTONUP => {
                    let _ = toggle_active_mode();
                    self.invalidate_if_visible();
                }
                _ => {}
            }
        }

        fn deactivate(&self, tray: HWND) {
            // Explorer can deactivate the popup before sending the tray button-down.
            let id = NOTIFYICONIDENTIFIER {
                cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: tray,
                uID: TRAY_UID,
                ..Default::default()
            };
            let mut cursor = POINT::default();
            // SAFETY: The icon identifier matches the registered tray icon and cursor is writable.
            unsafe {
                if GetAsyncKeyState(i32::from(VK_RBUTTON.0)) < 0
                    && GetCursorPos(&mut cursor).is_ok()
                    && let Ok(rect) = Shell_NotifyIconGetRect(&id)
                    && (rect.left..rect.right).contains(&cursor.x)
                    && (rect.top..rect.bottom).contains(&cursor.y)
                {
                    self.suppress_next_rbuttonup.set(true);
                }
            }
            self.hide();
        }

        fn hit(&self, point: LPARAM) -> Option<usize> {
            let x = i32::from(point.0 as i16);
            let y = i32::from((point.0 >> 16) as i16);
            hit_test_popup_row(&self.layout, self.width, x, y)
        }

        fn mouse_move(&self, point: LPARAM) {
            if !self.tracking_mouse.get() {
                let mut event = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: self.hwnd,
                    ..Default::default()
                };
                // SAFETY: The sized tracking request targets this live UI-thread window.
                self.tracking_mouse
                    .set(unsafe { TrackMouseEvent(&mut event) }.is_ok());
            }
            let row = self.hit(point).and_then(|cmd| {
                self.layout
                    .items
                    .iter()
                    .position(|i| i.command == Some(cmd))
            });
            if self.hovered_row.replace(row) != row {
                self.invalidate();
            }
        }

        fn key_down(&self, key: VIRTUAL_KEY) -> Option<usize> {
            match key {
                VK_ESCAPE => {
                    let previous = self.prev_foreground_hwnd.get();
                    // SAFETY: Restore only on explicit cancellation while we still own foreground.
                    let restore =
                        !previous.is_invalid() && unsafe { GetForegroundWindow() } == self.hwnd;
                    self.hide();
                    if restore {
                        // SAFETY: Windows validates the saved handle if the previous window closed.
                        unsafe {
                            let _ = SetForegroundWindow(previous);
                        }
                    }
                }
                VK_UP | VK_DOWN => {
                    let delta = if key == VK_UP { -1 } else { 1 };
                    self.hovered_row.set(next_selectable_row(
                        &self.layout,
                        self.hovered_row.get(),
                        delta,
                    ));
                    self.invalidate();
                }
                VK_RETURN | VK_SPACE => {
                    return self.layout.items.get(self.hovered_row.get()?)?.command;
                }
                _ => {}
            }
            None
        }
    }

    unsafe extern "system" fn popup_wnd_proc(
        hwnd: HWND,
        msg: u32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        let handled = catch_unwind(AssertUnwindSafe(|| {
            if msg == WM_ERASEBKGND {
                return Some(LRESULT(1));
            }
            let tray = tray_state()?;
            let popup = &tray.popup;
            match msg {
                WM_PAINT => popup.paint(tray.snapshot()),
                WM_MOUSEMOVE => popup.mouse_move(l_param),
                WM_MOUSELEAVE => {
                    popup.tracking_mouse.set(false);
                    popup.hovered_row.set(None);
                    popup.invalidate();
                }
                WM_LBUTTONDOWN => popup.pressed_cmd.set(popup.hit(l_param)),
                WM_LBUTTONUP => {
                    if let Some(cmd) = popup.pressed_cmd.take()
                        && popup.hit(l_param) == Some(cmd)
                    {
                        tray.invoke(cmd);
                    }
                }
                WM_KEYDOWN => {
                    if let Some(cmd) = popup.key_down(VIRTUAL_KEY(w_param.0 as u16)) {
                        tray.invoke(cmd);
                    }
                }
                WM_ACTIVATE if w_param.0 & 0xffff == WA_INACTIVE as usize => {
                    popup.deactivate(tray.hwnd)
                }
                WM_RBUTTONUP | WM_CANCELMODE | WM_CLOSE => popup.hide(),
                WM_DESTROY => popup.reset_input(),
                _ => return None,
            }
            Some(LRESULT(0))
        }));
        match handled {
            Ok(Some(result)) => result,
            // SAFETY: Forward unhandled messages to the default procedure for this window.
            _ => unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) },
        }
    }

    unsafe extern "system" fn tray_wnd_proc(
        hwnd: HWND,
        msg: u32,
        w_param: WPARAM,
        l_param: LPARAM,
    ) -> LRESULT {
        let handled = catch_unwind(AssertUnwindSafe(|| {
            let Some(tray) = tray_state() else {
                return false;
            };
            if tray.taskbar_created_msg != 0 && msg == tray.taskbar_created_msg {
                tray.sync_icon(tray.snapshot().mode, true);
                return true;
            }

            match msg {
                WM_TRAY_ICON => {
                    tray.popup.on_tray_mouse((l_param.0 & 0xffff) as u32);
                    true
                }
                WM_MODE_SYNC => {
                    let mode = if w_param.0 == 0 {
                        InputMode::Vietnamese
                    } else {
                        InputMode::English
                    };
                    tray.sync_icon(mode, false);
                    tray.popup.invalidate_if_visible();
                    true
                }
                WM_REINSTALL_HOOKS => {
                    let _ = reinstall_active_hooks(true);
                    true
                }
                WM_WTSSESSION_CHANGE => {
                    if u32::try_from(w_param.0).ok() == Some(WTS_SESSION_UNLOCK) {
                        let _ = reinstall_active_hooks(true);
                    }
                    true
                }
                WM_POWERBROADCAST => {
                    if matches!(
                        u32::try_from(w_param.0).ok(),
                        Some(PBT_APMRESUMEAUTOMATIC | PBT_APMRESUMESUSPEND)
                    ) {
                        let _ = reinstall_active_hooks(true);
                    }
                    true
                }
                WM_COMMAND => {
                    let cmd = w_param.0 & 0xFFFF;
                    tray.invoke(cmd);
                    true
                }
                WM_DESTROY => {
                    remove_tray_icon(hwnd);
                    // SAFETY: Signals the UI thread message loop to exit cleanly.
                    unsafe { PostQuitMessage(0) };
                    true
                }
                _ => false,
            }
        }))
        .unwrap_or(false);

        if handled {
            LRESULT(0)
        } else {
            // SAFETY: Default Win32 window procedure for unhandled messages.
            unsafe { DefWindowProcW(hwnd, msg, w_param, l_param) }
        }
    }

    #[derive(Default)]
    struct TrayCleanup {
        hwnd: HWND,
        popup: HWND,
        wts_registered: bool,
    }

    impl Drop for TrayCleanup {
        fn drop(&mut self) {
            // SAFETY: Both windows and the optional registration belong to this thread.
            unsafe {
                if self.wts_registered {
                    let _ = WTSUnRegisterSessionNotification(self.hwnd);
                }
                if !self.popup.is_invalid() {
                    let _ = DestroyWindow(self.popup);
                }
                let _ = DestroyWindow(self.hwnd);
            }
            // Drop the owned menu font and badge icons after the last window message.
            TRAY_STATE.take();
        }
    }

    /// Runs the full Windows tray application: acquires the single-instance mutex, creates the
    /// V/E system tray icon & menu, installs keyboard/mouse/focus hooks, and pumps the Win32 loop.
    ///
    /// Returns the final map of remembered per-application V/E modes on clean exit so the caller
    /// can persist `state.toml`.
    pub fn run_tray_app(
        config: SessionConfig,
        remembered_modes: HashMap<String, InputMode>,
        initial_autostart: bool,
        on_prefs_changed: Option<PrefsCallback>,
    ) -> Result<HashMap<String, InputMode>, TrayAppError> {
        let _instance = SingleInstanceGuard::acquire(DEFAULT_MUTEX_NAME)
            .map_err(TrayAppError::SingleInstance)?;

        // SAFETY: Queries the current executable module handle.
        let module = unsafe { GetModuleHandleW(None) }
            .map_err(|e| TrayAppError::Win32(format!("GetModuleHandleW failed: {e}")))?;
        let hinstance = HINSTANCE(module.0);
        let class_name = w!("TypeonTrayWindowClass");

        let wc = WNDCLASSW {
            lpfnWndProc: Some(tray_wnd_proc),
            hInstance: hinstance,
            lpszClassName: class_name,
            ..WNDCLASSW::default()
        };
        // SAFETY: `wc` is valid and `class_name` is a static UTF-16 literal.
        let _ = unsafe { RegisterClassW(&wc) };

        // SAFETY: Creates a hidden top-level window to own the tray icon and popup menu.
        let hwnd = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE(0),
                class_name,
                w!("Typeon"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(hinstance),
                None,
            )
        }
        .map_err(|e| TrayAppError::Win32(format!("CreateWindowExW failed: {e}")))?;

        let mut cleanup = TrayCleanup {
            hwnd,
            ..Default::default()
        };
        let popup_class = WNDCLASSW {
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: hinstance,
            lpszClassName: w!("TypeonTrayPopupClass"),
            hbrBackground: HBRUSH::default(),
            // SAFETY: IDC_ARROW designates a shared system cursor.
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW) }.unwrap_or_default(),
            ..Default::default()
        };
        // SAFETY: The class name and procedure live for the process lifetime. The popup
        // is created hidden and owned by the tray window on the same UI thread.
        cleanup.popup = unsafe {
            let _ = RegisterClassW(&popup_class);
            CreateWindowExW(
                POPUP_EX_STYLE,
                popup_class.lpszClassName,
                w!("Typeon"),
                POPUP_STYLE,
                0,
                0,
                0,
                0,
                Some(hwnd),
                None,
                Some(hinstance),
                None,
            )
        }
        .map_err(|e| TrayAppError::Win32(format!("Create popup failed: {e}")))?;

        let tray = Rc::new(TrayState {
            hwnd,
            icon_v: create_badge_icon(true)?,
            icon_e: create_badge_icon(false)?,
            autostart: Cell::new(initial_autostart),
            // SAFETY: The registered message name is a static UTF-16 literal.
            taskbar_created_msg: unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) },
            on_prefs_changed: Cell::new(on_prefs_changed),
            popup: Popup::new(cleanup.popup)?,
        });
        // SAFETY: Registers for session notifications on this thread's tray window.
        cleanup.wts_registered =
            unsafe { WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION) }.is_ok();
        TRAY_STATE.set(Some(Rc::clone(&tray)));
        tray.sync_icon(config.default_mode, true);

        let hwnd_raw = hwnd.0 as isize;
        // Post a lightweight message to the tray window whenever mode changes from a hook callback.
        let on_mode_changed = Box::new(move |mode: InputMode| {
            let target = HWND(hwnd_raw as *mut core::ffi::c_void);
            let wparam = match mode {
                InputMode::Vietnamese => WPARAM(0),
                InputMode::English => WPARAM(1),
            };
            // SAFETY: `PostMessageW` is asynchronous and safe to call from hook callbacks.
            unsafe {
                let _ = PostMessageW(Some(target), WM_MODE_SYNC, wparam, LPARAM(0));
            }
        });

        let on_reinstall_needed = Box::new(move || {
            let target = HWND(hwnd_raw as *mut core::ffi::c_void);
            // SAFETY: `PostMessageW` dispatches hook reinstall onto the UI message loop.
            unsafe {
                let _ = PostMessageW(Some(target), WM_REINSTALL_HOOKS, WPARAM(0), LPARAM(0));
            }
        });

        let _hooks = WindowsHook::install(
            config,
            remembered_modes,
            Some(on_mode_changed),
            Some(on_reinstall_needed),
        )
        .map_err(TrayAppError::Hook)?;

        let mut msg = MSG::default();
        // SAFETY: Standard Win32 message loop; exits cleanly on `WM_QUIT` or error.
        while unsafe { GetMessageW(&mut msg, None, 0, 0).0 } > 0 {
            // SAFETY: `msg` was populated by `GetMessageW`.
            unsafe {
                let _ = TranslateMessage(&msg);
                let _ = DispatchMessageW(&msg);
            }
        }

        Ok(snapshot_remembered_modes())
    }
}

#[cfg(windows)]
pub use win32::{TrayAppError, TrayPreferences, run_tray_app};
