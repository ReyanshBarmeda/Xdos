//! Terminal - an interactive command window backed by `zeybros-shell`.
//!
//! Supports line editing (arrows, Home/End, Delete), command history
//! (Up/Down), Ctrl+L/C/U, mouse-wheel scrollback and launching console
//! `.exe` programs in a ring-3 child process.

use super::{App, MouseEvent};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use zeybros_gfx::{rgb, Canvas};
use zeybros_runtime::input::{Key, KeyEvent};
use zeybros_shell::Session;

const BG: u32 = rgb(8, 13, 24);
const TEXT: u32 = rgb(203, 213, 225);
const INPUT_TEXT: u32 = rgb(240, 246, 255);
const ACCENT: u32 = rgb(56, 189, 248);

const PAD: i32 = 8;
const CHAR_W: i32 = 8;
const LINE_H: i32 = 16;
const MAX_SCROLLBACK: usize = 400;
const MAX_HISTORY: usize = 100;

pub struct TerminalApp {
    session: Session,
    lines: Vec<String>,
    input: String,
    cursor: usize,
    history: Vec<String>,
    hist_pos: usize,
    saved_input: String,
    scroll: usize,
    cols: usize,
    rows: usize,
    close: bool,
}

impl TerminalApp {
    pub fn new() -> Self {
        let mut lines = Vec::new();
        lines.push(format!(
            "Zeybros Terminal {} ({})",
            zeybros_runtime::build::VERSION,
            zeybros_runtime::build::stamp()
        ));
        lines.push(String::from(
            "Type `help` for commands; run .exe programs like `hello.exe`.",
        ));
        lines.push(String::new());
        TerminalApp {
            session: Session::new(),
            lines,
            input: String::new(),
            cursor: 0,
            history: Vec::new(),
            hist_pos: 0,
            saved_input: String::new(),
            scroll: 0,
            cols: 78,
            rows: 24,
            close: false,
        }
    }

    fn push_line(&mut self, line: &str) {
        self.lines.push(String::from(line));
        if self.lines.len() > MAX_SCROLLBACK {
            let excess = self.lines.len() - MAX_SCROLLBACK;
            self.lines.drain(0..excess);
        }
    }

    fn push_output(&mut self, text: &str) {
        let mut rest = text;
        while !rest.is_empty() {
            let (part, next) = match rest.find('\n') {
                Some(i) => (&rest[..i], &rest[i + 1..]),
                None => (rest, ""),
            };
            let clean = part.trim_end_matches('\r');
            let expanded = clean.replace('\t', "    ");
            self.push_line(&expanded);
            rest = next;
        }
    }

    fn prev_boundary(&self, idx: usize) -> usize {
        if idx == 0 {
            return 0;
        }
        let mut i = idx - 1;
        while i > 0 && !self.input.is_char_boundary(i) {
            i -= 1;
        }
        i
    }

    fn next_boundary(&self, idx: usize) -> usize {
        let len = self.input.len();
        if idx >= len {
            return len;
        }
        let mut i = idx + 1;
        while i < len && !self.input.is_char_boundary(i) {
            i += 1;
        }
        i
    }

    fn insert_char(&mut self, ch: char) {
        self.input.insert(self.cursor, ch);
        self.cursor += ch.len_utf8();
    }

    fn history_up(&mut self) {
        if self.history.is_empty() || self.hist_pos == 0 {
            return;
        }
        if self.hist_pos == self.history.len() {
            self.saved_input = self.input.clone();
        }
        self.hist_pos -= 1;
        self.input = self.history[self.hist_pos].clone();
        self.cursor = self.input.len();
    }

    fn history_down(&mut self) {
        if self.hist_pos >= self.history.len() {
            return;
        }
        self.hist_pos += 1;
        if self.hist_pos == self.history.len() {
            self.input = core::mem::take(&mut self.saved_input);
        } else {
            self.input = self.history[self.hist_pos].clone();
        }
        self.cursor = self.input.len();
    }

    fn submit(&mut self) {
        let line = core::mem::take(&mut self.input);
        self.cursor = 0;
        self.scroll = 0;
        let prompt = self.session.prompt();
        self.push_line(&format!("{}{}", prompt, line));
        let trimmed = line.trim();
        if !trimmed.is_empty() {
            if self.history.len() >= MAX_HISTORY {
                self.history.remove(0);
            }
            self.history.push(line.clone());
        }
        self.hist_pos = self.history.len();
        self.saved_input.clear();
        if trimmed.is_empty() {
            return;
        }
        let outcome = self.session.execute(&line);
        if outcome.clear {
            self.lines.clear();
        }
        if !outcome.output.is_empty() {
            self.push_output(&outcome.output);
        }
        if outcome.exit {
            self.close = true;
        }
    }
}

impl App for TerminalApp {
    fn default_size(&self) -> (i32, i32) {
        (720, 420)
    }

    fn on_resize(&mut self, w: i32, h: i32) {
        self.cols = ((w - 2 * PAD) / CHAR_W).max(1) as usize;
        self.rows = ((h - 2 * PAD) / LINE_H).max(1) as usize;
    }

