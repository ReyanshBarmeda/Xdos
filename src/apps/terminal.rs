//! Graphical terminal app — scrollback, line editing, command history,
//! and a bridge into the shared shell and app launcher.

use super::{App, MouseEvent};
use crate::gui::draw::{rgb, Canvas};
use crate::keyboard::Key;
use crate::shell;
use alloc::string::String;
use alloc::vec::Vec;

const COLS: usize = 68;
const MAX_LINES: usize = 240;
const MAX_INPUT: usize = 120;

const BG: u32 = rgb(11, 18, 32);
const TEXT: u32 = rgb(203, 213, 225);
const PROMPT: u32 = rgb(56, 189, 248);
const CMD: u32 = rgb(134, 239, 172);
const CURSOR_BG: u32 = rgb(226, 232, 240);

pub struct TerminalApp {
    lines: Vec<String>,
    input: String,
    history: Vec<String>,
}

impl TerminalApp {
    pub fn new() -> Self {
        let mut app = TerminalApp {
            lines: Vec::new(),
            input: String::new(),
            history: Vec::new(),
        };
        app.push_lines("Xdos Terminal 0.3.1 (Rust no_std kernel)");
        app.push_lines("Type `help` for commands, `apps` or `games` to see what is installed.");
        app.push_lines("Try: sysinfo, ls, run hello.exe, cat readme.txt, snake, 2048");
        app.push_lines("");
        app
    }

    fn push_wrapped(&mut self, line: &str, color: bool) {
        // Keep colour intent by prefixing command echoes with a marker-free
        // convention: lines starting with "xdos>" are drawn in CMD colour.
        let _ = color;
        let bytes = line.as_bytes();
        if bytes.is_empty() {
            self.lines.push(String::new());
        } else {
            let mut start = 0;
            while start < bytes.len() {
                let end = (start + COLS).min(bytes.len());
                let chunk = core::str::from_utf8(&bytes[start..end])
                    .unwrap_or("?")
                    .trim_end_matches('\r');
                self.lines.push(String::from(chunk));
                start = end;
            }
        }
        if self.lines.len() > MAX_LINES {
            let overflow = self.lines.len() - MAX_LINES;
            self.lines.drain(0..overflow);
        }
    }

    fn push_lines(&mut self, text: &str) {
        for line in text.split('\n') {
            self.push_wrapped(line, false);
        }
    }

    fn submit(&mut self) {
        let line = core::mem::take(&mut self.input);
        let echo = alloc::format!("xdos> {}", line);
        self.push_wrapped(&echo, true);
        if line.trim().is_empty() {
            return;
        }
        if self.history.last().map(|h| h.as_str()) != Some(line.as_str()) {
            self.history.push(line.clone());
        }
        let out = shell::execute(&line);
        if out.clear {
            self.lines.clear();
            return;
        }
        if let Some(id) = out.launch {
            crate::gui::request_launch(id);
        }
        if !out.text.is_empty() {
            self.push_lines(&out.text);
        }
    }

    fn draw_cursor_block(&self, c: &Canvas, x: i32, y: i32) {
        // Block cursor plus a small gap so it reads as an editable field.
        c.fill_rect(x, y, 8, 16, CURSOR_BG);
    }
}

impl App for TerminalApp {
    fn default_size(&self) -> (i32, i32) {
        (560, 340)
    }

    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        c.clear(BG);

        let rows = ((h - 10) / 16).max(2) as usize;
        let visible = rows - 1; // one row reserved for the input line
        let start = self.lines.len().saturating_sub(visible);
        let mut y = 6;
        for line in &self.lines[start..] {
            let color = if line.starts_with("xdos>") { CMD } else { TEXT };
            c.text(8, y, line, color, 1);
            y += 16;
        }

        // Input line pinned to the bottom of the client area.
        let input_y = h - 22;
        c.hline(6, input_y - 4, w - 12, rgb(30, 41, 59));
        let px = c.text(8, input_y, "xdos> ", PROMPT, 1);
        let max_chars = COLS.saturating_sub(6).max(8);
        let shown = if self.input.len() > max_chars {
            &self.input[self.input.len() - max_chars..]
        } else {
            self.input.as_str()
        };
        let end_x = c.text(px, input_y, shown, rgb(248, 250, 252), 1);
        if end_x + 8 < w - 4 {
            self.draw_cursor_block(c, end_x, input_y);
        }
    }

    fn on_key(&mut self, key: Key) -> bool {
        match key {
            Key::Char(ch) if (0x20..=0x7e).contains(&ch) => {
                if self.input.len() < MAX_INPUT {
                    self.input.push(ch as char);
                }
                true
            }
            Key::Char(b'\n') | Key::Enter => {
                self.submit();
                true
            }
            Key::Backspace => {
                self.input.pop();
                true
            }
            Key::Tab => {
                if self.input.len() + 2 <= MAX_INPUT {
                    self.input.push_str("  ");
                }
                true
            }
            Key::Up => {
                if !self.history.is_empty() {
                    // Cycle backwards through history; empty input means
                    // "most recent command".
                    let idx = if self.input.is_empty() {
                        self.history.len() - 1
                    } else {
                        self.history
                            .iter()
                            .rposition(|h| h.as_str() == self.input.as_str())
                            .map(|i| i.saturating_sub(1))
                            .unwrap_or(self.history.len() - 1)
                    };
                    self.input = self.history[idx].clone();
                }
                true
            }
            Key::Down => {
                if !self.history.is_empty() {
                    if let Some(i) = self
                        .history
                        .iter()
                        .rposition(|h| h.as_str() == self.input.as_str())
                    {
                        if i + 1 < self.history.len() {
                            self.input = self.history[i + 1].clone();
                        } else {
                            self.input.clear();
                        }
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn on_mouse(&mut self, _ev: MouseEvent, _x: i32, _y: i32) -> bool {
        false
    }
}
