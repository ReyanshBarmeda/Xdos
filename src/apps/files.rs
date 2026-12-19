//! Files app — browse the in-memory ramfs and preview text files.

use super::{App, MouseEvent};
use crate::gui::draw::{rgb, Canvas};
use crate::keyboard::Key;
use crate::vfs;
use alloc::string::String;
use alloc::vec::Vec;

const BG: u32 = rgb(15, 23, 42);
const PANEL: u32 = rgb(17, 25, 40);
const LIST_BG: u32 = rgb(13, 20, 36);
const PREVIEW_BG: u32 = rgb(9, 14, 26);
const TEXT: u32 = rgb(203, 213, 225);
const DIM: u32 = rgb(125, 145, 170);
const ACCENT: u32 = rgb(56, 189, 248);
const SELECT: u32 = rgb(29, 78, 216);

const TOOLBAR_H: i32 = 26;
const SIDEBAR_W: i32 = 204;
const ROW_H: i32 = 24;

pub struct FilesApp {
    entries: Vec<(String, usize)>,
    selected: usize,
    content: String,
}

impl FilesApp {
    pub fn new() -> Self {
        let mut app = FilesApp {
            entries: Vec::new(),
            selected: 0,
            content: String::new(),
        };
        app.refresh();
        app
    }

    fn refresh(&mut self) {
        self.entries = vfs::list();
        if self.selected >= self.entries.len() {
            self.selected = self.entries.len().saturating_sub(1);
        }
        self.load_selected();
    }

    fn load_selected(&mut self) {
        self.content.clear();
        if let Some((path, _)) = self.entries.get(self.selected) {
            if let Some(data) = vfs::read_file(path) {
                match core::str::from_utf8(&data) {
                    Ok(s) => self.content.push_str(s),
                    Err(_) => self.content.push_str("<binary file>"),
                }
            }
        }
    }

    fn select(&mut self, idx: usize) {
        if idx < self.entries.len() && idx != self.selected {
            self.selected = idx;
            self.load_selected();
        }
    }

    fn draw_doc_icon(&self, c: &Canvas, x: i32, y: i32, color: u32) {
        c.fill_rect(x, y, 11, 14, color);
        c.fill_rect(x + 2, y + 3, 7, 1, LIST_BG);
        c.fill_rect(x + 2, y + 6, 7, 1, LIST_BG);
        c.fill_rect(x + 2, y + 9, 5, 1, LIST_BG);
    }
}

impl App for FilesApp {
    fn default_size(&self) -> (i32, i32) {
        (580, 350)
    }

    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        c.clear(BG);
        // Toolbar
        c.fill_rect(0, 0, w, TOOLBAR_H, PANEL);
        c.hline(0, TOOLBAR_H - 1, w, rgb(30, 41, 59));
        c.text(8, 5, "ramfs", ACCENT, 1);
        c.text(58, 5, "/  (in-memory filesystem)", DIM, 1);
        let count_label = alloc::format!("{} file(s)  R refresh", self.entries.len());
        let cw = c.text_width(&count_label, 1);
        c.text(w - cw - 8, 5, &count_label, DIM, 1);

        // Sidebar list
        c.fill_rect(0, TOOLBAR_H, SIDEBAR_W, h - TOOLBAR_H, LIST_BG);
        c.vline(SIDEBAR_W, TOOLBAR_H, h - TOOLBAR_H, rgb(30, 41, 59));
        let list_y = TOOLBAR_H + 4;
        for (i, (path, size)) in self.entries.iter().enumerate() {
            let y = list_y + i as i32 * ROW_H;
            if y + ROW_H > h {
                break;
            }
            if i == self.selected {
                c.fill_rect(4, y, SIDEBAR_W - 8, ROW_H - 2, SELECT);
            }
            let sel_color = if i == self.selected {
                rgb(255, 255, 255)
            } else {
                TEXT
            };
            let _ = size;
            self.draw_doc_icon(c, 10, y + 4, if i == self.selected { ACCENT } else { DIM });
            let name = path.trim_start_matches('/');
            let max_chars = ((SIDEBAR_W - 34) / 8) as usize;
            let shown = if name.len() > max_chars {
                &name[..max_chars]
            } else {
                name
            };
            c.text(28, y + 4, shown, sel_color, 1);
        }
        if self.entries.is_empty() {
            c.text(12, list_y + 4, "(no files)", DIM, 1);
        }

        // Preview pane
        let px = SIDEBAR_W + 1;
        c.fill_rect(px, TOOLBAR_H, w - px, h - TOOLBAR_H, PREVIEW_BG);
        let content_x = px + 12;
        let content_w = w - content_x - 8;
        let mut y = TOOLBAR_H + 8;
        if let Some((path, size)) = self.entries.get(self.selected) {
            c.text(content_x, y, path, ACCENT, 1);
            let sizestr = alloc::format!("{} B", size);
            let sw = c.text_width(&sizestr, 1);
            c.text(w - sw - 10, y, &sizestr, DIM, 1);
            y += 22;
            c.hline(content_x, y - 4, content_w, rgb(30, 41, 59));
            let cols = (content_w / 8).max(8) as usize;
            let max_rows = ((h - y - 6) / 16).max(1) as usize;
            let mut rows = 0usize;
            if self.content.is_empty() {
                c.text(content_x, y, "(empty file)", DIM, 1);
            } else {
                'outer: for line in self.content.split('\n') {
                    let clean = line.trim_end_matches('\r');
                    if clean.is_empty() {
                        if rows >= max_rows {
                            break;
                        }
                        y += 16;
                        rows += 1;
                        continue;
                    }
                    let bytes = clean.as_bytes();
                    let mut start = 0;
                    while start < bytes.len() {
                        if rows >= max_rows {
                            break 'outer;
                        }
                        let end = (start + cols).min(bytes.len());
                        let chunk = core::str::from_utf8(&bytes[start..end]).unwrap_or("?");
                        c.text(content_x, y, chunk, TEXT, 1);
                        y += 16;
                        rows += 1;
                        start = end;
                    }
                }
            }
        } else {
            c.text(content_x, y, "No files in ramfs", DIM, 1);
        }
    }

    fn on_key(&mut self, key: Key) -> bool {
        match key {
            Key::Up => {
                let sel = self.selected.saturating_sub(1);
                self.select(sel);
                true
            }
            Key::Down => {
                if self.selected + 1 < self.entries.len() {
                    self.selected += 1;
                    self.load_selected();
                }
                true
            }
            Key::Char(b'r') | Key::Char(b'R') => {
                self.refresh();
                true
            }
            _ => false,
        }
    }

    fn on_mouse(&mut self, ev: MouseEvent, x: i32, y: i32) -> bool {
        if ev != MouseEvent::Press {
            return false;
        }
        if x >= 0 && x < SIDEBAR_W && y >= TOOLBAR_H + 4 {
            let idx = ((y - TOOLBAR_H - 4) / ROW_H) as usize;
            if idx < self.entries.len() {
                let changed = idx != self.selected;
                self.select(idx);
                return changed || true;
            }
        }
        false
    }
}
