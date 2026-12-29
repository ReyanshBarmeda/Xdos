//! Windows 10/11 `cmd.exe`-style Terminal.
//!
//! The whole client area is a cell grid rendered with the Campbell console
//! palette: a real scrollback buffer, ANSI colour support, mouse selection
//! with QuickEdit copy/paste, a full line editor with history and Tab
//! completion, and an asynchronous command job so PE programs can stream
//! output while the desktop stays responsive.

use super::{App, MouseEvent};
use crate::cmd::builtins;
use crate::cmd::job::{self, Job};
use crate::cmd::ShellSession;
use crate::console::{self, Console};
use crate::gui::draw::{rgb, Canvas};
use crate::keyboard::{Key, KeyEvent};
use crate::sync::Mutex;
use crate::vfs;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;

const CELL_W: i32 = 8;
const CELL_H: i32 = 16;
const PAD_X: i32 = 6;
const PAD_Y: i32 = 6;
const SCROLLBAR_W: i32 = 10;
const MAX_INPUT: usize = 1024;

pub struct TerminalApp {
    console: Console,
    session: Arc<Mutex<ShellSession>>,
    job: Option<Arc<Job>>,
    input: Vec<char>,
    cursor: usize,
    overtype: bool,
    history: Vec<String>,
    history_idx: Option<usize>,
    draft: String,
    editor_start: Option<(usize, usize)>,
    editor_rows: usize,
    cols: usize,
    rows: usize,
    width: i32,
    height: i32,
    selecting: bool,
    sel_anchor: (usize, usize),
    window_title: String,
    close_requested: bool,
}

impl TerminalApp {
    pub fn new() -> Self {
        let session = Arc::new(Mutex::new(ShellSession::new()));
        let mut app = TerminalApp {
            console: Console::new(80, 25),
            session,
            job: None,
            input: Vec::new(),
            cursor: 0,
            overtype: false,
            history: Vec::new(),
            history_idx: None,
            draft: String::new(),
            editor_start: None,
            editor_rows: 1,
            cols: 80,
            rows: 25,
            width: 720,
            height: 420,
            selecting: false,
            sel_anchor: (0, 0),
            window_title: String::from("Terminal"),
            close_requested: false,
        };
        app.console.set_attr(7, 0);
        app.console.write_str(&format!(
            "Xdos [Version {}]\r\n(c) Xdos Project. All rights reserved.\r\n\r\n",
            crate::cmd::VERSION
        ));
        app.console
            .write_str("Type help for a list of commands, apps or games to list programs.\r\n\r\n");
        app.new_prompt();
        app
    }

    // --- prompt / line editor ----------------------------------------

    fn print_prompt(&mut self) {
        let (prompt, attr, title) = {
            let s = self.session.lock();
            (s.render_prompt(), s.color_attr, s.title.clone())
        };
        self.window_title = title;
        self.console.set_attr(attr & 0x0f, (attr >> 4) & 0x0f);
        self.console.scroll_to_bottom();
        self.console.write_str(&prompt);
        if self.console.cursor().1 + 1 >= self.console.cols() {
            self.console.write_str("\r\n");
        }
        self.editor_start = Some(self.console.cursor());
        self.editor_rows = 1;
    }

    fn new_prompt(&mut self) {
        self.input.clear();
        self.cursor = 0;
        self.history_idx = None;
        self.draft.clear();
        self.editor_rows = 0;
        self.print_prompt();
        self.redraw_editor();
    }

