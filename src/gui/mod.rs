//! Graphical user interface: boot splash, desktop window manager and
//! mouse pointer. The desktop owns the whole framebuffer once the splash
//! finishes; boot console mirroring is turned off at that point.

pub mod draw;
mod desktop;

use crate::cpu;
use crate::framebuffer::{self, Fb};
use crate::mouse;
use crate::pit;
use crate::sync::Mutex;
use alloc::vec::Vec;
use draw::{draw_logo, mix, rgb, Canvas, Rect};

pub use draw::Rect as GuiRect;

/// Requests from apps (e.g. the Terminal's `run` command) to open another
/// window. Drained by the desktop event loop every frame.
static LAUNCH_QUEUE: Mutex<Vec<apps::AppId>> = Mutex::new(Vec::new());

use crate::apps;

/// Queue an app or game to be launched by the desktop.
pub fn request_launch(id: apps::AppId) {
    LAUNCH_QUEUE.lock().push(id);
}

/// Classic arrow pointer: 0 = transparent, 1 = black outline, 2 = white fill.
const CURSOR_W: usize = 12;
const CURSOR_H: usize = 19;
const CURSOR_BITMAP: [[u8; CURSOR_W]; CURSOR_H] = [
    [1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 2, 2, 1, 0, 0, 0, 0, 0, 0, 0, 0],
    [1, 2, 2, 2, 1, 0, 0, 0, 0, 0, 0, 0],
    [1, 2, 2, 2, 2, 1, 0, 0, 0, 0, 0, 0],
    [1, 2, 2, 2, 2, 2, 1, 0, 0, 0, 0, 0],
    [1, 2, 2, 2, 2, 2, 2, 1, 0, 0, 0, 0],
    [1, 2, 2, 2, 2, 2, 2, 2, 1, 0, 0, 0],
    [1, 2, 2, 2, 2, 2, 2, 2, 2, 1, 0, 0],
    [1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1, 0],
    [1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2, 1],
    [1, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1],
    [1, 2, 2, 1, 2, 2, 1, 0, 0, 0, 0, 0],
    [1, 2, 1, 0, 1, 2, 2, 1, 0, 0, 0, 0],
    [1, 1, 0, 0, 1, 2, 2, 1, 0, 0, 0, 0],
    [1, 0, 0, 0, 0, 1, 2, 2, 1, 0, 0, 0],
    [0, 0, 0, 0, 0, 1, 2, 2, 1, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 1, 1, 0, 0, 0, 0],
];

pub(super) fn draw_cursor(c: &Canvas, x: i32, y: i32) {
    let dark = rgb(0, 0, 0);
    let light = rgb(255, 255, 255);
    // Soft drop shadow one pixel down-right for visibility on light and
    // dark backgrounds alike.
    for (dy, row) in CURSOR_BITMAP.iter().enumerate() {
        for (dx, &px) in row.iter().enumerate() {
            if px != 0 {
                c.put_pixel(x + dx as i32 + 1, y + dy as i32 + 1, rgb(8, 12, 22));
            }
        }
    }
    for (dy, row) in CURSOR_BITMAP.iter().enumerate() {
        for (dx, &px) in row.iter().enumerate() {
            if px == 1 {
                c.put_pixel(x + dx as i32, y + dy as i32, dark);
            } else if px == 2 {
                c.put_pixel(x + dx as i32, y + dy as i32, light);
            }
        }
    }
}

/// Called once during early boot, after the framebuffer is initialized.
pub fn init() {
    if let Some(fb) = framebuffer::info() {
        if fb.supported {
            mouse::set_position(fb.width as i32 / 2, fb.height as i32 / 2);
            crate::println!(
                "[ ok ] GUI compositor: desktop, windows, {} apps/games",
                apps::AppId::ALL.len()
            );
        }
    }
}

/// Branded boot splash shown after kernel self-tests pass and before the
/// scheduler starts the desktop task.
pub fn boot_splash() {
    let Some(fb) = framebuffer::info() else {
        return;
    };
    if !fb.supported {
        return;
    }
    // The desktop is about to own the screen: stop mirroring kernel log
    // output into the framebuffer so it cannot scribble over the splash
    // or the windows that follow.
    framebuffer::set_console_mirror(false);

    let start = pit::uptime_ms();
    const DURATION_MS: u64 = 1100;
    let mut last_pct: i32 = -1;
    loop {
        let elapsed = pit::uptime_ms().saturating_sub(start);
        let pct = ((elapsed * 100) / DURATION_MS).min(100) as i32;
        if pct != last_pct {
            draw_splash(&fb, pct as u32);
            last_pct = pct;
        }
        if pct >= 100 {
            break;
        }
        cpu::hlt();
    }
}

fn draw_splash(fb: &Fb, pct: u32) {
    let w = fb.width as i32;
    let h = fb.height as i32;
    let c = Canvas::root(fb, Rect::new(0, 0, w, h));
    let top_col = rgb(6, 11, 23);
    let bot_col = rgb(13, 29, 52);
    c.vgradient(0, 0, w, h, top_col, bot_col);

    // Decorative rings echoed from the desktop wallpaper.
    let base_mid = mix(top_col, bot_col, 140);
    c.circle_outline(w - 150, h - 110, 280, 3, mix(base_mid, rgb(56, 189, 248), 40));
    c.circle_outline(w - 150, h - 110, 228, 2, mix(base_mid, rgb(56, 189, 248), 24));
    c.circle_outline(120, 110, 180, 2, mix(base_mid, rgb(56, 189, 248), 24));

    let logo_size = (h / 4).clamp(72, 148);
    let block_h = logo_size + 18 + 64 + 10 + 16 + 28 + 14 + 14 + 16;
    let top = ((h - block_h) / 2).max(14);
    let cx = w / 2;

    draw_logo(
        &c,
        cx - logo_size / 2,
        top,
        logo_size,
        rgb(56, 189, 248),
        rgb(12, 27, 48),
    );

    let title_y = top + logo_size + 16;
    c.text_centered(cx, title_y, "Xdos", rgb(248, 250, 252), 4);

    let tag_y = title_y + 64 + 12;
    c.text_centered(
        cx,
        tag_y,
        "x86_64  |  Rust no_std  |  Version 0.3.0",
        rgb(125, 211, 252),
        1,
    );

    let bar_w = (w * 2 / 3).clamp(220, 460);
    let bar_h = 14;
    let bar_x = cx - bar_w / 2;
    let bar_y = tag_y + 16 + 30;
    c.round_rect(bar_x - 2, bar_y - 2, bar_w + 4, bar_h + 4, 8, rgb(30, 58, 95));
    c.round_rect(bar_x, bar_y, bar_w, bar_h, 6, rgb(10, 21, 39));
    let fill_w = (bar_w - 4) * pct as i32 / 100;
    if fill_w > 0 {
        c.round_rect(bar_x + 2, bar_y + 2, fill_w, bar_h - 4, 4, rgb(56, 189, 248));
    }
    let status = match pct {
        0..=24 => "Starting kernel services...",
        25..=49 => "Mounting ramfs and devices...",
        50..=74 => "Preparing desktop...",
        75..=99 => "Almost ready...",
        _ => "Welcome to Xdos",
    };
    c.text_centered(cx, bar_y + bar_h + 14, status, rgb(148, 163, 184), 1);
}

/// Entry point of the desktop scheduler task.
pub extern "C" fn desktop_task(_arg: u64) -> ! {
    desktop::run()
}
