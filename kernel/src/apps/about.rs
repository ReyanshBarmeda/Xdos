//! About Xdos — logo, system summary and credits.

use super::App;
use crate::gui::draw::{draw_logo, rgb, Canvas};
use crate::shell;

const TOP: u32 = rgb(10, 18, 32);
const BOTTOM: u32 = rgb(15, 30, 52);
const TEXT: u32 = rgb(226, 232, 240);
const DIM: u32 = rgb(125, 145, 170);
const ACCENT: u32 = rgb(56, 189, 248);
const ACCENT_SOFT: u32 = rgb(125, 211, 252);

pub struct AboutApp {
    last_sec: u64,
}

impl AboutApp {
    pub fn new() -> Self {
        AboutApp {
            last_sec: crate::pit::uptime_ms() / 1000,
        }
    }
}

impl App for AboutApp {
    fn default_size(&self) -> (i32, i32) {
        (620, 336)
    }

    fn update(&mut self, now_ms: u64) -> bool {
        let sec = now_ms / 1000;
        if sec != self.last_sec {
            self.last_sec = sec;
            return true;
        }
        false
    }

    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        c.vgradient(0, 0, w, h, TOP, BOTTOM);

        draw_logo(c, 22, 20, 72, ACCENT, rgb(13, 27, 48));
        c.text(108, 22, "Xdos", rgb(248, 250, 252), 3);
        let version = alloc::format!(
            "Version {}  |  {}  |  x86_64",
            crate::build::VERSION,
            crate::build::stamp()
        );
        c.text(110, 72, &version, ACCENT_SOFT, 1);
        c.text(
            24,
            104,
            "An independent x86_64 operating system with zero crates.io dependencies.",
            DIM,
            1,
        );
        c.hline(24, 124, w - 48, rgb(30, 52, 82));

        let mut y = 134;
        if let Some(fb) = crate::framebuffer::info() {
            let line = alloc::format!(
                "Display   {}x{} framebuffer, {} bpp (linear pixel surface)",
                fb.width, fb.height, fb.bpp
            );
            c.text(24, y, &line, TEXT, 1);
        }
        y += 20;
        let (used, total) = crate::memory::stats();
        let mem = alloc::format!(
            "Memory    {} KiB in use / {} KiB usable, {} KiB kernel heap",
            used * 4,
            total * 4,
            crate::allocator::HEAP_SIZE / 1024
        );
        c.text(24, y, &mem, TEXT, 1);
        y += 20;
        let up = alloc::format!(
            "Uptime    {}   ({} tasks, PIT 100 Hz)",
            shell::format_uptime(crate::pit::uptime_ms(), false),
            crate::scheduler::task_count()
        );
        c.text(24, y, &up, TEXT, 1);
        y += 20;
        c.text(
            24,
            y,
            "Input     PS/2 keyboard + PS/2 mouse, 16/24/32bpp GUI toolkit",
            TEXT,
            1,
        );
        y += 20;
        c.text(
            24,
            y,
            "Boot      GRUB2 / Multiboot2  (BIOS + UEFI)",
            TEXT,
            1,
        );
        y += 26;
        c.hline(24, y - 8, w - 48, rgb(30, 52, 82));
        c.text(24, y, "Apps      Terminal, Files, Notepad, Calculator", ACCENT_SOFT, 1);
        y += 20;
        c.text(24, y, "Games     Snake, Pong, Tic-Tac-Toe, 2048", ACCENT_SOFT, 1);
        y += 20;
        c.text(
            24,
            y,
            "Tip       Click the Xdos menu or a desktop icon to launch apps.",
            DIM,
            1,
        );
    }
}
