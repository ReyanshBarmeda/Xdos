//! Notepad — a small keyboard-driven text editor backed by ramfs
//! (`/home/admin/notes.txt`). Save/Clear buttons live in the client toolbar.

use super::{App, MouseEvent};
use zeybros_gfx::{rgb, Canvas};
use zeybros_runtime::input::Key;
use zeybros_runtime::fs as vfs;
use alloc::vec::Vec;

const PATH: &str = "/home/admin/notes.txt";
const TOOLBAR_H: i32 = 30;
const PAD: i32 = 8;
const LINE_H: i32 = 16;
const MAX_TEXT: usize = 4096;

const BG: u32 = rgb(12, 18, 30);
const TOOLBAR_BG: u32 = rgb(23, 33, 52);
const TEXT: u32 = rgb(226, 232, 240);
const DIM: u32 = rgb(125, 145, 170);
const ACCENT: u32 = rgb(56, 189, 248);
const BTN: u32 = rgb(37, 55, 84);
const OK: u32 = rgb(74, 222, 128);

pub struct NotepadApp {
    text: Vec<u8>,
    cursor: usize,
    saved_at: u64,
    cols: usize,
    scroll_top: usize,
}

impl NotepadApp {
    pub fn new() -> Self {
        let text = vfs::read_file(PATH).unwrap_or_default();
        let cursor = text.len();
        NotepadApp {
            text,
            cursor,
            saved_at: 0,
            cols: 60,
            scroll_top: 0,
        }
    }

    fn save(&mut self) {
        let _ = vfs::write_file(PATH, &self.text);
        self.saved_at = zeybros_runtime::time::uptime_ms().max(1);
    }

    fn clear(&mut self) {
        self.text.clear();
        self.cursor = 0;
    }

    fn insert(&mut self, bytes: &[u8]) {
        if self.text.len() + bytes.len() > MAX_TEXT {
            return;
        }
        for (i, &b) in bytes.iter().enumerate() {
            self.text.insert(self.cursor + i, b);
        }
        self.cursor += bytes.len();
    }

    fn move_up_down(&mut self, up: bool) {
        let cols = self.cols.max(8);
        let (row, col) = layout_pos(&self.text, self.cursor, cols);
        let target_row = if up { row.saturating_sub(1) } else { row + 1 };
        if !up && target_row == row {
            return;
        }
        let total_rows = layout_pos(&self.text, self.text.len(), cols).0;
        if target_row > total_rows {
            return;
        }
        self.cursor = index_at(&self.text, target_row, col, cols);
    }
}

/// Walk `text[..upto]` with soft wrapping and return `(row, col)`.
fn layout_pos(text: &[u8], upto: usize, cols: usize) -> (usize, usize) {
    let cols = cols.max(1);
    let mut row = 0usize;
    let mut col = 0usize;
    for &b in text.iter().take(upto) {
        if b == b'\n' {
            row += 1;
            col = 0;
        } else {
            if col >= cols {
                row += 1;
                col = 0;
            }
            col += 1;
        }
    }
    (row, col)
}

/// Find the byte index nearest to `(target_row, target_col)`.
fn index_at(text: &[u8], target_row: usize, target_col: usize, cols: usize) -> usize {
    let cols = cols.max(1);
    let mut row = 0usize;
    let mut col = 0usize;
    for (i, &b) in text.iter().enumerate() {
        if row > target_row || (row == target_row && col >= target_col) {
            return i;
        }
        if b == b'\n' {
            if row == target_row {
                return i;
            }
            row += 1;
            col = 0;
        } else {
            if col >= cols {
                row += 1;
                col = 0;
                if row > target_row || (row == target_row && target_col == 0) {
                    return i;
                }
            }
            col += 1;
        }
    }
    text.len()
}

impl App for NotepadApp {
    fn default_size(&self) -> (i32, i32) {
        (540, 360)
    }

