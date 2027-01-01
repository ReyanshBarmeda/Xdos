//! Desktop environment: wallpaper, desktop icons, top panel with start
//! menu and task buttons, draggable/closable windows and the main input
//! and repaint loop. Runs as a ring-3 process on the Xdos kernel and talks
//! to it only through `zeybros-runtime`.

use crate::cursor::draw_cursor;
use alloc::boxed::Box;
use alloc::vec::Vec;
use zeybros_abi::types::{
    DamageRect, InputEvent, BUTTON_LEFT, BUTTON_MIDDLE, BUTTON_RIGHT, INPUT_KEY,
    INPUT_POINTER_BUTTON, INPUT_POINTER_MOVE, INPUT_POINTER_WHEEL,
};
use zeybros_apps::{self as apps, App, AppId, MouseEvent};
use zeybros_gfx::{draw_logo, mix, rgb, Canvas, Rect, Surface};
use zeybros_runtime::display::Display;
use zeybros_runtime::println;
use zeybros_runtime::input::{self, Key, KeyEvent};
use zeybros_runtime::time;

const BORDER: i32 = 1;
const TITLE_H: i32 = 26;
const PANEL_H: i32 = 32;

const START_X: i32 = 4;
const START_W: i32 = 104;
const START_H: i32 = PANEL_H - 6;
const TASKBAR_START: i32 = 112;
const TASKBAR_BTN_W: i32 = 116;
const TASKBAR_BTN_H: i32 = 24;
const TASKBAR_GAP: i32 = 4;
const CLOCK_W: i32 = 104;

const MENU_W: i32 = 336;
const MENU_HEADER_H: i32 = 42;
const MENU_ROW_H: i32 = 36;
const GAMES_LABEL_H: i32 = 18;
const MENU_FOOTER_H: i32 = 22;
const APPS_COUNT: usize = 5;
const MENU_ITEMS: usize = AppId::ALL.len();
const MENU_H: i32 = MENU_HEADER_H
    + APPS_COUNT as i32 * MENU_ROW_H
    + GAMES_LABEL_H
    + (MENU_ITEMS - APPS_COUNT) as i32 * MENU_ROW_H
    + MENU_FOOTER_H;

const ICON_START_X: i32 = 18;
const ICON_START_Y: i32 = PANEL_H + 12;
const ICON_COLS: usize = 4;
const ICON_CELL_W: i32 = 96;
const ICON_CELL_H: i32 = 84;
const ICON_CELL_INNER_W: i32 = 88;
const ICON_CELL_INNER_H: i32 = 80;
const ICON_SIZE: i32 = 44;

const VERSION_LABEL: &str = "Zeybros 0.1.0";

#[derive(Clone, Copy, Default)]
struct MouseState {
    x: i32,
    y: i32,
    buttons: u8,
}

struct Window {
    id: u32,
    app_id: AppId,
    app: Box<dyn App>,
    x: i32,
    y: i32,
    cw: i32,
    ch: i32,
    minimized: bool,
    maximized: bool,
    /// Window position and size to restore when un-maximizing.
    restore: Option<(i32, i32, i32, i32)>,
}

impl Window {
    fn outer_w(&self) -> i32 {
        self.cw + 2 * BORDER
    }

    fn outer_h(&self) -> i32 {
        TITLE_H + self.ch + BORDER
    }

    fn outer_rect(&self) -> Rect {
        Rect::new(self.x, self.y, self.outer_w(), self.outer_h())
    }

    fn client_rect(&self) -> Rect {
        Rect::new(self.x + BORDER, self.y + TITLE_H, self.cw, self.ch)
    }

    fn title_rect(&self) -> Rect {
        Rect::new(self.x, self.y, self.outer_w(), TITLE_H)
    }

    fn min_rect(&self) -> Rect {
        Rect::new(self.x + self.outer_w() - 70, self.y + 4, 18, 18)
    }

    fn max_rect(&self) -> Rect {
        Rect::new(self.x + self.outer_w() - 48, self.y + 4, 18, 18)
    }

    fn close_rect(&self) -> Rect {
        Rect::new(self.x + self.outer_w() - 26, self.y + 4, 18, 18)
    }

    fn title(&self) -> &str {
        self.app.title().unwrap_or_else(|| self.app_id.title())
    }
}

#[derive(Clone, Copy)]
struct Drag {
    id: u32,
    off_x: i32,
    off_y: i32,
}

struct Desktop {
    windows: Vec<Window>,
    next_id: u32,
    focused: Option<u32>,
    menu_open: bool,
    dragging: Option<Drag>,
    mouse: MouseState,
    last_clock_sec: u64,
    last_title_click: Option<(u32, u64)>,
    dirty: bool,
}

