//! About Zeybros: logo, build identity and system summary.

use super::App;
use zeybros_gfx::{draw_logo, rgb, Canvas};
use zeybros_runtime::{build, sys, time};

const TOP: u32 = rgb(10, 18, 32);
const BOTTOM: u32 = rgb(15, 30, 52);
const TEXT: u32 = rgb(226, 232, 240);
const DIM: u32 = rgb(125, 145, 170);
const ACCENT: u32 = rgb(56, 189, 248);
const ACCENT_SOFT: u32 = rgb(125, 211, 252);

pub struct AboutApp {
    last_sec: u64,
    display: Option<(u32, u32)>,
}

impl AboutApp {
    pub fn new() -> Self {
        let display = sys::display_info()
            .ok()
            .map(|info| (info.width, info.height));
        AboutApp {
            last_sec: time::uptime_ms() / 1000,
            display,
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
        c.text(108, 22, "Zeybros", rgb(248, 250, 252), 3);
        let version = alloc::format!(
            "Version {}  |  {}  |  x86_64",
            build::VERSION,
            build::stamp()
        );
        c.text(110, 72, &version, ACCENT_SOFT, 1);
        c.text(
            24,
            104,
            "The Zeybros desktop environment running in ring 3 on the Xdos kernel.",
            DIM,
            1,
        );
        c.hline(24, 124, w - 48, rgb(30, 52, 82));

        let mut y = 134;
        let display_line = match self.display {
            Some((dw, dh)) => alloc::format!(
                "Display   {}x{} XRGB8888 shared backbuffer, 32 bpp",
                dw,
                dh
            ),
            None => alloc::string::String::from("Display   no framebuffer detected"),
        };
        c.text(24, y, &display_line, TEXT, 1);
        y += 20;
        let now = time::now();
        let clock_line = alloc::format!(
            "Clock     {:04}-{:02}-{:02} {:02}:{:02}:{:02}  ({})",
            now.year,
            now.month,
            now.day,
            now.hour,
            now.minute,
            now.second,
            time::format_uptime(now.uptime_ms, true)
        );
        c.text(24, y, &clock_line, TEXT, 1);
        y += 20;
        c.text(
            24,
            y,
            "Input     PS/2 keyboard + PS/2 mouse via SYS_INPUT_READ",
            TEXT,
            1,
        );
        y += 20;
        c.text(
            24,
            y,
            "Display   SYS_DISPLAY_MAP backbuffer + SYS_DISPLAY_PRESENT damage",
            TEXT,
            1,
        );
        y += 20;
        c.text(
            24,
            y,
            "Boot      GRUB2 / Multiboot2  (BIOS + UEFI), no_std, no crates.io",
            TEXT,
            1,
        );
        y += 26;
        c.hline(24, y - 8, w - 48, rgb(30, 52, 82));
        c.text(
            24,
            y,
            "Apps      Terminal, Files, Notepad, Calculator, About",
            ACCENT_SOFT,
            1,
        );
        y += 20;
        c.text(24, y, "Games     Snake, Pong, Tic-Tac-Toe, 2048", ACCENT_SOFT, 1);
        y += 20;
        c.text(
            24,
            y,
            "Tip       Click the Zeybros menu or a desktop icon to launch apps.",
            DIM,
            1,
        );
    }
}
