//! Snake — classic grid arcade game. Arrow keys or WASD turn, Enter/R
//! restarts after a collision, and the step speed ramps up with score.

use super::{App, MouseEvent};
use zeybros_gfx::{mix, rgb, Canvas};
use zeybros_runtime::input::Key;

const COLS: i32 = 20;
const ROWS: i32 = 15;
const CELL: i32 = 18;
const GRID_W: i32 = COLS * CELL;
const GRID_H: i32 = ROWS * CELL;
const GX: i32 = 12;
const GY: i32 = 38;
const CLIENT_W: i32 = 384;
const CLIENT_H: i32 = 320;
const MAX_LEN: usize = (COLS * ROWS) as usize;

const BG: u32 = rgb(8, 13, 24);
const GRID_BG: u32 = rgb(11, 20, 36);
const GRID_LINE: u32 = rgb(18, 33, 55);
const BORDER: u32 = rgb(30, 64, 100);
const TEXT: u32 = rgb(241, 245, 249);
const DIM: u32 = rgb(125, 145, 170);
const FOOD: u32 = rgb(239, 68, 68);
const FOOD_HI: u32 = rgb(252, 165, 165);
const LEAF: u32 = rgb(34, 197, 94);
const SNAKE_DARK: u32 = rgb(22, 163, 74);
const SNAKE_LIGHT: u32 = rgb(134, 239, 172);
const DANGER: u32 = rgb(248, 113, 113);

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Playing,
    Over,
}

pub struct SnakeApp {
    body: [(i32, i32); MAX_LEN],
    len: usize,
    dir: (i32, i32),
    next_dir: (i32, i32),
    food: (i32, i32),
    score: u32,
    state: State,
    step_ms: u64,
    last_step_ms: u64,
    rng: u32,
}

impl SnakeApp {
    pub fn new() -> Self {
        let now = zeybros_runtime::time::uptime_ms();
        let mut app = SnakeApp {
            body: [(0, 0); MAX_LEN],
            len: 3,
            dir: (1, 0),
            next_dir: (1, 0),
            food: (15, 7),
            score: 0,
            state: State::Playing,
            step_ms: 150,
            last_step_ms: now,
            rng: (now as u32) ^ 0x9e37_79b9,
        };
        app.reset(now);
        app
    }

    fn reset(&mut self, now: u64) {
        self.len = 3;
        self.body[0] = (5, 7);
        self.body[1] = (4, 7);
        self.body[2] = (3, 7);
        self.dir = (1, 0);
        self.next_dir = (1, 0);
        self.score = 0;
        self.step_ms = 150;
        self.last_step_ms = now;
        self.state = State::Playing;
        self.spawn_food();
    }

    fn next_random(&mut self) -> u32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    fn occupied(&self, x: i32, y: i32) -> bool {
        for i in 0..self.len {
            if self.body[i] == (x, y) {
                return true;
            }
        }
        false
    }

    fn spawn_food(&mut self) {
        for _ in 0..400 {
            let rx = self.next_random();
            let ry = self.next_random();
            let x = (rx % COLS as u32) as i32;
            let y = (ry % ROWS as u32) as i32;
            if !self.occupied(x, y) {
                self.food = (x, y);
                return;
            }
        }
        // Board nearly full: scan for the first free cell.
        for y in 0..ROWS {
            for x in 0..COLS {
                if !self.occupied(x, y) {
                    self.food = (x, y);
                    return;
                }
            }
        }
    }

    fn step(&mut self) {
        if self.state != State::Playing {
            return;
        }
        self.dir = self.next_dir;
        let head = self.body[0];
        let next = (head.0 + self.dir.0, head.1 + self.dir.1);
        if next.0 < 0 || next.0 >= COLS || next.1 < 0 || next.1 >= ROWS {
            self.state = State::Over;
            return;
        }
        let eating = next == self.food;
        let collision_len = if eating {
            self.len
        } else {
            self.len.saturating_sub(1)
        };
        for i in 0..collision_len {
            if self.body[i] == next {
                self.state = State::Over;
                return;
            }
        }
        let new_len = if eating {
            (self.len + 1).min(MAX_LEN)
        } else {
            self.len
        };
        for i in (1..new_len).rev() {
            self.body[i] = self.body[i - 1];
        }
        self.body[0] = next;
        self.len = new_len;
        if eating {
            self.score += 1;
            if self.step_ms > 72 {
                self.step_ms = self.step_ms.saturating_sub(4);
            }
            if self.len < MAX_LEN {
                self.spawn_food();
            } else {
                self.state = State::Over;
            }
        }
    }

    fn try_turn(&mut self, nd: (i32, i32)) {
        if self.state != State::Playing {
            return;
        }
        let cur = self.dir;
        if self.len > 1 && nd.0 == -cur.0 && nd.1 == -cur.1 {
            return;
        }
        self.next_dir = nd;
    }
}

impl App for SnakeApp {
    fn default_size(&self) -> (i32, i32) {
        (CLIENT_W, CLIENT_H)
    }

