//! Zeybros command interpreter.
//!
//! A small ring-3 shell session: parses a command line, runs the built-in
//! file and system commands through `zeybros-runtime`, and launches other
//! programs (PE32+ `.exe` or ELF) as child processes over `SYS_SPAWN`.
//! The Terminal app drives a `Session` and renders its output; nothing
//! here depends on a particular UI.

#![no_std]

extern crate alloc;

use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use zeybros_abi::syscall::*;
use zeybros_abi::types::{FILE_KIND_DIR, FILE_KIND_FILE};
use zeybros_runtime::fs;
use zeybros_runtime::process::Command;
use zeybros_runtime::sys;
use zeybros_runtime::time;

pub const VERSION: &str = zeybros_runtime::build::VERSION;

/// Result of running one command line.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    /// Text to print to the terminal (usually newline-terminated).
    pub output: String,
    /// The terminal should clear its scrollback.
    pub clear: bool,
    /// The terminal window should close.
    pub exit: bool,
}

impl Outcome {
    fn text(output: String) -> Outcome {
        Outcome {
            output,
            clear: false,
            exit: false,
        }
    }

    fn error(message: String) -> Outcome {
        Outcome::text(format!("{}\n", message))
    }
}

/// Human-readable name for a negative errno returned by a syscall.
pub fn describe_error(code: i64) -> String {
    let errno = if code < 0 { -code } else { code };
    let name = match errno {
        EPERM => "EPERM",
        ENOENT => "ENOENT",
        ESRCH => "ESRCH",
        EINTR => "EINTR",
        EIO => "EIO",
        ENOEXEC => "ENOEXEC",
        EBADF => "EBADF",
        ECHILD => "ECHILD",
        EAGAIN => "EAGAIN",
        ENOMEM => "ENOMEM",
        EACCES => "EACCES",
        EFAULT => "EFAULT",
        EBUSY => "EBUSY",
        EEXIST => "EEXIST",
        ENODEV => "ENODEV",
        ENOTDIR => "ENOTDIR",
        EISDIR => "EISDIR",
        EINVAL => "EINVAL",
        ENFILE => "ENFILE",
        EMFILE => "EMFILE",
        ENOSPC => "ENOSPC",
        ESPIPE => "ESPIPE",
        EPIPE => "EPIPE",
        ERANGE => "ERANGE",
        ENAMETOOLONG => "ENAMETOOLONG",
        ENOSYS => "ENOSYS",
        ENOTEMPTY => "ENOTEMPTY",
        EOVERFLOW => "EOVERFLOW",
        ENOTSUP => "ENOTSUP",
        ETIMEDOUT => "ETIMEDOUT",
        _ => "error",
    };
    format!("{} ({})", name, errno)
}

/// Split a command line into words. Double quotes group text with spaces;
/// a backslash escapes the next character.
pub fn split_args(line: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut cur = String::new();
    let mut in_quote = false;
    let mut has_token = false;
    let mut chars = line.chars();
    while let Some(ch) = chars.next() {
        match ch {
            '"' => {
                in_quote = !in_quote;
                has_token = true;
            }
            '\\' => {
                if let Some(next) = chars.next() {
                    cur.push(next);
                    has_token = true;
                }
            }
            c if c.is_whitespace() && !in_quote => {
                if has_token {
                    args.push(core::mem::take(&mut cur));
                    has_token = false;
                }
            }
            c => {
                cur.push(c);
                has_token = true;
            }
        }
    }
    if has_token {
        args.push(cur);
    }
    args
}

/// An interactive shell session with its own working directory.
pub struct Session {
    cwd: String,
}

impl Default for Session {
    fn default() -> Self {
        Session::new()
    }
}

impl Session {
    pub fn new() -> Session {
        Session {
            cwd: String::from(fs::HOME),
        }
    }

    pub fn cwd(&self) -> &str {
        &self.cwd
    }

    /// Prompt string shown before the cursor, e.g. `~> `.
    pub fn prompt(&self) -> String {
        format!("{}> ", fs::contract_home(&self.cwd))
    }

    fn path(&self, arg: &str) -> String {
        let replaced = arg.replace('\\', "/");
        fs::resolve(&self.cwd, &replaced)
    }

    fn resolve_program(&self, name: &str) -> Option<String> {
        let mut candidates: Vec<String> = Vec::new();
        if name.contains('/') || name.contains('\\') {
            candidates.push(self.path(name));
        } else {
            let local = fs::join(&self.cwd, name);
            candidates.push(local.clone());
            if !name.contains('.') {
                candidates.push(format!("{}.exe", local));
            }
            let bin = fs::join("/bin", name);
            candidates.push(bin.clone());
            if !name.contains('.') {
                candidates.push(format!("{}.exe", bin));
            }
        }
        candidates.into_iter().find(|p| {
            sys::stat(p)
                .map(|st| st.kind == FILE_KIND_FILE)
                .unwrap_or(false)
        })
    }

