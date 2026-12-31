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
