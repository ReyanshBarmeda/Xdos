//! 2048 — slide and merge tiles on a 4x4 board. Arrow keys or WASD
//! move, R starts a new game.

use super::{App, MouseEvent};
use zeybros_gfx::{mix, rgb, Canvas, Rect};
use zeybros_runtime::input::Key;

const CLIENT_W: i32 = 368;
const CLIENT_H: i32 = 464;
const BOARD_X: i32 = 12;
const BOARD_Y: i32 = 84;
const BOARD_SIZE: i32 = 344;
const PAD: i32 = 8;
const GAP: i32 = 8;
const CELL: i32 = (BOARD_SIZE - 2 * PAD - 3 * GAP) / 4;

const BG: u32 = rgb(14, 22, 38);
const BOARD_BG: u32 = rgb(30, 41, 59);
const HEADER_TEXT: u32 = rgb(241, 245, 249);
const DIM: u32 = rgb(148, 163, 184);
const BOX_BG: u32 = rgb(30, 41, 59);
const ACCENT: u32 = rgb(56, 189, 248);
const OVERLAY: u32 = rgb(15, 23, 42);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Playing,
    Won,
    Over,
}

pub struct Game2048App {
    board: [u32; 16],
    score: u32,
    best: u32,
    phase: Phase,
    rng: u32,
}

impl Game2048App {
    pub fn new() -> Self {
        let now = zeybros_runtime::time::uptime_ms();
        let mut app = Game2048App {
            board: [0; 16],
            score: 0,
            best: 0,
            phase: Phase::Playing,
            rng: (now as u32) ^ 0x2048_1234,
        };
        app.spawn_tile();
        app.spawn_tile();
        app
    }

