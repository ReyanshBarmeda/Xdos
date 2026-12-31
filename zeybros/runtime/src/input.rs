//! Keyboard and pointer event polling.

use zeybros_abi::types::InputEvent;

/// Read up to `events.len()` pending events. When `nonblock` is true the
/// call returns `-EAGAIN` instead of blocking if nothing is queued.
pub fn read(events: &mut [InputEvent], nonblock: bool) -> i64 {
    crate::sys::input_read(events, nonblock)
}
