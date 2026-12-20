//! Shared line-oriented shell used by the graphical Terminal app and
//! the text-mode fallback console.

use crate::apps::AppId;
use alloc::string::String;
use core::fmt::Write;

pub const VERSION: &str = "0.3.2";

pub struct ShellOutput {
    pub text: String,
    pub clear: bool,
    pub launch: Option<AppId>,
}

impl ShellOutput {
    fn text(text: String) -> Self {
        ShellOutput {
            text,
            clear: false,
            launch: None,
        }
    }
}

pub fn execute(line: &str) -> ShellOutput {
    // Free processes that exited since the last syscall or spawn; this is
    // also safe here because the shell runs on a kernel task, not in any
    // exiting user address space.
    crate::scheduler::reap_pending();
    let trimmed = line.trim();
    if trimmed.is_empty() {
        return ShellOutput::text(String::new());
    }

    let mut parts = trimmed.splitn(2, |c: char| c.is_ascii_whitespace());
    let cmd = parts.next().unwrap_or("");
    let rest = parts.next().unwrap_or("").trim();

    if cmd.eq_ignore_ascii_case("help") {
        return ShellOutput::text(String::from(
            "Xdos shell commands:\n  help           show this help\n  apps           list applications\n  games          list games\n  run <name>     launch an app or game in a window\n  run <file.exe> load and run a PE32+ executable (e.g. hello.exe)\n  ls             list files\n  cat <file>     print a file\n  echo <text>    print text\n  clear          clear the terminal\n  sysinfo        kernel, memory and display info\n  uname          identify the kernel\n  uptime         time since boot\n  mem            physical memory statistics\n  ticks          PIT tick counter\n  logo           print the Xdos banner\n  version        print the Xdos version\n\nApps and games can also be launched by typing their name directly.",
        ));
    }
    if cmd.eq_ignore_ascii_case("apps") || cmd.eq_ignore_ascii_case("games") {
        let games = cmd.eq_ignore_ascii_case("games");
        let mut out = String::new();
        for id in AppId::ALL {
            if id.is_game() == games {
                let _ = writeln!(out, "  {:<12} {}", id.title(), id.blurb());
            }
        }
        let _ = writeln!(
            out,
            "\nType `run <name>` (or just the name) to launch one."
        );
        return ShellOutput::text(out);
    }
    if cmd.eq_ignore_ascii_case("run") {
        if rest.is_empty() {
            return ShellOutput::text(String::from(
                "usage: run <name> | run <file.exe>  (try `apps`, `games` or `ls`)",
            ));
        }
        if rest.to_ascii_lowercase().ends_with(".exe") {
            return run_pe(rest);
        }
        return match AppId::from_name(rest) {
            Some(id) => launch_output(id),
            None => ShellOutput::text(alloc::format!(
                "run: unknown app `{}` (try `apps` or `games`, or `run <file.exe>`)",
                rest
            )),
        };
    }
    if rest.is_empty() && cmd.len() > 4 && cmd.to_ascii_lowercase().ends_with(".exe") {
        return run_pe(cmd);
    }
    if let Some(id) = AppId::from_name(cmd) {
        return launch_output(id);
    }

    if cmd.eq_ignore_ascii_case("ls") {
        let files = crate::vfs::list();
        if files.is_empty() {
            return ShellOutput::text(String::from("(ramfs is empty)"));
        }
        let mut out = String::new();
        for (path, size) in files {
            let _ = writeln!(out, "{:<28} {:>6} B", path, size);
        }
        return ShellOutput::text(out);
    }
    if cmd.eq_ignore_ascii_case("cat") {
        if rest.is_empty() {
            return ShellOutput::text(String::from("usage: cat <file>"));
        }
        let path = crate::vfs::normalize_path(rest);
        return match crate::vfs::read_file(&path) {
            Some(data) => match core::str::from_utf8(&data) {
                Ok(s) => ShellOutput::text(String::from(s)),
                Err(_) => ShellOutput::text(String::from("<binary file>")),
            },
            None => ShellOutput::text(alloc::format!("cat: {}: no such file", path)),
        };
    }
    if cmd.eq_ignore_ascii_case("echo") {
        return ShellOutput::text(String::from(rest));
    }
    if cmd.eq_ignore_ascii_case("clear") {
        return ShellOutput {
            text: String::new(),
            clear: true,
            launch: None,
        };
    }
    if cmd.eq_ignore_ascii_case("version") {
        return ShellOutput::text(alloc::format!("Xdos {}", VERSION));
    }
    if cmd.eq_ignore_ascii_case("uname") {
        return ShellOutput::text(alloc::format!(
            "Xdos {} x86_64 (Rust no_std kernel)",
            VERSION
        ));
    }
    if cmd.eq_ignore_ascii_case("whoami") {
        return ShellOutput::text(String::from("root"));
    }
    if cmd.eq_ignore_ascii_case("uptime") {
        let ms = crate::pit::uptime_ms();
        return ShellOutput::text(format_uptime(ms, true));
    }
    if cmd.eq_ignore_ascii_case("ticks") {
        return ShellOutput::text(alloc::format!("{} PIT ticks (100 Hz)", crate::pit::ticks()));
    }
    if cmd.eq_ignore_ascii_case("mem") {
        let (used, total) = crate::memory::stats();
        let text = alloc::format!(
            "physical memory: {} KiB usable, {} KiB in use ({} KiB free)\nheap: {} KiB mapped",
            total * 4,
            used * 4,
            total.saturating_sub(used) * 4,
            crate::allocator::HEAP_SIZE / 1024
        );
        return ShellOutput::text(text);
    }
    if cmd.eq_ignore_ascii_case("sysinfo") {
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
            crate::scheduler::task_count(),
            crate::pit::ticks()
        );
        let _ = writeln!(
            out,
            "Devices: PS/2 keyboard + mouse, {} PCI device(s), ramfs VFS",
            crate::pci::device_count()
        );
        let _ = writeln!(out, "Uptime:  {}", format_uptime(crate::pit::uptime_ms(), false));
        return ShellOutput::text(out);
    }
    if cmd.eq_ignore_ascii_case("logo") {
        return ShellOutput::text(String::from(
            "##   ##  ######    #####    ######\n ## ##   ##   ##  ##   ##  ##     \n  ###    ##   ##  ##   ##  ##### \n  ###    ##   ##  ##   ##      ##\n ## ##   ##   ##  ##   ##  ##   ##\n##   ##  ######    #####    ##### \n",
        ));
    }

    ShellOutput::text(alloc::format!(
        "sh: {}: command not found (try `help`)",
        cmd
    ))
}

