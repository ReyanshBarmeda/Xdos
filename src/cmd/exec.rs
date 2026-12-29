//! Pipelines, redirection, executable resolution and PE launching.

use super::builtins;
use super::io::{self, Io, Sink, Stdin};
use super::parser::{Pipeline, Redirect, RedirKind, Word};
use super::ShellSession;
use crate::sync::Mutex;
use crate::vfs;
use crate::win32::ConsoleSink;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

struct PendingFile {
    path: String,
    buffer: Arc<Mutex<Vec<u8>>>,
}

struct SinkAdapter(Sink);

impl ConsoleSink for SinkAdapter {
    fn emit(&self, bytes: &[u8]) {
        self.0.write_bytes(bytes);
    }
}

fn dup_io(src: &Io) -> Io {
    Io {
        stdin: src.stdin.clone(),
        out: src.out.clone(),
        err: src.err.clone(),
        job: src.job.clone(),
        direct: src.direct,
        stderr_merged: src.stderr_merged,
        exit_code: src.exit_code,
        clear: false,
        launches: Vec::new(),
    }
}

fn is_null_target(target: &str) -> bool {
    target.eq_ignore_ascii_case("nul")
        || target.eq_ignore_ascii_case("nul:")
        || target.eq_ignore_ascii_case("/dev/null")
        || target.eq_ignore_ascii_case("\\\\.\\nul")
}

/// Build the output sink for a `>`, `>>`, `2>` or `2>>` redirect.
fn make_file_sink(
    session: &ShellSession,
    target: &str,
    append: bool,
) -> Result<(Sink, Option<PendingFile>), &'static str> {
    if is_null_target(target) {
        return Ok((Sink::Null, None));
    }
    let abs = session.resolve(target);
    if let Some(st) = vfs::stat(&abs) {
        if st.is_dir {
            return Err("Access is denied.");
        }
    }
    match vfs::parent_of(&abs) {
        Some(parent) => match vfs::stat(&parent) {
            Some(st) if st.is_dir => {}
            _ => return Err("The system cannot find the path specified."),
        },
        None => return Err("Access is denied."),
    }
    let buffer = Arc::new(Mutex::new(Vec::new()));
    if append {
        if let Some(existing) = vfs::read_file(&abs) {
            buffer.lock().extend_from_slice(&existing);
        }
    }
    Ok((
        Sink::Buffer(buffer.clone()),
        Some(PendingFile {
            path: abs,
            buffer,
        }),
    ))
}

/// Apply a list of redirections to a fresh copy of `base`. When `first` is
/// false (later pipeline stages), `<` redirects are ignored because stdin
/// comes from the previous stage. Returns the prepared IO plus the file
/// buffers that must be flushed after the command finishes.
fn prepare_io(
    session: &ShellSession,
    base: &Io,
    redirects: &[Redirect],
    first: bool,
) -> Result<(Io, Vec<PendingFile>), i32> {
    let mut io = dup_io(base);
    let mut flushes: Vec<PendingFile> = Vec::new();
    for r in redirects {
        match r.kind {
            RedirKind::In => {
                if !first {
                    continue;
                }
                let abs = session.resolve(&r.target);
                match vfs::stat(&abs) {
                    None => {
                        io.err_line("The system cannot find the file specified.");
                        return Err(1);
                    }
                    Some(st) if st.is_dir => {
                        io.err_line("Access is denied.");
                        return Err(1);
                    }
                    Some(_) => match vfs::read_file(&abs) {
                        Some(data) => io.stdin = Stdin::from_bytes(data),
                        None => {
                            io.err_line("Access is denied.");
                            return Err(1);
                        }
                    },
                }
            }
            RedirKind::Out | RedirKind::OutAppend => {
                let append = r.kind == RedirKind::OutAppend;
                match make_file_sink(session, &r.target, append) {
                    Ok((sink, pending)) => {
                        io.out = sink;
                        if let Some(p) = pending {
                            flushes.push(p);
                        }
                    }
                    Err(msg) => {
                        io.err_line(msg);
                        return Err(1);
                    }
                }
            }
            RedirKind::ErrOut | RedirKind::ErrAppend => {
                let append = r.kind == RedirKind::ErrAppend;
                match make_file_sink(session, &r.target, append) {
                    Ok((sink, pending)) => {
                        io.err = sink;
                        if let Some(p) = pending {
                            flushes.push(p);
                        }
                    }
                    Err(msg) => {
                        io.err_line(msg);
                        return Err(1);
                    }
                }
            }
            RedirKind::ErrToOut => {
                io.err = io.out.clone();
                io.stderr_merged = true;
            }
            RedirKind::OutToErr => {
                io.out = io.err.clone();
            }
        }
    }
    Ok((io, flushes))
}

