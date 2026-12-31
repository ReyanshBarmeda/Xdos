//! Classic arrow mouse pointer drawn into the desktop canvas.

use zeybros_gfx::{rgb, Canvas};

/// 0 = transparent, 1 = black outline, 2 = white fill.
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

pub fn draw_cursor(c: &Canvas, x: i32, y: i32) {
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