fn clamp_pos(value: i32, lo: i32, hi: i32) -> i32 {
    if hi < lo {
        lo
    } else {
        value.clamp(lo, hi)
    }
}

fn icon_cell(index: usize) -> Rect {
    let col = (index % ICON_COLS) as i32;
    let row = (index / ICON_COLS) as i32;
    Rect::new(
        ICON_START_X + col * ICON_CELL_W,
        ICON_START_Y + row * ICON_CELL_H,
        ICON_CELL_INNER_W,
        ICON_CELL_INNER_H,
    )
}

fn icon_at(x: i32, y: i32) -> Option<AppId> {
    for (i, id) in AppId::ALL.iter().enumerate() {
        if icon_cell(i).contains(x, y) {
            return Some(*id);
        }
    }
    None
}

fn taskbar_button_rect(index: usize, fb_w: i32) -> Option<Rect> {
    let x = TASKBAR_START + index as i32 * (TASKBAR_BTN_W + TASKBAR_GAP);
    let clock_x = fb_w - CLOCK_W;
    if x + TASKBAR_BTN_W <= clock_x - 4 {
        Some(Rect::new(x, 4, TASKBAR_BTN_W, TASKBAR_BTN_H))
    } else {
        None
    }
}

fn menu_rect() -> Rect {
    Rect::new(4, PANEL_H + 4, MENU_W, MENU_H)
}

fn menu_item_rect(menu: Rect, index: usize) -> Rect {
    let offset = if index < APPS_COUNT {
        index as i32 * MENU_ROW_H
    } else {
        APPS_COUNT as i32 * MENU_ROW_H
            + GAMES_LABEL_H
            + (index - APPS_COUNT) as i32 * MENU_ROW_H
    };
    Rect::new(
        menu.x + 4,
        menu.y + MENU_HEADER_H + offset,
        menu.w - 8,
        MENU_ROW_H - 2,
    )
}

fn menu_item_at(menu: Rect, x: i32, y: i32) -> Option<usize> {
    for i in 0..MENU_ITEMS {
        if menu_item_rect(menu, i).contains(x, y) {
            return Some(i);
        }
    }
    None
}

/// Draw the colourful per-app icon badge.
fn app_icon(c: &Canvas, id: AppId, x: i32, y: i32, size: i32) {
    if id == AppId::About {
        draw_logo(c, x, y, size, rgb(125, 211, 252), rgb(12, 24, 44));
        return;
    }
    let (bg, glyph): (u32, &str) = match id {
        AppId::Terminal => (rgb(8, 145, 178), ">_"),
        AppId::Files => (rgb(202, 138, 4), "F"),
        AppId::Notepad => (rgb(37, 99, 235), "N"),
        AppId::Calculator => (rgb(13, 148, 136), "="),
        AppId::Snake => (rgb(22, 163, 74), "S"),
        AppId::Pong => (rgb(219, 39, 119), "P"),
        AppId::TicTacToe => (rgb(234, 88, 12), "X"),
        AppId::Game2048 => (rgb(124, 58, 237), "2"),
        AppId::About => unreachable!(),
    };
    let radius = (size / 5).max(2);
    c.round_rect(x, y, size, size, radius, bg);
    // Small brighter highlight strip along the top edge for depth.
    let hi = mix(bg, rgb(255, 255, 255), 46);
    c.fill_rect(x + radius, y + 1, (size - 2 * radius).max(0), 2, hi);
    let scale = if size >= 36 { 2 } else { 1 };
    let tw = glyph.len() as i32 * 8 * scale;
    let th = 16 * scale;
    let gx = x + (size - tw) / 2;
    let gy = y + (size - th) / 2;
    c.text(gx, gy, glyph, rgb(255, 255, 255), scale);
}

impl Desktop {
    fn new() -> Self {
        Desktop {
            windows: Vec::new(),
            next_id: 1,
            focused: None,
            menu_open: false,
            dragging: None,
            mouse: MouseState::default(),
            last_clock_sec: 0,
            last_title_click: None,
            dirty: true,
        }
    }

    fn focus_window(&mut self, id: u32) {
        if let Some(pos) = self.windows.iter().position(|w| w.id == id) {
            let win = self.windows.remove(pos);
            self.windows.push(win);
            self.focused = Some(id);
            self.dirty = true;
        }
    }

    fn close_window(&mut self, id: u32) {
        if let Some(pos) = self.windows.iter().position(|w| w.id == id) {
            self.windows.remove(pos);
        }
        if self.dragging.map(|d| d.id) == Some(id) {
            self.dragging = None;
        }
        if self.focused == Some(id) {
            self.focused = self
                .windows
                .iter()
                .rev()
                .find(|w| !w.minimized)
                .map(|w| w.id);
        }
        self.dirty = true;
    }