fn flush_outputs(flushes: Vec<PendingFile>, io: &mut Io) {
    for p in flushes {
        let data = p.buffer.lock().clone();
        if let Err(e) = vfs::write_file(&p.path, &data) {
            io.err_line(e.message());
            io.exit_code = 1;
        }
    }
}

/// Execute one pipeline: possibly several stages joined by `|`.
pub fn run_pipeline(session: &mut ShellSession, io: &mut Io, pipeline: &Pipeline) {
    if pipeline.stages.is_empty() {
        return;
    }
    io.clear = false;
    if pipeline.stages.len() == 1 {
        match prepare_io(session, io, &pipeline.redirects, true) {
            Ok((mut stage_io, flushes)) => {
                let code = run_stage(session, &mut stage_io, &pipeline.stages[0]);
                stage_io.exit_code = code;
                flush_outputs(flushes, &mut stage_io);
                if stage_io.clear {
                    io.clear = true;
                }
                io.exit_code = if stage_io.exit_code != 0 {
                    stage_io.exit_code
                } else {
                    code
                };
                io.launches.append(&mut stage_io.launches);
            }
            Err(code) => {
                io.exit_code = code;
            }
        }
        return;
    }

    let n = pipeline.stages.len();
    // The last stage owns the pipeline's redirections (stderr redirects
    // also flow into earlier stages through the shared `err` sink).
    let (mut last_io, flushes) = match prepare_io(session, io, &pipeline.redirects, false) {
        Ok(v) => v,
        Err(code) => {
            io.exit_code = code;
            return;
        }
    };

    let mut prev: Option<Arc<Mutex<Vec<u8>>>> = None;
    let mut last_code = 0i32;
    let mut cancelled = false;

    for i in 0..n {
        let first = i == 0;
        let last = i == n - 1;
        let mut stage_io = if last {
            core::mem::replace(
                &mut last_io,
                dup_io(io), // placeholder, replaced right below
            )
        } else {
            let mut sio = dup_io(io);
            sio.err = last_io.err.clone();
            sio.out = Sink::null();
            if first {
                // Honour an input redirect on the first stage.
                let ins: Vec<Redirect> = pipeline
                    .redirects
                    .iter()
                    .filter(|r| r.kind == RedirKind::In)
                    .cloned()
                    .collect();
                match prepare_io(session, &sio, &ins, true) {
                    Ok((prepared, _)) => sio.stdin = prepared.stdin,
                    Err(code) => {
                        last_io.exit_code = code;
                        last_code = code;
                        break;
                    }
                }
            }
            sio
        };

        if !first {
            let bytes = match prev.take() {
                Some(buf) => io::buffer_bytes(&buf),
                None => Vec::new(),
            };
            stage_io.stdin = Stdin::from_bytes(bytes);
        }

        if !last {
            let (sink, buf) = Sink::buffer();
            stage_io.out = sink;
            let code = run_stage(session, &mut stage_io, &pipeline.stages[i]);
            prev = Some(buf);
            last_code = code;
            if stage_io.cancelled() || io.cancelled() {
                cancelled = true;
                last_io = stage_io;
                break;
            }
        } else {
            let code = run_stage(session, &mut stage_io, &pipeline.stages[n - 1]);
            stage_io.exit_code = code;
            last_code = code;
            last_io = stage_io;
        }
    }

    let _ = cancelled;
    flush_outputs(flushes, &mut last_io);
    if last_io.clear {
        io.clear = true;
    }
    io.exit_code = last_code;
    io.launches.append(&mut last_io.launches);
}

