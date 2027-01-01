//! Win32 exit-status handoff and default-console fallback for the PE loader.
//!
//! Console I/O for PE processes normally follows the process handle table:
//! channel and file bindings installed by `SYS_SPAWN`, or the default
//! serial/VGA console handles, are dispatched in `syscall.rs`. The helpers
//! here keep the exit status for `exit_current_user()` and cover the
//! default-console fallback when no bound handle applies.

use core::sync::atomic::{AtomicI64, Ordering};

static EXIT_CODE: AtomicI64 = AtomicI64::new(0);

/// Record the exit status of the terminating process before the scheduler
/// switches away from it (`exit_current_user()` reads it back).
pub fn finish(code: i64) {
    EXIT_CODE.store(code, Ordering::Relaxed);
}

pub fn exit_code() -> i64 {
    EXIT_CODE.load(Ordering::Relaxed)
}

/// Read bytes for a Win32 console input call on the default console
/// binding: wait for a character from the kernel keyboard queue.
pub fn read_console_input(buf: &mut [u8]) -> usize {
    if buf.is_empty() {
        return 0;
    }
    loop {
        if let Some(ch) = crate::keyboard::pop_char() {
            buf[0] = ch;
            return 1;
        }
        crate::cpu::enable_interrupts();
        crate::cpu::hlt();
    }
}

/// Fallback console write when handle 1/2 is not bound to a channel, file,
/// serial port or VGA console: emit to the serial log.
pub fn write_console_bytes(handle: u64, bytes: &[u8]) -> bool {
    if handle != 1 && handle != 2 {
        return false;
    }
    for &b in bytes {
        crate::serial::write_byte(b);
    }
    true
}