    fn launch(&mut self, id: AppId, fw: i32, fh: i32) {
        self.menu_open = false;
        self.dirty = true;
        if let Some(pos) = self.windows.iter().position(|w| w.app_id == id) {
            if let Some(w) = self.windows.get_mut(pos) {
                w.minimized = false;
            }
            let wid = self.windows[pos].id;
            self.focus_window(wid);
            return;
        }

        let mut app = apps::create(id);
        let (req_cw, req_ch) = app.default_size();
        let max_cw = (fw - 8 - 2 * BORDER).max(160);
        let max_ch = (fh - PANEL_H - 8 - TITLE_H - BORDER).max(120);
        let cw = req_cw.min(max_cw);
        let ch = req_ch.min(max_ch);
        app.on_resize(cw, ch);
        let ow = cw + 2 * BORDER;
        let oh = TITLE_H + ch + BORDER;
        let slot = self.windows.len() as i32 % 5;
        let step = slot * 24;
        let base_x = (fw - ow) / 2 - 48 + step;
        let base_y = PANEL_H + ((fh - PANEL_H) - oh) / 2 - 24 + step;
        let x = clamp_pos(base_x, 4, (fw - ow - 4).max(4));
        let y = clamp_pos(base_y, PANEL_H + 4, (fh - oh - 4).max(PANEL_H + 4));
        let wid = self.next_id;
        self.next_id += 1;
        self.windows.push(Window {
            id: wid,
            app_id: id,
            app,
            x,
            y,
            cw,
            ch,
            minimized: false,
            maximized: false,
            restore: None,
        });
        self.focused = Some(wid);
    }

