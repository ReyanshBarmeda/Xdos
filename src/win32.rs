//! Tiny Win64 console shim backing the PE `.exe` loader.
//!
//! `WriteFile` output is written to COM1 (for serial logs) and appended
//! here so the shell can show it in the Terminal after the process
//! exits. Only one console `.exe` runs at a time.

use crate::sync::Mutex;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicI64, Ordering};

const MAX_CAPTURE: usize = 8 * 1024;

static OUTPUT: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static DONE: AtomicBool = AtomicBool::new(true);
static EXIT_CODE: AtomicI64 = AtomicI64::new(0);

/// Clear captured output and mark the next process as running. Call
/// before spawning the PE so a fast-exiting process cannot race ahead.
pub fn reset() {
    OUTPUT.lock().clear();
    EXIT_CODE.store(0, Ordering::Relaxed);
    DONE.store(false, Ordering::Release);
}

/// Append console bytes (capped at 8 KiB).
pub fn write(bytes: &[u8]) {
    let mut out = OUTPUT.lock();
    let room = MAX_CAPTURE.saturating_sub(out.len());
    let n = room.min(bytes.len());
    out.extend_from_slice(&bytes[..n]);
}

/// Record the exit code and wake up the waiting shell.
pub fn finish(code: i64) {
    EXIT_CODE.store(code, Ordering::Relaxed);
    DONE.store(true, Ordering::Release);
}

pub fn done() -> bool {
    DONE.load(Ordering::Acquire)
}

pub fn exit_code() -> i64 {
    EXIT_CODE.load(Ordering::Relaxed)
}

/// Take and clear the captured output as a lossy UTF-8 string.
pub fn take_output() -> String {
    let bytes = core::mem::take(&mut *OUTPUT.lock());
    match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    }
}
