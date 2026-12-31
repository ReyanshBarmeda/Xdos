//! Built-in commands for the Xdos shell.
//!
//! `dispatch` returns `None` when the command is not a built-in so the
//! executor can fall through to `.exe`/`.bat`/`.cmd` files and apps.

use super::exec;
use super::io::Io;
use super::{expand_wildcards_abs, split_dir_leaf, ShellSession, VERSION};
use crate::apps::AppId;
use crate::rtc;
use crate::scheduler;
use crate::vfs;
use alloc::format;
use alloc::string::String;
use alloc::string::ToString;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write as _;

/// Command names offered by Tab completion in the Terminal.
pub const COMMAND_NAMES: &[&str] = &[
    "help", "cls", "clear", "ver", "echo", "cd", "chdir", "dir", "type", "cat", "copy", "move",
    "ren", "rename", "del", "erase", "mkdir", "md", "rmdir", "rd", "attrib", "tree", "find",
    "sort", "more", "where", "title", "color", "prompt", "pause", "exit", "start", "run", "apps",
    "games", "ls", "mem", "sysinfo", "uname", "uptime", "ticks", "logo", "version", "date",
    "time", "vol", "whoami", "hostname", "systeminfo", "tasklist", "cmd", "set", "setlocal",
    "endlocal", "shift", "goto", "call",
];

fn thousands(n: u64) -> String {
    let digits = format!("{}", n);
    let bytes = digits.as_bytes();
    let mut out = String::new();
    let len = bytes.len();
    for (i, &b) in bytes.iter().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(b as char);
    }
    out
}

fn path_listing(session: &ShellSession) -> String {
    let path = session.var("PATH").unwrap_or_default();
    path
}

/// Entry point: run a built-in. Returns `Some(exit_code)` when handled.
pub fn dispatch(
    session: &mut ShellSession,
    io: &mut Io,
    cmd: &str,
    args: &[String],
    display: &[String],
) -> Option<i32> {
    let lower = cmd.to_ascii_lowercase();
    let code = match lower.as_str() {
        "help" | "/?" => cmd_help(io, args),
        "cls" | "clear" => {
            io.clear_screen();
            0
        }
        "ver" => {
            io.out_line(&format!(
                "Xdos [Version {}] {}",
                VERSION,
                crate::build::stamp()
            ));
            0
        }
        "echo" => cmd_echo(session, io, args, display),
        "echo." => {
            if display.is_empty() {
                io.out_line("");
            } else {
                io.out_line(&display.join(" "));
            }
            0
        }
        "cd" | "chdir" => cmd_cd(session, io, args),
        "dir" => cmd_dir(session, io, args),
        "type" => cmd_type(session, io, args),
        "cat" => cmd_cat(session, io, args),
        "copy" => cmd_copy(session, io, args),
        "move" => cmd_move(session, io, args),
        "ren" | "rename" => cmd_ren(session, io, args),
        "del" | "erase" => cmd_del(session, io, args),
        "mkdir" | "md" => cmd_mkdir(session, io, args),
        "rmdir" | "rd" => cmd_rmdir(session, io, args),
        "attrib" => cmd_attrib(session, io, args),
        "tree" => cmd_tree(session, io, args),
        "find" => cmd_find(session, io, args),
        "sort" => cmd_sort(session, io, args),
        "more" => cmd_more(session, io, args),
        "where" => cmd_where(session, io, args),
        "title" => cmd_title(session, args),
        "color" => cmd_color(session, io, args),
        "prompt" => cmd_prompt(session, args),
        "pause" => cmd_pause(io),
        "exit" => cmd_exit(session, io, args),
        "start" => cmd_start(session, io, args),
        "date" => cmd_date(io, args),
        "time" => cmd_time(io, args),
        "vol" => cmd_vol(io),
        "whoami" => cmd_whoami(session, io),
        "hostname" => cmd_hostname(session, io),
        "systeminfo" => cmd_systeminfo(io),
        "tasklist" => cmd_tasklist(io),
        "cmd" => cmd_cmd(session, io, args),
        "set" => cmd_set(session, io, args),
        "setlocal" => {
            session.push_local();
            0
        }
        "endlocal" => {
            if !session.pop_local() {
                io.err_line("Cannot endlocal - no setlocal in effect.");
                1
            } else {
                0
            }
        }
        "shift" => {
            if !session.args.is_empty() {
                session.args.remove(0);
            }
            0
        }
        "goto" => cmd_goto(session, io, args),
        "call" => cmd_call(session, io, args),
        "run" => cmd_run(session, io, args),
        "apps" | "games" => cmd_apps(io, lower == "games"),
        "ls" => cmd_ls(session, io, args),
        "mem" => cmd_mem(io),
        "sysinfo" => cmd_sysinfo(io),
        "uname" => {
            io.out_line(&format!("Xdos {} x86_64 (Rust no_std kernel)", VERSION));
            0
        }
        "uptime" => {
            io.out_line(&crate::shell::format_uptime(crate::pit::uptime_ms(), true));
            0
        }
        "ticks" => {
            io.out_line(&format!("{} PIT ticks (100 Hz)", crate::pit::ticks()));
            0
        }
        "logo" => {
            io.out_str(LOGO);
            0
        }
        "version" => {
            io.out_line(&format!("Xdos {} {}", VERSION, crate::build::stamp()));
            0
        }
        _ => return None,
    };
    session.errorlevel = code;
    Some(code)
}

const LOGO: &str = "##   ##  ######    #####    ######\r\n ## ##   ##   ##  ##   ##  ##     \r\n  ###    ##   ##  ##   ##  ##### \r\n  ###    ##   ##  ##   ##      ##\r\n ## ##   ##   ##  ##   ##  ##   ##\r\n##   ##  ######    #####    ##### \r\n";

const HELP_TEXT: &str = "\
Xdos command shell (cmd.exe style)\r\n\
\r\n\
Built-in commands:\r\n\
  help            Show this help\r\n\
  cls / clear     Clear the screen\r\n\
  ver / version   Show the Xdos version\r\n\
  echo [text]     Print text (also: echo on | echo off, echo. for blank line)\r\n\
  set [/a expr]   Show or change environment variables (set /p var=prompt)\r\n\
  cd / chdir      Change directory (cd ~ goes home)\r\n\
  dir [/b] [/a]   List directory contents\r\n\
  type / cat      Print file contents\r\n\
  copy / move     Copy or move files (wildcards allowed)\r\n\
  ren             Rename a file\r\n\
  del / erase     Delete files (wildcards allowed)\r\n\
  mkdir / md      Create directories\r\n\
  rmdir / rd      Remove directories (/s recursive, /q quiet)\r\n\
  attrib          Show or change file attributes (+r -r +h -h +s -s +a -a)\r\n\
  tree [/f] [/a]  Draw the directory tree\r\n\
  find [/i] [/v] [/c] [/n] \"text\" [files]\r\n\
  sort [/r]       Sort lines from files or stdin\r\n\
  more            Page file or stdin output\r\n\
  where <name>    Locate an executable or file\r\n\
  title <text>    Set the Terminal window title\r\n\
  color [XY]      Set console colours (hex, e.g. color 0A; no args resets)\r\n\
  prompt [fmt]    Set the prompt (cmd $P$G codes; no args restores default)\r\n\
  pause           Wait for a key press\r\n\
  exit [/b] [n]   Close the shell (or leave a batch file with /b)\r\n\
  start <name>    Launch an app or program\r\n\
  run <name>      Run an app or file (try apps, games or ls)\r\n\
  date [/t]       Show the date\r\n\
  time [/t]       Show the time\r\n\
  vol             Show volume label and serial number\r\n\
  whoami          Show the current user\r\n\
  hostname        Show the computer name\r\n\
  systeminfo      Show system information\r\n\
  tasklist        List scheduler tasks\r\n\
  cmd [/c line]   Run a nested command line\r\n\
  shift           Shift batch arguments\r\n\
  goto <label>    Jump to a batch label\r\n\
  call <file|:label>  Call a batch file or label\r\n\
  start / run     Launch apps: terminal files notepad calculator about\r\n\
                  snake pong tictactoe 2048; run <file.exe> for PE programs\r\n\
\r\n\
Batch files (.bat / .cmd): @echo off, echo, set, if [not] exist|errorlevel|\r\n\
  defined|a==b, for %i in (...) do, for /f, for /d, goto :label, call, shift,\r\n\
  setlocal / endlocal, pause, %0..%9, %*, %~ modifiers, %ERRORLEVEL%.\r\n\
Operators: | & && || > >> < 2> 2>> 2>&1, quotes \"...\" and ^ escapes.\r\n\
\r\n\
Xdos extras: ls cat run apps games mem sysinfo uname uptime ticks logo\r\n";

