//! Minimal GUI — title bar and mouse pointer drawn on the linear
//! framebuffer. The text console occupies everything below the title bar.

use crate::framebuffer;
use crate::mouse;
use crate::println;
use crate::sync::Mutex;
use crate::vga_buffer;

const TITLE_BAR_RGB: u32 = 0x00335577;
const CURSOR_W: u32 = 12;
const CURSOR_H: u32 = 19;

/// Classic arrow pointer: 0 = transparent, 1 = black outline, 2 = white fill.
const CURSOR_BITMAP: [[u8; CURSOR_W as usize]; CURSOR_H as usize] = [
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

struct CursorState {
    last: Option<(u32, u32)>,
}

static CURSOR: Mutex<CursorState> = Mutex::new(CursorState { last: None });

pub fn init() {
    if framebuffer::info().is_some() {
        println!("[ ok ] GUI compositor (framebuffer + cursor)");
        draw_title_bar();
        update_cursor(true);
    }
}

fn fb_width() -> u32 {
    framebuffer::info().map(|f| f.width).unwrap_or(0)
}

fn fb_height() -> u32 {
    framebuffer::info().map(|f| f.height).unwrap_or(0)
}

fn draw_title_bar() {
    let h = framebuffer::TOP_INSET.min(fb_height());
    framebuffer::fill_rect(0, 0, fb_width(), h, TITLE_BAR_RGB);
}

/// Restore the scene under a rectangle: the title bar colour above
/// TOP_INSET, and the console cells below it from the text shadow.
fn restore_rect(x: u32, y: u32, w: u32, h: u32) {
    let (fw, fh) = (fb_width(), fb_height());
    let x1 = (x + w).min(fw);
    let y1 = (y + h).min(fh);
    if x >= x1 || y >= y1 {
        return;
    }

    let inset = framebuffer::TOP_INSET.min(fh);
    if y < inset {
        let bar_y1 = y1.min(inset);
        framebuffer::fill_rect(x, y, x1 - x, bar_y1 - y, TITLE_BAR_RGB);
    }
    if y1 > inset {
        let Some(fb) = framebuffer::info() else {
            return;
        };
        let cell_w = (fb.width / 80).max(1);
        let cell_h = ((fb.height - inset) / 25).max(1);
        let cy0 = y.max(inset);
        let col0 = x / cell_w;
        let col1 = ((x1 - 1) / cell_w).min(79);
        let row0 = (cy0 - inset) / cell_h;
        let row1 = ((y1 - 1 - inset) / cell_h).min(24);
        for row in row0..=row1 {
            for col in col0..=col1 {
                vga_buffer::redraw_cell(col as usize, row as usize);
            }
        }
    }
}

fn draw_cursor_at(x: u32, y: u32) {
    for (dy, row) in CURSOR_BITMAP.iter().enumerate() {
        for (dx, &px) in row.iter().enumerate() {
            let rgb = match px {
                1 => 0x000000,
                2 => 0xFFFFFF,
                _ => continue,
            };
            framebuffer::put_pixel(x + dx as u32, y + dy as u32, rgb);
        }
    }
}

fn update_cursor(force: bool) {
    if framebuffer::info().is_none() {
        return;
    }
    let (fw, fh) = (fb_width(), fb_height());
    if fw < CURSOR_W || fh < CURSOR_H {
        return;
    }
    let st = mouse::state();
    let nx = (st.x.max(0) as u32).min(fw - CURSOR_W);
    let ny = (st.y.max(0) as u32).min(fh - CURSOR_H);

    let mut cs = CURSOR.lock();
    if !force && cs.last == Some((nx, ny)) {
        return;
    }
    if let Some((ox, oy)) = cs.last {
        restore_rect(ox, oy, CURSOR_W, CURSOR_H);
    }
    draw_cursor_at(nx, ny);
    cs.last = Some((nx, ny));
}

/// Redraw the pointer if the mouse moved since the last call.
pub fn redraw_cursor() {
    update_cursor(false);
}

/// Force a pointer redraw even if the mouse stayed still (e.g. after
/// console text was printed underneath it).
pub fn refresh_cursor() {
    update_cursor(true);
}