    /// Redraw the input text after the prompt directly into console cells.
    fn redraw_editor(&mut self) {
        let Some((start_row, start_col)) = self.editor_start else {
            return;
        };
        let cols = self.console.cols();
        let attr = { self.session.lock().color_attr };
        let total = start_col + self.input.len();
        let rows = total / cols + 1;
        let clear_rows = rows.max(self.editor_rows);
        for i in 0..clear_rows {
            let from = if i == 0 { start_col } else { 0 };
            self.console
                .blank_row_range(start_row + i, from, cols, attr);
        }
        self.console.ensure_rows(start_row + rows);
        let mut row = start_row;
        let mut col = start_col;
        for &ch in &self.input {
            if col >= cols {
                row += 1;
                col = 0;
            }
            self.console.put_cell(row, col, ch as u8, attr);
            col += 1;
        }
        let pos = start_col + self.cursor;
        let cr = start_row + pos / cols;
        let cc = pos % cols;
        self.console.ensure_rows(cr + 1);
        self.console.goto(cr, cc);
        self.console.scroll_to_bottom();
        self.editor_rows = rows;
    }

    fn submit(&mut self) {
        if self.cursor != self.input.len() {
            self.cursor = self.input.len();
            self.redraw_editor();
        }
        self.console.scroll_to_bottom();
        self.console.write_str("\r\n");
        self.editor_start = None;
        self.editor_rows = 0;
        let line: String = self.input.iter().collect();
        self.input.clear();
        self.cursor = 0;
        if line.trim().is_empty() {
            self.new_prompt();
            return;
        }
        if self.history.last().map(|h| h.as_str()) != Some(line.as_str()) {
            self.history.push(line.clone());
            if self.history.len() > 200 {
                self.history.remove(0);
            }
        }
        self.history_idx = None;
        self.draft.clear();
        match job::spawn_job(line, self.session.clone()) {
            Some(j) => self.job = Some(j),
            None => {
                self.console
                    .write_str("Failed to start a command worker task.\r\n");
                self.new_prompt();
            }
        }
    }

    // --- asynchronous job --------------------------------------------

    fn drain_job(&mut self) -> bool {
        let Some(job) = self.job.clone() else {
            return false;
        };
        let mut changed = false;
        let bytes = job.take_output();
        if !bytes.is_empty() {
            self.console.write_bytes(&bytes);
            changed = true;
        }
        if let Some(res) = job.result() {
            let tail = job.take_output();
            if !tail.is_empty() {
                self.console.write_bytes(&tail);
            }
            self.job = None;
            self.session.lock().refresh_meta();
            if res.close {
                self.close_requested = true;
            } else {
                self.console.scroll_to_bottom();
                self.new_prompt();
            }
            changed = true;
        }
        changed
    }

    fn cancel_job(&mut self) {
        if let Some(job) = &self.job {
            job.cancel();
        }
    }

    // --- history / editing helpers ------------------------------------

    fn history_prev(&mut self) {
        if self.history.is_empty() {
            return;
        }
        let idx = match self.history_idx {
            Some(i) => i.saturating_sub(1),
            None => {
                self.draft = self.input.iter().collect();
                self.history.len() - 1
            }
        };
        self.history_idx = Some(idx);
        self.input = self.history[idx].chars().collect();
        self.cursor = self.input.len();
        self.redraw_editor();
    }

    fn history_next(&mut self) {
        let Some(i) = self.history_idx else {
            return;
        };
        if i + 1 < self.history.len() {
            self.history_idx = Some(i + 1);
            self.input = self.history[i + 1].chars().collect();
        } else {
            self.history_idx = None;
            self.input = self.draft.chars().collect();
        }
        self.cursor = self.input.len();
        self.redraw_editor();
    }

    fn word_left(&self) -> usize {
        let mut i = self.cursor;
        while i > 0 && !self.input[i - 1].is_whitespace() {
            i -= 1;
        }
        while i > 0 && self.input[i - 1].is_whitespace() {
            i -= 1;
        }
        i
    }

    fn word_right(&self) -> usize {
        let mut i = self.cursor;
        while i < self.input.len() && !self.input[i].is_whitespace() {
            i += 1;
        }
        while i < self.input.len() && self.input[i].is_whitespace() {
            i += 1;
        }
        i
    }

