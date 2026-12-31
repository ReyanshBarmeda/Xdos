//! Pong — player (left) versus a tracking CPU (right), first to 7.
//! Move with W/S, Up/Down or the mouse; Space serves; R resets.

use super::{App, MouseEvent};
use zeybros_gfx::{rgb, Canvas};
use zeybros_runtime::input::{Key, KeyEvent};

const FIELD_W: i32 = 500;
const FIELD_H: i32 = 300;
const FIELD_X: i32 = 16;
const FIELD_Y: i32 = 34;
const CLIENT_W: i32 = 532;
const CLIENT_H: i32 = 360;

const PADDLE_W: i32 = 10;
const PADDLE_H: i32 = 64;
const MARGIN: i32 = 10;
const BALL: i32 = 10;
const PADDLE_SPEED: f32 = 8.0;
const AI_SPEED: f32 = 4.8;
const STEP_MS: u64 = 40;
const WIN_SCORE: u32 = 7;

const BG: u32 = rgb(8, 13, 24);
const FIELD_BG: u32 = rgb(11, 21, 38);
const BORDER: u32 = rgb(30, 64, 100);
const CENTER_LINE: u32 = rgb(28, 52, 82);
const DIM: u32 = rgb(125, 145, 170);
const P1: u32 = rgb(56, 189, 248);
const P2: u32 = rgb(251, 113, 133);
const BALL_COLOR: u32 = rgb(248, 250, 252);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Serve,
    Rally,
    Over,
}

pub struct PongApp {
    left_y: f32,
    right_y: f32,
    ball_x: f32,
    ball_y: f32,
    vx: f32,
    vy: f32,
    score_l: u32,
    score_r: u32,
    phase: Phase,
    serve_at_ms: u64,
    serve_dir: f32,
    next_step_ms: u64,
    winner: u8,
    mouse_control: bool,
    mouse_y: i32,
    held_up: bool,
    held_down: bool,
    rng: u32,
}