    fn toggle_maximize(&mut self, id: u32, fw: i32, fh: i32) {
        if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
            if w.maximized {
                if let Some((x, y, cw, ch)) = w.restore.take() {
                    w.x = x;
                    w.y = y;
                    w.cw = cw;
                    w.ch = ch;
                }
                w.maximized = false;
            } else {
                w.restore = Some((w.x, w.y, w.cw, w.ch));
                w.x = 0;
                w.y = PANEL_H;
                w.cw = (fw - 2 * BORDER).max(160);
                w.ch = (fh - PANEL_H - TITLE_H - BORDER).max(120);
                w.maximized = true;
            }
            let (cw, ch) = (w.cw, w.ch);
            w.app.on_resize(cw, ch);
            self.dirty = true;
        }
    }

    fn window_under(&self, mx: i32, my: i32) -> Option<u32> {
        self.windows
            .iter()
            .rev()
            .find(|w| !w.minimized && w.outer_rect().contains(mx, my))
            .map(|w| w.id)
    }

    /// Deliver a right-click to the topmost window under the cursor.
    fn handle_right_press(&mut self, mx: i32, my: i32) {
        let Some(id) = self.window_under(mx, my) else {
            return;
        };
        self.focus_window(id);
        let redraw = match self.windows.iter_mut().find(|w| w.id == id) {
            Some(w) => {
                let cr = w.client_rect();
                if cr.contains(mx, my) {
                    w.app
                        .on_mouse(MouseEvent::RightPress, mx - cr.x, my - cr.y)
                } else {
                    false
                }
            }
            None => false,
        };
        if redraw {
            self.dirty = true;
        }
    }

    /// Route a wheel event to the topmost window under the cursor (or the
    /// focused window if the cursor is over the desktop/panel).
    fn handle_wheel(&mut self, delta: i32, mx: i32, my: i32) {
        let target = self.window_under(mx, my).or(self.focused);
        let Some(id) = target else {
            return;
        };
        let redraw = match self.windows.iter_mut().find(|w| w.id == id && !w.minimized) {
            Some(w) => {
                let cr = w.client_rect();
                w.app.on_wheel(delta, mx - cr.x, my - cr.y)
            }
            None => false,
        };
        if redraw {
            self.dirty = true;
        }
    }

    fn panel_press(&mut self, mx: i32, my: i32, fb_w: i32) {
        let start = Rect::new(START_X, 3, START_W, START_H);
        if start.contains(mx, my) {
            self.menu_open = !self.menu_open;
            self.dirty = true;
            return;
        }
        for i in 0..self.windows.len() {
            if let Some(r) = taskbar_button_rect(i, fb_w) {
                if r.contains(mx, my) {
                    let id = self.windows[i].id;
                    if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
                        w.minimized = false;
                    }
                    self.menu_open = false;
                    self.focus_window(id);
                    return;
                }
            }
        }
        if self.menu_open {
            self.menu_open = false;
            self.dirty = true;
        }
    }

    fn handle_press(&mut self, mx: i32, my: i32, fw: i32, fh: i32) {
        if my < PANEL_H {
            self.panel_press(mx, my, fw);
            return;
        }

        if self.menu_open {
            let menu = menu_rect();
            if menu.contains(mx, my) {
                if let Some(i) = menu_item_at(menu, mx, my) {
                    self.launch(AppId::ALL[i], fw, fh);
                }
                return;
            }
            self.menu_open = false;
            self.dirty = true;
        }

        // Topmost window under the cursor.
        let hit = self
            .windows
            .iter()
            .rev()
            .find(|w| !w.minimized && w.outer_rect().contains(mx, my))
            .map(|w| w.id);
        if let Some(id) = hit {
            self.focus_window(id);

            enum Act {
                Close,
                Minimize,
                Maximize,
                ToggleMaximize,
                Drag(i32, i32),
                Client(i32, i32),
                Frame,
            }
            let now = time::uptime_ms();
            let act = {
                let w = self.windows.iter().find(|w| w.id == id).unwrap();
                if w.close_rect().contains(mx, my) {
                    Act::Close
                } else if w.max_rect().contains(mx, my) {
                    Act::Maximize
                } else if w.min_rect().contains(mx, my) {
                    Act::Minimize
                } else if w.title_rect().contains(mx, my) {
                    let double = matches!(self.last_title_click, Some((last_id, t))
                        if last_id == id && now.saturating_sub(t) <= 450);
                    if double {
                        self.last_title_click = None;
                        Act::ToggleMaximize
                    } else {
                        self.last_title_click = Some((id, now));
                        if w.maximized {
                            Act::Frame
                        } else {
                            Act::Drag(mx - w.x, my - w.y)
                        }
                    }
                } else {
                    let cr = w.client_rect();
                    if cr.contains(mx, my) {
                        Act::Client(mx - cr.x, my - cr.y)
                    } else {
                        Act::Frame
                    }
                }
            };

            match act {
                Act::Close => self.close_window(id),
                Act::Minimize => {
                    if let Some(w) = self.windows.iter_mut().find(|w| w.id == id) {
                        w.minimized = true;
                    }
                    self.focused = self
                        .windows
                        .iter()
                        .rev()
                        .find(|w| !w.minimized)
                        .map(|w| w.id);
                    self.dirty = true;
                }
                Act::Maximize | Act::ToggleMaximize => self.toggle_maximize(id, fw, fh),
                Act::Drag(off_x, off_y) => {
                    self.dragging = Some(Drag { id, off_x, off_y });
                }
                Act::Client(cx, cy) => {
                    let redraw = match self.windows.iter_mut().find(|w| w.id == id) {
                        Some(w) => w.app.on_mouse(MouseEvent::Press, cx, cy),
                        None => false,
                    };
                    if redraw {
                        self.dirty = true;
                    }
                }
                Act::Frame => {}
            }
            return;
        }

        if let Some(id) = icon_at(mx, my) {
            self.launch(id, fw, fh);
        }
    }

    fn handle_release(&mut self, mx: i32, my: i32) {
        if self.dragging.take().is_some() {
            self.dirty = true;
        }
        let Some(fid) = self.focused else { return };
        let redraw = match self.windows.iter_mut().find(|w| w.id == fid && !w.minimized) {
            Some(w) => {
                let cr = w.client_rect();
                w.app
                    .on_mouse(MouseEvent::Release, mx - cr.x, my - cr.y)
            }
            None => false,
        };
        if redraw {
            self.dirty = true;
        }
    }

    fn pointer_moved(&mut self, fw: i32, fh: i32) {
        self.dirty = true;
        if let Some(drag) = self.dragging {
            if let Some(w) = self.windows.iter_mut().find(|w| w.id == drag.id && !w.maximized) {
                let max_x = (fw - w.outer_w()).max(0);
                let max_y = (fh - TITLE_H).max(PANEL_H);
                w.x = (self.mouse.x - drag.off_x).clamp(0, max_x);
                w.y = (self.mouse.y - drag.off_y).clamp(PANEL_H, max_y);
            }
            return;
        }
        if let Some(fid) = self.focused {
            let hover_client = self
                .windows
                .iter()
                .find(|w| w.id == fid && !w.minimized)
                .map(|w| w.client_rect());
            if let Some(cr) = hover_client {
                if cr.contains(self.mouse.x, self.mouse.y) {
                    let mx = self.mouse.x - cr.x;
                    let my = self.mouse.y - cr.y;
                    let redraw = match self.windows.iter_mut().find(|w| w.id == fid && !w.minimized)
                    {
                        Some(w) => w.app.on_mouse(MouseEvent::Move, mx, my),
                        None => false,
                    };
                    if redraw {
                        self.dirty = true;
                    }
                }
            }
        }
    }

    /// Apply one input event from the kernel queue.
    fn handle_event(&mut self, ev: &InputEvent, fw: i32, fh: i32) {
        match ev.kind {
            INPUT_POINTER_MOVE => {
                let x = ev.x.clamp(0, fw - 1);
                let y = ev.y.clamp(0, fh - 1);
                if x != self.mouse.x || y != self.mouse.y {
                    self.mouse.x = x;
                    self.mouse.y = y;
                    self.pointer_moved(fw, fh);
                }
            }
            INPUT_POINTER_BUTTON => {
                let bit = match ev.code {
                    BUTTON_LEFT => 1u8,
                    BUTTON_RIGHT => 2u8,
                    BUTTON_MIDDLE => 4u8,
                    _ => 0,
                };
                if bit == 0 {
                    return;
                }
                let press = ev.value != 0;
                let was_down = self.mouse.buttons & bit != 0;
                if press {
                    self.mouse.buttons |= bit;
                } else {
                    self.mouse.buttons &= !bit;
                }
                let x = ev.x.clamp(0, fw - 1);
                let y = ev.y.clamp(0, fh - 1);
                self.mouse.x = x;
                self.mouse.y = y;
                if bit == 1 {
                    if press && !was_down {
                        self.handle_press(x, y, fw, fh);
                        self.dirty = true;
                    } else if !press && was_down {
                        self.handle_release(x, y);
                        self.dirty = true;
                    }
                } else if bit == 2 && press && !was_down {
                    self.handle_right_press(x, y);
                    self.dirty = true;
                }
            }
            INPUT_POINTER_WHEEL => {
                if ev.value != 0 {
                    self.handle_wheel(ev.value, self.mouse.x, self.mouse.y);
                }
            }
            INPUT_KEY => {
                let Some(key_ev) = KeyEvent::from_input(ev) else {
                    return;
                };
                if self.menu_open && key_ev.key == Key::Escape && !key_ev.released {
                    self.menu_open = false;
                    self.dirty = true;
                    return;
                }
                if let Some(fid) = self.focused {
                    let redraw = match self.windows.iter_mut().find(|w| w.id == fid && !w.minimized)
                    {
                        Some(w) => w.app.on_key_event(key_ev),
                        None => false,
                    };
                    if redraw {
                        self.dirty = true;
                    }
                }
            }
            _ => {}
        }
    }

    fn draw(&mut self, surface: &Surface) {
        let w = surface.width();
        let h = surface.height();
        let mouse = self.mouse;
        let screen = Rect::new(0, 0, w, h);
        let c = Canvas::root(surface, screen);

        draw_wallpaper(&c, w, h);
        draw_desktop_icons(&c, mouse.x, mouse.y);

        let focused = self.focused;
        for win in &mut self.windows {
            if !win.minimized {
                draw_window(&c, surface, win, focused == Some(win.id), mouse.x, mouse.y);
            }
        }

        draw_panel(&c, self, w, mouse);
        if self.menu_open {
            draw_start_menu(&c, mouse.x, mouse.y);
        }

        draw_cursor(&c, mouse.x, mouse.y);
    }
}