/// Run one simple command (stage) with its prepared streams.
fn run_stage(session: &mut ShellSession, io: &mut Io, words: &[Word]) -> i32 {
    if words.is_empty() {
        return io.exit_code;
    }
    let cmd = words[0].text.clone();
    if cmd.is_empty() {
        return io.exit_code;
    }
    let args: Vec<String> = words[1..].iter().map(|w| w.text.clone()).collect();
    let display: Vec<String> = words[1..].iter().map(|w| w.display.clone()).collect();

    if let Some(code) = builtins::dispatch(session, io, &cmd, &args, &display) {
        io.exit_code = code;
        return code;
    }

    if let Some((path, kind)) = find_executable(session, &cmd) {
        let code = match kind {
            ExecKind::Pe => run_pe(session, io, &path, &display),
            ExecKind::Batch => {
                // Batch arguments keep their original quotes so `%1` and
                // `%~1` behave like cmd.exe.
                let bargs: Vec<String> = display.clone();
                super::run_batch_file(session, io, &path, &bargs)
            }
        };
        io.exit_code = code;
        return code;
    }

    // Direct app-name invocation (`notepad`, `snake`, `calculator`, ...).
    if args.is_empty() {
        if let Some(id) = crate::apps::AppId::from_name(&cmd) {
            io.launch_app(id);
            io.exit_code = 0;
            return 0;
        }
    }

    io.err_line(&format!(
        "'{}' is not recognized as an internal or external command, operable program or batch file.",
        cmd
    ));
    io.exit_code = 9009;
    9009
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExecKind {
    Pe,
    Batch,
}

fn probe_path(session: &ShellSession, candidate: &str) -> Option<(String, ExecKind)> {
    let lower = candidate.to_ascii_lowercase();
    let explicit = lower.ends_with(".exe") || lower.ends_with(".bat") || lower.ends_with(".cmd");
    let exts: &[&str] = if explicit {
        &[""]
    } else {
        &[".exe", ".bat", ".cmd"]
    };
    for ext in exts {
        let p = format!("{}{}", candidate, ext);
        let abs = session.resolve(&p);
        if let Some(st) = vfs::stat(&abs) {
            if st.is_dir {
                continue;
            }
            let l = abs.to_ascii_lowercase();
            if l.ends_with(".bat") || l.ends_with(".cmd") {
                return Some((abs, ExecKind::Batch));
            }
            if l.ends_with(".exe") {
                return Some((abs, ExecKind::Pe));
            }
            // An explicitly-named existing file with no extension is not
            // treated as executable here.
        }
    }
    None
}

/// Resolve a command name using cwd, then each `PATH` directory, trying
/// `.exe`, `.bat` and `.cmd` when no extension was supplied.
pub fn find_executable(session: &ShellSession, cmd: &str) -> Option<(String, ExecKind)> {
    if cmd.contains('/') || cmd.contains('\\') || cmd.starts_with('~') || cmd.starts_with('.') {
        return probe_path(session, cmd);
    }
    if let Some(r) = probe_path(session, cmd) {
        return Some(r);
    }
    let path = session.var("PATH").unwrap_or_default();
    for dir in path.split(|c| c == ';' || c == ':') {
        let d = dir.trim();
        if d.is_empty() {
            continue;
        }
        let cand = format!("{}/{}", d.trim_end_matches('/'), cmd);
        if let Some(r) = probe_path(session, &cand) {
            return Some(r);
        }
    }
    None
}

/// Run an already-resolved `.bat`/`.cmd` or `.exe` path (used by the
/// `run` and `start` built-ins).
pub fn run_resolved(session: &mut ShellSession, io: &mut Io, path: &str, args: &[String]) -> i32 {
    let lower = path.to_ascii_lowercase();
    if lower.ends_with(".bat") || lower.ends_with(".cmd") {
        super::run_batch_file(session, io, path, args)
    } else if lower.ends_with(".exe") {
        run_pe(session, io, path, args)
    } else {
        io.err_line(&format!("'{}' is not recognized as an executable file.", path));
        io.exit_code = 1;
        1
    }
}

/// Run a PE32+ program, streaming its stdout/stderr live into `io.out` /
/// `io.err`. Stops early (exit code 130) when the job is cancelled and
/// kills the user process.
pub fn run_pe(session: &mut ShellSession, io: &mut Io, path: &str, args: &[String]) -> i32 {
    let abs = session.resolve(path);
    let image = match vfs::stat(&abs) {
        None => {
            io.err_line("The system cannot find the file specified.");
            io.exit_code = 1;
            return 1;
        }
        Some(st) if st.is_dir => {
            io.err_line("Access is denied.");
            io.exit_code = 1;
            return 1;
        }
        Some(_) => match vfs::read_file(&abs) {
            Some(d) => d,
            None => {
                io.err_line("Access is denied.");
                io.exit_code = 1;
                return 1;
            }
        },
    };

    // Raw command line for GetCommandLineA/W: quoted module path followed
    // by each argument as the user typed it.
    let mut cmdline = String::from("\"");
    cmdline.push_str(&abs);
    cmdline.push('"');
    for a in args {
        cmdline.push(' ');
        cmdline.push_str(a);
    }

    crate::win32::reset();
    crate::win32::set_live_console(io.out.job().is_some());
    let out_adapter: Arc<dyn ConsoleSink> = Arc::new(SinkAdapter(io.out.clone()));
    crate::win32::attach_stdout_sink(Some(out_adapter.clone()));
    if io.err.same_as(&io.out) {
        crate::win32::attach_stderr_sink(Some(out_adapter));
    } else {
        let err_adapter: Arc<dyn ConsoleSink> = Arc::new(SinkAdapter(io.err.clone()));
        crate::win32::attach_stderr_sink(Some(err_adapter));
    }
    let interactive_stdin = io.stdin.is_interactive();
    if !interactive_stdin {
        if let Some(data) = io.stdin.take_buffer_for_pe() {
            crate::win32::set_stdin(data);
        }
    } else {
        // Live Terminal stdin: ReadFile/ReadConsoleA block until Enter.
        crate::win32::set_stdin_live();
    }

    let startup = crate::process::WinStartup {
        module: abs.clone(),
        cwd: session.cwd.clone(),
        env: session.env.clone(),
        text_attr: session.color_attr as u16,
    };
    let image = match crate::process::Process::spawn_pe("pe-exe", &image, &cmdline, startup) {
        Ok(info) => info,
        Err(e) => {
            crate::win32::detach_sinks();
            crate::win32::set_live_console(false);
            io.err_line(&format!("cannot run {}: {}", abs, e));
            io.exit_code = 1;
            return 1;
        }
    };
    let pid = image.pid;

    loop {
        if crate::win32::done() {
            break;
        }
        if let Some(job) = &io.job {
            if job.cancelled() {
                crate::scheduler::kill_user_process(pid);
                crate::win32::finish(130);
                break;
            }
            if interactive_stdin {
                let bytes = job.take_input();
                if !bytes.is_empty() {
                    crate::win32::push_stdin(&bytes);
                }
            }
        }
        crate::scheduler::reap_pending();
        crate::cpu::hlt();
    }

    let code = crate::win32::exit_code() as i32;
    crate::win32::reset_attr_live();
    crate::win32::detach_sinks();
    crate::win32::set_live_console(false);
    io.exit_code = code;
    code
}