    fn on_key_event(&mut self, ev: KeyEvent) -> bool {
        if ev.released {
            return false;
        }
        if ev.ctrl {
            match ev.key {
                Key::Char(b'l') | Key::Char(b'L') => {
                    self.lines.clear();
                    self.scroll = 0;
                    return true;
                }
                Key::Char(b'c') | Key::Char(b'C') => {
                    self.input.clear();
                    self.cursor = 0;
                    self.hist_pos = self.history.len();
                    self.saved_input.clear();
                    return true;
                }
                Key::Char(b'u') | Key::Char(b'U') => {
                    self.input.clear();
                    self.cursor = 0;
                    return true;
                }
                _ => return false,
            }
        }
        match ev.key {
            Key::Char(ch) => {
                if (0x20..0x7f).contains(&ch) {
                    self.insert_char(ch as char);
                }
                true
            }
            Key::Enter => {
                self.submit();
                true
            }
            Key::Backspace => {
                if self.cursor > 0 {
                    let prev = self.prev_boundary(self.cursor);
                    self.input.remove(prev);
                    self.cursor = prev;
                }
                true
            }
            Key::Delete => {
                if self.cursor < self.input.len() {
                    self.input.remove(self.cursor);
                }
                true
            }
            Key::Left => {
                self.cursor = self.prev_boundary(self.cursor);
                true
            }
            Key::Right => {
                self.cursor = self.next_boundary(self.cursor);
                true
            }
            Key::Home => {
                self.cursor = 0;
                true
            }
            Key::End => {
                self.cursor = self.input.len();
                true
            }
            Key::Up => {
                self.history_up();
                true
            }
            Key::Down => {
                self.history_down();
                true
            }
            Key::PageUp => {
                self.scroll += self.rows.saturating_sub(2).max(1);
                true
            }
            Key::PageDown => {
                self.scroll = self.scroll.saturating_sub(self.rows.saturating_sub(2).max(1));
                true
            }
            _ => false,
        }
    }

    fn on_mouse(&mut self, ev: MouseEvent, _x: i32, _y: i32) -> bool {
        if ev == MouseEvent::Press {
            self.scroll = 0;
            return true;
        }
        false
    }

    fn on_wheel(&mut self, delta: i32, _x: i32, _y: i32) -> bool {
        if delta > 0 {
            self.scroll = self.scroll.saturating_add(delta as usize);
        } else {
            self.scroll = self.scroll.saturating_sub((-delta) as usize);
        }
        true
    }

    fn wants_close(&mut self) -> bool {
        self.close
    }

    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        c.fill_rect(0, 0, w, h, BG);
        self.cols = ((w - 2 * PAD) / CHAR_W).max(1) as usize;
        self.rows = ((h - 2 * PAD) / LINE_H).max(1) as usize;
        let cols = self.cols;
        let rows = self.rows;

        let mut wrapped: Vec<String> = Vec::new();
        for line in &self.lines {
            wrap_into(line, cols, &mut wrapped);
        }
        let visible = rows.saturating_sub(1).max(1);
        let max_scroll = wrapped.len().saturating_sub(visible);
        if self.scroll > max_scroll {
            self.scroll = max_scroll;
        }
        let end = wrapped.len() - self.scroll;
        let start = end.saturating_sub(visible);
        for (i, line) in wrapped[start..end].iter().enumerate() {
            c.text(PAD, PAD + i as i32 * LINE_H, line, TEXT, 1);
        }

        // Input line pinned to the bottom row, scrolled horizontally so
        // the cursor stays visible.
        let prompt = self.session.prompt();
        let full = format!("{}{}", prompt, self.input);
        let cursor_chars = prompt.chars().count() + self.input[..self.cursor].chars().count();
        let view_start = if cursor_chars >= cols {
            cursor_chars + 1 - cols
        } else {
            0
        };
        let visible_line: String = full.chars().skip(view_start).take(cols).collect();
        let y = PAD + (rows as i32 - 1) * LINE_H;
        c.text(PAD, y, &visible_line, INPUT_TEXT, 1);
        let cx = PAD + (cursor_chars - view_start) as i32 * CHAR_W;
        let under = full.chars().nth(cursor_chars);
        if let Some(ch) = under {
            if cursor_chars < view_start + cols {
                c.fill_rect(cx, y, CHAR_W, LINE_H, ACCENT);
                let mut buf = [0u8; 4];
                c.text(cx, y, ch.encode_utf8(&mut buf), BG, 1);
            }
        } else {
            c.fill_rect(cx, y + LINE_H - 2, CHAR_W, 2, ACCENT);
        }
    }
}

fn wrap_into(line: &str, cols: usize, out: &mut Vec<String>) {
    if line.is_empty() {
        out.push(String::new());
        return;
    }
    let mut cur = String::new();
    let mut count = 0usize;
    for ch in line.chars() {
        if count == cols {
            out.push(core::mem::take(&mut cur));
            count = 0;
        }
        cur.push(ch);
        count += 1;
    }
    out.push(cur);
}
