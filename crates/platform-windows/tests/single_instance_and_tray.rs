//! Tests for M2.4: named-mutex single-instance guard, tray V/E badge pixel generation,
//! and executable name extraction.

use ime_core::InputMode;
use ime_engine::{InputMethodKind, ToneStyle};
use ime_platform_windows::tray::{
    BADGE_SIZE, CMD_EXIT, CMD_METHOD_TELEX, CMD_METHOD_VNI, CMD_REINSTALL_HOOKS,
    CMD_TOGGLE_AUTOSTART, CMD_TOGGLE_MODE, CMD_TOGGLE_SPELL_CHECK, CMD_TONE_NEW, CMD_TONE_OLD,
    PopupMetrics, RowKind, TrayMenuState, WorkArea, build_badge_bgra, build_menu_layout,
    compute_popup_rect, hit_test_popup_row, is_command_checked, next_selectable_row, scale_px,
    should_reopen_tray_menu,
};

#[test]
fn tray_badges_have_expected_size_and_distinct_v_and_e_pixels() {
    let v_pixels = build_badge_bgra(true);
    let e_pixels = build_badge_bgra(false);

    assert_eq!(v_pixels.len(), BADGE_SIZE * BADGE_SIZE * 4);
    assert_eq!(e_pixels.len(), BADGE_SIZE * BADGE_SIZE * 4);
    assert_ne!(v_pixels, e_pixels);

    // Top-left corner (0, 0) is background: red (#D32F2F -> BGRA 0x2F,0x2F,0xD3,0xFF) for V,
    // slate (#455A64 -> BGRA 0x64,0x5A,0x45,0xFF) for E.
    assert_eq!(v_pixels.get(0..4), Some(&[0x2F, 0x2F, 0xD3, 0xFF][..]));
    assert_eq!(e_pixels.get(0..4), Some(&[0x64, 0x5A, 0x45, 0xFF][..]));

    // Both glyphs must contain white foreground pixels.
    let white = [0xFFu8, 0xFF, 0xFF, 0xFF];
    assert!(v_pixels.as_chunks::<4>().0.contains(&white));
    assert!(e_pixels.as_chunks::<4>().0.contains(&white));
}

#[cfg(windows)]
#[test]
fn single_instance_guard_blocks_second_acquire_and_releases_on_drop() {
    use ime_platform_windows::single_instance::{SingleInstanceError, SingleInstanceGuard};

    let unique_name = format!("Local\\TypeonUnitTestSingleInstance_{}", std::process::id());

    let first = SingleInstanceGuard::acquire(&unique_name);
    assert!(first.is_ok(), "first acquire should succeed: {first:?}");

    let second = SingleInstanceGuard::acquire(&unique_name);
    assert_eq!(second.err(), Some(SingleInstanceError::AlreadyRunning));

    drop(first);

    let third = SingleInstanceGuard::acquire(&unique_name);
    assert!(
        third.is_ok(),
        "acquire after drop should succeed: {third:?}"
    );
}

#[cfg(windows)]
#[test]
fn extract_exe_name_handles_windows_and_posix_paths() {
    use ime_platform_windows::hook::extract_exe_name;

    assert_eq!(
        extract_exe_name("C:\\Windows\\System32\\notepad.exe"),
        "notepad.exe"
    );
    assert_eq!(extract_exe_name("Code.exe"), "Code.exe");
    assert_eq!(extract_exe_name(""), "");
}

