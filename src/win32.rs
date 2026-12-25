//! Tiny Win64 console shim backing the PE `.exe` loader.
//!
//! When a console program runs directly in a Terminal, `WriteFile` output
//! is forwarded live to the active terminal's sink (the command job), so
//! `hello.exe` prints while it runs. When output is redirected or piped,
//! the bytes are captured in an in-memory buffer instead and collected
//! after the process exits. Only one console `.exe` runs at a time.

use crate::sync::Mutex;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicI64, Ordering};

/// Live output destination (implemented by a Terminal command job).
pub trait ConsoleSink: Send + Sync {
    fn emit(&self, bytes: &[u8]);
}

const MAX_CAPTURE: usize = 256 * 1024;

static STDOUT_BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static STDERR_BUF: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static STDOUT_SINK: Mutex<Option<Arc<dyn ConsoleSink>>> = Mutex::new(None);
static STDERR_SINK: Mutex<Option<Arc<dyn ConsoleSink>>> = Mutex::new(None);
static STDERR_MERGED: AtomicBool = AtomicBool::new(false);
static STDIN_DATA: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static STDIN_POS: Mutex<usize> = Mutex::new(0);
static DONE: AtomicBool = AtomicBool::new(true);
static EXIT_CODE: AtomicI64 = AtomicI64::new(0);

/// Clear captured output/input and mark the next process as running. Call
/// before spawning the PE so a fast-exiting process cannot race ahead.
pub fn reset() {
    STDOUT_BUF.lock().clear();
    STDERR_BUF.lock().clear();
    STDOUT_SINK.lock().take();
    STDERR_SINK.lock().take();
    STDERR_MERGED.store(false, Ordering::Relaxed);
    STDIN_DATA.lock().clear();
    *STDIN_POS.lock() = 0;
    EXIT_CODE.store(0, Ordering::Relaxed);
    DONE.store(false, Ordering::Release);
}

pub fn attach_stdout_sink(sink: Option<Arc<dyn ConsoleSink>>) {
    *STDOUT_SINK.lock() = sink;
}

pub fn attach_stderr_sink(sink: Option<Arc<dyn ConsoleSink>>) {
    *STDERR_SINK.lock() = sink;
}

/// Drop any attached streaming sinks (after the PE exits).
pub fn detach_sinks() {
    STDOUT_SINK.lock().take();
    STDERR_SINK.lock().take();
}

pub fn set_stderr_merged(merged: bool) {
    STDERR_MERGED.store(merged, Ordering::Relaxed);
}

pub fn set_stdin(data: Vec<u8>) {
    *STDIN_DATA.lock() = data;
    *STDIN_POS.lock() = 0;
}

/// Append bytes to the stdin queue (used to pump live Terminal input into
/// a running PE program).
pub fn push_stdin(bytes: &[u8]) {
    if bytes.is_empty() {
        return;
    }
    STDIN_DATA.lock().extend_from_slice(bytes);
}

/// Read up to `buf.len()` bytes of stdin. Returns 0 at end of input.
pub fn read_stdin(buf: &mut [u8]) -> usize {
    let data = STDIN_DATA.lock();
    let mut pos = STDIN_POS.lock();
    if *pos >= data.len() {
        return 0;
    }
    let n = (data.len() - *pos).min(buf.len());
    buf[..n].copy_from_slice(&data[*pos..*pos + n]);
    *pos += n;
    n
}

fn push_capped(buf: &mut Vec<u8>, bytes: &[u8]) {
    let room = MAX_CAPTURE.saturating_sub(buf.len());
    let n = room.min(bytes.len());
    buf.extend_from_slice(&bytes[..n]);
}

/// Append bytes written to stdout (`WriteFile` handle 1).
pub fn write_stdout(bytes: &[u8]) {
    if let Some(sink) = STDOUT_SINK.lock().as_ref() {
        sink.emit(bytes);
        return;
    }
    if STDERR_MERGED.load(Ordering::Relaxed) {
        // stdout stays buffered separately from the merged copy below;
        // nothing extra to do here.
    }
    push_capped(&mut STDOUT_BUF.lock(), bytes);
}

/// Append bytes written to stderr (`WriteFile` handle 2). When `2>&1` is
/// active, stderr follows the stdout destination.
pub fn write_stderr(bytes: &[u8]) {
    if STDERR_MERGED.load(Ordering::Relaxed) {
        write_stdout(bytes);
        return;
    }
    if let Some(sink) = STDERR_SINK.lock().as_ref() {
        sink.emit(bytes);
        return;
    }
    push_capped(&mut STDERR_BUF.lock(), bytes);
}

/// Legacy single-stream helper used by the old shell bridge.
pub fn write(bytes: &[u8]) {
    write_stdout(bytes);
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

pub fn take_stdout_bytes() -> Vec<u8> {
    core::mem::take(&mut *STDOUT_BUF.lock())
}

pub fn take_stderr_bytes() -> Vec<u8> {
    core::mem::take(&mut *STDERR_BUF.lock())
}

fn lossy(bytes: Vec<u8>) -> String {
    match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    }
}

/// Take and clear the captured stdout as a lossy UTF-8 string.
pub fn take_output() -> String {
    lossy(take_stdout_bytes())
}

pub fn take_error() -> String {
    lossy(take_stderr_bytes())
}