fn draw_wallpaper(c: &Canvas, w: i32, h: i32) {
    let top = rgb(7, 12, 25);
    let bottom = rgb(13, 29, 52);
    c.vgradient(0, 0, w, h, top, bottom);

    // Large subtle rings in the lower-right corner.
    let base_at = |y: i32| -> u32 {
        let t = (y.clamp(0, h) as u32 * 256) / h.max(1) as u32;
        mix(top, bottom, t.min(256))
    };
    let ring_y = h - 90;
    let ring_base = base_at(ring_y);
    c.circle_outline(w - 120, ring_y, 260, 3, mix(ring_base, rgb(56, 189, 248), 42));
    c.circle_outline(w - 120, ring_y, 208, 2, mix(ring_base, rgb(56, 189, 248), 26));
    c.circle_outline(w - 120, ring_y, 160, 1, mix(ring_base, rgb(56, 189, 248), 20));

    // Faint rings top-left, behind the desktop icons.
    let tl_base = base_at(PANEL_H + 80);
    c.circle_outline(70, PANEL_H + 80, 170, 2, mix(tl_base, rgb(56, 189, 248), 22));
    c.circle_outline(70, PANEL_H + 80, 120, 1, mix(tl_base, rgb(56, 189, 248), 18));

    // Watermark logo on the open right side of the desktop.
    let logo_size = (150.min(h / 3)).max(80);
    let wx = w - logo_size - 84;
    let wy = PANEL_H + (h - PANEL_H - logo_size) / 2 - 16;
    let base = base_at(wy + logo_size / 2);
    draw_logo(
        c,
        wx,
        wy,
        logo_size,
        mix(base, rgb(56, 189, 248), 78),
        mix(base, rgb(8, 16, 32), 96),
    );
    let label_col = mix(base, rgb(148, 163, 184), 124);
    c.text_centered(wx + logo_size / 2, wy + logo_size + 14, VERSION_LABEL, label_col, 2);
    c.text_centered(
        wx + logo_size / 2,
        wy + logo_size + 48,
        "Xdos kernel | ring 3",
        mix(base, rgb(100, 116, 139), 96),
        1,
    );
}