    fn update(&mut self, now_ms: u64) -> bool {
        if self.saved_at != 0 && now_ms >= self.saved_at + 2500 {
            self.saved_at = 0;
            return true;
        }
        false
    }

    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        c.clear(BG);

        let cols = ((w - 2 * PAD) / 8).max(8) as usize;
        self.cols = cols;
        let rows_visible = ((h - TOOLBAR_H - 2 * PAD) / LINE_H).max(1) as usize;

        // Toolbar with Save / Clear buttons.
        c.fill_rect(0, 0, w, TOOLBAR_H, TOOLBAR_BG);
        c.hline(0, TOOLBAR_H - 1, w, rgb(31, 45, 70));
        c.round_rect(PAD, 5, 52, 20, 5, BTN);
        c.text_centered(PAD + 26, 7, "Save", rgb(240, 246, 255), 1);
        c.round_rect(PAD + 58, 5, 52, 20, 5, BTN);
        c.text_centered(PAD + 84, 7, "Clear", rgb(240, 246, 255), 1);
        c.text(PAD + 122, 7, "~/notes.txt", ACCENT, 1);
        if self.saved_at != 0 {
            c.text(PAD + 122 + 96, 7, "Saved!", OK, 1);
        }
        let count = alloc::format!("{}/{}", self.text.len(), MAX_TEXT);
        let cw = c.text_width(&count, 1);
        c.text(w - cw - PAD, 7, &count, DIM, 1);

        // Scroll so the cursor is visible.
        let (cursor_row, cursor_col) = layout_pos(&self.text, self.cursor, cols);
        if cursor_row < self.scroll_top {
            self.scroll_top = cursor_row;
        } else if cursor_row >= self.scroll_top + rows_visible {
            self.scroll_top = cursor_row + 1 - rows_visible;
        }
        let top = self.scroll_top;
        let text_y = TOOLBAR_H + PAD;
        let mut row = 0usize;
        let mut col = 0usize;
        for &b in &self.text {
            if b == b'\n' {
                row += 1;
                col = 0;
                continue;
            }
            if col >= cols {
                row += 1;
                col = 0;
            }
            if row >= top && row < top + rows_visible {
                let y = text_y + (row - top) as i32 * LINE_H;
                let x = PAD + col as i32 * 8;
                let byte = if b >= 0x20 && b < 0x7f { b } else { b'?' };
                c.glyph(x, y, byte, TEXT, None, 1);
            }
            col += 1;
        }
        // Draw a caret at the cursor.
        if cursor_row >= top && cursor_row < top + rows_visible {
            let y = text_y + (cursor_row - top) as i32 * LINE_H;
            let x = PAD + cursor_col as i32 * 8;
            c.fill_rect(x, y, 2, LINE_H, ACCENT);
        }
    }

    fn on_key(&mut self, key: Key) -> bool {
        match key {
            Key::Char(ch) if (0x20..=0x7e).contains(&ch) => {
                self.insert(&[ch]);
                true
            }
            Key::Char(b'\n') | Key::Enter => {
                self.insert(b"\n");
                true
            }
            Key::Tab => {
                self.insert(b"  ");
                true
            }
            Key::Backspace => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                    self.text.remove(self.cursor);
                }
                true
            }
            Key::Left => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                }
                true
            }
            Key::Right => {
                if self.cursor < self.text.len() {
                    self.cursor += 1;
                }
                true
            }
            Key::Up => {
                self.move_up_down(true);
                true
            }
            Key::Down => {
                self.move_up_down(false);
                true
            }
            _ => false,
        }
    }

    fn on_mouse(&mut self, ev: MouseEvent, x: i32, y: i32) -> bool {
        if ev != MouseEvent::Press || y >= TOOLBAR_H {
            return false;
        }
        if x >= PAD && x < PAD + 52 && y >= 5 && y < 25 {
            self.save();
            return true;
        }
        if x >= PAD + 58 && x < PAD + 110 && y >= 5 && y < 25 {
            self.clear();
            return true;
        }
        false
    }
}