    fn update(&mut self, now_ms: u64) -> bool {
        if self.state == State::Playing && now_ms >= self.last_step_ms + self.step_ms {
            self.last_step_ms = now_ms;
            self.step();
            true
        } else {
            false
        }
    }

    fn draw(&mut self, c: &mut Canvas, w: i32, _h: i32) {
        c.clear(BG);
        // HUD
        let score_text = alloc::format!("SCORE {:03}", self.score);
        c.text(12, 6, &score_text, TEXT, 2);
        let hint = alloc::format!("LEN {:02}   Arrows / WASD", self.len);
        let hw = c.text_width(&hint, 1);
        c.text(w - hw - 12, 14, &hint, DIM, 1);

        // Board
        c.round_rect(GX - 3, GY - 3, GRID_W + 6, GRID_H + 6, 6, BORDER);
        c.fill_rect(GX, GY, GRID_W, GRID_H, GRID_BG);
        for col in 1..COLS {
            c.vline(GX + col * CELL, GY, GRID_H, GRID_LINE);
        }
        for row in 1..ROWS {
            c.hline(GX, GY + row * CELL, GRID_W, GRID_LINE);
        }

        // Food (little apple)
        let fx = GX + self.food.0 * CELL + CELL / 2;
        let fy = GY + self.food.1 * CELL + CELL / 2;
        c.circle_fill(fx, fy, 6, FOOD);
        c.fill_rect(fx - 3, fy - 3, 3, 2, FOOD_HI);
        c.fill_rect(fx, fy - 8, 4, 3, LEAF);

        // Snake body from tail to head
        for i in (0..self.len).rev() {
            let (sx, sy) = self.body[i];
            let px = GX + sx * CELL;
            let py = GY + sy * CELL;
            let color = if i == 0 {
                SNAKE_LIGHT
            } else {
                let t = ((i * 200) / self.len.max(1)) as u32;
                mix(SNAKE_LIGHT, SNAKE_DARK, t.min(220))
            };
            c.round_rect(px + 1, py + 1, CELL - 2, CELL - 2, 4, color);
        }
        // Eyes on the head
        let (hx, hy) = self.body[0];
        let head_x = GX + hx * CELL + CELL / 2;
        let head_y = GY + hy * CELL + CELL / 2;
        let (dx, dy) = self.dir;
        let (px, py) = (-dy, dx);
        let ex = head_x + dx * 3;
        let ey = head_y + dy * 3;
        let eye = rgb(6, 20, 14);
        c.fill_rect(ex + px * 4 - 1, ey + py * 4 - 1, 3, 3, eye);
        c.fill_rect(ex - px * 4 - 1, ey - py * 4 - 1, 3, 3, eye);

        if self.state == State::Over {
            let panel_w = 264;
            let panel_h = 126;
            let px = GX + (GRID_W - panel_w) / 2;
            let py = GY + (GRID_H - panel_h) / 2;
            c.round_rect(px - 2, py - 2, panel_w + 4, panel_h + 4, 10, DANGER);
            c.round_rect(px, py, panel_w, panel_h, 8, rgb(15, 25, 44));
            c.text_centered(GX + GRID_W / 2, py + 14, "GAME OVER", DANGER, 2);
            let score = alloc::format!("Score: {}", self.score);
            c.text_centered(GX + GRID_W / 2, py + 54, &score, TEXT, 1);
            c.text_centered(
                GX + GRID_W / 2,
                py + 84,
                "Press Enter or R to restart",
                DIM,
                1,
            );
        }
    }

    fn on_key(&mut self, key: Key) -> bool {
        match key {
            Key::Up | Key::Char(b'w') | Key::Char(b'W') => {
                self.try_turn((0, -1));
                false
            }
            Key::Down | Key::Char(b's') | Key::Char(b'S') => {
                self.try_turn((0, 1));
                false
            }
            Key::Left | Key::Char(b'a') | Key::Char(b'A') => {
                self.try_turn((-1, 0));
                false
            }
            Key::Right | Key::Char(b'd') | Key::Char(b'D') => {
                self.try_turn((1, 0));
                false
            }
            Key::Enter | Key::Char(b'\n') | Key::Char(b'r') | Key::Char(b'R') | Key::Char(b' ')
                if self.state == State::Over =>
            {
                self.reset(zeybros_runtime::time::uptime_ms());
                true
            }
            _ => false,
        }
    }

    fn on_mouse(&mut self, ev: MouseEvent, x: i32, y: i32) -> bool {
        if ev != MouseEvent::Press || self.state != State::Over {
            return false;
        }
        let panel_w = 264;
        let panel_h = 126;
        let px = GX + (GRID_W - panel_w) / 2;
        let py = GY + (GRID_H - panel_h) / 2;
        if x >= px && x < px + panel_w && y >= py && y < py + panel_h {
            self.reset(zeybros_runtime::time::uptime_ms());
            return true;
        }
        false
    }
}
