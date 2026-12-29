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
/// True when stdin is the live Terminal (blocking, line-buffered input)
/// rather than a finite redirect/pipe buffer.
static STDIN_LIVE: AtomicBool = AtomicBool::new(false);
/// True when stdout is attached to a live Terminal rather than a buffer.
static LIVE_CONSOLE: AtomicBool = AtomicBool::new(false);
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
    STDIN_LIVE.store(false, Ordering::Relaxed);
    LIVE_CONSOLE.store(false, Ordering::Relaxed);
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
    STDIN_LIVE.store(false, Ordering::Release);
    *STDIN_DATA.lock() = data;
    *STDIN_POS.lock() = 0;
}

/// Use the live Terminal as stdin: reads block until a line arrives.
pub fn set_stdin_live() {
    STDIN_DATA.lock().clear();
    *STDIN_POS.lock() = 0;
    STDIN_LIVE.store(true, Ordering::Release);
}

/// True when stdout is currently streaming to a live Terminal.
pub fn is_live_console() -> bool {
    LIVE_CONSOLE.load(Ordering::Relaxed)
}

pub fn set_live_console(live: bool) {
    LIVE_CONSOLE.store(live, Ordering::Relaxed);
}

/// Emit the SGR sequence for a Windows console text attribute when the
/// output is a live Terminal. Captured output is left untouched.
pub fn write_attr_sgr(attr: u16) {
    if !is_live_console() {
        return;
    }
    let fg = (attr & 0x0f) as u8;
    let bg = ((attr >> 4) & 0x0f) as u8;
    let fg_code = if fg < 8 { 30 + fg } else { 90 + fg - 8 };
    let bg_code = if bg < 8 { 40 + bg } else { 100 + bg - 8 };
    let s = alloc::format!("\x1b[0;{};{}m", fg_code, bg_code);
    write_stdout(s.as_bytes());
}

/// Reset the console text attributes on the live Terminal when a PE that
/// may have called `SetConsoleTextAttribute` exits.
pub fn reset_attr_live() {
    if is_live_console() {
        write_stdout(b"\x1b[0m");
    }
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

/// Read console input into `buf`.
///
/// Buffered stdin (a redirected file or pipe) returns up to `buf.len()`
/// bytes immediately and 0 at EOF. Live Terminal stdin (`set_stdin_live`)
/// blocks until a full line is available (or the buffer fills), returning
/// one line at a time. Interrupts are re-enabled while waiting so the
/// Terminal worker task can pump keystrokes into the queue; a Ctrl+C from
/// the worker retires this task before it can resume.
pub fn read_console_input(buf: &mut [u8]) -> usize {
    if buf.is_empty() {
        return 0;
    }
    loop {
        let live = STDIN_LIVE.load(Ordering::Acquire);
        let mut wait = false;
        let mut take = 0usize;
        {
            let data = STDIN_DATA.lock();
            let mut pos = STDIN_POS.lock();
            let avail = data.len().saturating_sub(*pos);
            if live {
                if avail == 0 {
                    wait = true;
                } else if let Some(nl) = data[*pos..].iter().position(|&b| b == b'\n') {
                    take = (nl + 1).min(buf.len()).min(avail);
                } else if avail >= buf.len() {
                    take = buf.len();
                } else {
                    wait = true;
                }
            } else {
                take = avail.min(buf.len());
            }
            if !wait && take > 0 {
                buf[..take].copy_from_slice(&data[*pos..*pos + take]);
                *pos += take;
            }
        }
        if !wait {
            return take;
        }
        crate::cpu::enable_interrupts();
        crate::cpu::hlt();
    }
}

/// Append bytes written by the Win32 console APIs (handles 1/2) to COM1
/// and the attached stdout/stderr destination.
pub fn write_console_bytes(handle: u64, bytes: &[u8]) -> bool {
    if handle != 1 && handle != 2 {
        return false;
    }
    for &b in bytes {
        crate::serial::write_byte(b);
    }
    if handle == 2 {
        write_stderr(bytes);
    } else {
        write_stdout(bytes);
    }
    true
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