fn cmd_help(io: &mut Io, args: &[String]) -> i32 {
    if args.is_empty() {
        io.out_str(HELP_TEXT);
        return 0;
    }
    // Topical short help.
    let topic = args[0].to_ascii_lowercase();
    let text: &str = match topic.as_str() {
        "dir" => "dir [/b] [/a] [path]\r\n  Lists files and directories. /b uses bare names, /a shows hidden/system entries.\r\n",
        "set" => "set [name[=value]] | set /a expr | set /p name=prompt\r\n  Shows or sets environment variables; /a evaluates integer arithmetic.\r\n",
        "if" => "if [/i] [not] exist file | errorlevel n | defined var | a==b command\r\n  (else ( ... ) supported).\r\n",
        "for" => "for [%i] in (set) do command | for /d | for /f [\"delims=... tokens=...\"]\r\n",
        "find" => "find [/i] [/v] [/c] [/n] \"string\" [file...]\r\n",
        "color" => "color [XY]\r\n  Two hex digits: X = background, Y = foreground. No args resets to 07.\r\n",
        "copy" => "copy [/y] <source> [destination]\r\n",
        "del" => "del [/q] [/f] [/s] <pattern...>\r\n",
        _ => HELP_TEXT,
    };
    io.out_str(text);
    0
}

// ---------------------------------------------------------------------
// echo / cd / prompt / title / color
// ---------------------------------------------------------------------

fn cmd_echo(
    session: &mut ShellSession,
    io: &mut Io,
    args: &[String],
    display: &[String],
) -> i32 {
    let _ = args;
    if display.is_empty() {
        if session.echo {
            io.out_line("ECHO is on.");
        } else {
            io.out_line("ECHO is off.");
        }
        return 0;
    }
    if display.len() == 1 && display[0].eq_ignore_ascii_case("off") {
        session.echo = false;
        return 0;
    }
    if display.len() == 1 && display[0].eq_ignore_ascii_case("on") {
        session.echo = true;
        return 0;
    }
    io.out_line(&display.join(" "));
    0
}

fn cmd_cd(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut parts: Vec<&str> = Vec::new();
    for a in args {
        if a.eq_ignore_ascii_case("/d") {
            continue;
        }
        parts.push(a.as_str());
    }
    if parts.is_empty() {
        let cwd = session.cwd.clone();
        io.out_line(&cwd);
        return 0;
    }
    let target = parts.join(" ");
    let abs = session.resolve(&target);
    match vfs::stat(&abs) {
        None => {
            io.err_line("The system cannot find the path specified.");
            1
        }
        Some(st) if !st.is_dir => {
            io.err_line("The directory name is invalid.");
            1
        }
        Some(_) => {
            session.cwd = abs;
            session.refresh_meta();
            0
        }
    }
}

fn cmd_prompt(session: &mut ShellSession, args: &[String]) -> i32 {
    if args.is_empty() {
        session.prompt_format = None;
    } else {
        session.prompt_format = Some(args.join(" "));
    }
    session.refresh_meta();
    0
}

fn cmd_title(session: &mut ShellSession, args: &[String]) -> i32 {
    if args.is_empty() {
        session.title = String::from("Terminal");
    } else {
        session.title = args.join(" ");
    }
    0
}

fn hex_nibble(c: char) -> Option<u8> {
    match c {
        '0'..='9' => Some(c as u8 - b'0'),
        'a'..='f' => Some(c as u8 - b'a' + 10),
        'A'..='F' => Some(c as u8 - b'A' + 10),
        _ => None,
    }
}

fn cmd_color(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let spec: String = args.join("").trim().to_string();
    let attr = if spec.is_empty() {
        0x07u8
    } else {
        let chars: Vec<char> = spec.chars().collect();
        if chars.len() != 2 {
            io.err_line("The syntax of the command is incorrect.");
            return 1;
        }
        match (hex_nibble(chars[0]), hex_nibble(chars[1])) {
            (Some(bg), Some(fg)) => (bg << 4) | fg,
            _ => {
                io.err_line("The syntax of the command is incorrect.");
                return 1;
            }
        }
    };
    session.color_attr = attr;
    io.apply_attr_live(attr);
    0
}

// ---------------------------------------------------------------------
// dir
// ---------------------------------------------------------------------

fn cmd_dir(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut bare = false;
    let mut show_all = false;
    let mut target: Option<String> = None;
    for a in args {
        let low = a.to_ascii_lowercase();
        let is_switch = (low.len() == 2 && low.starts_with('/') && matches!(b"bawsopqtxn".contains(&&low.as_bytes()[1]), true))
            || low.starts_with("/a:")
            || low.starts_with("/o:")
            || low.starts_with("/t:");
        if is_switch {
            match low.as_bytes()[1] {
                b'b' => bare = true,
                b'a' => show_all = true,
                _ => {}
            }
        } else {
            target = Some(a.clone());
        }
    }
    let target = target.unwrap_or_else(|| String::from("."));

    let (dir_part, leaf) = split_dir_leaf(&target);
    let dir_abs = if dir_part.is_empty() {
        session.cwd.clone()
    } else {
        session.resolve(dir_part)
    };
    let pattern = if leaf.is_empty() { "*" } else { leaf };
    let has_wild = pattern.contains('*') || pattern.contains('?');
    let single_file = if !has_wild && leaf.is_empty() {
        // Target had no trailing slash: might be a file or a directory.
        let full = session.resolve(&target);
        match vfs::stat(&full) {
            Some(st) if !st.is_dir => Some((full, st)),
            _ => None,
        }
    } else {
        None
    };

    let mut entries: Vec<vfs::DirEntry> = Vec::new();
    let mut dir_missing = false;
    let header_dir: String;
    if let Some((full, st)) = single_file {
        header_dir = vfs::parent_of(&full).unwrap_or_else(|| String::from("/"));
        entries.push(vfs::DirEntry {
            name: vfs::file_name_of(&full).to_string(),
            is_dir: false,
            size: st.size,
            modified: st.modified,
            attrs: st.attrs,
        });
    } else if !has_wild {
        // Plain directory name.
        let dir = session.resolve(&target);
        match vfs::stat(&dir) {
            Some(st) if st.is_dir => {
                header_dir = dir.clone();
                match vfs::list_dir(&dir) {
                    Ok(list) => {
                        for e in list {
                            if !show_all && (e.attrs & (vfs::ATTR_HIDDEN | vfs::ATTR_SYSTEM)) != 0 {
                                continue;
                            }
                            entries.push(e);
                        }
                    }
                    Err(_) => {}
                }
            }
            _ => {
                dir_missing = true;
                header_dir = dir;
            }
        }
    } else {
        header_dir = dir_abs.clone();
        match vfs::list_dir(&dir_abs) {
            Ok(list) => {
                for e in list {
                    if !show_all && (e.attrs & (vfs::ATTR_HIDDEN | vfs::ATTR_SYSTEM)) != 0 {
                        continue;
                    }
                    if vfs::wildcard_match(pattern, &e.name) {
                        entries.push(e);
                    }
                }
            }
            Err(_) => dir_missing = true,
        }
    }

    if dir_missing {
        io.err_line("File Not Found");
        return 1;
    }

    // Directories first, then files, each sorted case-insensitively.
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });

    if bare {
        if entries.is_empty() {
            io.err_line("File Not Found");
            return 1;
        }
        for e in &entries {
            io.out_line(&e.name);
        }
        return 0;
    }

    let mut out = String::new();
    let _ = writeln!(out, " Volume in drive C is {}", vfs::VOLUME_LABEL);
    let _ = writeln!(out, " Volume Serial Number is {}", vfs::VOLUME_SERIAL);
    let _ = writeln!(out);
    let _ = writeln!(out, " Directory of {}", header_dir);
    let _ = writeln!(out);

    let mut nfiles = 0u64;
    let mut ndirs = 0u64;
    let mut total_bytes = 0u64;
    for e in &entries {
        if e.is_dir {
            ndirs += 1;
        } else {
            nfiles += 1;
            total_bytes += e.size as u64;
        }
        let size_col = if e.is_dir {
            String::from("<DIR>")
        } else {
            thousands(e.size as u64)
        };
        let _ = writeln!(
            out,
            "{}  {}  {:>14}  {}",
            e.modified.date_mdy(),
            e.modified.time_ampm(),
            size_col,
            e.name
        );
    }
    let _ = writeln!(out, "{:>16} File(s) {:>14} bytes", nfiles, thousands(total_bytes));
    let _ = writeln!(
        out,
        "{:>16} Dir(s)  {:>14} bytes free",
        ndirs,
        thousands(vfs::free_bytes() as u64)
    );
    io.out_str(&out);
    0
}

