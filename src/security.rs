//! User pointer checks for syscalls.

use crate::scheduler;
use crate::task::TaskKind;

/// Verify `[ptr, ptr+len)` lies in a user mapping when the caller is ring 3.
pub fn verify_user_buffer(ptr: u64, len: u64) -> Result<(), i64> {
    if len == 0 {
        return Ok(());
    }
    if ptr == 0 {
        return Err(-14); // EFAULT
    }
    let end = ptr.saturating_add(len).saturating_sub(1);
    if end < ptr {
        return Err(-14);
    }

    if scheduler::current_process_kind() != Some(TaskKind::User) {
        return Ok(());
    }

    // Walk the current page tables and require user permission on every
    // page covering [ptr, ptr + len). This covers the PE image, stub
    // page and stack without hard-coded ranges.
    if crate::memory::user_range_ok(ptr, len) {
        Ok(())
    } else {
        Err(-14)
    }
}
