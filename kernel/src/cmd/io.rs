//! Standard streams for shell command execution.

use super::job::Job;
use crate::apps::AppId;
use crate::sync::Mutex;
use crate::vfs;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::Ordering;

/// Maximum bytes captured by a pipe or redirect buffer.
pub const CAPTURE_CAP: usize = 512 * 1024;

/// Where a command's output goes: live to the Terminal job, into a
/// captured buffer (pipe/redirect), or nowhere (`nul`).
#[derive(Clone)]
pub enum Sink {
    Job(Arc<Job>),
    Buffer(Arc<Mutex<Vec<u8>>>),
    Null,
}

impl Sink {
    pub fn buffer() -> (Sink, Arc<Mutex<Vec<u8>>>) {
        let b = Arc::new(Mutex::new(Vec::new()));
        (Sink::Buffer(b.clone()), b)
    }

    pub fn null() -> Sink {
        Sink::Null
    }

    pub fn live(job: Arc<Job>) -> Sink {
        Sink::Job(job)
    }

    pub fn write_bytes(&self, bytes: &[u8]) {
        match self {
            Sink::Job(job) => job.emit(bytes),
            Sink::Buffer(buf) => {
                let mut b = buf.lock();
                let room = CAPTURE_CAP.saturating_sub(b.len());
                let n = room.min(bytes.len());
                if n > 0 {
                    b.extend_from_slice(&bytes[..n]);
                }
            }
            Sink::Null => {}
        }
    }

    pub fn write_str(&self, s: &str) {
        self.write_bytes(s.as_bytes());
    }

    /// The backing job when this is a live console sink (used to attach
    /// streaming PE output).
    pub fn job(&self) -> Option<Arc<Job>> {
        match self {
            Sink::Job(j) => Some(j.clone()),
            _ => None,
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Sink::Null)
    }

    /// True when two sinks write to the same destination (used to detect
    /// `2>&1` for streaming PE stderr).
    pub fn same_as(&self, other: &Sink) -> bool {
        match (self, other) {
            (Sink::Job(a), Sink::Job(b)) => Arc::ptr_eq(a, b),
            (Sink::Buffer(a), Sink::Buffer(b)) => Arc::ptr_eq(a, b),
            (Sink::Null, Sink::Null) => true,
            _ => false,
        }
    }
}

pub fn buffer_bytes(buf: &Arc<Mutex<Vec<u8>>>) -> Vec<u8> {
    core::mem::take(&mut *buf.lock())
}

pub fn buffer_string(buf: &Arc<Mutex<Vec<u8>>>) -> String {
    let bytes = buffer_bytes(buf);
    match String::from_utf8(bytes) {
        Ok(s) => s,
        Err(e) => String::from_utf8_lossy(e.as_bytes()).into_owned(),
    }
}

/// Input source for a stage. `Buffer` is finite (file redirect, pipe, or
/// captured script); `Job` blocks for keys typed into the running Terminal.
#[derive(Clone)]
pub enum Stdin {
    Buffer { data: Vec<u8>, pos: usize },
    Job(Arc<Job>),
}

impl Stdin {
    pub fn from_bytes(data: Vec<u8>) -> Stdin {
        Stdin::Buffer { data, pos: 0 }
    }

    pub fn empty() -> Stdin {
        Stdin::Buffer {
            data: Vec::new(),
            pos: 0,
        }
    }

    pub fn is_interactive(&self) -> bool {
        matches!(self, Stdin::Job(_))
    }

    /// Take all remaining buffered input; for a live job, drain whatever
    /// is already queued without blocking.
    pub fn read_all(&mut self) -> Vec<u8> {
        match self {
            Stdin::Buffer { data, pos } => {
                let out = if *pos < data.len() {
                    data[*pos..].to_vec()
                } else {
                    Vec::new()
                };
                *pos = data.len();
                out
            }
            Stdin::Job(job) => job.take_input(),
        }
    }

