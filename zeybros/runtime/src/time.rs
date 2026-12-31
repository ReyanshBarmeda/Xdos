//! Monotonic uptime and wall-clock helpers.

use zeybros_abi::types::ClockInfo;

/// One snapshot of uptime and wall-clock time.
pub fn now() -> ClockInfo {
    crate::sys::clock().unwrap_or_default()
}

/// Milliseconds since boot.
pub fn uptime_ms() -> u64 {
    now().uptime_ms
}

/// Busy-safe sleep using the kernel's timer wait queue.
pub fn sleep_ms(ms: u64) {
    if ms > 0 {
        crate::sys::sleep_ms(ms);
    }
}

/// `HH:MM` for taskbar clocks.
pub fn hhmm() -> alloc::string::String {
    let c = now();
    alloc::format!("{:02}:{:02}", c.hour, c.minute)
}

/// `HH:MM:SS` (or `up 1h 02m 03s (3723000 ms)` when `verbose`) from an
/// uptime in milliseconds.
pub fn format_uptime(ms: u64, verbose: bool) -> alloc::string::String {
    let total_s = ms / 1000;
    let h = total_s / 3600;
    let m = (total_s % 3600) / 60;
    let s = total_s % 60;
    if verbose {
        alloc::format!("up {}h {:02}m {:02}s ({} ms)", h, m, s, ms)
    } else {
        alloc::format!("{:02}:{:02}:{:02}", h, m, s)
    }
}