    /// Execute a command line in this session.
    pub fn execute(&mut self, line: &str) -> Outcome {
        let args = split_args(line);
        let Some(first) = args.first() else {
            return Outcome::default();
        };
        let cmd = first.to_ascii_lowercase();
        let rest = &args[1..];
        match cmd.as_str() {
            "help" => Outcome::text(help_text()),
            "ver" | "version" | "about" => Outcome::text(format!(
                "Zeybros {} - {}\nXdos kernel, x86_64, ring-3 userland\n",
                zeybros_runtime::build::VERSION,
                zeybros_runtime::build::stamp()
            )),
            "echo" => {
                let mut out = rest.join(" ");
                out.push('\n');
                Outcome::text(out)
            }
            "pwd" => Outcome::text(format!("{}\n", self.cwd)),
            "cd" => self.builtin_cd(rest),
            "ls" | "dir" => self.builtin_ls(rest),
            "cat" | "type" => self.builtin_cat(rest),
            "mkdir" | "md" => self.builtin_mkdir(rest),
            "rmdir" | "rd" => self.builtin_rmdir(rest),
            "rm" | "del" | "erase" => self.builtin_rm(rest),
            "touch" => self.builtin_touch(rest),
            "mv" | "move" | "rename" | "ren" => self.builtin_mv(rest),
            "write" => self.builtin_write(rest),
            "date" => {
                let n = time::now();
                Outcome::text(format!(
                    "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC\n",
                    n.year, n.month, n.day, n.hour, n.minute, n.second
                ))
            }
            "time" => {
                let n = time::now();
                Outcome::text(format!("{:02}:{:02}:{:02}\n", n.hour, n.minute, n.second))
            }
            "uptime" => Outcome::text(format!(
                "{}\n",
                time::format_uptime(time::uptime_ms(), true)
            )),
            "sleep" => {
                let ms = rest
                    .first()
                    .and_then(|s| s.parse::<u64>().ok())
                    .unwrap_or(0)
                    .min(60_000);
                time::sleep_ms(ms);
                Outcome::default()
            }
            "clear" | "cls" => Outcome {
                output: String::new(),
                clear: true,
                exit: false,
            },
            "exit" | "quit" => Outcome {
                output: String::new(),
                clear: false,
                exit: true,
            },
            _ => self.run_program(first, &args),
        }
    }

    fn run_program(&mut self, name: &str, args: &[String]) -> Outcome {
        let Some(path) = self.resolve_program(name) else {
            return Outcome::error(format!("{}: command not found", name));
        };
        let mut cmd = Command::new(&path);
        for arg in &args[1..] {
            cmd = cmd.arg(arg);
        }
        match cmd.output() {
            Ok(out) => {
                let mut text = String::new();
                let stdout = out.stdout_lossy();
                let stderr = out.stderr_lossy();
                if !stdout.is_empty() {
                    text.push_str(&stdout);
                    if !text.ends_with('\n') {
                        text.push('\n');
                    }
                }
                if !stderr.is_empty() {
                    text.push_str(&stderr);
                    if !text.ends_with('\n') {
                        text.push('\n');
                    }
                }
                if out.status != 0 {
                    text.push_str(&format!("[exit {}]\n", out.status));
                }
                Outcome::text(text)
            }
            Err(e) => Outcome::error(format!("{}: {}", name, describe_error(e))),
        }
    }

    fn builtin_cd(&mut self, rest: &[String]) -> Outcome {
        let target = match rest.first() {
            None => String::from(fs::HOME),
            Some(p) if p == "-" => String::from(fs::HOME),
            Some(p) => self.path(p),
        };
        match sys::stat(&target) {
            Ok(st) if st.kind == FILE_KIND_DIR => {
                self.cwd = target;
                Outcome::default()
            }
            Ok(_) => Outcome::error(format!("cd: {}: not a directory", target)),
            Err(e) => Outcome::error(format!("cd: {}: {}", target, describe_error(e))),
        }
    }

    fn builtin_ls(&mut self, rest: &[String]) -> Outcome {
        let target = match rest.first() {
            Some(p) => self.path(p),
            None => self.cwd.clone(),
        };
        let mut out = String::new();
        match fs::list_dir(&target) {
            Ok(entries) => {
                if entries.is_empty() {
                    return Outcome::text(String::from("(empty)\n"));
                }
                let mut dirs = 0usize;
                let mut files = 0usize;
                for e in &entries {
                    let size = if e.is_dir {
                        dirs += 1;
                        String::from("<DIR>")
                    } else {
                        files += 1;
                        format!("{}", e.size)
                    };
                    out.push_str(&format!(
                        "{:<9} {:>10}  {}  {}\n",
                        e.modified.date_mdy(),
                        size,
                        fs::attrs_string(e.attrs),
                        e.name
                    ));
                }
                out.push_str(&format!("{} dir(s), {} file(s)\n", dirs, files));
                Outcome::text(out)
            }
            Err(e) => {
                // Listing a single file prints its name.
                match sys::stat(&target) {
                    Ok(st) if st.kind == FILE_KIND_FILE => Outcome::text(format!("{}\n", target)),
                    _ => Outcome::error(format!("ls: {}: {}", target, describe_error(e))),
                }
            }
        }
    }

