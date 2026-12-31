//! Calculator app — keyboard and on-screen button input, basic
//! arithmetic with a single pending operator.

use super::{App, MouseEvent};
use zeybros_gfx::{rgb, Canvas, Rect};
use zeybros_runtime::input::Key;
use alloc::string::String;

const BG: u32 = rgb(15, 23, 42);
const DISPLAY_BG: u32 = rgb(9, 14, 26);
const TEXT: u32 = rgb(241, 245, 249);
const DIM: u32 = rgb(148, 163, 184);
const NUM_BTN: u32 = rgb(36, 48, 71);
const FN_BTN: u32 = rgb(51, 65, 85);
const OP_BTN: u32 = rgb(217, 119, 6);
const EQ_BTN: u32 = rgb(2, 132, 199);

const LABELS: [&str; 20] = [
    "C", "+/-", "%", "/",
    "7", "8", "9", "*",
    "4", "5", "6", "-",
    "1", "2", "3", "+",
    "0", ".", "<", "=",
];

const TOP: i32 = 72;
const PAD: i32 = 8;
const GAP: i32 = 6;

fn button_rect(i: usize, w: i32, h: i32) -> Rect {
    let bw = (w - 2 * PAD - 3 * GAP) / 4;
    let bh = (h - TOP - PAD - 4 * GAP) / 5;
    let col = (i % 4) as i32;
    let row = (i / 4) as i32;
    Rect::new(PAD + col * (bw + GAP), TOP + row * (bh + GAP), bw, bh)
}

pub struct CalculatorApp {
    display: String,
    acc: f64,
    pending: Option<char>,
    fresh: bool,
}

impl CalculatorApp {
    pub fn new() -> Self {
        CalculatorApp {
            display: String::from("0"),
            acc: 0.0,
            pending: None,
            fresh: true,
        }
    }

    fn reset(&mut self) {
        self.display = String::from("0");
        self.acc = 0.0;
        self.pending = None;
        self.fresh = true;
    }

    fn current(&self) -> f64 {
        self.display.parse::<f64>().unwrap_or(0.0)
    }

    fn set_display(&mut self, v: f64) {
        if !v.is_finite() {
            self.display = String::from("Error");
            self.pending = None;
            self.fresh = true;
            return;
        }
        let mut s = alloc::format!("{:.6}", v);
        if s.contains('.') {
            while s.ends_with('0') {
                s.pop();
            }
            if s.ends_with('.') {
                s.pop();
            }
        }
        if s == "-0" {
            s = String::from("0");
        }
        if s.len() > 14 {
            s.truncate(14);
        }
        self.display = s;
    }

    fn digit(&mut self, ch: u8) {
        if self.display == "Error" {
            self.reset();
        }
        if ch == b'.' {
            if self.fresh {
                self.display = String::from("0.");
                self.fresh = false;
                return;
            }
            if !self.display.contains('.') && self.display.len() < 14 {
                self.display.push('.');
            }
            return;
        }
        if self.fresh {
            self.display.clear();
            self.fresh = false;
        }
        if self.display == "0" {
            self.display.clear();
        }
        if self.display.len() < 14 {
            self.display.push(ch as char);
        }
    }

    fn apply(a: f64, b: f64, op: char) -> f64 {
        match op {
            '+' => a + b,
            '-' => a - b,
            '*' => a * b,
            '/' => {
                if b == 0.0 {
                    f64::INFINITY
                } else {
                    a / b
                }
            }
            _ => b,
        }
    }

    fn set_op(&mut self, op: char) {
        if self.display == "Error" {
            return;
        }
        if let Some(prev) = self.pending {
            if !self.fresh {
                let val = self.current();
                let result = Self::apply(self.acc, val, prev);
                self.acc = result;
                self.set_display(result);
            }
        } else {
            self.acc = self.current();
        }
        self.pending = Some(op);
        self.fresh = true;
    }

    fn equals(&mut self) {
        if self.display == "Error" {
            return;
        }
        if let Some(op) = self.pending.take() {
            let val = self.current();
            let result = Self::apply(self.acc, val, op);
            self.set_display(result);
            self.acc = result;
            self.fresh = true;
        }
    }