// ---------------------------------------------------------------------
// type / cat / copy / move / ren / del / mkdir / rmdir
// ---------------------------------------------------------------------

fn print_file(session: &ShellSession, io: &mut Io, arg: &str, unix_style: bool) -> i32 {
    let abs = session.resolve(arg);
    match vfs::stat(&abs) {
        None => {
            if unix_style {
                io.err_line(&format!("cat: {}: No such file or directory", arg));
            } else {
                io.err_line("The system cannot find the file specified.");
            }
            1
        }
        Some(st) if st.is_dir => {
            if unix_style {
                io.err_line(&format!("cat: {}: Is a directory", arg));
            } else {
                io.err_line("Access is denied.");
            }
            1
        }
        Some(_) => match vfs::read_file(&abs) {
            Some(data) => {
                io.out.write_bytes(&data);
                0
            }
            None => {
                io.err_line("Access is denied.");
                1
            }
        },
    }
}

fn cmd_type(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    if args.is_empty() {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let mut code = 0;
    for a in args {
        for abs in expand_wildcards_abs(session, a) {
            if vfs::stat(&abs).is_none() {
                io.err_line("The system cannot find the file specified.");
                code = 1;
                continue;
            }
            if print_file(session, io, &abs, false) != 0 {
                code = 1;
            }
        }
    }
    code
}

fn cmd_cat(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    if args.is_empty() {
        io.err_line("usage: cat <file>...");
        return 1;
    }
    let mut code = 0;
    for a in args {
        for abs in expand_wildcards_abs(session, a) {
            if print_file(session, io, &abs, true) != 0 {
                code = 1;
            }
        }
    }
    code
}

fn cmd_copy(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut pos: Vec<String> = Vec::new();
    for a in args {
        let low = a.to_ascii_lowercase();
        if low.starts_with('/') && low.len() == 2 && matches!(low.as_bytes()[1], b'y' | b'b' | b'v' | b'-') {
            continue;
        }
        pos.push(a.clone());
    }
    if pos.is_empty() || pos.len() > 2 {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let src_pat = &pos[0];
    let dst_arg = if pos.len() == 2 { pos[1].clone() } else { String::from(".") };

    let sources = expand_wildcards_abs(session, src_pat);
    let mut files: Vec<String> = Vec::new();
    for s in sources {
        if let Some(st) = vfs::stat(&s) {
            if !st.is_dir {
                files.push(s);
            }
        }
    }
    if files.is_empty() {
        io.err_line("The system cannot find the file specified.");
        return 1;
    }

    let dst_resolved = session.resolve(&dst_arg);
    let dst_is_dir = vfs::stat(&dst_resolved).map(|s| s.is_dir).unwrap_or(false)
        || dst_arg.ends_with('/')
        || dst_arg.ends_with('\\')
        || dst_arg == "."
        || dst_arg == ".."
        || files.len() > 1;
    if files.len() > 1 && !vfs::stat(&dst_resolved).map(|s| s.is_dir).unwrap_or(false)
        && !(dst_arg.ends_with('/') || dst_arg.ends_with('\\') || dst_arg == "." || dst_arg == "..")
    {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }

    let mut copied = 0usize;
    let mut code = 0;
    for src in &files {
        let target = if dst_is_dir && vfs::stat(&dst_resolved).map(|s| s.is_dir).unwrap_or(false) {
            super::join_abs(&dst_resolved, vfs::file_name_of(src))
        } else if dst_is_dir && !dst_resolved.ends_with(".txt") && !dst_arg.contains('.') {
            // Destination directory does not exist: create it like copy does?
            match vfs::mkdir(&dst_resolved) {
                Ok(()) => super::join_abs(&dst_resolved, vfs::file_name_of(src)),
                Err(_) => {
                    io.err_line("The system cannot find the path specified.");
                    code = 1;
                    continue;
                }
            }
        } else {
            dst_resolved.clone()
        };
        if let Some(parent) = vfs::parent_of(&target) {
            if vfs::stat(&parent).map(|s| s.is_dir).unwrap_or(false) == false {
                io.err_line("The system cannot find the path specified.");
                code = 1;
                continue;
            }
        }
        let data = match vfs::read_file(src) {
            Some(d) => d,
            None => {
                io.err_line("Access is denied.");
                code = 1;
                continue;
            }
        };
        match vfs::write_file(&target, &data) {
            Ok(()) => copied += 1,
            Err(e) => {
                io.err_line(e.message());
                code = 1;
            }
        }
    }
    io.out_line(&format!("{:>9} file(s) copied.", copied));
    if code != 0 {
        code
    } else {
        0
    }
}

fn cmd_move(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut pos: Vec<String> = Vec::new();
    for a in args {
        let low = a.to_ascii_lowercase();
        if low.starts_with('/') && low.len() == 2 && matches!(low.as_bytes()[1], b'y' | b'-' | b'v') {
            continue;
        }
        pos.push(a.clone());
    }
    if pos.len() != 2 {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let sources = expand_wildcards_abs(session, &pos[0]);
    let mut files: Vec<String> = Vec::new();
    for s in sources {
        if let Some(st) = vfs::stat(&s) {
            if !st.is_dir {
                files.push(s);
            }
        }
    }
    if files.is_empty() {
        io.err_line("The system cannot find the file specified.");
        return 1;
    }
    let dst_resolved = session.resolve(&pos[1]);
    let dst_existing_dir = vfs::stat(&dst_resolved).map(|s| s.is_dir).unwrap_or(false);
    if files.len() > 1 && !dst_existing_dir {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let mut moved = 0usize;
    let mut code = 0;
    for src in &files {
        let target = if dst_existing_dir {
            super::join_abs(&dst_resolved, vfs::file_name_of(src))
        } else {
            dst_resolved.clone()
        };
        let target = if dst_existing_dir {
            target
        } else if target.to_ascii_lowercase().ends_with(".exe") || target.contains('.') {
            target
        } else {
            super::join_abs(&dst_resolved, vfs::file_name_of(src))
        };
        if vfs::stat(&target).map(|s| !s.is_dir).unwrap_or(false) {
            let _ = vfs::remove_file(&target);
        }
        match vfs::rename(src, &target) {
            Ok(()) => moved += 1,
            Err(e) => {
                io.err_line(e.message());
                code = 1;
            }
        }
    }
    io.out_line(&format!("{:>9} file(s) moved.", moved));
    if code != 0 {
        code
    } else {
        0
    }
}

fn cmd_ren(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    if args.len() != 2 {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let new = &args[1];
    if new.contains('/') || new.contains('\\') {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let src = session.resolve(&args[0]);
    match vfs::stat(&src) {
        None => {
            io.err_line("The system cannot find the file specified.");
            return 1;
        }
        Some(st) if st.is_dir => {
            io.err_line("Access is denied.");
            return 1;
        }
        Some(_) => {}
    }
    let parent = vfs::parent_of(&src).unwrap_or_else(|| String::from("/"));
    let dst = super::join_abs(&parent, new);
    if vfs::stat(&dst).is_some() {
        io.err_line("A duplicate file name exists, or the file cannot be found.");
        return 1;
    }
    match vfs::rename(&src, &dst) {
        Ok(()) => 0,
        Err(e) => {
            io.err_line(e.message());
            1
        }
    }
}

fn cmd_del(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut patterns: Vec<String> = Vec::new();
    let mut recursive = false;
    for a in args {
        let low = a.to_ascii_lowercase();
        if low.starts_with('/') && low.len() == 2 {
            match low.as_bytes()[1] {
                b'q' | b'f' | b'p' => continue,
                b's' => {
                    recursive = true;
                    continue;
                }
                _ => {}
            }
        }
        patterns.push(a.clone());
    }
    // `/s` combined switches like /s /q are handled above.
    let _ = recursive;
    if patterns.is_empty() {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let mut code = 0;
    let mut any = false;
    for pat in &patterns {
        let matches = expand_wildcards_abs(session, pat);
        let mut deleted = 0usize;
        for abs in matches {
            match vfs::stat(&abs) {
                Some(st) if !st.is_dir => match vfs::remove_file(&abs) {
                    Ok(()) => {
                        deleted += 1;
                        any = true;
                    }
                    Err(e) => {
                        io.err_line(e.message());
                        code = 1;
                    }
                },
                Some(_) => {}
                None => {}
            }
        }
        if deleted == 0 && !pat.contains('*') && !pat.contains('?') {
            io.err_line(&format!("Could Not Find {}", pat));
            code = 1;
        }
        if deleted == 0 && (pat.contains('*') || pat.contains('?')) {
            // No matches is not an error in cmd for wildcards.
            any = true;
        }
    }
    let _ = any;
    code
}

fn cmd_mkdir(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    if args.is_empty() {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let mut code = 0;
    for a in args {
        let abs = session.resolve(a);
        if vfs::stat(&abs).is_some() {
            io.err_line(&format!("A subdirectory or file {} already exists.", a));
            code = 1;
            continue;
        }
        if let Err(e) = vfs::mkdir_all(&abs) {
            io.err_line(e.message());
            code = 1;
        }
    }
    code
}

fn cmd_rmdir(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut recursive = false;
    let mut pos: Vec<String> = Vec::new();
    for a in args {
        let low = a.to_ascii_lowercase();
        if low.starts_with('/') && low.len() > 1 {
            let rest: Vec<char> = low[1..].chars().collect();
            if rest.iter().all(|c| matches!(c, 's' | 'q')) {
                if rest.contains(&'s') {
                    recursive = true;
                }
                continue;
            }
        }
        pos.push(a.clone());
    }
    if pos.is_empty() {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let mut code = 0;
    for a in &pos {
        let abs = session.resolve(a);
        match vfs::stat(&abs) {
            None => {
                io.err_line("The system cannot find the file specified.");
                code = 1;
            }
            Some(st) if !st.is_dir => {
                io.err_line("The directory name is invalid.");
                code = 1;
            }
            Some(_) => {
                if abs == "/" || abs == vfs::HOME {
                    io.err_line("Access is denied.");
                    code = 1;
                    continue;
                }
                if let Err(e) = vfs::remove_dir(&abs, recursive) {
                    io.err_line(e.message());
                    code = 1;
                }
            }
        }
    }
    code
}

// ---------------------------------------------------------------------
// attrib / tree / ls
// ---------------------------------------------------------------------

fn cmd_attrib(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut set_bits: u8 = 0;
    let mut clear_bits: u8 = 0;
    let mut have_change = false;
    let mut targets: Vec<String> = Vec::new();
    for a in args {
        let chars: Vec<char> = a.chars().collect();
        if chars.len() == 2 && (chars[0] == '+' || chars[0] == '-') {
            let bit = match chars[1].to_ascii_uppercase() {
                'R' => vfs::ATTR_READONLY,
                'H' => vfs::ATTR_HIDDEN,
                'S' => vfs::ATTR_SYSTEM,
                'A' => vfs::ATTR_ARCHIVE,
                _ => 0,
            };
            if bit != 0 {
                have_change = true;
                if chars[0] == '+' {
                    set_bits |= bit;
                } else {
                    clear_bits |= bit;
                }
                continue;
            }
        }
        targets.push(a.clone());
    }
    if targets.is_empty() {
        targets.push(String::from("*"));
    }

    if have_change {
        let mut code = 0;
        let mut touched = 0usize;
        for t in &targets {
            let matches = expand_wildcards_abs(session, t);
            for abs in matches {
                if let Some(st) = vfs::stat(&abs) {
                    let new_attrs = (st.attrs & !clear_bits) | set_bits;
                    if let Err(e) = vfs::set_attrs(&abs, new_attrs) {
                        io.err_line(e.message());
                        code = 1;
                    } else {
                        touched += 1;
                    }
                } else if !t.contains('*') && !t.contains('?') {
                    io.err_line("File not found");
                    code = 1;
                }
            }
        }
        let _ = touched;
        return code;
    }

    let mut entries: Vec<(String, u8)> = Vec::new();
    for t in &targets {
        let (dir_part, leaf) = split_dir_leaf(t);
        let dir_abs = if dir_part.is_empty() {
            session.cwd.clone()
        } else {
            session.resolve(dir_part)
        };
        let pat = if leaf.is_empty() { "*" } else { leaf };
        if let Ok(list) = vfs::list_dir(&dir_abs) {
            for e in list {
                if vfs::wildcard_match(pat, &e.name) {
                    entries.push((super::join_abs(&dir_abs, &e.name), e.attrs));
                }
            }
        }
    }
    if entries.is_empty() {
        io.err_line("File not found");
        return 1;
    }
    entries.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
    for (path, attrs) in entries {
        let f = |bit: u8, ch: char| if attrs & bit != 0 { ch } else { ' ' };
        let line = format!(
            "{}{}{}{}            {}",
            f(vfs::ATTR_ARCHIVE, 'A'),
            f(vfs::ATTR_SYSTEM, 'S'),
            f(vfs::ATTR_HIDDEN, 'H'),
            f(vfs::ATTR_READONLY, 'R'),
            path
        );
        io.out_line(&line);
    }
    0
}

fn tree_walk(
    dir: &str,
    prefix: &str,
    files_mode: bool,
    io: &mut Io,
    depth: usize,
) {
    if depth > 16 {
        return;
    }
    let Ok(list) = vfs::list_dir(dir) else {
        return;
    };
    let mut entries: Vec<vfs::DirEntry> = list
        .into_iter()
        .filter(|e| e.is_dir || files_mode)
        .collect();
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    let n = entries.len();
    for (i, e) in entries.iter().enumerate() {
        let last = i + 1 == n;
        let connector = if last { "\\--- " } else { "+--- " };
        io.out_line(&format!("{}{}{}", prefix, connector, e.name));
        if e.is_dir {
            let child = format!("{}{}", prefix, if last { "     " } else { "|    " });
            tree_walk(&super::join_abs(dir, &e.name), &child, files_mode, io, depth + 1);
        }
    }
}

fn cmd_tree(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut files_mode = false;
    let mut target: Option<String> = None;
    for a in args {
        let low = a.to_ascii_lowercase();
        if low == "/f" {
            files_mode = true;
        } else if low == "/a" {
            // ASCII mode is always used.
        } else if !low.starts_with('/') {
            target = Some(a.clone());
        }
    }
    let abs = session.resolve(target.as_deref().unwrap_or("."));
    match vfs::stat(&abs) {
        None => {
            io.err_line("The system cannot find the path specified.");
            return 1;
        }
        Some(st) if !st.is_dir => {
            io.err_line("The directory name is invalid.");
            return 1;
        }
        Some(_) => {}
    }
    io.out_line(&abs);
    tree_walk(&abs, "", files_mode, io, 0);
    0
}

fn cmd_ls(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut long = false;
    let mut all = false;
    let mut target: Option<String> = None;
    for a in args {
        if a.starts_with('-') && a.len() > 1 {
            for c in a[1..].chars() {
                match c {
                    'l' => long = true,
                    'a' => all = true,
                    _ => {}
                }
            }
        } else {
            target = Some(a.clone());
        }
    }
    let abs = session.resolve(target.as_deref().unwrap_or("."));
    let st = match vfs::stat(&abs) {
        Some(s) => s,
        None => {
            io.err_line(&format!(
                "ls: cannot access '{}': No such file or directory",
                target.unwrap_or_else(|| String::from("."))
            ));
            return 1;
        }
    };
    if !st.is_dir {
        if long {
            io.out_line(&format!(
                "{} {:>8} {} {}",
                vfs::attrs_string(st.attrs),
                st.size,
                st.modified,
                vfs::file_name_of(&abs)
            ));
        } else {
            io.out_line(vfs::file_name_of(&abs));
        }
        return 0;
    }
    let list = match vfs::list_dir(&abs) {
        Ok(l) => l,
        Err(e) => {
            io.err_line(e.message());
            return 1;
        }
    };
    let mut entries: Vec<vfs::DirEntry> = list
        .into_iter()
        .filter(|e| all || !e.name.starts_with('.'))
        .collect();
    entries.sort_by(|a, b| {
        b.is_dir
            .cmp(&a.is_dir)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
    });
    if long {
        let mut out = String::new();
        let _ = writeln!(out, "total {}", entries.len());
        for e in &entries {
            let _ = writeln!(
                out,
                "{} {:>8} {} {}",
                vfs::attrs_string(e.attrs),
                e.size,
                e.modified,
                if e.is_dir {
                    format!("{}/", e.name)
                } else {
                    e.name.clone()
                }
            );
        }
        io.out_str(&out);
    } else {
        let names: Vec<String> = entries
            .iter()
            .map(|e| if e.is_dir { format!("{}/", e.name) } else { e.name.clone() })
            .collect();
        if !names.is_empty() {
            io.out_line(&names.join("  "));
        }
    }
    0
}

// ---------------------------------------------------------------------
// find / sort / more / where
// ---------------------------------------------------------------------

fn split_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.split('\n') {
        out.push(String::from(line.strip_suffix('\r').unwrap_or(line)));
    }
    // Drop the trailing empty element produced by a final newline.
    if out.last().map(|s| s.is_empty()).unwrap_or(false) {
        out.pop();
    }
    out
}

fn bytes_split_lines(data: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(data);
    split_lines(&text)
}

fn cmd_find(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut ignore_case = false;
    let mut invert = false;
    let mut count_only = false;
    let mut line_numbers = false;
    let mut pos: Vec<String> = Vec::new();
    for a in args {
        let low = a.to_ascii_lowercase();
        if pos.is_empty() && low.starts_with('/') && low.len() >= 2 {
            let mut all_known = true;
            for c in low[1..].chars() {
                if !matches!(c, 'i' | 'v' | 'c' | 'n') {
                    all_known = false;
                    break;
                }
            }
            if all_known {
                for c in low[1..].chars() {
                    match c {
                        'i' => ignore_case = true,
                        'v' => invert = true,
                        'c' => count_only = true,
                        'n' => line_numbers = true,
                        _ => {}
                    }
                }
                continue;
            }
        }
        pos.push(a.clone());
    }
    if pos.is_empty() {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let needle = pos[0].clone();
    let needle_cmp = if ignore_case {
        needle.to_ascii_lowercase()
    } else {
        needle.clone()
    };
    let files: Vec<String> = pos[1..].to_vec();

    let mut any_match = false;
    if files.is_empty() {
        let data = io.stdin.read_all();
        let lines = bytes_split_lines(&data);
        let mut matched_lines: Vec<String> = Vec::new();
        let mut count = 0u64;
        for (idx, line) in lines.iter().enumerate() {
            let hay = if ignore_case {
                line.to_ascii_lowercase()
            } else {
                line.clone()
            };
            let mut m = hay.contains(&needle_cmp);
            if invert {
                m = !m;
            }
            if m {
                count += 1;
                any_match = true;
                if !count_only {
                    if line_numbers {
                        matched_lines.push(format!("[{}]{}", idx + 1, line));
                    } else {
                        matched_lines.push(line.clone());
                    }
                }
            }
        }
        if count_only {
            io.out_line(&format!("{}", count));
        } else {
            for l in matched_lines {
                io.out_line(&l);
            }
        }
        return if any_match { 0 } else { 1 };
    }

    let mut code = 1;
    for f in &files {
        let abs = session.resolve(f);
        let data = match vfs::read_file(&abs) {
            Some(d) => d,
            None => {
                io.err_line("The system cannot find the file specified.");
                code = 1;
                continue;
            }
        };
        let lines = bytes_split_lines(&data);
        let mut count = 0u64;
        for (idx, line) in lines.iter().enumerate() {
            let hay = if ignore_case {
                line.to_ascii_lowercase()
            } else {
                line.clone()
            };
            let mut m = hay.contains(&needle_cmp);
            if invert {
                m = !m;
            }
            if m {
                count += 1;
                any_match = true;
                if !count_only {
                    if line_numbers {
                        io.out_line(&format!("[{}]{}", idx + 1, line));
                    } else {
                        io.out_line(line);
                    }
                }
            }
        }
        if count_only {
            io.out_line(&format!("---------- {}: {}", f, count));
        }
        if any_match {
            code = 0;
        }
    }
    code
}

fn read_input_text(session: &mut ShellSession, io: &mut Io, files: &[String], code: &mut i32) -> Vec<u8> {
    let mut data: Vec<u8> = Vec::new();
    if files.is_empty() {
        data = io.stdin.read_all();
        return data;
    }
    for f in files {
        let abs = session.resolve(f);
        match vfs::read_file(&abs) {
            Some(d) => data.extend_from_slice(&d),
            None => {
                io.err_line("The system cannot find the file specified.");
                *code = 1;
            }
        }
    }
    data
}

fn cmd_sort(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut reverse = false;
    let mut files: Vec<String> = Vec::new();
    for a in args {
        let low = a.to_ascii_lowercase();
        if low == "/r" {
            reverse = true;
        } else if low.starts_with('/') && low.len() == 2 {
            continue;
        } else {
            files.push(a.clone());
        }
    }
    let mut code = 0;
    let data = read_input_text(session, io, &files, &mut code);
    if code != 0 {
        return code;
    }
    let mut lines = bytes_split_lines(&data);
    lines.sort_by(|a, b| {
        a.to_ascii_lowercase()
            .cmp(&b.to_ascii_lowercase())
            .then_with(|| a.cmp(b))
    });
    if reverse {
        lines.reverse();
    }
    let mut out = String::new();
    for l in lines {
        out.push_str(&l);
        out.push_str("\r\n");
    }
    io.out_str(&out);
    0
}

fn cmd_more(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let files: Vec<String> = args
        .iter()
        .filter(|a| !a.starts_with('/'))
        .cloned()
        .collect();
    let mut code = 0;
    let data = read_input_text(session, io, &files, &mut code);
    if code != 0 {
        return code;
    }
    let lines = bytes_split_lines(&data);
    let mut out = String::new();
    for l in lines {
        out.push_str(&l);
        out.push_str("\r\n");
    }
    io.out_str(&out);
    0
}

fn cmd_where(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut patterns: Vec<String> = Vec::new();
    for a in args {
        let low = a.to_ascii_lowercase();
        if low.starts_with('/') && low.len() == 2 && matches!(low.as_bytes()[1], b'r' | b'q' | b'f' | b't') {
            continue;
        }
        patterns.push(a.clone());
    }
    if patterns.is_empty() {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let mut found: Vec<String> = Vec::new();
    for pat in &patterns {
        // Build candidate patterns: add executable extensions when the
        // pattern has none and no wildcards.
        let leaf_pat = match pat.rfind(|c| c == '/' || c == '\\') {
            Some(i) => &pat[i + 1..],
            None => pat.as_str(),
        };
        let has_ext = leaf_pat.contains('.');
        let has_wild = leaf_pat.contains('*') || leaf_pat.contains('?');
        let mut pats: Vec<String> = vec![pat.clone()];
        if !has_ext && !has_wild {
            pats.push(format!("{}.exe", pat));
            pats.push(format!("{}.bat", pat));
            pats.push(format!("{}.cmd", pat));
        }
        let has_sep = pat.contains('/') || pat.contains('\\');
        for p in pats {
            let (dir_part, leaf) = split_dir_leaf(&p);
            let mut dirs: Vec<String> = Vec::new();
            if has_sep {
                dirs.push(if dir_part.is_empty() {
                    session.cwd.clone()
                } else {
                    session.resolve(dir_part)
                });
            } else {
                dirs.push(session.cwd.clone());
                for d in path_listing(session).split(|c| c == ';' || c == ':') {
                    let d = d.trim();
                    if d.is_empty() {
                        continue;
                    }
                    let abs = session.resolve(d);
                    if !dirs.iter().any(|x| x == &abs) {
                        dirs.push(abs);
                    }
                }
            }
            for d in dirs {
                if let Ok(list) = vfs::list_dir(&d) {
                    let mut names: Vec<String> = list
                        .into_iter()
                        .filter(|e| !e.is_dir && vfs::wildcard_match(leaf, &e.name))
                        .map(|e| e.name)
                        .collect();
                    names.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
                    for n in names {
                        let full = super::join_abs(&d, &n);
                        if !found.iter().any(|x| x.eq_ignore_ascii_case(&full)) {
                            found.push(full);
                        }
                    }
                }
            }
        }
    }
    if found.is_empty() {
        io.err_line("INFO: Could not find files for the given pattern(s).");
        return 1;
    }
    for f in found {
        io.out_line(&f);
    }
    0
}

// ---------------------------------------------------------------------
// pause / exit / start / date / time / vol / whoami / hostname
// ---------------------------------------------------------------------

fn cmd_pause(io: &mut Io) -> i32 {
    io.out_str("Press any key to continue . . .");
    if io.stdin.is_interactive() {
        io.stdin.wait_any_key();
    }
    io.out_str("\r\n");
    0
}

fn cmd_exit(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let _ = io;
    let mut rest: &[String] = args;
    let mut batch = false;
    if !rest.is_empty() && rest[0].eq_ignore_ascii_case("/b") {
        batch = true;
        rest = &rest[1..];
    }
    let code = if rest.is_empty() {
        session.errorlevel
    } else {
        rest[0].parse::<i32>().unwrap_or(session.errorlevel)
    };
    if batch && session.batch_depth > 0 {
        session.pending_exit_batch = Some(code);
    } else {
        session.pending_exit_shell = Some(code);
    }
    code
}

fn cmd_start(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    let mut pos: Vec<String> = Vec::new();
    let mut i = 0usize;
    while i < args.len() {
        let low = args[i].to_ascii_lowercase();
        if pos.is_empty() && low.starts_with('/') && low.len() >= 2 {
            if matches!(low.as_str(), "/d" | "/node" | "/affinity" | "/b" | "/wait" | "/min" | "/max" | "/low" | "/normal" | "/high" | "/realtime" | "/abovenormal" | "/belownormal") {
                i += 1;
                continue;
            }
        }
        pos.push(args[i].clone());
        i += 1;
    }
    if pos.is_empty() {
        return 0;
    }
    let target = &pos[0];
    // `start notepad.exe` should launch the Xdos Notepad app.
    if let Some(id) = app_from_exe_name(target) {
        io.launch_app(id);
        return 0;
    }
    if let Some((path, kind)) = exec::find_executable(session, target) {
        let code = match kind {
            exec::ExecKind::Pe => exec::run_pe(session, io, &path, &pos[1..]),
            exec::ExecKind::Batch => super::run_batch_file(session, io, &path, &pos[1..]),
        };
        return code;
    }
    if let Some(id) = AppId::from_name(target) {
        io.launch_app(id);
        return 0;
    }
    io.err_line("The system cannot find the file specified.");
    1
}

fn app_from_exe_name(name: &str) -> Option<AppId> {
    let low = name.to_ascii_lowercase();
    let stem = low.strip_suffix(".exe").unwrap_or(&low);
    // Only map names that are app aliases, not PE fixtures like hello.
    match stem {
        "terminal" | "term" | "cmd" | "shell" => None,
        other => AppId::from_name(other),
    }
}

fn cmd_date(io: &mut Io, args: &[String]) -> i32 {
    let now = rtc::now();
    if args.iter().any(|a| a.eq_ignore_ascii_case("/t")) {
        io.out_line(&now.date_mdy());
    } else {
        io.out_line(&format!("The current date is: {}", now.date_mdy()));
    }
    0
}

fn cmd_time(io: &mut Io, args: &[String]) -> i32 {
    let now = rtc::now();
    if args.iter().any(|a| a.eq_ignore_ascii_case("/t")) {
        io.out_line(&now.time_ampm());
    } else {
        io.out_line(&format!("The current time is: {}", now.time_hms()));
    }
    0
}

fn cmd_vol(io: &mut Io) -> i32 {
    io.out_line(&format!(" Volume in drive C is {}", vfs::VOLUME_LABEL));
    io.out_line(&format!(" Volume Serial Number is {}", vfs::VOLUME_SERIAL));
    0
}

fn cmd_whoami(session: &ShellSession, io: &mut Io) -> i32 {
    let user = session
        .var("USER")
        .or_else(|| session.var("USERNAME"))
        .unwrap_or_else(|| String::from("admin"));
    io.out_line(&user);
    0
}

fn cmd_hostname(session: &ShellSession, io: &mut Io) -> i32 {
    let name = session
        .var("HOSTNAME")
        .unwrap_or_else(|| String::from("xdos"));
    io.out_line(&name);
    0
}

// ---------------------------------------------------------------------
// systeminfo / tasklist / cmd / run / apps / mem / sysinfo
// ---------------------------------------------------------------------

fn cmd_systeminfo(io: &mut Io) -> i32 {
    let (used, total) = crate::memory::stats();
    let total_mb = (total as u64 * 4) / 1024;
    let used_mb = (used as u64 * 4) / 1024;
    let free_mb = total_mb.saturating_sub(used_mb);
    let up = crate::pit::uptime_ms() / 1000;
    let days = up / 86400;
    let hours = (up % 86400) / 3600;
    let mins = (up % 3600) / 60;
    let host = String::from("XDOS");
    let now = rtc::now();
    let mut out = String::new();
    let _ = writeln!(out, "Host Name:                 {}", host);
    let _ = writeln!(out, "OS Name:                   Xdos");
    let _ = writeln!(out, "OS Version:                {}", VERSION);
    let _ = writeln!(out, "OS Manufacturer:           Xdos Project");
    let _ = writeln!(out, "OS Configuration:          Independent x86_64 operating system");
    let _ = writeln!(out, "System Type:               x86_64-based PC");
    let _ = writeln!(out, "Processor(s):              1 processor (64-bit, long mode)");
    let _ = writeln!(out, "BIOS Version:              GRUB / Multiboot2");
    let _ = writeln!(out, "Total Physical Memory:     {} MB", total_mb);
    let _ = writeln!(out, "Available Physical Memory: {} MB", free_mb);
    let _ = writeln!(out, "Kernel Heap:               {} KiB", crate::allocator::HEAP_SIZE / 1024);
    let _ = writeln!(out, "System Uptime:             {} days, {} hours, {} minutes", days, hours, mins);
    let _ = writeln!(out, "Local Time:                {} {}", now.date_mdy(), now.time_ampm());
    let _ = writeln!(out, "Tasks:                     {}", scheduler::task_count());
    if let Some(fb) = crate::framebuffer::info() {
        let _ = writeln!(
            out,
            "Display:                   {}x{} framebuffer, {} bpp",
            fb.width, fb.height, fb.bpp
        );
    } else {
        let _ = writeln!(out, "Display:                   VGA text mode");
    }
    let _ = writeln!(out, "Filesystem:                in-memory VFS ({} of {} KiB used)", vfs::used_bytes() / 1024, vfs::VOLUME_BYTES / 1024);
    let _ = writeln!(out, "PCI Devices:               {}", crate::pci::device_count());
    io.out_str(&out);
    0
}

fn cmd_tasklist(io: &mut Io) -> i32 {
    let mut out = String::new();
    let _ = writeln!(out, "Image Name                     PID  Type    State");
    let _ = writeln!(out, "========================= ======== ======= =========");
    for t in scheduler::list_tasks() {
        let kind = match t.kind {
            crate::task::TaskKind::User => "user",
            crate::task::TaskKind::KernelThread => "kernel",
        };
        let state = if t.running { "running" } else { "ready" };
        let _ = writeln!(out, "{:<25} {:>8} {:<7} {}", t.name, t.pid, kind, state);
    }
    io.out_str(&out);
    0
}

fn cmd_cmd(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    if args.is_empty() {
        // Already inside the command processor; nested interactive cmd is a
        // no-op at the top level.
        return 0;
    }
    let first = args[0].to_ascii_lowercase();
    if first == "/c" || first == "/k" {
        if args.len() < 2 {
            return 0;
        }
        let line = args[1..].join(" ");
        let saved_exit = io.exit_code;
        io.exit_code = 0;
        super::execute_raw_line(session, io, &line);
        let code = io.exit_code;
        let _ = saved_exit;
        return code;
    }
    if first == "/?" || first == "help" {
        io.out_line("cmd [/c command | /k command]");
        return 0;
    }
    let line = args.join(" ");
    io.exit_code = 0;
    super::execute_raw_line(session, io, &line);
    io.exit_code
}

fn cmd_run(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    if args.is_empty() {
        io.err_line("usage: run <name> | run <file.exe>  (try `apps`, `games` or `ls`)");
        return 1;
    }
    let target = args[0].clone();
    let rest: Vec<String> = args[1..].to_vec();
    if let Some((path, kind)) = exec::find_executable(session, &target) {
        return match kind {
            exec::ExecKind::Pe => exec::run_pe(session, io, &path, &rest),
            exec::ExecKind::Batch => super::run_batch_file(session, io, &path, &rest),
        };
    }
    if let Some(id) = AppId::from_name(&target) {
        io.out_line(&format!("Launching {}...", id.title()));
        io.launch_app(id);
        return 0;
    }
    if let Some(id) = app_from_exe_name(&target) {
        io.out_line(&format!("Launching {}...", id.title()));
        io.launch_app(id);
        return 0;
    }
    io.err_line(&format!(
        "run: unknown app or file `{}` (try `apps`, `games` or `ls`)",
        target
    ));
    1
}

fn cmd_apps(io: &mut Io, games: bool) -> i32 {
    let mut out = String::new();
    for id in AppId::ALL {
        if id.is_game() == games {
            let _ = writeln!(out, "  {:<12} {}", id.title(), id.blurb());
        }
    }
    let _ = writeln!(out);
    let _ = writeln!(out, "Type `run <name>` (or just the name) to launch one.");
    io.out_str(&out);
    0
}

fn cmd_mem(io: &mut Io) -> i32 {
    let (used, total) = crate::memory::stats();
    let mut out = String::new();
    let _ = writeln!(
        out,
        "physical memory: {} KiB usable, {} KiB in use ({} KiB free)",
        total * 4,
        used * 4,
        total.saturating_sub(used) * 4
    );
    let _ = writeln!(out, "heap: {} KiB mapped", crate::allocator::HEAP_SIZE / 1024);
    io.out_str(&out);
    0
}

fn cmd_sysinfo(io: &mut Io) -> i32 {
    let mut out = String::new();
    let _ = writeln!(out, "Xdos {} (x86_64, Rust no_std)", VERSION);
    if let Some(fb) = crate::framebuffer::info() {
        let _ = writeln!(
            out,
            "Display: {}x{} framebuffer, {} bpp, pitch {} B",
            fb.width, fb.height, fb.bpp, fb.pitch
        );
    } else {
        let _ = writeln!(out, "Display: VGA text mode (no linear framebuffer)");
    }
    let (used, total) = crate::memory::stats();
    let _ = writeln!(
        out,
        "Memory:  {} KiB used / {} KiB usable; {} KiB kernel heap",
        used * 4,
        total * 4,
        crate::allocator::HEAP_SIZE / 1024
    );
    let _ = writeln!(
        out,
        "Kernel:  {} task(s), PIT 100 Hz, {} ticks, syscalls enabled",
        scheduler::task_count(),
        crate::pit::ticks()
    );
    let _ = writeln!(
        out,
        "Devices: PS/2 keyboard + mouse, {} PCI device(s), in-memory VFS",
        crate::pci::device_count()
    );
    let _ = writeln!(
        out,
        "Uptime:  {}",
        crate::shell::format_uptime(crate::pit::uptime_ms(), false)
    );
    io.out_str(&out);
    0
}

// ---------------------------------------------------------------------
// set, goto, call
// ---------------------------------------------------------------------

fn cmd_set(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    if args.is_empty() {
        let mut out = String::new();
        for (k, v) in session.env.iter() {
            let _ = writeln!(out, "{}={}", k, v);
        }
        io.out_str(&out);
        return 0;
    }
    let first_low = args[0].to_ascii_lowercase();
    if first_low == "/a" {
        let expr = args[1..].join(" ");
        return cmd_set_a(session, io, &expr);
    }
    if first_low == "/p" {
        return cmd_set_p(session, io, &args[1..].join(" "));
    }
    let joined = args.join(" ");
    if let Some(eq) = joined.find('=') {
        let name = joined[..eq].trim();
        if name.is_empty() {
            io.err_line("The syntax of the command is incorrect.");
            return 1;
        }
        let value = &joined[eq + 1..];
        session.set_var(name, value);
        return 0;
    }
    // Prefix listing.
    let prefix = joined.to_ascii_uppercase();
    let mut out = String::new();
    for (k, v) in session.env.iter() {
        if k.starts_with(&prefix) {
            let _ = writeln!(out, "{}={}", k, v);
        }
    }
    io.out_str(&out);
    if out.is_empty() {
        0
    } else {
        0
    }
}

fn cmd_set_p(session: &mut ShellSession, io: &mut Io, arg: &str) -> i32 {
    let Some(eq) = arg.find('=') else {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    };
    let name = arg[..eq].trim();
    let prompt = &arg[eq + 1..];
    if name.is_empty() {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    if !prompt.is_empty() {
        io.out_str(prompt);
    }
    match io.stdin.read_line() {
        Some(line) => {
            if line.is_empty() {
                1
            } else {
                session.set_var(name, &line);
                0
            }
        }
        None => 1,
    }
}

/// Locate an assignment in a `set /a` expression. Returns
/// `(name_end, op_start, rhs_start)` where `op = &t[op_start..rhs_start-1]`
/// (empty for plain `=`).
fn find_set_assign(t: &str) -> Option<(usize, usize, usize)> {
    let bytes = t.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'=' {
            let prev = if i > 0 { bytes[i - 1] } else { 0 };
            let next = if i + 1 < bytes.len() { bytes[i + 1] } else { 0 };
            if next == b'=' || prev == b'!' || prev == b'=' {
                i += 1;
                continue;
            }
            if prev == b'<' || prev == b'>' {
                if i >= 2 && bytes[i - 2] == prev {
                    return Some((i - 2, i - 2, i + 1));
                }
                i += 1;
                continue;
            }
            if matches!(prev, b'+' | b'-' | b'*' | b'/' | b'%' | b'&' | b'|' | b'^') {
                return Some((i - 1, i - 1, i + 1));
            }
            return Some((i, i, i + 1));
        }
        i += 1;
    }
    None
}

fn apply_set_op(old: i64, op: &str, rhs: i64) -> Option<i64> {
    Some(match op {
        "" => rhs,
        "+" => old.wrapping_add(rhs),
        "-" => old.wrapping_sub(rhs),
        "*" => old.wrapping_mul(rhs),
        "/" => {
            if rhs == 0 {
                return None;
            }
            old.wrapping_div(rhs)
        }
        "%" => {
            if rhs == 0 {
                return None;
            }
            old.wrapping_rem(rhs)
        }
        "&" => old & rhs,
        "|" => old | rhs,
        "^" => old ^ rhs,
        "<<" => old.wrapping_shl(rhs as u32 & 63),
        ">>" => old.wrapping_shr(rhs as u32 & 63),
        _ => return None,
    })
}

fn cmd_set_a(session: &mut ShellSession, io: &mut Io, expr: &str) -> i32 {
    let t = expr.trim();
    if t.is_empty() {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    if let Some((name_end, op_start, rhs_start)) = find_set_assign(t) {
        let name = t[..name_end].trim();
        let op = &t[op_start..rhs_start - 1];
        let rhs = t[rhs_start..].trim();
        if name.is_empty() || !is_ident(name) {
            io.err_line("The syntax of the command is incorrect.");
            return 1;
        }
        let rhs_val = match eval_expr(session, rhs) {
            Some(v) => v,
            None => {
                io.err_line("Missing operator.");
                return 1;
            }
        };
        let old = if op.is_empty() {
            0
        } else {
            session
                .var(name)
                .and_then(|v| parse_i64(&v))
                .unwrap_or(0)
        };
        match apply_set_op(old, op, rhs_val) {
            Some(v) => {
                session.set_var(name, &v.to_string());
                io.out_line(&v.to_string());
                0
            }
            None => {
                io.err_line("Missing operator.");
                1
            }
        }
    } else {
        match eval_expr(session, t) {
            Some(v) => {
                io.out_line(&v.to_string());
                0
            }
            None => {
                io.err_line("Missing operator.");
                1
            }
        }
    }
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return false,
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_i64(s: &str) -> Option<i64> {
    let t = s.trim();
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        i64::from_str_radix(hex, 16).ok()
    } else {
        t.parse::<i64>().ok()
    }
}

struct ExprParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> ExprParser<'a> {
    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn eat(&mut self, b: u8) -> bool {
        if self.peek() == Some(b) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn parse_expr(&mut self, session: &ShellSession) -> Option<i64> {
        let mut v = self.parse_xor(session)?;
        loop {
            let save = self.pos;
            if self.eat(b'|') {
                v |= self.parse_xor(session)?;
            } else {
                self.pos = save;
                break;
            }
        }
        Some(v)
    }

    fn parse_xor(&mut self, session: &ShellSession) -> Option<i64> {
        let mut v = self.parse_and(session)?;
        loop {
            let save = self.pos;
            if self.eat(b'^') {
                v ^= self.parse_and(session)?;
            } else {
                self.pos = save;
                break;
            }
        }
        Some(v)
    }

    fn parse_and(&mut self, session: &ShellSession) -> Option<i64> {
        let mut v = self.parse_shift(session)?;
        loop {
            self.skip_ws();
            if self.pos < self.bytes.len() && self.bytes[self.pos] == b'&' {
                // Avoid consuming `&&`.
                if self.pos + 1 < self.bytes.len() && self.bytes[self.pos + 1] == b'&' {
                    break;
                }
                self.pos += 1;
                v &= self.parse_shift(session)?;
            } else {
                break;
            }
        }
        Some(v)
    }

    fn parse_shift(&mut self, session: &ShellSession) -> Option<i64> {
        let mut v = self.parse_add(session)?;
        loop {
            self.skip_ws();
            if self.pos + 1 < self.bytes.len()
                && self.bytes[self.pos] == b'<'
                && self.bytes[self.pos + 1] == b'<'
            {
                self.pos += 2;
                let r = self.parse_add(session)?;
                v = v.wrapping_shl(r as u32 & 63);
            } else if self.pos + 1 < self.bytes.len()
                && self.bytes[self.pos] == b'>'
                && self.bytes[self.pos + 1] == b'>'
            {
                self.pos += 2;
                let r = self.parse_add(session)?;
                v = v.wrapping_shr(r as u32 & 63);
            } else {
                break;
            }
        }
        Some(v)
    }

    fn parse_add(&mut self, session: &ShellSession) -> Option<i64> {
        let mut v = self.parse_mul(session)?;
        loop {
            self.skip_ws();
            match self.bytes.get(self.pos).copied() {
                Some(b'+') => {
                    self.pos += 1;
                    v = v.wrapping_add(self.parse_mul(session)?);
                }
                Some(b'-') => {
                    self.pos += 1;
                    v = v.wrapping_sub(self.parse_mul(session)?);
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_mul(&mut self, session: &ShellSession) -> Option<i64> {
        let mut v = self.parse_unary(session)?;
        loop {
            self.skip_ws();
            match self.bytes.get(self.pos).copied() {
                Some(b'*') => {
                    self.pos += 1;
                    v = v.wrapping_mul(self.parse_unary(session)?);
                }
                Some(b'/') => {
                    self.pos += 1;
                    let r = self.parse_unary(session)?;
                    if r == 0 {
                        return None;
                    }
                    v = v.wrapping_div(r);
                }
                Some(b'%') => {
                    self.pos += 1;
                    let r = self.parse_unary(session)?;
                    if r == 0 {
                        return None;
                    }
                    v = v.wrapping_rem(r);
                }
                _ => break,
            }
        }
        Some(v)
    }

    fn parse_unary(&mut self, session: &ShellSession) -> Option<i64> {
        self.skip_ws();
        match self.bytes.get(self.pos).copied() {
            Some(b'+') => {
                self.pos += 1;
                self.parse_unary(session)
            }
            Some(b'-') => {
                self.pos += 1;
                Some(self.parse_unary(session)?.wrapping_neg())
            }
            Some(b'~') => {
                self.pos += 1;
                Some(!self.parse_unary(session)?)
            }
            Some(b'!') => {
                self.pos += 1;
                let v = self.parse_unary(session)?;
                Some(if v == 0 { 1 } else { 0 })
            }
            _ => self.parse_primary(session),
        }
    }

    fn parse_primary(&mut self, session: &ShellSession) -> Option<i64> {
        self.skip_ws();
        let b = *self.bytes.get(self.pos)?;
        if b == b'(' {
            self.pos += 1;
            let v = self.parse_expr(session)?;
            if !self.eat(b')') {
                return None;
            }
            return Some(v);
        }
        if b.is_ascii_digit() {
            let start = self.pos;
            if b == b'0'
                && self.pos + 1 < self.bytes.len()
                && (self.bytes[self.pos + 1] == b'x' || self.bytes[self.pos + 1] == b'X')
            {
                self.pos += 2;
                while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_hexdigit() {
                    self.pos += 1;
                }
                let s = core::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
                return parse_i64(s);
            }
            while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
                self.pos += 1;
            }
            let s = core::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
            return s.parse::<i64>().ok();
        }
        if b.is_ascii_alphabetic() || b == b'_' {
            let start = self.pos;
            while self.pos < self.bytes.len()
                && (self.bytes[self.pos].is_ascii_alphanumeric() || self.bytes[self.pos] == b'_')
            {
                self.pos += 1;
            }
            let name = core::str::from_utf8(&self.bytes[start..self.pos]).ok()?;
            let val = session.var(name).unwrap_or_default();
            return parse_i64(&val).or(Some(0));
        }
        None
    }
}

fn eval_expr(session: &ShellSession, expr: &str) -> Option<i64> {
    let mut p = ExprParser {
        bytes: expr.as_bytes(),
        pos: 0,
    };
    let v = p.parse_expr(session)?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return None;
    }
    Some(v)
}

fn cmd_goto(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    if args.is_empty() {
        io.err_line("The syntax of the command is incorrect.");
        return 1;
    }
    let label = args.join(" ");
    let label = label.trim();
    if session.batch_depth == 0 {
        io.err_line(&format!(
            "The system cannot find the batch label specified - {}",
            label.trim_start_matches(':')
        ));
        return 1;
    }
    session.pending_goto = Some(String::from(label));
    0
}

fn cmd_call(session: &mut ShellSession, io: &mut Io, args: &[String]) -> i32 {
    if args.is_empty() {
        return 0;
    }
    let target = args[0].clone();
    if target.starts_with(':') {
        let label = target.trim_start_matches(':');
        let idx_opt = {
            let Some(frame) = session.frames.last() else {
                io.err_line(&format!(
                    "The system cannot find the batch label specified - {}",
                    label
                ));
                return 1;
            };
            frame.lines.iter().position(|l| {
                let t = l.trim_start();
                t.starts_with(':')
                    && !t.starts_with("::")
                    && t[1..].trim().eq_ignore_ascii_case(label)
            })
        };
        match idx_opt {
            Some(idx) => {
                let saved_pc = match session.frames.last() {
                    Some(f) => f.pc,
                    None => return 1,
                };
                let saved_args = session.args.clone();
                if let Some(f) = session.frames.last_mut() {
                    f.call_stack.push(super::CallReturn {
                        pc: saved_pc,
                        args: saved_args,
                    });
                    f.pc = idx;
                }
                session.args = args[1..].to_vec();
                0
            }
            None => {
                io.err_line(&format!(
                    "The system cannot find the batch label specified - {}",
                    label
                ));
                1
            }
        }
    } else {
        if let Some((path, kind)) = exec::find_executable(session, &target) {
            let cargs: Vec<String> = args[1..].to_vec();
            return match kind {
                exec::ExecKind::Batch => super::run_batch_file(session, io, &path, &cargs),
                exec::ExecKind::Pe => exec::run_pe(session, io, &path, &cargs),
            };
        }
        // Calling a batch file by explicit path even without an extension
        // probe match falls through to the standard error.
        io.err_line(&format!(
            "'{}' is not recognized as an internal or external command, operable program or batch file.",
            target
        ));
        1
    }
}