impl PongApp {
    pub fn new() -> Self {
        let now = zeybros_runtime::time::uptime_ms();
        let mut app = PongApp {
            left_y: (FIELD_H - PADDLE_H) as f32 / 2.0,
            right_y: (FIELD_H - PADDLE_H) as f32 / 2.0,
            ball_x: 0.0,
            ball_y: 0.0,
            vx: 0.0,
            vy: 0.0,
            score_l: 0,
            score_r: 0,
            phase: Phase::Serve,
            serve_at_ms: now + 900,
            serve_dir: 1.0,
            next_step_ms: now,
            winner: 0,
            mouse_control: false,
            mouse_y: (FIELD_Y + FIELD_H / 2) as i32,
            held_up: false,
            held_down: false,
            rng: (now as u32) ^ 0xa5a5_5a5a,
        };
        app.center_ball();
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

    fn center_ball(&mut self) {
        self.ball_x = (FIELD_W - BALL) as f32 / 2.0;
        self.ball_y = (FIELD_H - BALL) as f32 / 2.0;
        self.vx = 0.0;
        self.vy = 0.0;
    }

    fn reset_match(&mut self, now: u64) {
        self.score_l = 0;
        self.score_r = 0;
        self.winner = 0;
        self.left_y = (FIELD_H - PADDLE_H) as f32 / 2.0;
        self.right_y = (FIELD_H - PADDLE_H) as f32 / 2.0;
        self.center_ball();
        self.phase = Phase::Serve;
        self.serve_dir = 1.0;
        self.serve_at_ms = now + 900;
        self.next_step_ms = now;
    }

    fn launch(&mut self, dir: f32) {
        let r = self.next_random();
        let vy_mag = (r % 140) as f32 / 100.0 + 1.7;
        let vy = if r & 0x100 != 0 { vy_mag } else { -vy_mag };
        self.serve_dir = dir;
        self.vx = dir * 4.2;
        self.vy = vy;
        self.phase = Phase::Rally;
    }

    fn move_paddle_toward(current: f32, target: f32, max_step: f32) -> f32 {
        let delta = target - current;
        if delta > max_step {
            current + max_step
        } else if delta < -max_step {
            current - max_step
        } else {
            target
        }
    }

    fn clamp_paddle(y: f32) -> f32 {
        y.clamp(0.0, (FIELD_H - PADDLE_H) as f32)
    }

    fn update_paddles(&mut self) -> bool {
        let mut moved = false;
        let old_left = self.left_y;
        let old_right = self.right_y;

        let up = self.held_up;
        let down = self.held_down;
        if up || down {
            self.mouse_control = false;
            let mut target = self.left_y;
            if up {
                target -= PADDLE_SPEED;
            }
            if down {
                target += PADDLE_SPEED;
            }
            self.left_y = Self::clamp_paddle(target);
        } else if self.mouse_control {
            let target = self.mouse_y as f32 - FIELD_Y as f32 - PADDLE_H as f32 / 2.0;
            let speed = PADDLE_SPEED * 1.6;
            self.left_y = Self::clamp_paddle(Self::move_paddle_toward(
                self.left_y, target, speed,
            ));
        }

        // CPU tracks the ball (or its idle position at center).
        let target = if self.phase == Phase::Rally {
            self.ball_y + BALL as f32 / 2.0 - PADDLE_H as f32 / 2.0
        } else {
            (FIELD_H - PADDLE_H) as f32 / 2.0
        };
        self.right_y =
            Self::clamp_paddle(Self::move_paddle_toward(self.right_y, target, AI_SPEED));

        if (self.left_y - old_left).abs() > 0.01 || (self.right_y - old_right).abs() > 0.01 {
            moved = true;
        }
        moved
    }

    fn step(&mut self, now: u64) -> bool {
        let paddles_moved = self.update_paddles();

        match self.phase {
            Phase::Serve => {
                if now >= self.serve_at_ms {
                    let dir = self.serve_dir;
                    self.launch(dir);
                    return true;
                }
                paddles_moved
            }
            Phase::Over => paddles_moved,
            Phase::Rally => {
                self.ball_x += self.vx;
                self.ball_y += self.vy;

                // Top / bottom walls.
                if self.ball_y < 0.0 {
                    self.ball_y = -self.ball_y;
                    self.vy = -self.vy;
                }
                let bottom = (FIELD_H - BALL) as f32;
                if self.ball_y > bottom {
                    self.ball_y = bottom - (self.ball_y - bottom);
                    self.vy = -self.vy;
                }

                // Left paddle.
                let lp_x = MARGIN as f32;
                if self.vx < 0.0
                    && self.ball_x <= lp_x + PADDLE_W as f32
                    && self.ball_x + BALL as f32 >= lp_x
                    && self.ball_y + BALL as f32 >= self.left_y
                    && self.ball_y <= self.left_y + PADDLE_H as f32
                {
                    self.ball_x = lp_x + PADDLE_W as f32;
                    let paddle_center = self.left_y + PADDLE_H as f32 / 2.0;
                    let ball_center = self.ball_y + BALL as f32 / 2.0;
                    let rel = ((ball_center - paddle_center) / (PADDLE_H as f32 / 2.0))
                        .clamp(-1.0, 1.0);
                    self.vx = (self.vx.abs() * 1.05).min(8.5);
                    self.vy = (rel * 4.0 + self.vy * 0.25).clamp(-5.2, 5.2);
                    if self.vy.abs() < 0.7 {
                        self.vy = if self.vy >= 0.0 { 0.7 } else { -0.7 };
                    }
                }

                // Right paddle.
                let rp_x = (FIELD_W - MARGIN - PADDLE_W) as f32;
                if self.vx > 0.0
                    && self.ball_x + BALL as f32 >= rp_x
                    && self.ball_x <= rp_x + PADDLE_W as f32
                    && self.ball_y + BALL as f32 >= self.right_y
                    && self.ball_y <= self.right_y + PADDLE_H as f32
                {
                    self.ball_x = rp_x - BALL as f32;
                    let paddle_center = self.right_y + PADDLE_H as f32 / 2.0;
                    let ball_center = self.ball_y + BALL as f32 / 2.0;
                    let rel = ((ball_center - paddle_center) / (PADDLE_H as f32 / 2.0))
                        .clamp(-1.0, 1.0);
                    self.vx = -(self.vx.abs() * 1.05).min(8.5);
                    self.vy = (rel * 4.0 + self.vy * 0.25).clamp(-5.2, 5.2);
                    if self.vy.abs() < 0.7 {
                        self.vy = if self.vy >= 0.0 { 0.7 } else { -0.7 };
                    }
                }

                // Scoring.
                if self.ball_x + (BALL as f32) < 0.0 {
                    self.score_r += 1;
                    if self.score_r >= WIN_SCORE {
                        self.winner = 2;
                        self.phase = Phase::Over;
                        self.vx = 0.0;
                        self.vy = 0.0;
                    } else {
                        self.center_ball();
                        self.phase = Phase::Serve;
                        self.serve_dir = -1.0;
                        self.serve_at_ms = now + 900;
                    }
                } else if self.ball_x > FIELD_W as f32 {
                    self.score_l += 1;
                    if self.score_l >= WIN_SCORE {
                        self.winner = 1;
                        self.phase = Phase::Over;
                        self.vx = 0.0;
                        self.vy = 0.0;
                    } else {
                        self.center_ball();
                        self.phase = Phase::Serve;
                        self.serve_dir = 1.0;
                        self.serve_at_ms = now + 900;
                    }
                }
                true
            }
        }
    }
}

impl App for PongApp {
    fn default_size(&self) -> (i32, i32) {
        (CLIENT_W, CLIENT_H)
    }

    fn update(&mut self, now_ms: u64) -> bool {
        if now_ms < self.next_step_ms {
            return false;
        }
        self.next_step_ms += STEP_MS;
        if self.next_step_ms <= now_ms {
            self.next_step_ms = now_ms + STEP_MS;
        }
        self.step(now_ms)
    }