fn draw_desktop_icons(c: &Canvas, mx: i32, my: i32) {
    for (i, id) in AppId::ALL.iter().enumerate() {
        let cell = icon_cell(i);
        if cell.contains(mx, my) {
            c.round_rect(cell.x, cell.y, cell.w, cell.h, 8, rgb(17, 36, 64));
        }
        let ix = cell.x + (cell.w - ICON_SIZE) / 2;
        let iy = cell.y + 3;
        app_icon(c, *id, ix, iy, ICON_SIZE);
        let label = id.title();
        let tw = c.text_width(label, 1);
        let lx = cell.x + (cell.w - tw) / 2;
        let _ = c.text(lx + 1, cell.y + 53, label, rgb(4, 8, 16), 1);
        c.text(lx, cell.y + 52, label, rgb(226, 232, 240), 1);
    }
}

/// Draw the visible strips of the 4px-right / 5px-bottom drop shadow.
/// The opaque window or menu frame covers the rest of the offset shadow
/// rectangle, so skipping the covered area removes most of the overdraw.
fn draw_shadow(c: &Canvas, x: i32, y: i32, w: i32, h: i32) {
    let shadow = rgb(4, 8, 16);
    c.fill_rect(x + w, y + 5, 4, h, shadow);
    c.fill_rect(x + 4, y + h, w, 5, shadow);
}

fn draw_window(c: &Canvas, surface: &Surface, w: &mut Window, active: bool, mx: i32, my: i32) {
    let ow = w.outer_w();
    let oh = w.outer_h();

    // Drop shadow (only the strips not covered by the opaque frame).
    draw_shadow(c, w.x, w.y, ow, oh);

    // Frame and title bar.
    let border = if active { rgb(56, 189, 248) } else { rgb(51, 65, 85) };
    c.fill_rect(w.x, w.y, ow, oh, border);
    let (top, bot) = if active {
        (rgb(30, 64, 110), rgb(18, 40, 72))
    } else {
        (rgb(27, 41, 66), rgb(18, 29, 49))
    };
    c.vgradient(w.x + 1, w.y + 1, ow - 2, TITLE_H - 1, top, bot);

    app_icon(c, w.app_id, w.x + 7, w.y + 5, 16);
    let title = alloc::string::String::from(w.title());
    let max_chars = ((ow - 2 - 30 - 74) / 8).max(1) as usize;
    let shown = if title.len() > max_chars {
        &title[..max_chars]
    } else {
        title.as_str()
    };
    let text_col = if active { rgb(248, 250, 252) } else { rgb(148, 163, 184) };
    c.text(w.x + 29, w.y + 5, shown, text_col, 1);

    // Minimize button (-)
    let mr = w.min_rect();
    let min_bg = if mr.contains(mx, my) {
        rgb(71, 85, 105)
    } else {
        rgb(51, 65, 85)
    };
    c.round_rect(mr.x, mr.y, mr.w, mr.h, 4, min_bg);
    c.fill_rect(mr.x + 4, mr.y + mr.h / 2 - 1, mr.w - 8, 2, rgb(226, 232, 240));

    // Maximize / Restore button
    let xr = w.max_rect();
    let max_bg = if xr.contains(mx, my) {
        rgb(71, 85, 105)
    } else {
        rgb(51, 65, 85)
    };
    c.round_rect(xr.x, xr.y, xr.w, xr.h, 4, max_bg);
    if w.maximized {
        // Restore: two overlapping squares.
        c.rect_outline(xr.x + 4, xr.y + 7, 8, 7, 1, rgb(226, 232, 240));
        c.fill_rect(xr.x + 7, xr.y + 5, 7, 2, max_bg);
        c.fill_rect(xr.x + 12, xr.y + 6, 2, 6, rgb(226, 232, 240));
        c.fill_rect(xr.x + 7, xr.y + 4, 7, 1, rgb(226, 232, 240));
    } else {
        c.rect_outline(xr.x + 4, xr.y + 4, 10, 10, 1, rgb(226, 232, 240));
        c.fill_rect(xr.x + 5, xr.y + 4, 9, 1, rgb(226, 232, 240));
    }

    // Close button (X)
    let cr = w.close_rect();
    let close_bg = if cr.contains(mx, my) {
        rgb(239, 68, 68)
    } else {
        rgb(190, 48, 60)
    };
    c.round_rect(cr.x, cr.y, cr.w, cr.h, 4, close_bg);
    c.line(cr.x + 5, cr.y + 5, cr.x + cr.w - 6, cr.y + cr.h - 6, 2, rgb(255, 255, 255));
    c.line(cr.x + cr.w - 6, cr.y + 5, cr.x + 5, cr.y + cr.h - 6, 2, rgb(255, 255, 255));

    // Client area.
    let rect = w.client_rect();
    let screen = Rect::new(0, 0, surface.width(), surface.height());
    let mut cc = Canvas::new(surface, rect.x, rect.y, w.cw, w.ch, screen);
    w.app.draw(&mut cc, w.cw, w.ch);
}