#[test]
fn autostart_run_command_quotes_executable_path() {
    use std::path::Path;

    use ime_platform_windows::autostart::format_run_command;

    let cmd = format_run_command(Path::new(r"C:\Program Files\Typeon\typeon.exe"));
    assert_eq!(cmd, r#""C:\Program Files\Typeon\typeon.exe""#);
}

#[test]
fn resilience_policy_enforces_idle_threshold_and_cooldown() {
    use core::time::Duration;

    use ime_platform_windows::resilience::{
        IDLE_REINSTALL_THRESHOLD, MIN_REINSTALL_COOLDOWN, should_reinstall_on_idle_focus,
        should_reinstall_on_system_event,
    };

    // Too recent keystroke -> do not reinstall.
    assert!(!should_reinstall_on_idle_focus(
        Duration::from_secs(10),
        MIN_REINSTALL_COOLDOWN
    ));

    // Idle long enough, but cooldown not elapsed -> do not reinstall.
    assert!(!should_reinstall_on_idle_focus(
        IDLE_REINSTALL_THRESHOLD,
        Duration::from_secs(1)
    ));

    // Both idle threshold and cooldown satisfied -> reinstall.
    assert!(should_reinstall_on_idle_focus(
        IDLE_REINSTALL_THRESHOLD,
        MIN_REINSTALL_COOLDOWN
    ));

    // System unlock/resume respects cooldown.
    assert!(!should_reinstall_on_system_event(Duration::from_secs(2)));
    assert!(should_reinstall_on_system_event(MIN_REINSTALL_COOLDOWN));
}

#[test]
fn tray_menu_reopens_after_config_toggles_but_closes_on_cancel_reinstall_or_exit() {
    for cmd in [
        CMD_TOGGLE_MODE,
        CMD_METHOD_TELEX,
        CMD_METHOD_VNI,
        CMD_TONE_OLD,
        CMD_TONE_NEW,
        CMD_TOGGLE_SPELL_CHECK,
        CMD_TOGGLE_AUTOSTART,
    ] {
        assert!(
            should_reopen_tray_menu(cmd),
            "config command {cmd} should keep the tray menu open"
        );
    }

    assert!(!should_reopen_tray_menu(0));
    assert!(!should_reopen_tray_menu(CMD_REINSTALL_HOOKS));
    assert!(!should_reopen_tray_menu(CMD_EXIT));
}

#[test]
fn scale_px_scales_and_rounds_across_common_windows_dpis() {
    assert_eq!(scale_px(28, 96), 28);
    assert_eq!(scale_px(28, 120), 35); // 125%
    assert_eq!(scale_px(28, 144), 42); // 150%
    assert_eq!(scale_px(28, 192), 56); // 200%
    assert_eq!(scale_px(9, 120), 11); // 11.25 -> 11
    assert_eq!(scale_px(0, 144), 0);
}

#[test]
fn popup_layout_hit_test_and_keyboard_navigation_skip_separators() {
    let metrics = PopupMetrics::for_dpi(96);
    let layout = build_menu_layout(metrics);
    let width = 260;

    // Must contain all 9 interactive commands plus separators.
    let commands: Vec<usize> = layout.items.iter().filter_map(|it| it.command).collect();
    assert_eq!(
        commands,
        vec![
            CMD_TOGGLE_MODE,
            CMD_METHOD_TELEX,
            CMD_METHOD_VNI,
            CMD_TONE_OLD,
            CMD_TONE_NEW,
            CMD_TOGGLE_SPELL_CHECK,
            CMD_TOGGLE_AUTOSTART,
            CMD_REINSTALL_HOOKS,
            CMD_EXIT,
        ]
    );
    assert!(
        layout
            .items
            .iter()
            .any(|it| it.kind == RowKind::Separator && it.command.is_none())
    );
    assert!(layout.total_height > 0);

    // Out-of-bounds coordinates return None.
    assert_eq!(hit_test_popup_row(&layout, width, -1, 10), None);
    assert_eq!(hit_test_popup_row(&layout, width, width, 10), None);
    assert_eq!(hit_test_popup_row(&layout, width, 20, -1), None);
    assert_eq!(
        hit_test_popup_row(&layout, width, 20, layout.total_height),
        None
    );

    // Every item's [top, bottom) range maps to its command (or None for separators).
    for item in &layout.items {
        assert!(item.top < item.bottom);
        let mid_y = item.top + (item.bottom - item.top) / 2;
        assert_eq!(
            hit_test_popup_row(&layout, width, 20, item.top),
            item.command
        );
        assert_eq!(hit_test_popup_row(&layout, width, 20, mid_y), item.command);
        assert_eq!(
            hit_test_popup_row(&layout, width, 20, item.bottom - 1),
            item.command
        );
    }

    // Keyboard navigation skips separators and wraps around cleanly.
    let first = next_selectable_row(&layout, None, 1);
    assert_eq!(first, Some(0));
    let last = next_selectable_row(&layout, None, -1);
    assert_eq!(
        last.and_then(|idx| layout.items.get(idx).and_then(|it| it.command)),
        Some(CMD_EXIT)
    );

    let mut cur = first;
    let mut visited = Vec::new();
    for _ in 0..commands.len() {
        let Some(idx) = cur else {
            assert!(cur.is_some(), "expected selectable row index");
            break;
        };
        let Some(item) = layout.items.get(idx) else {
            assert!(layout.items.get(idx).is_some(), "valid row index");
            break;
        };
        assert_ne!(item.kind, RowKind::Separator);
        if let Some(cmd) = item.command {
            visited.push(cmd);
        }
        cur = next_selectable_row(&layout, cur, 1);
    }
    assert_eq!(visited, commands);
    assert_eq!(cur, first);
}

#[test]
fn popup_rect_clamps_to_work_area_including_corners_and_negative_monitors() {
    let primary = WorkArea {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1040,
    };
    let w = 260;
    let h = 300;

    // Bottom-right tray (typical Windows taskbar): opens upward and stays inside work area.
    let br = compute_popup_rect(1880, 1035, w, h, primary);
    assert!(br.x >= primary.left && br.x + br.width <= primary.right);
    assert!(br.y >= primary.top && br.y + br.height <= primary.bottom);

    // Top-left taskbar / corner: opens downward-right and clamps inside work area.
    let tl = compute_popup_rect(5, 5, w, h, primary);
    assert!(tl.x >= primary.left && tl.x + tl.width <= primary.right);
    assert!(tl.y >= primary.top && tl.y + tl.height <= primary.bottom);

    // Secondary monitor to the left with negative coordinates.
    let left_mon = WorkArea {
        left: -1920,
        top: 0,
        right: 0,
        bottom: 1040,
    };
    let neg = compute_popup_rect(-20, 1030, w, h, left_mon);
    assert!(neg.x >= left_mon.left && neg.x + neg.width <= left_mon.right);
    assert!(neg.y >= left_mon.top && neg.y + neg.height <= left_mon.bottom);
}

#[test]
fn tray_menu_checkmarks_reflect_radio_groups_and_toggles() {
    let state = TrayMenuState {
        mode: InputMode::Vietnamese,
        input_method: InputMethodKind::Vni,
        tone_style: ToneStyle::New,
        spell_check: false,
        autostart: true,
    };

    assert!(!is_command_checked(CMD_METHOD_TELEX, state));
    assert!(is_command_checked(CMD_METHOD_VNI, state));
    assert!(!is_command_checked(CMD_TONE_OLD, state));
    assert!(is_command_checked(CMD_TONE_NEW, state));
    assert!(!is_command_checked(CMD_TOGGLE_SPELL_CHECK, state));
    assert!(is_command_checked(CMD_TOGGLE_AUTOSTART, state));
    assert!(!is_command_checked(CMD_TOGGLE_MODE, state));
    assert!(!is_command_checked(CMD_REINSTALL_HOOKS, state));
    assert!(!is_command_checked(CMD_EXIT, state));
}

#[cfg(windows)]
#[test]
fn hook_focus_filter_ignores_typeon_own_process_id() {
    use ime_platform_windows::hook::should_ignore_focus_pid;

    assert!(should_ignore_focus_pid(1234, 1234));
    assert!(!should_ignore_focus_pid(5678, 1234));
    assert!(!should_ignore_focus_pid(0, 1234));
}