    fn draw(&mut self, c: &mut Canvas, _w: i32, _h: i32) {
        c.clear(BG);

        // HUD scores
        let left = alloc::format!("YOU {}", self.score_l);
        c.text(FIELD_X, 5, &left, P1, 2);
        let right = alloc::format!("{} CPU", self.score_r);
        let rw = c.text_width(&right, 2);
        c.text(FIELD_X + FIELD_W - rw, 5, &right, P2, 2);
        c.text_centered(CLIENT_W / 2, 12, "FIRST TO 7", DIM, 1);

        // Field
        c.round_rect(FIELD_X - 3, FIELD_Y - 3, FIELD_W + 6, FIELD_H + 6, 8, BORDER);
        c.fill_rect(FIELD_X, FIELD_Y, FIELD_W, FIELD_H, FIELD_BG);
        let mid_x = FIELD_X + FIELD_W / 2;
        let mut y = FIELD_Y + 6;
        while y + 8 < FIELD_Y + FIELD_H {
            c.fill_rect(mid_x - 1, y, 2, 8, CENTER_LINE);
            y += 16;
        }

        // Paddles
        c.round_rect(
            FIELD_X + MARGIN,
            FIELD_Y + self.left_y as i32,
            PADDLE_W,
            PADDLE_H,
            4,
            P1,
        );
        c.round_rect(
            FIELD_X + FIELD_W - MARGIN - PADDLE_W,
            FIELD_Y + self.right_y as i32,
            PADDLE_W,
            PADDLE_H,
            4,
            P2,
        );

        // Ball
        if self.phase != Phase::Over {
            let bx = FIELD_X + self.ball_x as i32 + BALL / 2;
            let by = FIELD_Y + self.ball_y as i32 + BALL / 2;
            c.circle_fill(bx, by, 6, rgb(30, 64, 100));
            c.circle_fill(bx, by, 4, BALL_COLOR);
        }

        // Overlays / state text
        let cx = FIELD_X + FIELD_W / 2;
        let cy = FIELD_Y + FIELD_H / 2;
        match self.phase {
            Phase::Serve => {
                c.text_centered(cx, cy - 34, "READY", rgb(148, 163, 184), 2);
                c.text_centered(cx, cy + 8, "Space / click to serve", DIM, 1);
            }
            Phase::Over => {
                let pw = 320;
                let ph = 120;
                let px = cx - pw / 2;
                let py = cy - ph / 2;
                let color = if self.winner == 1 { P1 } else { P2 };
                c.round_rect(px - 2, py - 2, pw + 4, ph + 4, 12, color);
                c.round_rect(px, py, pw, ph, 10, rgb(11, 21, 38));
                let title = if self.winner == 1 { "YOU WIN!" } else { "CPU WINS" };
                c.text_centered(cx, py + 18, title, color, 2);
                c.text_centered(cx, py + 56, "First to 7", DIM, 1);
                c.text_centered(cx, py + 82, "Press R or click to play again", DIM, 1);
            }
            Phase::Rally => {}
        }

        // Footer hint
        c.text_centered(
            CLIENT_W / 2,
            342,
            "W/S or mouse move  |  SPACE serve  |  R reset",
            DIM,
            1,
        );
    }

    fn on_key_event(&mut self, ev: KeyEvent) -> bool {
        match ev.key {
            Key::Up | Key::Char(b'w') | Key::Char(b'W') => {
                self.held_up = !ev.released;
                return false;
            }
            Key::Down | Key::Char(b's') | Key::Char(b'S') => {
                self.held_down = !ev.released;
                return false;
            }
            _ => {}
        }
        if ev.released {
            return false;
        }
        self.on_key(ev.key)
    }

    fn on_key(&mut self, key: Key) -> bool {
        let now = zeybros_runtime::time::uptime_ms();
        match key {
            Key::Char(b'r') | Key::Char(b'R') => {
                self.reset_match(now);
                true
            }
            Key::Char(b' ') | Key::Enter | Key::Char(b'\n') => match self.phase {
                Phase::Serve => {
                    let dir = self.serve_dir;
                    self.launch(dir);
                    true
                }
                Phase::Over => {
                    self.reset_match(now);
                    true
                }
                Phase::Rally => false,
            },
            _ => false,
        }
    }

    fn on_mouse(&mut self, ev: MouseEvent, _x: i32, y: i32) -> bool {
        match ev {
            MouseEvent::Move => {
                self.mouse_control = true;
                self.mouse_y = y;
                false
            }
            MouseEvent::Press => {
                match self.phase {
                    Phase::Serve => {
                        let dir = self.serve_dir;
                        self.launch(dir);
                        true
                    }
                    Phase::Over => {
                        self.reset_match(zeybros_runtime::time::uptime_ms());
                        true
                    }
                    Phase::Rally => {
                        self.mouse_control = true;
                        self.mouse_y = y;
                        false
                    }
                }
            }
            _ => false,
        }
    }
}
