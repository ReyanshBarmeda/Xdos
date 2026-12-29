//! Text-mode fallback shell (no linear framebuffer) and shared version /
//! uptime helpers. The real shell lives in [`crate::cmd`]; this module runs
//! the same command engine in captured-output mode.

use crate::apps::AppId;
use crate::cmd::io::{self, Io};
use crate::cmd::ShellSession;
use crate::sync::Mutex;
use alloc::string::String;

pub const VERSION: &str = crate::cmd::VERSION;

pub struct ShellOutput {
    pub text: String,
    pub clear: bool,
    pub launch: Option<AppId>,
}

static SESSION: Mutex<Option<ShellSession>> = Mutex::new(None);

pub fn execute(line: &str) -> ShellOutput {
    // Free processes that exited since the last syscall or spawn; this is
    // also safe here because the shell runs on a kernel task, not in any
    // exiting user address space.
    crate::scheduler::reap_pending();
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return ShellOutput {
            text: String::new(),
            clear: false,
            launch: None,
        };
    }

    // Take the persistent text-mode session, run the command without
    // holding the lock (commands can block on `hlt`), then store it back.
    let mut session = {
        let mut guard = SESSION.lock();
        guard.take().unwrap_or_else(ShellSession::new)
    };
    let (mut io, out_buf, err_buf) = Io::captured();
    crate::cmd::run_command_line(&mut session, &mut io, line);
    let clear = io.clear;
    let launch = io.launches.first().copied();
    *SESSION.lock() = Some(session);

    let mut text = io::buffer_string(&out_buf);
    let err = io::buffer_string(&err_buf);
    if !err.is_empty() {
        text.push_str(&err);
    }
    ShellOutput {
        text,
        clear,
        launch,
    }
}

pub fn format_uptime(ms: u64, verbose: bool) -> String {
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