fn draw_panel(c: &Canvas, d: &Desktop, w: i32, mouse: MouseState) {
    c.vgradient(0, 0, w, PANEL_H, rgb(9, 17, 32), rgb(13, 25, 46));
    c.hline(0, PANEL_H - 1, w, rgb(30, 58, 95));

    // Start button.
    let start = Rect::new(START_X, 3, START_W, START_H);
    let open = d.menu_open;
    let hover = start.contains(mouse.x, mouse.y);
    let btn_bg = if open {
        rgb(8, 145, 178)
    } else if hover {
        rgb(28, 54, 94)
    } else {
        rgb(21, 41, 72)
    };
    c.round_rect(start.x, start.y, start.w, start.h, 6, btn_bg);
    c.round_rect_outline(
        start.x,
        start.y,
        start.w,
        start.h,
        6,
        1,
        if open { rgb(125, 211, 252) } else { rgb(42, 73, 118) },
        btn_bg,
    );
    draw_logo(c, start.x + 7, start.y + 3, 18, rgb(125, 211, 252), rgb(12, 27, 48));
    c.text(start.x + 31, start.y + 4, "Zeybros", rgb(240, 246, 255), 1);

    // Task buttons.
    for (i, win) in d.windows.iter().enumerate() {
        let Some(r) = taskbar_button_rect(i, w) else { break };
        let active = d.focused == Some(win.id) && !win.minimized;
        let bg = if active {
            rgb(24, 58, 98)
        } else if r.contains(mouse.x, mouse.y) {
            rgb(20, 38, 66)
        } else {
            rgb(15, 28, 50)
        };
        c.round_rect(r.x, r.y, r.w, r.h, 5, bg);
        if active {
            c.round_rect_outline(r.x, r.y, r.w, r.h, 5, 1, rgb(56, 189, 248), bg);
        }
        let dot = if win.minimized {
            rgb(148, 163, 184)
        } else if active {
            rgb(56, 189, 248)
        } else {
            rgb(100, 116, 139)
        };
        c.circle_fill(r.x + 11, r.y + r.h / 2, 3, dot);
        let title = alloc::string::String::from(win.title());
        let max_chars = ((r.w - 30) / 8).max(1) as usize;
        let shown = if title.len() > max_chars {
            &title[..max_chars]
        } else {
            title.as_str()
        };
        let text_col = if active {
            rgb(240, 246, 255)
        } else {
            rgb(148, 163, 184)
        };
        c.text(r.x + 20, r.y + 4, shown, text_col, 1);
    }

    // Wall-clock from the kernel RTC, 24-hour HH:MM.
    let clock = time::hhmm();
    let cw = c.text_width(&clock, 1);
    c.text(w - cw - 12, 8, &clock, rgb(203, 213, 225), 1);
}