    fn next_random(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    fn spawn_tile(&mut self) {
        let mut empty = [0usize; 16];
        let mut count = 0usize;
        for (i, &v) in self.board.iter().enumerate() {
            if v == 0 {
                empty[count] = i;
                count += 1;
            }
        }
        if count == 0 {
            return;
        }
        let r = self.next_random();
        let idx = empty[(r as usize) % count];
        let value = if (r >> 8) % 10 == 0 { 4 } else { 2 };
        self.board[idx] = value;
    }

    fn reset(&mut self) {
        self.board = [0; 16];
        self.score = 0;
        self.phase = Phase::Playing;
        self.spawn_tile();
        self.spawn_tile();
    }

    fn slide_line(mut line: [u32; 4]) -> ([u32; 4], u32) {
        let mut compact = [0u32; 4];
        let mut n = 0usize;
        for &v in &line {
            if v != 0 {
                compact[n] = v;
                n += 1;
            }
        }
        let mut merged = [0u32; 4];
        let mut out = 0usize;
        let mut i = 0usize;
        let mut gained = 0u32;
        while i < n {
            if i + 1 < n && compact[i] == compact[i + 1] {
                let v = compact[i] * 2;
                merged[out] = v;
                gained += v;
                out += 1;
                i += 2;
            } else {
                merged[out] = compact[i];
                out += 1;
                i += 1;
            }
        }
        line = merged;
        (line, gained)
    }

    fn read_line(&self, dir: u8, idx: usize) -> [u32; 4] {
        let mut line = [0u32; 4];
        for k in 0..4 {
            let (row, col) = match dir {
                0 | 1 => (idx, if dir == 0 { k } else { 3 - k }),
                2 | 3 => (if dir == 2 { k } else { 3 - k }, idx),
                _ => (0, 0),
            };
            line[k] = self.board[row * 4 + col];
        }
        line
    }

    fn write_line(&mut self, dir: u8, idx: usize, line: [u32; 4]) -> bool {
        let mut changed = false;
        for k in 0..4 {
            let (row, col) = match dir {
                0 | 1 => (idx, if dir == 0 { k } else { 3 - k }),
                2 | 3 => (if dir == 2 { k } else { 3 - k }, idx),
                _ => (0, 0),
            };
            let i = row * 4 + col;
            if self.board[i] != line[k] {
                self.board[i] = line[k];
                changed = true;
            }
        }
        changed
    }

    fn can_move(&self) -> bool {
        for i in 0..16 {
            if self.board[i] == 0 {
                return true;
            }
            let row = i / 4;
            let col = i % 4;
            if col < 3 && self.board[i] == self.board[i + 1] {
                return true;
            }
            if row < 3 && self.board[i] == self.board[i + 4] {
                return true;
            }
        }
        false
    }

    fn has_value(&self, v: u32) -> bool {
        self.board.iter().any(|&x| x == v)
    }

    fn do_move(&mut self, dir: u8) -> bool {
        if self.phase != Phase::Playing {
            return false;
        }
        let mut moved = false;
        let mut gained = 0u32;
        for idx in 0..4 {
            let line = self.read_line(dir, idx);
            let (slid, gain) = Self::slide_line(line);
            gained += gain;
            if self.write_line(dir, idx, slid) {
                moved = true;
            }
        }
        if !moved {
            return false;
        }
        self.score += gained;
        if self.score > self.best {
            self.best = self.score;
        }
        self.spawn_tile();
        if self.has_value(2048) {
            self.phase = Phase::Won;
        } else if !self.can_move() {
            self.phase = Phase::Over;
        }
        true
    }

    fn continue_after_win(&mut self) {
        self.phase = if self.can_move() {
            Phase::Playing
        } else {
            Phase::Over
        };
    }

    fn tile_colors(value: u32) -> (u32, u32) {
        match value {
            0 => (rgb(23, 33, 52), rgb(23, 33, 52)),
            2 => (rgb(238, 228, 218), rgb(55, 65, 81)),
            4 => (rgb(237, 224, 200), rgb(55, 65, 81)),
            8 => (rgb(242, 177, 121), rgb(255, 255, 255)),
            16 => (rgb(245, 149, 99), rgb(255, 255, 255)),
            32 => (rgb(246, 124, 95), rgb(255, 255, 255)),
            64 => (rgb(246, 94, 59), rgb(255, 255, 255)),
            128 => (rgb(237, 207, 114), rgb(40, 30, 10)),
            256 => (rgb(237, 204, 97), rgb(40, 30, 10)),
            512 => (rgb(237, 200, 80), rgb(40, 30, 10)),
            1024 => (rgb(237, 197, 63), rgb(40, 30, 10)),
            2048 => (rgb(237, 194, 46), rgb(40, 30, 10)),
            _ => (rgb(60, 58, 50), rgb(255, 255, 255)),
        }
    }

    fn draw_tile(&self, c: &Canvas, x: i32, y: i32, value: u32) {
        let (bg, fg) = Self::tile_colors(value);
        c.round_rect(x, y, CELL, CELL, 6, bg);
        if value == 0 {
            return;
        }
        let label = alloc::format!("{}", value);
        let scale = if value < 100 { 2 } else { 1 };
        let tw = c.text_width(&label, scale);
        let th = 16 * scale;
        c.text(
            x + (CELL - tw) / 2,
            y + (CELL - th) / 2,
            &label,
            fg,
            scale,
        );
    }
}

impl App for Game2048App {
    fn default_size(&self) -> (i32, i32) {
        (CLIENT_W, CLIENT_H)
    }

