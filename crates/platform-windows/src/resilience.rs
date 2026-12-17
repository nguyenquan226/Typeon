//! Pure-Rust policy helpers for deciding when low-level Windows hooks should be reinstalled.

use core::time::Duration;

/// Minimum idle duration without keyboard events before a foreground window switch
/// triggers a preventive hook reinstall (5 minutes).
pub const IDLE_REINSTALL_THRESHOLD: Duration = Duration::from_secs(300);

/// Cooldown between consecutive hook reinstalls to avoid thrashing on bursts of system events.
pub const MIN_REINSTALL_COOLDOWN: Duration = Duration::from_secs(5);

/// Returns `true` when enough idle time has passed since the last observed keyboard event
/// and the reinstall cooldown has elapsed.
#[must_use]
pub const fn should_reinstall_on_idle_focus(
    elapsed_since_last_key: Duration,
    elapsed_since_last_reinstall: Duration,
) -> bool {
    elapsed_since_last_key.as_secs() >= IDLE_REINSTALL_THRESHOLD.as_secs()
        && elapsed_since_last_reinstall.as_secs() >= MIN_REINSTALL_COOLDOWN.as_secs()
}

/// Returns `true` when a system resume/unlock event should trigger a hook reinstall
/// without violating the cooldown window.
#[must_use]
pub const fn should_reinstall_on_system_event(elapsed_since_last_reinstall: Duration) -> bool {
    elapsed_since_last_reinstall.as_secs() >= MIN_REINSTALL_COOLDOWN.as_secs()
}