fn draw_start_menu(c: &Canvas, mx: i32, my: i32) {
    let menu = menu_rect();

    // Shadow and frame.
    draw_shadow(c, menu.x, menu.y, menu.w, menu.h);
    c.fill_rect(menu.x, menu.y, menu.w, menu.h, rgb(51, 65, 85));
    c.fill_rect(menu.x + 1, menu.y + 1, menu.w - 2, menu.h - 2, rgb(10, 19, 35));

    // Header.
    let hx = menu.x + 12;
    let hy = menu.y + 8;
    draw_logo(c, hx, hy, 26, rgb(56, 189, 248), rgb(12, 27, 48));
    c.text(hx + 34, menu.y + 7, VERSION_LABEL, rgb(240, 246, 255), 1);
    c.text(hx + 34, menu.y + 23, "Applications & Games", rgb(125, 145, 170), 1);
    c.hline(menu.x + 1, menu.y + MENU_HEADER_H - 1, menu.w - 2, rgb(30, 52, 84));

    // Application and game rows.
    let games_y = menu.y + MENU_HEADER_H + APPS_COUNT as i32 * MENU_ROW_H;
    for i in 0..MENU_ITEMS {
        let row = menu_item_rect(menu, i);
        let hover = row.contains(mx, my);
        if hover {
            c.round_rect(row.x, row.y, row.w, row.h, 5, rgb(21, 48, 84));
        }
        let id = AppId::ALL[i];
        app_icon(c, id, row.x + 8, row.y + 6, 22);
        let title_col = if hover { rgb(248, 250, 252) } else { rgb(226, 232, 240) };
        c.text(row.x + 40, row.y + 2, id.title(), title_col, 1);
        let blurb_col = if hover { rgb(186, 210, 235) } else { rgb(125, 145, 170) };
        c.text(row.x + 40, row.y + 18, id.blurb(), blurb_col, 1);
    }

    // "GAMES" section label with a rule.
    c.text(menu.x + 16, games_y + 1, "GAMES", rgb(56, 189, 248), 1);
    c.hline(
        menu.x + 16 + 48,
        games_y + 8,
        menu.w - 32 - 56,
        rgb(30, 52, 84),
    );

    // Footer.
    let fy = menu.y + menu.h - MENU_FOOTER_H;
    c.hline(menu.x + 1, fy, menu.w - 2, rgb(30, 52, 84));
    c.text_centered(
        menu.x + menu.w / 2,
        fy + 3,
        "Click an app or game to launch",
        rgb(125, 145, 170),
        1,
    );
}

/// Desktop main loop. Never returns.
pub fn run() -> ! {
    let display = match Display::open() {
        Ok(d) => d,
        Err(code) => {
            println!("zeybros-desktop: no usable display (error {})", code);
            zeybros_runtime::sys::exit(1);
        }
    };
    let fw = display.width();
    let fh = display.height();
    let stride = display.stride();
    // SAFETY: the kernel mapped the display backbuffer for this process for
    // its whole lifetime, covering `stride * height` pixels.
    let surface = unsafe { Surface::from_raw(display.base(), fw, fh, stride) };

    println!(
        "zeybros-desktop: display {}x{} stride {} ({})",
        fw,
        fh,
        stride,
        zeybros_runtime::build::stamp()
    );

    let mut d = Desktop::new();
    d.mouse.x = fw / 2;
    d.mouse.y = fh / 2;
    d.dirty = true;

    let mut events = [InputEvent::default(); 32];
    let mut last_update_ms: u64 = 0;

    loop {
        let n = input::read(&mut events, true);
        let count = if n > 0 { n as usize } else { 0 };
        for ev in &events[..count] {
            d.handle_event(ev, fw, fh);
        }

        // Apps that asked to close (e.g. Terminal `exit`) are removed here.
        let closing: Vec<u32> = d
            .windows
            .iter_mut()
            .filter_map(|w| if w.app.wants_close() { Some(w.id) } else { None })
            .collect();
        for id in closing {
            d.close_window(id);
        }

        let now = time::uptime_ms();
        let clock_sec = now / 1000;
        let mut clock_dirty = false;
        if clock_sec != d.last_clock_sec {
            d.last_clock_sec = clock_sec;
            // The clock lives in the top panel, which no window or start-menu
            // row can cover, so a clock tick only needs to repaint the panel
            // instead of the whole desktop.
            clock_dirty = true;
        }
        if now >= last_update_ms + 30 {
            last_update_ms = now;
            for w in d.windows.iter_mut() {
                if !w.minimized && w.app.update(now) {
                    d.dirty = true;
                }
            }
            let closing: Vec<u32> = d
                .windows
                .iter_mut()
                .filter_map(|w| if w.app.wants_close() { Some(w.id) } else { None })
                .collect();
            for id in closing {
                d.close_window(id);
            }
        }

        if d.dirty {
            d.draw(&surface);
            display.present_all();
            d.dirty = false;
        } else if clock_dirty {
            let region = Rect::new(0, 0, fw, PANEL_H);
            let c = Canvas::root(&surface, region);
            draw_panel(&c, &d, fw, d.mouse);
            if d.mouse.y < PANEL_H {
                draw_cursor(&c, d.mouse.x, d.mouse.y);
            }
            let damage = [DamageRect {
                x: 0,
                y: 0,
                width: fw,
                height: PANEL_H,
            }];
            display.present(&damage);
        }

        if count == 0 {
            time::sleep_ms(8);
        }
    }
}
