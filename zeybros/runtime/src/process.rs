//! Spawning child processes with channel-backed standard streams.
//!
//! `Command` creates three channels (stdin, stdout, stderr), hands one
//! endpoint of each to the child through `SYS_SPAWN`, and keeps the other
//! end in the returned `Child`. The child can be anything the kernel can
//! load: a Zeybros ELF binary or a PE32+ `.exe`.

use alloc::string::{String, ToString};
use alloc::vec::Vec;
use zeybros_abi::syscall::*;
use zeybros_abi::types::StdioHandles;

/// Result of running a child with captured throughput.
pub struct Output {
    pub status: i32,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

impl Output {
    pub fn stdout_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stdout).into_owned()
    }

    pub fn stderr_lossy(&self) -> String {
        String::from_utf8_lossy(&self.stderr).into_owned()
    }
}

/// Builder for a child process with piped standard streams.
pub struct Command {
    program: String,
    args: Vec<String>,
    env: Vec<String>,
}

impl Command {
    pub fn new(program: &str) -> Command {
        Command {
            program: program.to_string(),
            args: Vec::new(),
            env: Vec::new(),
        }
    }

    pub fn arg(mut self, arg: &str) -> Command {
        self.args.push(arg.to_string());
        self
    }

    pub fn args<I, S>(mut self, args: I) -> Command
    where
        I: IntoIterator<Item = S>,
        S: AsRef<str>,
    {
        for a in args {
            self.args.push(a.as_ref().to_string());
        }
        self
    }

    /// Add a `KEY=VALUE` environment entry.
    pub fn env(mut self, key: &str, value: &str) -> Command {
        let mut entry = String::from(key);
        entry.push('=');
        entry.push_str(value);
        self.env.push(entry);
        self
    }

    /// Spawn the program. The child starts with stdin/stdout/stderr wired
    /// to channels owned by the returned `Child`.
    pub fn spawn(self) -> Result<Child, i64> {
        let to_child_stdin = crate::sys::channel_create()?;
        let from_child_stdout = match crate::sys::channel_create() {
            Ok(p) => p,
            Err(e) => {
                close_pair(to_child_stdin);
                return Err(e);
            }
        };
        let from_child_stderr = match crate::sys::channel_create() {
            Ok(p) => p,
            Err(e) => {
                close_pair(to_child_stdin);
                close_pair(from_child_stdout);
                return Err(e);
            }
        };

        // Endpoint `a` of each pair goes to the child; the parent keeps `b`.
        let stdio = StdioHandles {
            stdin: to_child_stdin.a,
            stdout: from_child_stdout.a,
            stderr: from_child_stderr.a,
        };

        let mut argv_storage: Vec<String> = Vec::with_capacity(1 + self.args.len());
        argv_storage.push(self.program.clone());
        argv_storage.extend(self.args.iter().cloned());
        let argv: Vec<&str> = argv_storage.iter().map(|s| s.as_str()).collect();
        let envp: Vec<&str> = self.env.iter().map(|s| s.as_str()).collect();

        let result = crate::sys::spawn(&self.program, &argv, &envp, Some(&stdio));

        // The child now owns its endpoints; close our copies so EOF is
        // reported correctly when the child exits.
        let _ = crate::sys::close(to_child_stdin.a);
        let _ = crate::sys::close(from_child_stdout.a);
        let _ = crate::sys::close(from_child_stderr.a);

        match result {
            Ok(pid) => Ok(Child {
                pid,
                stdin: Some(to_child_stdin.b),
                stdout: Some(from_child_stdout.b),
                stderr: Some(from_child_stderr.b),
            }),
            Err(e) => {
                let _ = crate::sys::close(to_child_stdin.b);
                let _ = crate::sys::close(from_child_stdout.b);
                let _ = crate::sys::close(from_child_stderr.b);
                Err(e)
            }
        }
    }

    /// Run to completion and return the exit status. Output is drained so
    /// a chatty child cannot stall on a full pipe.
    pub fn status(self) -> Result<i32, i64> {
        Ok(self.output()?.status)
    }

    /// Run to completion and capture stdout and stderr. Streams are
    /// drained concurrently (non-blocking polls while both ends are open),
    /// so neither pipe can fill up and stall the child.
    pub fn output(self) -> Result<Output, i64> {
        let child = self.spawn()?;
        child.wait_with_output()
    }
}

fn close_pair(pair: zeybros_abi::types::ChannelPair) {
    let _ = crate::sys::close(pair.a);
    let _ = crate::sys::close(pair.b);
}

/// A running child process and the parent ends of its standard streams.
pub struct Child {
    pid: u64,
    stdin: Option<u64>,
    stdout: Option<u64>,
    stderr: Option<u64>,
}