    fn insert_char(&mut self, ch: char) {
        if self.input.len() >= MAX_INPUT {
            return;
        }
        if self.overtype && self.cursor < self.input.len() {
            self.input[self.cursor] = ch;
        } else {
            self.input.insert(self.cursor, ch);
        }
        self.cursor += 1;
        self.history_idx = None;
        self.redraw_editor();
    }

    fn copy_selection(&mut self) -> bool {
        if let Some(text) = self.console.selection_text() {
            console::clipboard_set(&text);
            true
        } else {
            false
        }
    }

    fn paste_clipboard(&mut self) {
        let text = console::clipboard_get();
        if text.is_empty() {
            return;
        }
        if self.job.is_some() {
            let mut bytes: Vec<u8> = Vec::new();
            for ch in text.chars() {
                match ch {
                    '\r' => {}
                    '\n' => {
                        bytes.push(b'\r');
                        bytes.push(b'\n');
                    }
                    c if (c as u32) < 0x80 => bytes.push(c as u8),
                    _ => bytes.push(b'?'),
                }
            }
            if let Some(job) = &self.job {
                for &b in &bytes {
                    job.push_input(b);
                }
            }
            self.console.write_bytes(&bytes);
        } else {
            let mut chars: Vec<char> = Vec::new();
            for ch in text.chars() {
                match ch {
                    '\r' => {}
                    '\n' => chars.push(' '),
                    c if (c as u32) < 0x80 => chars.push(c),
                    _ => chars.push('?'),
                }
            }
            if chars.is_empty() {
                return;
            }
            let room = MAX_INPUT.saturating_sub(self.input.len());
            let n = chars.len().min(room);
            let insert: Vec<char> = chars[..n].to_vec();
            self.input.splice(self.cursor..self.cursor, insert.iter().cloned());
            self.cursor += n;
            self.history_idx = None;
            self.redraw_editor();
        }
    }

    // --- Tab completion ----------------------------------------------

    fn path_candidates(&self, token: &str) -> Vec<(String, bool)> {
        let (dir_part, leaf) = match token.rfind('/') {
            Some(i) => (&token[..i], &token[i + 1..]),
            None => ("", token),
        };
        let dir_abs = if dir_part.is_empty() {
            self.session.lock().cwd.clone()
        } else {
            self.session.lock().resolve(dir_part)
        };
        let prefix_len = token.len() - leaf.len();
        let mut out: Vec<(String, bool)> = Vec::new();
        if let Ok(list) = vfs::list_dir(&dir_abs) {
            for e in list {
                if e.name.to_ascii_lowercase().starts_with(&leaf.to_ascii_lowercase()) {
                    out.push((format!("{}{}", &token[..prefix_len], e.name), e.is_dir));
                }
            }
        }
        out.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
        out
    }

    fn completion_candidates(&self, token: &str, first_word: bool) -> Vec<(String, bool)> {
        if token.contains('/') || token.starts_with('~') || token.starts_with('.') {
            return self.path_candidates(token);
        }
        let mut out: Vec<(String, bool)> = Vec::new();
        if first_word {
            for name in builtins::COMMAND_NAMES {
                if name.starts_with(&token.to_ascii_lowercase()) {
                    out.push((String::from(*name), false));
                }
            }
            const APPS: &[&str] = &[
                "terminal", "files", "notepad", "calculator", "about", "snake", "pong",
                "tictactoe", "2048",
            ];
            for name in APPS {
                if name.starts_with(&token.to_ascii_lowercase()) {
                    out.push((String::from(*name), false));
                }
            }
        }
        // Files and directories in the current directory.
        let cwd = self.session.lock().cwd.clone();
        if let Ok(list) = vfs::list_dir(&cwd) {
            for e in list {
                if e.name.to_ascii_lowercase().starts_with(&token.to_ascii_lowercase()) {
                    out.push((e.name, e.is_dir));
                }
            }
        }
        // Executables on PATH (first word only).
        if first_word {
            let path = self.session.lock().var("PATH").unwrap_or_default();
            for dir in path.split(|c| c == ';' || c == ':') {
                let dir = dir.trim();
                if dir.is_empty() {
                    continue;
                }
                let abs = self.session.lock().resolve(dir);
                if let Ok(list) = vfs::list_dir(&abs) {
                    for e in list {
                        if e.is_dir {
                            continue;
                        }
                        let lower = e.name.to_ascii_lowercase();
                        let exe = lower.ends_with(".exe")
                            || lower.ends_with(".bat")
                            || lower.ends_with(".cmd");
                        if exe && lower.starts_with(&token.to_ascii_lowercase()) {
                            out.push((e.name, false));
                        }
                    }
                }
            }
        }
        out.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
        out.dedup_by(|a, b| a.0.eq_ignore_ascii_case(&b.0));
        out
    }