    /// Pull one byte out of the queued input, if any (never blocks).
    fn drain_byte(&mut self) -> Option<u8> {
        match self {
            Stdin::Buffer { data, pos } => {
                if *pos < data.len() {
                    let b = data[*pos];
                    *pos += 1;
                    Some(b)
                } else {
                    None
                }
            }
            Stdin::Job(job) => job.pop_input(),
        }
    }

    fn wait_tick() {
        // Worker tasks are ordinary kernel threads; hlt wakes on the next
        // timer interrupt. Interrupts are enabled at this point.
        crate::cpu::hlt();
    }

    /// Read one byte, blocking on a live job until input arrives or the
    /// job is cancelled.
    pub fn read_byte_blocking(&mut self) -> Option<u8> {
        loop {
            if let Some(b) = self.drain_byte() {
                if b == 0 {
                    // Generic "any key" marker from navigation keys; treat
                    // as a key press for pause-like readers.
                    return Some(b);
                }
                return Some(b);
            }
            if let Stdin::Job(job) = self {
                if job.cancelled() {
                    return None;
                }
            } else {
                return None;
            }
            Self::wait_tick();
        }
    }

    /// Read a line (without CR/LF), blocking on a live job. Returns None
    /// at end of buffered input, on cancellation, or on EOF.
    pub fn read_line(&mut self) -> Option<String> {
        let mut line = String::new();
        loop {
            match self.drain_byte() {
                Some(0) => continue,
                Some(b'\n') => {
                    while line.ends_with('\r') {
                        line.pop();
                    }
                    return Some(line);
                }
                Some(8) | Some(0x7f) => {
                    line.pop();
                }
                Some(b'\t') => line.push('\t'),
                Some(b) if b >= 0x20 => line.push(b as char),
                Some(_) => {}
                None => {
                    if let Stdin::Job(job) = self {
                        if job.cancelled() {
                            return if line.is_empty() { None } else { Some(line) };
                        }
                        Self::wait_tick();
                        continue;
                    }
                    if line.is_empty() {
                        return None;
                    }
                    while line.ends_with('\r') {
                        line.pop();
                    }
                    return Some(line);
                }
            }
        }
    }

    /// Wait for any single key press (used by `pause`): returns false if
    /// cancelled.
    pub fn wait_any_key(&mut self) -> bool {
        let mut got = false;
        loop {
            match self.drain_byte() {
                Some(_) => {
                    got = true;
                    break;
                }
                None => {
                    if let Stdin::Job(job) = self {
                        if job.cancelled() {
                            return false;
                        }
                        Self::wait_tick();
                        continue;
                    }
                    break;
                }
            }
        }
        got
    }

    /// Take buffered bytes for a PE's stdin. Returns `None` for a live
    /// job (the worker pumps keys into the Win32 stdin queue while the
    /// process runs).
    pub fn take_buffer_for_pe(&mut self) -> Option<Vec<u8>> {
        match self {
            Stdin::Buffer { data, pos } => {
                let out = if *pos < data.len() {
                    data[*pos..].to_vec()
                } else {
                    Vec::new()
                };
                *pos = data.len();
                Some(out)
            }
            Stdin::Job(_) => None,
        }
    }
}

/// Per-command execution context: streams, exit status, cancel/job hook.
pub struct Io {
    pub stdin: Stdin,
    pub out: Sink,
    pub err: Sink,
    /// The owning job when running inside a Terminal (for cancel checks,
    /// prompt shrink and window-title updates). None in the text-mode
    /// fallback shell.
    pub job: Option<Arc<Job>>,
    pub direct: bool,
    pub stderr_merged: bool,
    pub exit_code: i32,
    /// `cls` in a captured context (text-mode fallback).
    pub clear: bool,
    /// Apps launched while running without a live Terminal job.
    pub launches: Vec<AppId>,
}

