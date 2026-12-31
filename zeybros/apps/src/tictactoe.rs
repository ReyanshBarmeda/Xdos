//! Tic-Tac-Toe — player is X, clicks a square (or presses 1-9) and a
//! minimax CPU answers with O. Score is kept across rounds while the
//! window stays open.

use super::{App, MouseEvent};
use zeybros_gfx::{rgb, Canvas};
use zeybros_runtime::input::Key;

const CLIENT_W: i32 = 296;
const CLIENT_H: i32 = 330;
const BOARD_X: i32 = 28;
const BOARD_Y: i32 = 42;
const CELL: i32 = 80;

const BG: u32 = rgb(11, 20, 36);
const BOARD_BG: u32 = rgb(15, 27, 48);
const BORDER: u32 = rgb(30, 64, 100);
const GRID: u32 = rgb(38, 80, 126);
const TEXT: u32 = rgb(241, 245, 249);
const DIM: u32 = rgb(125, 145, 170);
const X_COLOR: u32 = rgb(56, 189, 248);
const O_COLOR: u32 = rgb(251, 191, 36);
const WIN: u32 = rgb(74, 222, 128);

pub struct TicTacToeApp {
    board: [u8; 9],
    outcome: u8, // 0 ongoing, 1 X wins, 2 O wins, 3 draw
    wins: u32,
    cpu_wins: u32,
    draws: u32,
}

impl TicTacToeApp {
    pub fn new() -> Self {
        TicTacToeApp {
            board: [0; 9],
            outcome: 0,
            wins: 0,
            cpu_wins: 0,
            draws: 0,
        }
    }

    fn restart(&mut self) {
        self.board = [0; 9];
        self.outcome = 0;
    }

    fn play_cell(&mut self, idx: usize) -> bool {
        if self.outcome != 0 || idx >= 9 || self.board[idx] != 0 {
            return false;
        }
        self.board[idx] = 1; // player X
        let mut o = outcome(&self.board);
        if o == 0 {
            self.ai_move();
            o = outcome(&self.board);
        }
        if o != 0 {
            self.outcome = o;
            match o {
                1 => self.wins += 1,
                2 => self.cpu_wins += 1,
                _ => self.draws += 1,
            }
        }
        true
    }

    fn ai_move(&mut self) {
        let mut best_score = -1000;
        let mut best_idx: Option<usize> = None;
        for i in 0..9 {
            if self.board[i] != 0 {
                continue;
            }
            self.board[i] = 2;
            let score = minimax(&mut self.board, 1);
            self.board[i] = 0;
            if score > best_score {
                best_score = score;
                best_idx = Some(i);
            }
        }
        if let Some(i) = best_idx {
            self.board[i] = 2;
        }
    }
}

fn outcome(b: &[u8; 9]) -> u8 {
    const LINES: [[usize; 3]; 8] = [
        [0, 1, 2],
        [3, 4, 5],
        [6, 7, 8],
        [0, 3, 6],
        [1, 4, 7],
        [2, 5, 8],
        [0, 4, 8],
        [2, 4, 6],
    ];
    for line in LINES {
        let a = b[line[0]];
        if a != 0 && a == b[line[1]] && a == b[line[2]] {
            return a;
        }
    }
    if b.iter().all(|&v| v != 0) {
        3
    } else {
        0
    }
}

/// Score from the CPU's (O) point of view.
fn minimax(b: &mut [u8; 9], player: u8) -> i32 {
    match outcome(b) {
        1 => return -10,
        2 => return 10,
        3 => return 0,
        _ => {}
    }
    let mut best = if player == 2 { -1000 } else { 1000 };
    for i in 0..9 {
        if b[i] != 0 {
            continue;
        }
        b[i] = player;
        let score = minimax(b, 3 - player);
        b[i] = 0;
        if player == 2 {
            if score > best {
                best = score;
            }
        } else if score < best {
            best = score;
        }
    }
    best
}

impl App for TicTacToeApp {
    fn default_size(&self) -> (i32, i32) {
        (CLIENT_W, CLIENT_H)
    }

    fn draw(&mut self, c: &mut Canvas, w: i32, _h: i32) {
        c.clear(BG);
        let cx = w / 2;
        match self.outcome {
            0 => {
                c.text_centered(cx, 12, "Your turn (X) - click a square", TEXT, 1);
            }
            1 => {
                c.text_centered(cx, 5, "YOU WIN!", WIN, 2);
            }
            2 => {
                c.text_centered(cx, 5, "CPU WINS", O_COLOR, 2);
            }
            _ => {
                c.text_centered(cx, 5, "DRAW", TEXT, 2);
            }
        }

        // Board frame and cells
        c.round_rect(BOARD_X - 5, BOARD_Y - 5, 250, 250, 10, BORDER);
        c.fill_rect(BOARD_X, BOARD_Y, 240, 240, BOARD_BG);
        for i in 1..3 {
            let gx = BOARD_X + i * CELL;
            let gy = BOARD_Y + i * CELL;
            c.fill_rect(gx - 1, BOARD_Y + 6, 3, 228, GRID);
            c.fill_rect(BOARD_X + 6, gy - 1, 228, 3, GRID);
        }

        for i in 0..9 {
            let mark = self.board[i];
            if mark == 0 {
                continue;
            }
            let ox = BOARD_X + (i as i32 % 3) * CELL;
            let oy = BOARD_Y + (i as i32 / 3) * CELL;
            let cx = ox + CELL / 2;
            let cy = oy + CELL / 2;
            if mark == 1 {
                c.line(cx - 21, cy - 21, cx + 21, cy + 21, 7, X_COLOR);
                c.line(cx + 21, cy - 21, cx - 21, cy + 21, 7, X_COLOR);
            } else {
                c.circle_outline(cx, cy, 24, 7, O_COLOR);
            }
        }

        let stats = alloc::format!(
            "You {}   CPU {}   Draws {}",
            self.wins,
            self.cpu_wins,
            self.draws
        );
        c.text_centered(cx, 292, &stats, DIM, 1);
        c.text_centered(cx, 310, "Click or 1-9 to play  |  R restarts", DIM, 1);
    }

    fn on_key(&mut self, key: Key) -> bool {
        match key {
            Key::Char(ch) if (b'1'..=b'9').contains(&ch) => {
                self.play_cell((ch - b'1') as usize)
            }
            Key::Char(b'r') | Key::Char(b'R') => {
                self.restart();
                true
            }
            Key::Enter | Key::Char(b'\n') | Key::Char(b' ') => {
                if self.outcome != 0 {
                    self.restart();
                    true
                } else {
                    false
                }
            }
            _ => false,
        }
    }

    fn on_mouse(&mut self, ev: MouseEvent, x: i32, y: i32) -> bool {
        if ev != MouseEvent::Press || self.outcome != 0 {
            return false;
        }
        if x < BOARD_X || y < BOARD_Y || x >= BOARD_X + 240 || y >= BOARD_Y + 240 {
            return false;
        }
        let col = ((x - BOARD_X) / CELL) as usize;
        let row = ((y - BOARD_Y) / CELL) as usize;
        self.play_cell(row * 3 + col)
    }
}