    fn complete(&mut self) {
        let mut start = self.cursor;
        while start > 0 && !self.input[start - 1].is_whitespace() {
            start -= 1;
        }
        let token: String = self.input[start..self.cursor].iter().collect();
        let first_word = self.input[..start].iter().all(|c| c.is_whitespace());
        let candidates = self.completion_candidates(&token, first_word);
        if candidates.is_empty() {
            return;
        }
        let mut common: Vec<char> = candidates[0].0.chars().collect();
        for c in &candidates[1..] {
            let other: Vec<char> = c.0.chars().collect();
            let mut n = 0usize;
            while n < common.len()
                && n < other.len()
                && common[n].eq_ignore_ascii_case(&other[n])
            {
                n += 1;
            }
            common.truncate(n);
        }
        let common_str: String = common.iter().collect();
        let token_chars = token.chars().count();
        let mut replacement = if common_str.chars().count() > token_chars {
            common_str
        } else if candidates.len() == 1 {
            candidates[0].0.clone()
        } else {
            return;
        };
        let is_dir = candidates.len() == 1 && candidates[0].1;
        replacement.push(if is_dir { '/' } else { ' ' });
        let repl: Vec<char> = replacement.chars().collect();
        self.input.splice(start..self.cursor, repl.iter().cloned());
        self.cursor = start + repl.len();
        self.history_idx = None;
        self.redraw_editor();
    }

    // --- layout / rendering -------------------------------------------

    fn grid_size(&self, w: i32, h: i32) -> (usize, usize) {
        let usable_w = (w - PAD_X * 2 - SCROLLBAR_W).max(CELL_W * 2);
        let usable_h = (h - PAD_Y * 2).max(CELL_H);
        (
            (usable_w / CELL_W) as usize,
            (usable_h / CELL_H) as usize,
        )
    }

    fn ensure_layout(&mut self, w: i32, h: i32) {
        self.width = w;
        self.height = h;
        let (cols, rows) = self.grid_size(w, h);
        if cols == self.console.cols() && rows == self.console.rows() {
            return;
        }
        if let Some((start_row, _)) = self.editor_start {
            let input = core::mem::take(&mut self.input);
            let cursor = self.cursor;
            self.console.truncate_blank(start_row);
            self.console.resize(cols, rows);
            if start_row > 0 {
                let last = self.console.line_count().saturating_sub(1);
                self.console.goto(last, 0);
                self.console.newline_crlf();
            } else {
                self.console.goto(0, 0);
            }
            self.print_prompt();
            self.input = input;
            self.cursor = cursor;
            self.editor_rows = 0;
            self.redraw_editor();
        } else {
            self.console.resize(cols, rows);
            self.console.scroll_to_bottom();
        }
        self.cols = cols;
        self.rows = rows;
    }

    fn cell_from_xy(&self, x: i32, y: i32) -> (usize, usize) {
        let cols = self.console.cols() as i32;
        let rows = self.console.rows() as i32;
        let col = ((x - PAD_X) / CELL_W).clamp(0, cols - 1) as usize;
        let row = ((y - PAD_Y) / CELL_H).clamp(0, rows - 1) as usize;
        let logical = (self.console.view_start() + row)
            .min(self.console.line_count().saturating_sub(1));
        (logical, col)
    }