impl Io {
    pub fn direct(job: Arc<Job>) -> Io {
        Io {
            stdin: Stdin::Job(job.clone()),
            out: Sink::live(job.clone()),
            err: Sink::live(job.clone()),
            job: Some(job),
            direct: true,
            stderr_merged: false,
            exit_code: 0,
            clear: false,
            launches: Vec::new(),
        }
    }

    pub fn captured() -> (Io, Arc<Mutex<Vec<u8>>>, Arc<Mutex<Vec<u8>>>) {
        let (out_sink, out_buf) = Sink::buffer();
        let (err_sink, err_buf) = Sink::buffer();
        (
            Io {
                stdin: Stdin::empty(),
                out: out_sink,
                err: err_sink,
                job: None,
                direct: false,
                stderr_merged: false,
                exit_code: 0,
                clear: false,
                launches: Vec::new(),
            },
            out_buf,
            err_buf,
        )
    }

    pub fn out_str(&self, s: &str) {
        self.out.write_str(s);
    }

    pub fn out_line(&self, s: &str) {
        self.out.write_str(s);
        self.out.write_str("\r\n");
    }

    pub fn err_line(&self, s: &str) {
        self.err.write_str(s);
        self.err.write_str("\r\n");
    }

    /// Fail with a cmd-style error on stderr.
    pub fn fail(&mut self, msg: &str) -> i32 {
        self.err_line(msg);
        self.exit_code = 1;
        1
    }

    pub fn set_exit(&mut self, code: i32) -> i32 {
        self.exit_code = code;
        code
    }

    pub fn cancelled(&self) -> bool {
        self.job.as_ref().map(|j| j.cancelled()).unwrap_or(false)
    }

    pub fn launch_app(&mut self, id: AppId) {
        if self.job.is_some() {
            crate::gui::request_launch(id);
        } else {
            self.launches.push(id);
        }
    }

    /// Clear the screen. Live console uses the ANSI clear sequence so the
    /// command order with surrounding output is preserved; captured mode
    /// sets the `clear` flag for the fallback text shell.
    pub fn clear_screen(&mut self) {
        if self.direct && self.out.job().is_some() {
            self.out.write_str("\x1b[2J\x1b[H");
        }
        self.clear = true;
    }

    /// Emit an SGR sequence on the live console so `color` takes effect
    /// immediately for following output.
    pub fn apply_attr_live(&self, attr: u8) {
        if self.out.job().is_none() {
            return;
        }
        let fg = attr & 0x0f;
        let bg = (attr >> 4) & 0x0f;
        let mut s = String::from("\x1b[0");
        s.push_str(&alloc::format!(";{}", if fg < 8 { 30 + fg } else { 90 + fg - 8 }));
        s.push_str(&alloc::format!(
            ";{}m",
            if bg < 8 { 40 + bg } else { 100 + bg - 8 }
        ));
        self.out.write_str(&s);
    }
}

/// Convenience: lossy text of a byte slice.
pub fn bytes_to_string(bytes: &[u8]) -> String {
    match core::str::from_utf8(bytes) {
        Ok(s) => String::from(s),
        Err(_) => {
            let mut out = String::new();
            for &b in bytes {
                out.push(if b < 0x80 { b as char } else { '?' });
            }
            out
        }
    }
}

/// Resolve `input` against the session cwd and read the file, mapping
/// errors to cmd messages. `what` names the failing path in messages.
pub fn read_vfs_file(path: &str) -> Result<Vec<u8>, &'static str> {
    match vfs::stat(path) {
        None => Err("The system cannot find the file specified."),
        Some(st) if st.is_dir => Err("Access is denied."),
        Some(_) => vfs::read_file(path).ok_or("Access is denied."),
    }
}

/// Atomically pop the queued stdin bytes of a job (pump helper).
pub fn job_input(job: &Arc<Job>) -> Vec<u8> {
    let _ = Ordering::Relaxed;
    job.take_input()
}