    fn draw(&mut self, c: &mut Canvas, _w: i32, _h: i32) {
        c.clear(BG);

        // Header: title and score boxes.
        c.text(14, 8, "2048", HEADER_TEXT, 3);
        c.text(122, 14, "Join the numbers to reach", DIM, 1);
        c.text(122, 32, "the 2048 tile!", DIM, 1);

        let boxes = [("SCORE", self.score), ("BEST", self.best)];
        for (i, (label, value)) in boxes.iter().enumerate() {
            let bx = CLIENT_W - 12 - (2 - i) as i32 * 86;
            c.round_rect(bx, 10, 80, 48, 6, BOX_BG);
            let lw = c.text_width(label, 1);
            c.text(bx + (80 - lw) / 2, 14, label, DIM, 1);
            let v = alloc::format!("{}", value);
            let vw = c.text_width(&v, 2);
            let scale = if vw > 72 { 1 } else { 2 };
            let vw = c.text_width(&v, scale);
            let y = if scale == 2 { 30 } else { 38 };
            c.text(bx + (80 - vw) / 2, y, &v, HEADER_TEXT, scale);
        }

        // Board background and grid cells.
        c.round_rect(BOARD_X, BOARD_Y, BOARD_SIZE, BOARD_SIZE, 10, BOARD_BG);
        for row in 0..4 {
            for col in 0..4 {
                let x = BOARD_X + PAD + col * (CELL + GAP);
                let y = BOARD_Y + PAD + row * (CELL + GAP);
                let value = self.board[(row * 4 + col) as usize];
                self.draw_tile(c, x, y, value);
            }
        }

        // New Game button.
        let btn = Rect::new(BOARD_X, BOARD_Y + BOARD_SIZE + 10, 112, 24);
        c.round_rect(btn.x, btn.y, btn.w, btn.h, 6, BOX_BG);
        c.text_centered(btn.x + btn.w / 2, btn.y + 4, "New Game (R)", ACCENT, 1);
        let hint = "Arrows / WASD to slide";
        let hw = c.text_width(hint, 1);
        c.text(CLIENT_W - hw - 14, btn.y + 4, hint, DIM, 1);

        // Phase overlays.
        match self.phase {
            Phase::Playing => {}
            Phase::Won => {
                let pw = 280;
                let ph = 108;
                let px = BOARD_X + (BOARD_SIZE - pw) / 2;
                let py = BOARD_Y + (BOARD_SIZE - ph) / 2;
                c.round_rect(px - 2, py - 2, pw + 4, ph + 4, 10, ACCENT);
                c.round_rect(px, py, pw, ph, 8, OVERLAY);
                c.text_centered(px + pw / 2, py + 16, "You made 2048!", ACCENT, 2);
                c.text_centered(
                    px + pw / 2,
                    py + 58,
                    "Press Enter to keep going",
                    HEADER_TEXT,
                    1,
                );
                c.text_centered(
                    px + pw / 2,
                    py + 80,
                    "or R for a new game",
                    DIM,
                    1,
                );
            }
            Phase::Over => {
                let pw = 260;
                let ph = 96;
                let px = BOARD_X + (BOARD_SIZE - pw) / 2;
                let py = BOARD_Y + (BOARD_SIZE - ph) / 2;
                c.round_rect(px - 2, py - 2, pw + 4, ph + 4, 10, rgb(248, 113, 113));
                c.round_rect(px, py, pw, ph, 8, OVERLAY);
                let title = mix(rgb(248, 250, 252), rgb(248, 113, 113), 128);
                c.text_centered(px + pw / 2, py + 14, "Game over", title, 2);
                c.text_centered(
                    px + pw / 2,
                    py + 56,
                    "Press R or click to restart",
                    DIM,
                    1,
                );
            }
        }
    }

    fn on_key(&mut self, key: Key) -> bool {
        match key {
            Key::Up | Key::Char(b'w') | Key::Char(b'W') => self.do_move(2),
            Key::Down | Key::Char(b's') | Key::Char(b'S') => self.do_move(3),
            Key::Left | Key::Char(b'a') | Key::Char(b'A') => self.do_move(0),
            Key::Right | Key::Char(b'd') | Key::Char(b'D') => self.do_move(1),
            Key::Char(b'r') | Key::Char(b'R') => {
                self.reset();
                true
            }
            Key::Enter | Key::Char(b'\n') | Key::Char(b' ') if self.phase == Phase::Won => {
                self.continue_after_win();
                true
            }
            Key::Enter | Key::Char(b'\n') | Key::Char(b' ') if self.phase == Phase::Over => {
                self.reset();
                true
            }
            _ => false,
        }
    }

    fn on_mouse(&mut self, ev: MouseEvent, x: i32, y: i32) -> bool {
        if ev != MouseEvent::Press {
            return false;
        }
        if self.phase == Phase::Over {
            self.reset();
            return true;
        }
        if self.phase == Phase::Won {
            self.continue_after_win();
            return true;
        }
        let btn = Rect::new(BOARD_X, BOARD_Y + BOARD_SIZE + 10, 112, 24);
        if btn.contains(x, y) {
            self.reset();
            return true;
        }
        false
    }
}