    fn in_selection(sel: console::Selection, row: usize, col: usize) -> bool {
        let (a, b) = sel.ordered();
        if row < a.0 || row > b.0 {
            return false;
        }
        if a.0 == b.0 {
            return row == a.0 && col >= a.1 && col <= b.1;
        }
        if row == a.0 {
            col >= a.1
        } else if row == b.0 {
            col <= b.1
        } else {
            true
        }
    }

    fn draw_scrollbar(&self, c: &Canvas, rows: usize) {
        if self.console.max_scroll() == 0 {
            return;
        }
        let track_x = self.width - SCROLLBAR_W + 2;
        let track_y = PAD_Y;
        let track_h = rows as i32 * CELL_H;
        c.fill_rect(track_x, track_y, 8, track_h, rgb(28, 28, 28));
        let total = self.console.line_count().max(1);
        let thumb_h = ((track_h as usize * rows) / total).max(24) as i32;
        let thumb_h = thumb_h.min(track_h);
        let max_scroll = self.console.max_scroll().max(1);
        let top = (max_scroll - self.console.view_offset()) as i32;
        let thumb_y = track_y + ((track_h - thumb_h) * top / max_scroll as i32);
        c.fill_rect(track_x, thumb_y, 8, thumb_h, rgb(96, 96, 96));
    }
}

impl App for TerminalApp {
    fn default_size(&self) -> (i32, i32) {
        (760, 460)
    }

    fn title(&self) -> Option<&str> {
        Some(self.window_title.as_str())
    }

    fn update(&mut self, _now_ms: u64) -> bool {
        self.drain_job()
    }

    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        self.ensure_layout(w, h);
        c.clear(console::palette_rgb(0));
        let start = self.console.view_start();
        let rows = self.console.rows();
        let cols = self.console.cols();
        let sel = self.console.selection();
        for r in 0..rows {
            let logical = start + r;
            for col in 0..cols {
                let cell = self.console.cell_at(logical, col);
                let selected = sel
                    .map(|s| Self::in_selection(s, logical, col))
                    .unwrap_or(false);
                let (mut fg, mut bg) = (cell.fg(), cell.bg());
                if selected {
                    fg = 15;
                    bg = 4;
                } else if cell.ch == b' ' && bg == 0 {
                    continue;
                }
                let x = PAD_X + col as i32 * CELL_W;
                let y = PAD_Y + r as i32 * CELL_H;
                c.glyph(
                    x,
                    y,
                    cell.ch,
                    console::palette_rgb(fg),
                    Some(console::palette_rgb(bg)),
                    1,
                );
            }
        }

        // Block cursor at the console cursor position (visible only when
        // the viewport is scrolled to the live bottom).
        let (cr, cc) = self.console.cursor();
        if cr >= start && cr < start + rows && cc < cols {
            let cell = self.console.cell_at(cr, cc);
            let block = if cell.fg() == cell.bg() {
                15
            } else {
                cell.fg()
            };
            let x = PAD_X + cc as i32 * CELL_W;
            let y = PAD_Y + (cr - start) as i32 * CELL_H;
            c.fill_rect(x, y, CELL_W, CELL_H, console::palette_rgb(block));
            c.glyph(
                x,
                y,
                cell.ch,
                console::palette_rgb(cell.bg()),
                None,
                1,
            );
        }