fn launch_output(id: AppId) -> ShellOutput {
    ShellOutput {
        text: alloc::format!("Launching {}...", id.title()),
        clear: false,
        launch: Some(id),
    }
}

/// Load a PE32+ `.exe` from ramfs, run it as a preemptible ring-3
/// process, and wait for its console output. The shell task sleeps in
/// `hlt` while the user task runs and is reaped on exit/fault.
fn run_pe(name: &str) -> ShellOutput {
    let path = crate::vfs::normalize_path(name);
    let Some(image) = crate::vfs::read_file(&path) else {
        return ShellOutput::text(alloc::format!(
            "run: {}: no such file (try `ls`)",
            path
        ));
    };
    crate::win32::reset();
    match crate::process::Process::spawn_pe("pe-exe", &image) {
        Ok(info) => {
            let mut out = alloc::format!(
                "PE32+ {}: image 0x{:X} ({} KiB), entry 0x{:X}, {} import(s)",
                name,
                info.image_base,
                (info.size_of_image + 1023) / 1024,
                info.entry,
                info.imports,
            );
            if info.relocations > 0 {
                let _ = write!(
                    out,
                    ", relocated from 0x{:X} ({} fixups)",
                    info.preferred_base, info.relocations
                );
            }
            let _ = writeln!(out, ", pid {}", info.pid);
            while !crate::win32::done() {
                crate::cpu::hlt();
            }
            out.push_str(&alloc::format!(
                "process exited with code {}\n",
                crate::win32::exit_code()
            ));
            let text = crate::win32::take_output();
            if !text.is_empty() {
                out.push_str("--- program output ---\n");
                out.push_str(&text);
                if !text.ends_with('\n') {
                    out.push('\n');
                }
            }
            ShellOutput::text(out)
        }
        Err(e) => ShellOutput::text(alloc::format!("run: {}: {}", path, e)),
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
