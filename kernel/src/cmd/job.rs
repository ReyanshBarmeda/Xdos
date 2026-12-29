//! Asynchronous shell job: runs one command line on a kernel worker task
//! while the Terminal stays responsive and drains output every frame.

use super::io::Io;
use super::ShellSession;
use crate::cpu;
use crate::scheduler;
use crate::sync::Mutex;
use crate::win32::ConsoleSink;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};

/// Cap on undrained job output (protects the 2 MiB kernel heap).
pub const JOB_OUTPUT_CAP: usize = 512 * 1024;

#[derive(Clone, Debug, Default)]
pub struct JobResult {
    pub exit_code: i32,
    pub close: bool,
}

pub struct Job {
    /// Shared shell state. The worker works on a clone and writes it back
    /// when the command finishes, so the Terminal always sees the latest
    /// environment, cwd and title.
    pub session: Arc<Mutex<ShellSession>>,
    output: Mutex<Vec<u8>>,
    input: Mutex<VecDeque<u8>>,
    done: AtomicBool,
    cancel: AtomicBool,
    close: AtomicBool,
    result: Mutex<Option<JobResult>>,
}

impl Job {
    pub fn from_shared(session: Arc<Mutex<ShellSession>>) -> Arc<Job> {
        Arc::new(Job {
            session,
            output: Mutex::new(Vec::new()),
            input: Mutex::new(VecDeque::new()),
            done: AtomicBool::new(false),
            cancel: AtomicBool::new(false),
            close: AtomicBool::new(false),
            result: Mutex::new(None),
        })
    }

    pub fn emit(&self, bytes: &[u8]) {
        let mut out = self.output.lock();
        let room = JOB_OUTPUT_CAP.saturating_sub(out.len());
        let n = room.min(bytes.len());
        if n > 0 {
            out.extend_from_slice(&bytes[..n]);
        }
    }

    pub fn take_output(&self) -> Vec<u8> {
        let mut out = self.output.lock();
        core::mem::take(&mut *out)
    }

    pub fn push_input(&self, byte: u8) {
        self.input.lock().push_back(byte);
    }

    pub fn pop_input(&self) -> Option<u8> {
        self.input.lock().pop_front()
    }

    pub fn take_input(&self) -> Vec<u8> {
        let mut q = self.input.lock();
        q.drain(..).collect()
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Release);
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Acquire)
    }

    pub fn request_close(&self) {
        self.close.store(true, Ordering::Release);
    }

    pub fn done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    pub fn result(&self) -> Option<JobResult> {
        self.result.lock().clone()
    }

    /// Block the calling task until the job finishes (text fallback use).
    pub fn wait(&self) {
        while !self.done() {
            scheduler::reap_pending();
            cpu::hlt();
        }
    }
}

impl ConsoleSink for Job {
    fn emit(&self, bytes: &[u8]) {
        Job::emit(self, bytes);
    }
}

struct Payload {
    job: Arc<Job>,
    line: String,
}

extern "C" fn job_entry(arg: u64) -> ! {
    let payload = unsafe { Box::from_raw(arg as *mut Payload) };
    let job = payload.job.clone();
    scheduler::reap_pending();

    let mut session = job.session.lock().clone();
    session.clear_control();
    let mut io = Io::direct(job.clone());
    super::run_command_line(&mut session, &mut io, &payload.line);
    let exit = io.exit_code;
    session.errorlevel = exit;
    let close = session.pending_exit_shell.is_some();
    session.clear_control();
    session.refresh_meta();
    *job.session.lock() = session;

    *job.result.lock() = Some(JobResult {
        exit_code: exit,
        close,
    });
    job.done.store(true, Ordering::Release);
    drop(io);
    drop(job);
    drop(payload);
    scheduler::exit_current_kernel();
}

/// Spawn a worker task to run `line` against a fresh copy of `session`.
pub fn spawn_job(line: String, session: Arc<Mutex<ShellSession>>) -> Option<Arc<Job>> {
    let job = Job::from_shared(session);
    let payload = Box::into_raw(Box::new(Payload {
        job: job.clone(),
        line,
    }));
    match crate::process::Process::spawn_kernel_thread("cmd-job", job_entry, payload as u64) {
        Ok(_) => Some(job),
        Err(_) => {
            unsafe {
                drop(Box::from_raw(payload));
            }
            None
        }
    }
}