impl Child {
    pub fn pid(&self) -> u64 {
        self.pid
    }

    pub fn stdin_fd(&self) -> Option<u64> {
        self.stdin
    }

    pub fn stdout_fd(&self) -> Option<u64> {
        self.stdout
    }

    pub fn stderr_fd(&self) -> Option<u64> {
        self.stderr
    }

    /// Detach a stream handle from the `Child` (the caller then owns it).
    pub fn take_stdin(&mut self) -> Option<u64> {
        self.stdin.take()
    }

    pub fn take_stdout(&mut self) -> Option<u64> {
        self.stdout.take()
    }

    pub fn take_stderr(&mut self) -> Option<u64> {
        self.stderr.take()
    }

    /// Write all of `data` to the child's stdin.
    pub fn write_stdin(&mut self, mut data: &[u8]) -> Result<(), i64> {
        let Some(fd) = self.stdin else {
            return Err(-EBADF);
        };
        while !data.is_empty() {
            let n = crate::sys::channel_send(fd, data, false);
            if n < 0 {
                return Err(n);
            }
            if n == 0 {
                return Err(-EPIPE);
            }
            data = &data[n as usize..];
        }
        Ok(())
    }

    /// Close the child's stdin, signalling end of input.
    pub fn close_stdin(&mut self) {
        if let Some(fd) = self.stdin.take() {
            let _ = crate::sys::close(fd);
        }
    }

    /// Read a chunk from stdout. Returns 0 at end of stream. With
    /// `nonblock` returns `-EAGAIN` when no data is queued.
    pub fn read_stdout(&self, buf: &mut [u8], nonblock: bool) -> i64 {
        match self.stdout {
            Some(fd) => crate::sys::channel_recv(fd, buf, nonblock),
            None => 0,
        }
    }

    /// Read a chunk from stderr; same contract as `read_stdout`.
    pub fn read_stderr(&self, buf: &mut [u8], nonblock: bool) -> i64 {
        match self.stderr {
            Some(fd) => crate::sys::channel_recv(fd, buf, nonblock),
            None => 0,
        }
    }

    /// Ask the child to terminate (`SIGKILL`). The status still has to be
    /// collected with `wait`.
    pub fn kill(&mut self) -> i64 {
        if self.pid == 0 {
            return -ESRCH;
        }
        crate::sys::kill(self.pid, SIGKILL)
    }

    /// Block until the child exits and return its exit status.
    pub fn wait(&mut self) -> Result<i32, i64> {
        if self.pid == 0 {
            return Err(-ECHILD);
        }
        let (_, status) = crate::sys::wait(self.pid)?;
        self.pid = 0;
        Ok(status)
    }

    /// Drain stdout and stderr until both reach end of stream, then reap
    /// the child.
    pub fn wait_with_output(mut self) -> Result<Output, i64> {
        // No input is supplied, so close the child's stdin before waiting:
        // programs that read stdin then see end of input instead of hanging.
        self.close_stdin();
        let mut stdout = Vec::new();
        let mut stderr = Vec::new();
        let mut buf = [0u8; 4096];
        let mut out_fd = self.stdout.take();
        let mut err_fd = self.stderr.take();
        while out_fd.is_some() || err_fd.is_some() {
            let mut progressed = false;
            if pump(&mut out_fd, &mut stdout, &mut buf)? {
                progressed = true;
            }
            if pump(&mut err_fd, &mut stderr, &mut buf)? {
                progressed = true;
            }
            if !progressed && (out_fd.is_some() || err_fd.is_some()) {
                crate::sys::sleep_ms(1);
            }
        }
        let status = self.wait()?;
        Ok(Output {
            status,
            stdout,
            stderr,
        })
    }
}

/// Read everything currently queued on `fd`. Returns whether at least one
/// byte was read. Closes and clears `*fd` at end of stream.
fn pump(fd: &mut Option<u64>, out: &mut Vec<u8>, buf: &mut [u8]) -> Result<bool, i64> {
    let Some(f) = *fd else {
        return Ok(false);
    };
    let mut progressed = false;
    loop {
        let n = crate::sys::channel_recv(f, buf, true);
        if n == -EAGAIN {
            return Ok(progressed);
        }
        if n == 0 {
            let _ = crate::sys::close(f);
            *fd = None;
            return Ok(progressed);
        }
        if n < 0 {
            let _ = crate::sys::close(f);
            *fd = None;
            return Err(n);
        }
        out.extend_from_slice(&buf[..n as usize]);
        progressed = true;
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        for fd in [self.stdin.take(), self.stdout.take(), self.stderr.take()] {
            if let Some(f) = fd {
                let _ = crate::sys::close(f);
            }
        }
    }
}