        self.draw_scrollbar(c, rows);
    }

    fn on_key_event(&mut self, ev: KeyEvent) -> bool {
        // Ctrl+C / Ctrl+Insert copy a selection instead of interrupting.
        if ev.ctrl
            && matches!(ev.key, Key::Char(b'c') | Key::Char(b'C') | Key::Insert)
            && self.console.has_selection()
        {
            return self.copy_selection();
        }
        if ev.shift && ev.key == Key::Insert {
            self.paste_clipboard();
            return true;
        }
        if ev.ctrl && matches!(ev.key, Key::Char(b'v') | Key::Char(b'V')) {
            self.paste_clipboard();
            return true;
        }
        if self.job.is_some() {
            return self.handle_running_key(ev);
        }
        self.handle_editor_key(ev)
    }

    fn on_mouse(&mut self, ev: MouseEvent, x: i32, y: i32) -> bool {
        match ev {
            MouseEvent::Press => {
                if x < 0 || y < 0 || x >= self.width || y >= self.height {
                    return false;
                }
                self.console.clear_selection();
                let cell = self.cell_from_xy(x, y);
                self.sel_anchor = cell;
                self.console.set_selection(cell, cell);
                self.selecting = true;
                true
            }
            MouseEvent::Move => {
                if !self.selecting {
                    return false;
                }
                let cell = self.cell_from_xy(x, y);
                self.console.set_selection(self.sel_anchor, cell);
                true
            }
            MouseEvent::Release => {
                if !self.selecting {
                    return false;
                }
                self.selecting = false;
                if let Some(sel) = self.console.selection() {
                    if sel.anchor == sel.focus {
                        self.console.clear_selection();
                    }
                }
                true
            }
            MouseEvent::RightPress => {
                if self.console.has_selection() {
                    self.copy_selection();
                } else {
                    self.paste_clipboard();
                }
                true
            }
        }
    }

    fn on_wheel(&mut self, delta: i32, _x: i32, _y: i32) -> bool {
        let lines = delta.saturating_mul(3);
        if lines > 0 {
            self.console.scroll_up(lines as usize);
        } else if lines < 0 {
            self.console.scroll_down((-lines) as usize);
        }
        true
    }

    fn wants_close(&mut self) -> bool {
        if self.close_requested {
            self.cancel_job();
            true
        } else {
            false
        }
    }
}

impl TerminalApp {
    fn handle_running_key(&mut self, ev: KeyEvent) -> bool {
        let key = ev.key;
        if ev.ctrl && matches!(key, Key::Char(b'c') | Key::Char(b'C')) {
            self.cancel_job();
            self.console.write_str("^C\r\n");
            return true;
        }
        match key {
            Key::Enter => {
                if let Some(job) = &self.job {
                    job.push_input(b'\r');
                    job.push_input(b'\n');
                }
                self.console.write_str("\r\n");
                true
            }
            Key::Backspace => {
                if let Some(job) = &self.job {
                    job.push_input(0x08);
                }
                self.console.write_str("\x08 \x08");
                true
            }
            Key::Tab => {
                if let Some(job) = &self.job {
                    job.push_input(b'\t');
                }
                self.console.write_str("\t");
                true
            }
            Key::Char(b) => {
                let b = if ev.ctrl && b.is_ascii_alphabetic() {
                    b & 0x1f
                } else {
                    b
                };
                if let Some(job) = &self.job {
                    job.push_input(b);
                }
                if (0x20..=0x7e).contains(&b) || b == b'\t' {
                    self.console.write_raw(&[b]);
                }
                true
            }
            Key::PageUp => {
                self.console.scroll_up(self.rows.saturating_sub(1));
                true
            }
            Key::PageDown => {
                self.console.scroll_down(self.rows.saturating_sub(1));
                true
            }
            Key::Escape => {
                if let Some(job) = &self.job {
                    job.push_input(0x1b);
                }
                true
            }
            _ => {
                // Arrow/function/navigation keys wake a `pause` waiter.
                if let Some(job) = &self.job {
                    job.push_input(0);
                }
                true
            }
        }
    }