    fn backspace(&mut self) {
        if self.display == "Error" || self.fresh {
            return;
        }
        self.display.pop();
        if self.display.is_empty() || self.display == "-" {
            self.display = String::from("0");
            self.fresh = true;
        }
    }

    fn percent(&mut self) {
        if self.display == "Error" {
            return;
        }
        let v = self.current() / 100.0;
        self.set_display(v);
        self.fresh = true;
    }

    fn negate(&mut self) {
        if self.display == "Error" || self.display == "0" {
            return;
        }
        if let Some(rest) = self.display.strip_prefix('-') {
            self.display = String::from(rest);
        } else {
            self.display.insert(0, '-');
        }
    }

    fn press(&mut self, label: &str) {
        match label {
            "C" => self.reset(),
            "+/-" => self.negate(),
            "%" => self.percent(),
            "<" => self.backspace(),
            "=" => self.equals(),
            "/" | "*" | "-" | "+" => self.set_op(label.as_bytes()[0] as char),
            "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "." => {
                self.digit(label.as_bytes()[0]);
            }
            _ => {}
        }
    }
}

impl App for CalculatorApp {
    fn default_size(&self) -> (i32, i32) {
        (280, 380)
    }

    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32) {
        c.clear(BG);
        // Display panel
        c.fill_rect(0, 0, w, 64, DISPLAY_BG);
        c.hline(0, 63, w, rgb(30, 41, 59));
        c.text(10, 5, "CALCULATOR", DIM, 1);
        let scale = if self.display.len() <= 14 { 2 } else { 1 };
        let tw = c.text_width(&self.display, scale);
        let tx = (w - tw - 12).max(8);
        c.text(tx, 22, &self.display, TEXT, scale);

        for (i, label) in LABELS.iter().enumerate() {
            let r = button_rect(i, w, h);
            let bg = match *label {
                "=" => EQ_BTN,
                "/" | "*" | "-" | "+" => OP_BTN,
                "C" | "+/-" | "%" | "<" => FN_BTN,
                _ => NUM_BTN,
            };
            c.round_rect(r.x, r.y, r.w, r.h, 7, bg);
            let fg = if *label == "=" { rgb(255, 255, 255) } else { TEXT };
            let scale = if label.len() <= 1 { 2 } else { 1 };
            let tw = c.text_width(label, scale);
            let th = 16 * scale;
            c.text(
                r.x + (r.w - tw) / 2,
                r.y + (r.h - th) / 2,
                label,
                fg,
                scale,
            );
        }
    }

    fn on_key(&mut self, key: Key) -> bool {
        match key {
            Key::Char(ch) if ch.is_ascii_digit() || ch == b'.' => {
                self.digit(ch);
                true
            }
            Key::Char(b'+') => {
                self.set_op('+');
                true
            }
            Key::Char(b'-') => {
                self.set_op('-');
                true
            }
            Key::Char(b'*') => {
                self.set_op('*');
                true
            }
            Key::Char(b'/') => {
                self.set_op('/');
                true
            }
            Key::Char(b'=') | Key::Enter | Key::Char(b'\n') => {
                self.equals();
                true
            }
            Key::Char(b'c') | Key::Char(b'C') | Key::Escape => {
                self.reset();
                true
            }
            Key::Char(b'%') => {
                self.percent();
                true
            }
            Key::Backspace => {
                self.backspace();
                true
            }
            _ => false,
        }
    }

    fn on_mouse(&mut self, ev: MouseEvent, x: i32, y: i32) -> bool {
        if ev != MouseEvent::Press {
            return false;
        }
        // The draw() call knows the current client size; use the default
        // size for hit-testing (windows keep their creation size).
        let (w, h) = self.default_size();
        for (i, label) in LABELS.iter().enumerate() {
            let r = button_rect(i, w, h);
            if r.contains(x, y) {
                self.press(label);
                return true;
            }
        }
        false
    }
}
