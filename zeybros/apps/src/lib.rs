//! Zeybros applications and games.
//!
//! Every app implements the small `App` trait below: the desktop window
//! manager owns the window frame, focus, dragging and input routing, and
//! calls the app to draw its client area, handle keys/mouse events and
//! advance timed behaviour. Apps draw through `zeybros_gfx::Canvas`, so
//! they automatically respect window clipping and damaged-region redraws.

#![no_std]

extern crate alloc;

pub mod about;
pub mod calculator;
pub mod files;
pub mod game2048;
pub mod notepad;
pub mod pong;
pub mod snake;
pub mod terminal;
pub mod tictactoe;

use alloc::boxed::Box;
use zeybros_gfx::Canvas;
use zeybros_runtime::input::{Key, KeyEvent};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AppId {
    Terminal,
    Files,
    Notepad,
    Calculator,
    About,
    Snake,
    Pong,
    TicTacToe,
    Game2048,
}

impl AppId {
    /// Order shown in the start menu and on the desktop.
    pub const ALL: [AppId; 9] = [
        AppId::Terminal,
        AppId::Files,
        AppId::Notepad,
        AppId::Calculator,
        AppId::About,
        AppId::Snake,
        AppId::Pong,
        AppId::TicTacToe,
        AppId::Game2048,
    ];

    pub fn title(self) -> &'static str {
        match self {
            AppId::Terminal => "Terminal",
            AppId::Files => "Files",
            AppId::Notepad => "Notepad",
            AppId::Calculator => "Calculator",
            AppId::About => "About",
            AppId::Snake => "Snake",
            AppId::Pong => "Pong",
            AppId::TicTacToe => "Tic-Tac-Toe",
            AppId::Game2048 => "2048",
        }
    }

    pub fn blurb(self) -> &'static str {
        match self {
            AppId::Terminal => "Run commands and .exe programs",
            AppId::Files => "Browse the ramfs filesystem",
            AppId::Notepad => "Edit and save notes.txt",
            AppId::Calculator => "Simple desktop calculator",
            AppId::About => "System information and credits",
            AppId::Snake => "Classic arcade snake (arrows/WASD)",
            AppId::Pong => "Paddle duel against the CPU",
            AppId::TicTacToe => "Beat the minimax CPU",
            AppId::Game2048 => "Slide and merge tiles to 2048",
        }
    }

    pub fn is_game(self) -> bool {
        matches!(
            self,
            AppId::Snake | AppId::Pong | AppId::TicTacToe | AppId::Game2048
        )
    }

    pub fn from_name(name: &str) -> Option<AppId> {
        let mut buf = [0u8; 32];
        let bytes = name.as_bytes();
        let n = bytes.len().min(buf.len());
        for i in 0..n {
            buf[i] = bytes[i].to_ascii_lowercase();
        }
        match &buf[..n] {
            b"terminal" | b"term" | b"console" | b"cmd" => Some(AppId::Terminal),
            b"files" | b"file" | b"filesystem" => Some(AppId::Files),
            b"notepad" | b"notes" | b"editor" => Some(AppId::Notepad),
            b"calculator" | b"calc" => Some(AppId::Calculator),
            b"about" | b"info" | b"sysinfo" => Some(AppId::About),
            b"snake" => Some(AppId::Snake),
            b"pong" => Some(AppId::Pong),
            b"tictactoe" | b"ttt" | b"tic-tac-toe" => Some(AppId::TicTacToe),
            b"2048" | b"game2048" => Some(AppId::Game2048),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum MouseEvent {
    Press,
    RightPress,
    Release,
    Move,
}

pub trait App {
    /// Preferred client-area size in pixels (window frame is added by
    /// the desktop).
    fn default_size(&self) -> (i32, i32);

    /// Dynamic window title. Returning `None` uses the app's static name.
    fn title(&self) -> Option<&str> {
        None
    }

    /// Advance timed behaviour (games, clocks, background jobs). Return
    /// true when the client area needs repainting.
    fn update(&mut self, now_ms: u64) -> bool {
        let _ = now_ms;
        false
    }

    /// Draw the client area. Coordinates passed to `Canvas` are relative
    /// to the client area; `w`/`h` are its full dimensions (not the
    /// current clip, which may be a smaller damaged region).
    fn draw(&mut self, c: &mut Canvas, w: i32, h: i32);

    fn on_key(&mut self, key: Key) -> bool {
        let _ = key;
        false
    }

    /// Key event including Ctrl/Alt/Shift and press/release state. Apps
    /// that only care about presses can keep using `on_key`.
    fn on_key_event(&mut self, ev: KeyEvent) -> bool {
        if ev.released {
            return false;
        }
        self.on_key(ev.key)
    }

    fn on_mouse(&mut self, ev: MouseEvent, x: i32, y: i32) -> bool {
        let _ = (ev, x, y);
        false
    }

    /// Mouse wheel notches at client coordinates `(x, y)`; positive is
    /// away from the user (scroll up).
    fn on_wheel(&mut self, delta: i32, x: i32, y: i32) -> bool {
        let _ = (delta, x, y);
        false
    }

    /// Client area was resized (launch, maximize/restore).
    fn on_resize(&mut self, w: i32, h: i32) {
        let _ = (w, h);
    }

    /// Polled by the desktop; returning true closes the window.
    fn wants_close(&mut self) -> bool {
        false
    }
}

pub fn create(id: AppId) -> Box<dyn App> {
    match id {
        AppId::Terminal => Box::new(terminal::TerminalApp::new()),
        AppId::Files => Box::new(files::FilesApp::new()),
        AppId::Notepad => Box::new(notepad::NotepadApp::new()),
        AppId::Calculator => Box::new(calculator::CalculatorApp::new()),
        AppId::About => Box::new(about::AboutApp::new()),
        AppId::Snake => Box::new(snake::SnakeApp::new()),
        AppId::Pong => Box::new(pong::PongApp::new()),
        AppId::TicTacToe => Box::new(tictactoe::TicTacToeApp::new()),
        AppId::Game2048 => Box::new(game2048::Game2048App::new()),
    }
}