    fn handle_editor_key(&mut self, ev: KeyEvent) -> bool {
        let key = ev.key;
        if ev.ctrl {
            match key {
                Key::Char(b'c') | Key::Char(b'C') => {
                    self.input.clear();
                    self.cursor = 0;
                    self.history_idx = None;
                    self.draft.clear();
                    self.console.write_str("^C\r\n");
                    self.editor_start = None;
                    self.new_prompt();
                    return true;
                }
                Key::Char(b'l') | Key::Char(b'L') => {
                    let input = core::mem::take(&mut self.input);
                    let cursor = self.cursor;
                    self.console.clear_all();
                    self.editor_start = None;
                    self.print_prompt();
                    self.input = input;
                    self.cursor = cursor;
                    self.redraw_editor();
                    return true;
                }
                Key::Char(b'u') | Key::Char(b'U') => {
                    self.input.drain(..self.cursor);
                    self.cursor = 0;
                    self.history_idx = None;
                    self.redraw_editor();
                    return true;
                }
                Key::Char(b'k') | Key::Char(b'K') => {
                    self.input.truncate(self.cursor);
                    self.history_idx = None;
                    self.redraw_editor();
                    return true;
                }
                Key::Char(b'w') | Key::Char(b'W') => {
                    let start = self.word_left();
                    self.input.drain(start..self.cursor);
                    self.cursor = start;
                    self.history_idx = None;
                    self.redraw_editor();
                    return true;
                }
                Key::Char(b'a') | Key::Char(b'A') => {
                    self.cursor = 0;
                    self.redraw_editor();
                    return true;
                }
                Key::Char(b'e') | Key::Char(b'E') => {
                    self.cursor = self.input.len();
                    self.redraw_editor();
                    return true;
                }
                Key::Left => {
                    self.cursor = self.word_left();
                    self.redraw_editor();
                    return true;
                }
                Key::Right => {
                    self.cursor = self.word_right();
                    self.redraw_editor();
                    return true;
                }
                Key::Home => {
                    self.console.scroll_to_offset(usize::MAX);
                    return true;
                }
                Key::End => {
                    self.console.scroll_to_bottom();
                    return true;
                }
                _ => {}
            }
        }
        match key {
            Key::Char(b) if (0x20..=0x7e).contains(&b) => {
                self.insert_char(b as char);
                true
            }
            Key::Enter => {
                self.submit();
                true
            }
            Key::Backspace => {
                if self.cursor > 0 {
                    self.cursor -= 1;
                    self.input.remove(self.cursor);
                    self.history_idx = None;
                    self.redraw_editor();
                }
                true
            }
            Key::Delete => {
                if self.cursor < self.input.len() {
                    self.input.remove(self.cursor);
                    self.history_idx = None;
                    self.redraw_editor();
                }
                true
            }
            Key::Insert => {
                self.overtype = !self.overtype;
                true
            }
            Key::Left => {
                self.cursor = self.cursor.saturating_sub(1);
                self.redraw_editor();
                true
            }
            Key::Right => {
                if self.cursor < self.input.len() {
                    self.cursor += 1;
                    self.redraw_editor();
                }
                true
            }
            Key::Home => {
                self.cursor = 0;
                self.redraw_editor();
                true
            }
            Key::End => {
                self.cursor = self.input.len();
                self.redraw_editor();
                true
            }
            Key::Up => {
                self.history_prev();
                true
            }
            Key::Down => {
                self.history_next();
                true
            }
            Key::Tab => {
                self.complete();
                true
            }
            Key::Escape => {
                self.input.clear();
                self.cursor = 0;
                self.history_idx = None;
                self.redraw_editor();
                true
            }
            Key::PageUp => {
                self.console.scroll_up(self.rows.saturating_sub(1));
                true
            }
            Key::PageDown => {
                self.console.scroll_down(self.rows.saturating_sub(1));
                true
            }
            Key::F3 => {
                if let Some(last) = self.history.last().cloned() {
                    self.input = last.chars().collect();
                    self.cursor = self.input.len();
                    self.history_idx = None;
                    self.redraw_editor();
                }
                true
            }
            Key::F7 => {
                if !self.history.is_empty() {
                    self.history_idx = Some(self.history.len() - 1);
                    self.input = self.history[self.history.len() - 1].chars().collect();
                    self.cursor = self.input.len();
                    self.redraw_editor();
                }
                true
            }
            Key::F8 => {
                self.history_prev();
                true
            }
            _ => false,
        }
    }
}
