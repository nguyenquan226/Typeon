//! Tests for M2.4: named-mutex single-instance guard, tray V/E badge pixel generation,
//! and executable name extraction.

use ime_platform_windows::tray::{BADGE_SIZE, build_badge_bgra};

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