    fn builtin_cat(&mut self, rest: &[String]) -> Outcome {
        if rest.is_empty() {
            return Outcome::error(String::from("usage: cat FILE..."));
        }
        let mut out = String::new();
        for arg in rest {
            let path = self.path(arg);
            match fs::read_to_string(&path) {
                Ok(text) => {
                    out.push_str(&text);
                    if !text.is_empty() && !text.ends_with('\n') {
                        out.push('\n');
                    }
                }
                Err(e) => {
                    out.push_str(&format!("cat: {}: {}\n", path, describe_error(e)));
                }
            }
        }
        Outcome::text(out)
    }

    fn builtin_mkdir(&mut self, rest: &[String]) -> Outcome {
        if rest.is_empty() {
            return Outcome::error(String::from("usage: mkdir DIR..."));
        }
        let mut out = String::new();
        for arg in rest {
            let path = self.path(arg);
            let r = sys::mkdir(&path);
            if r < 0 {
                out.push_str(&format!("mkdir: {}: {}\n", path, describe_error(r)));
            }
        }
        Outcome::text(out)
    }

    fn builtin_rmdir(&mut self, rest: &[String]) -> Outcome {
        if rest.is_empty() {
            return Outcome::error(String::from("usage: rmdir DIR..."));
        }
        let mut out = String::new();
        for arg in rest {
            let path = self.path(arg);
            if path == self.cwd {
                out.push_str(&format!("rmdir: {}: directory in use\n", path));
                continue;
            }
            let r = sys::rmdir(&path);
            if r < 0 {
                out.push_str(&format!("rmdir: {}: {}\n", path, describe_error(r)));
            }
        }
        Outcome::text(out)
    }

    fn builtin_rm(&mut self, rest: &[String]) -> Outcome {
        if rest.is_empty() {
            return Outcome::error(String::from("usage: rm FILE..."));
        }
        let mut out = String::new();
        for arg in rest {
            if arg.starts_with('-') {
                continue;
            }
            let path = self.path(arg);
            let r = sys::unlink(&path);
            if r < 0 {
                out.push_str(&format!("rm: {}: {}\n", path, describe_error(r)));
            }
        }
        Outcome::text(out)
    }

    fn builtin_touch(&mut self, rest: &[String]) -> Outcome {
        if rest.is_empty() {
            return Outcome::error(String::from("usage: touch FILE..."));
        }
        let mut out = String::new();
        for arg in rest {
            let path = self.path(arg);
            if !fs::exists(&path) {
                if let Err(e) = fs::write_file(&path, &[]) {
                    out.push_str(&format!("touch: {}: {}\n", path, describe_error(e)));
                }
            }
        }
        Outcome::text(out)
    }

    fn builtin_mv(&mut self, rest: &[String]) -> Outcome {
        if rest.len() != 2 {
            return Outcome::error(String::from("usage: mv SOURCE DEST"));
        }
        let from = self.path(&rest[0]);
        let mut to = self.path(&rest[1]);
        if fs::is_dir(&to) {
            to = fs::join(&to, fs::basename(&from));
        }
        let r = sys::rename(&from, &to);
        if r < 0 {
            Outcome::error(format!("mv: {}: {}", from, describe_error(r)))
        } else {
            Outcome::default()
        }
    }

    fn builtin_write(&mut self, rest: &[String]) -> Outcome {
        if rest.len() < 2 {
            return Outcome::error(String::from("usage: write FILE TEXT..."));
        }
        let path = self.path(&rest[0]);
        let mut text = rest[1..].join(" ");
        text.push('\n');
        match fs::write_file(&path, text.as_bytes()) {
            Ok(()) => Outcome::default(),
            Err(e) => Outcome::error(format!("write: {}: {}", path, describe_error(e))),
        }
    }
}

fn help_text() -> String {
    let mut out = String::new();
    out.push_str("Zeybros shell built-ins:\n");
    out.push_str("  help               show this help\n");
    out.push_str("  ver | about        Zeybros and kernel build identity\n");
    out.push_str("  ls [path]          list a directory\n");
    out.push_str("  cd [path]          change directory (~ is /home/admin)\n");
    out.push_str("  pwd                print working directory\n");
    out.push_str("  cat FILE...        print text files\n");
    out.push_str("  echo TEXT...       print text\n");
    out.push_str("  write FILE TEXT    replace a file with a line of text\n");
    out.push_str("  touch FILE...      create empty files\n");
    out.push_str("  mkdir DIR...       create directories\n");
    out.push_str("  rmdir DIR...       remove empty directories\n");
    out.push_str("  rm FILE...         delete files\n");
    out.push_str("  mv SRC DST         rename or move a file\n");
    out.push_str("  date | time        wall clock from the RTC\n");
    out.push_str("  uptime             time since boot\n");
    out.push_str("  sleep MS           pause for MS milliseconds\n");
    out.push_str("  clear              clear the terminal\n");
    out.push_str("  exit               close the terminal\n");
    out.push_str("Other commands run matching ELF or .exe programs from the current\n");
    out.push_str("directory or /bin, e.g. `hello.exe` or `console.exe`.\n");
    out
}
