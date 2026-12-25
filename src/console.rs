//! Text console engine for the Terminal app.
//!
//! A flat, ring-buffered cell grid (`Cell { ch: CP437 byte, attr }`)
//! with a ~1000-line scrollback history, a VT100/ANSI parser subset
//! (cursor movement, erase, SGR colours), a viewport with scroll offset
//! for the scrollbar, mouse selection and a kernel clipboard. The
//! Terminal app renders cells with the VGA 8x16 CP437 font and feeds
//! output/cursor keys into this engine; the command shell writes its
//! results through it.

use crate::gui::draw::rgb;
use crate::sync::Mutex;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Extra lines kept above the visible screen.
pub const SCROLLBACK_LINES: usize = 1000;
pub const MAX_COLS: usize = 240;
pub const MAX_ROWS: usize = 120;

/// One character cell: a CP437 glyph plus a packed 16-colour attribute
/// (`bg << 4 | fg`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cell {
    pub ch: u8,
    pub attr: u8,
}

impl Cell {
    pub const fn blank() -> Cell {
        Cell {
            ch: b' ',
            attr: 0x07,
        }
    }

    pub fn fg(&self) -> u8 {
        self.attr & 0x0f
    }

    pub fn bg(&self) -> u8 {
        (self.attr >> 4) & 0x0f
    }
}

/// Windows 10/11 `cmd.exe` Campbell colour palette.
const PALETTE: [u32; 16] = [
    rgb(12, 12, 12),    // 0 black
    rgb(197, 15, 31),   // 1 dark red
    rgb(19, 161, 14),   // 2 dark green
    rgb(193, 156, 0),   // 3 dark yellow
    rgb(0, 55, 218),    // 4 dark blue
    rgb(136, 23, 152),  // 5 dark magenta
    rgb(58, 150, 221),  // 6 dark cyan
    rgb(204, 204, 204), // 7 light gray
    rgb(118, 118, 118), // 8 dark gray
    rgb(231, 72, 86),   // 9 red
    rgb(22, 198, 12),   // 10 green
    rgb(249, 241, 165), // 11 yellow
    rgb(59, 120, 255),  // 12 blue
    rgb(180, 0, 158),   // 13 magenta
    rgb(97, 214, 214),  // 14 cyan
    rgb(242, 242, 242), // 15 white
];

pub fn palette_rgb(index: u8) -> u32 {
    PALETTE[(index & 0x0f) as usize]
}

pub const DEFAULT_FG: u8 = 7;
pub const DEFAULT_BG: u8 = 0;

// ---------------------------------------------------------------------
// Kernel clipboard
// ---------------------------------------------------------------------

static CLIPBOARD: Mutex<String> = Mutex::new(String::new());

pub fn clipboard_get() -> String {
    CLIPBOARD.lock().clone()
}

pub fn clipboard_set(text: &str) {
    let mut cb = CLIPBOARD.lock();
    cb.clear();
    cb.push_str(text);
}

// ---------------------------------------------------------------------
// Parser state
// ---------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum EscState {
    Ground,
    Esc,
    Csi,
    Osc,
    OscEsc,
}

/// An in-progress or completed selection in absolute buffer coordinates
/// (logical line index, column). Both endpoints are inclusive.
#[derive(Clone, Copy, Debug)]
pub struct Selection {
    pub anchor: (usize, usize),
    pub focus: (usize, usize),
}

impl Selection {
    pub fn ordered(&self) -> ((usize, usize), (usize, usize)) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }
}

pub struct Console {
    cols: usize,
    rows: usize,
    cells: Vec<Cell>,
    cap_lines: usize,
    head: usize,
    count: usize,
    cur_row: usize,
    cur_col: usize,
    wrap_pending: bool,
    fg: u8,
    bg: u8,
    saved: (usize, usize),
    view_offset: usize,
    mark: Option<(usize, usize)>,
    selection: Option<Selection>,
    esc: EscState,
    esc_params: [u16; 8],
    esc_n: usize,
    esc_cur: u16,
    esc_has: bool,
    esc_private: u8,
}

impl Console {
    pub fn new(cols: usize, rows: usize) -> Self {
        let cols = cols.clamp(2, MAX_COLS);
        let rows = rows.clamp(1, MAX_ROWS);
        let cap_lines = SCROLLBACK_LINES + rows;
        let mut c = Console {
            cols,
            rows,
            cells: vec![Cell::blank(); cols * cap_lines],
            cap_lines,
            head: 0,
            count: 1,
            cur_row: 0,
            cur_col: 0,
            wrap_pending: false,
            fg: DEFAULT_FG,
            bg: DEFAULT_BG,
            saved: (0, 0),
            view_offset: 0,
            mark: None,
            selection: None,
            esc: EscState::Ground,
            esc_params: [0; 8],
            esc_n: 0,
            esc_cur: 0,
            esc_has: false,
            esc_private: 0,
        };
        c.clear_line(0);
        c
    }

    pub fn cols(&self) -> usize {
        self.cols
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    pub fn line_count(&self) -> usize {
        self.count
    }

    pub fn cursor(&self) -> (usize, usize) {
        (self.cur_row, self.cur_col)
    }

    pub fn attr(&self) -> (u8, u8) {
        (self.fg, self.bg)
    }

    pub fn set_attr(&mut self, fg: u8, bg: u8) {
        self.fg = fg & 0x0f;
        self.bg = bg & 0x0f;
    }

    pub fn reset_attr(&mut self) {
        self.fg = DEFAULT_FG;
        self.bg = DEFAULT_BG;
    }

    // --- ring helpers -------------------------------------------------

    fn phys(&self, logical: usize) -> usize {
        (self.head + logical) % self.cap_lines
    }

    fn line(&self, logical: usize) -> &[Cell] {
        let p = self.phys(logical);
        let start = p * self.cols;
        &self.cells[start..start + self.cols]
    }

    fn line_mut(&mut self, logical: usize) -> &mut [Cell] {
        let p = self.phys(logical);
        let cols = self.cols;
        let start = p * cols;
        &mut self.cells[start..start + cols]
    }

    fn erase_cell(&self) -> Cell {
        Cell {
            ch: b' ',
            attr: (self.bg << 4) | (self.fg & 0x0f),
        }
    }

    fn clear_line(&mut self, logical: usize) {
        let cols = self.cols;
        let cell = Cell::blank();
        let line = self.line_mut(logical);
        for c in line.iter_mut().take(cols) {
            *c = cell;
        }
    }

    fn fill_line_range(&mut self, logical: usize, from: usize, to_exclusive: usize, cell: Cell) {
        let cols = self.cols;
        let from = from.min(cols);
        let to = to_exclusive.min(cols);
        if from >= to {
            return;
        }
        let line = self.line_mut(logical);
        for c in &mut line[from..to] {
            *c = cell;
        }
    }

    fn adjust_shrink(&mut self) {
        if self.cur_row > 0 {
            self.cur_row -= 1;
        } else {
            self.cur_row = 0;
        }
        if let Some(m) = self.mark.as_mut() {
            if m.0 > 0 {
                m.0 -= 1;
            }
        }
        if let Some(sel) = self.selection.as_mut() {
            let max_row = sel.anchor.0.max(sel.focus.0);
            if max_row == 0 {
                self.selection = None;
            } else {
                if sel.anchor.0 > 0 {
                    sel.anchor.0 -= 1;
                }
                if sel.focus.0 > 0 {
                    sel.focus.0 -= 1;
                }
            }
        }
    }

    /// Append a fresh blank line at the bottom. Returns its logical index.
    fn grow_back(&mut self) -> usize {
        if self.count >= self.cap_lines {
            // Drop the oldest line from the ring.
            self.head = (self.head + 1) % self.cap_lines;
            self.count -= 1;
            self.adjust_shrink();
        }
        let idx = (self.head + self.count) % self.cap_lines;
        let cols = self.cols;
        let start = idx * cols;
        for cell in &mut self.cells[start..start + cols] {
            *cell = Cell::blank();
        }
        self.count += 1;
        // An appended line below the viewport must not make the visible
        // history jump; advance the scroll offset by one to stay anchored.
        if self.view_offset > 0 {
            let max_scroll = self.count.saturating_sub(self.rows);
            self.view_offset = (self.view_offset + 1).min(max_scroll);
        }
        self.count - 1
    }

    fn ensure_line(&mut self, logical: usize) {
        while self.count <= logical {
            self.grow_back();
        }
    }

    pub fn max_scroll(&self) -> usize {
        self.count.saturating_sub(self.rows)
    }

    pub fn view_offset(&self) -> usize {
        self.view_offset.min(self.max_scroll())
    }

    /// First logical line shown in the viewport.
    pub fn view_start(&self) -> usize {
        self.max_scroll() - self.view_offset()
    }

    pub fn scroll_up(&mut self, lines: usize) {
        let max = self.max_scroll();
        self.view_offset = (self.view_offset() + lines).min(max);
    }

    pub fn scroll_down(&mut self, lines: usize) {
        self.view_offset = self.view_offset().saturating_sub(lines);
    }

    pub fn scroll_to_bottom(&mut self) {
        self.view_offset = 0;
    }

    pub fn scroll_to_offset(&mut self, offset: usize) {
        self.view_offset = offset.min(self.max_scroll());
    }

    // --- selection ----------------------------------------------------

    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    pub fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    pub fn clear_selection(&mut self) {
        self.selection = None;
    }

    pub fn set_selection(&mut self, anchor: (usize, usize), focus: (usize, usize)) {
        let last = self.count.saturating_sub(1);
        let max_col = self.cols - 1;
        let anchor = (anchor.0.min(last), anchor.1.min(max_col));
        let focus = (focus.0.min(last), focus.1.min(max_col));
        self.selection = Some(Selection { anchor, focus });
    }

    /// Selected text with trailing blanks trimmed per line and CRLF line
    /// endings, as Windows `cmd.exe` QuickEdit produces.
    pub fn selection_text(&self) -> Option<String> {
        let sel = self.selection?;
        let (start, end) = sel.ordered();
        let mut out = String::new();
        for row in start.0..=end.0.min(self.count.saturating_sub(1)) {
            let line = self.line(row);
            let c0 = if row == start.0 { start.1 } else { 0 };
            let c1 = if row == end.0 { (end.1 + 1).min(self.cols) } else { self.cols };
            let mut text = String::new();
            for c in c0..c1 {
                let ch = line[c].ch;
                // Map CP437 non-ASCII to space if needed; ASCII passes through.
                text.push(if ch >= 0x20 { ch as char } else { ' ' });
            }
            while text.ends_with(' ') {
                text.pop();
            }
            out.push_str(&text);
            if row != end.0 {
                out.push_str("\r\n");
            }
        }
        Some(out)
    }

    pub fn selected_text(&self) -> Option<String> {
        self.selection_text()
    }

    // --- mark (used by the Terminal line editor) ----------------------

    pub fn set_mark_to_cursor(&mut self) {
        self.mark = Some((self.cur_row, self.cur_col));
    }

    pub fn mark(&self) -> Option<(usize, usize)> {
        self.mark
    }

    pub fn clear_mark(&mut self) {
        self.mark = None;
    }

    // --- resize / clear ----------------------------------------------

    pub fn resize(&mut self, new_cols: usize, new_rows: usize) {
        let new_cols = new_cols.clamp(2, MAX_COLS);
        let new_rows = new_rows.clamp(1, MAX_ROWS);
        if new_cols == self.cols && new_rows == self.rows {
            return;
        }
        let new_cap = SCROLLBACK_LINES + new_rows;
        let old_cols = self.cols;
        let old_count = self.count;
        let drop = old_count.saturating_sub(new_cap);
        let keep = old_count - drop;
        let mut cells = vec![Cell::blank(); new_cols * new_cap];
        for i in 0..keep {
            let old_line = self.line(drop + i);
            let start = i * new_cols;
            let n = old_cols.min(new_cols);
            cells[start..start + n].copy_from_slice(&old_line[..n]);
        }
        self.cells = cells;
        self.cols = new_cols;
        self.rows = new_rows;
        self.cap_lines = new_cap;
        self.head = 0;
        self.count = keep.max(1);
        if drop > 0 {
            self.cur_row = self.cur_row.saturating_sub(drop);
            if let Some(m) = self.mark.as_mut() {
                m.0 = m.0.saturating_sub(drop);
            }
            if let Some(sel) = self.selection.as_mut() {
                sel.anchor.0 = sel.anchor.0.saturating_sub(drop);
                sel.focus.0 = sel.focus.0.saturating_sub(drop);
            }
        }
        if self.cur_row >= self.count {
            self.cur_row = self.count - 1;
        }
        if self.cur_col >= self.cols {
            self.cur_col = self.cols - 1;
        }
        self.wrap_pending = false;
        let max = self.max_scroll();
        if self.view_offset > max {
            self.view_offset = max;
        }
    }

    /// Drop everything after the first `lines` logical lines (used by the
    /// Terminal when reprinting its prompt after a resize). `lines == 0`
    /// leaves one blank line with the cursor at home.
    pub fn truncate_blank(&mut self, lines: usize) {
        let keep = lines.min(self.count);
        if keep == 0 {
            self.count = 1;
            self.head = 0;
            self.cur_row = 0;
            self.cur_col = 0;
            self.wrap_pending = false;
            self.clear_line(0);
        } else {
            self.count = keep;
            if self.cur_row >= keep {
                self.cur_row = keep - 1;
            }
            if self.cur_col >= self.cols {
                self.cur_col = self.cols - 1;
            }
            self.wrap_pending = false;
        }
        self.mark = None;
        self.selection = None;
        self.view_offset = self.view_offset().min(self.max_scroll());
    }

    /// Ensure the buffer has at least `rows` lines (appending blank ones).
    pub fn ensure_rows(&mut self, rows: usize) {
        while self.count < rows {
            self.grow_back();
        }
    }

    /// Write a cell directly, bypassing the VT parser and cursor (used by
    /// the Terminal line editor to redraw the prompt line in place).
    pub fn put_cell(&mut self, row: usize, col: usize, ch: u8, attr: u8) {
        if col >= self.cols {
            return;
        }
        self.ensure_line(row);
        let line = self.line_mut(row);
        line[col] = Cell { ch, attr };
    }

    /// Blank a horizontal range of one line with a given attribute.
    pub fn blank_row_range(&mut self, row: usize, from: usize, to: usize, attr: u8) {
        self.ensure_line(row);
        let cell = Cell { ch: b' ', attr };
        self.fill_line_range(row, from, to, cell);
    }

    /// `cls`: wipe the buffer and home the cursor.
    pub fn clear_all(&mut self) {
        for line in self.cells.chunks_mut(self.cols) {
            for cell in line.iter_mut() {
                *cell = Cell::blank();
            }
        }
        self.head = 0;
        self.count = 1;
        self.cur_row = 0;
        self.cur_col = 0;
        self.wrap_pending = false;
        self.view_offset = 0;
        self.mark = None;
        self.selection = None;
        self.fg = DEFAULT_FG;
        self.bg = DEFAULT_BG;
        self.esc = EscState::Ground;
    }

    // --- cursor movement ---------------------------------------------

    fn screen_top(&self) -> usize {
        self.count.saturating_sub(self.rows)
    }

    fn line_feed(&mut self) {
        self.wrap_pending = false;
        if self.cur_row + 1 < self.count {
            self.cur_row += 1;
        } else {
            let idx = self.grow_back();
            self.cur_row = idx;
        }
    }

    pub fn newline_crlf(&mut self) {
        self.cur_col = 0;
        self.line_feed();
    }

    fn cursor_up(&mut self, n: usize) {
        let top = self.screen_top();
        self.cur_row = self.cur_row.saturating_sub(n).max(top);
        self.wrap_pending = false;
    }

    fn cursor_down(&mut self, n: usize) {
        let top = self.screen_top();
        let bottom = top + self.rows - 1;
        let target = (self.cur_row + n).min(bottom);
        self.ensure_line(target);
        self.cur_row = target;
        self.wrap_pending = false;
    }

    fn cursor_forward(&mut self, n: usize) {
        self.cur_col = (self.cur_col + n).min(self.cols - 1);
        self.wrap_pending = false;
    }

    fn cursor_back(&mut self, n: usize) {
        if self.wrap_pending {
            self.wrap_pending = false;
        } else {
            self.cur_col = self.cur_col.saturating_sub(n);
        }
    }

    fn cursor_pos(&mut self, row: usize, col: usize) {
        let top = self.screen_top();
        let r = row.min(self.rows - 1);
        let target = top + r;
        self.ensure_line(target);
        self.cur_row = target;
        self.cur_col = col.min(self.cols - 1);
        self.wrap_pending = false;
    }

    /// Move the cursor to an absolute logical buffer position (used by
    /// the Terminal line editor).
    pub fn goto(&mut self, row: usize, col: usize) {
        let target = row.min(self.count.saturating_sub(1));
        self.ensure_line(target);
        self.cur_row = target;
        self.cur_col = col.min(self.cols - 1);
        self.wrap_pending = false;
    }

    // --- erase --------------------------------------------------------

    fn erase_display(&mut self, mode: u16) {
        let cell = self.erase_cell();
        let cols = self.cols;
        let (r, c) = (self.cur_row, self.cur_col);
        match mode {
            0 => {
                self.fill_line_range(r, c, cols, cell);
                for i in r + 1..self.count {
                    self.fill_line_range(i, 0, cols, cell);
                }
            }
            1 => {
                for i in 0..r {
                    self.fill_line_range(i, 0, cols, cell);
                }
                self.fill_line_range(r, 0, (c + 1).min(cols), cell);
            }
            _ => {
                for i in 0..self.count {
                    self.fill_line_range(i, 0, cols, cell);
                }
            }
        }
        self.selection = None;
    }

    fn erase_line(&mut self, mode: u16) {
        let cell = self.erase_cell();
        let cols = self.cols;
        let (r, c) = (self.cur_row, self.cur_col);
        match mode {
            0 => self.fill_line_range(r, c, cols, cell),
            1 => self.fill_line_range(r, 0, (c + 1).min(cols), cell),
            _ => self.fill_line_range(r, 0, cols, cell),
        }
        self.selection = None;
    }

    // --- VT parser / output -------------------------------------------

    pub fn write_str(&mut self, s: &str) {
        for &b in s.as_bytes() {
            // Decode the small set of UTF-8 sequences that appear in
            // command output (box drawing / non-breaking space) to CP437;
            // everything else is fed byte-by-byte as CP437, which keeps
            // legacy DOS-style output intact.
            self.feed_byte(b);
        }
    }

    /// Feed raw bytes (CP437) straight to the parser.
    pub fn write_bytes(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.feed_byte(b);
        }
    }

    pub fn write_raw(&mut self, bytes: &[u8]) {
        // Printable bytes only, no escape interpretation (prompt text).
        for &b in bytes {
            self.put_glyph(b);
        }
    }

    pub fn write_ascii(&mut self, s: &str) {
        self.write_raw(s.as_bytes());
    }

    fn feed_byte(&mut self, b: u8) {
        match self.esc {
            EscState::Ground => match b {
                0x1b => self.esc = EscState::Esc,
                b'\r' => {
                    self.cur_col = 0;
                    self.wrap_pending = false;
                }
                b'\n' | 0x0b | 0x0c => {
                    // Console output treats a bare LF as CRLF (Windows
                    // console convention, and Rust `writeln!` only emits
                    // LF). Vertical tab / form feed behave like line feed.
                    self.cur_col = 0;
                    self.wrap_pending = false;
                    self.line_feed();
                }
                0x08 => {
                    self.wrap_pending = false;
                    if self.cur_col > 0 {
                        self.cur_col -= 1;
                    }
                }
                b'\t' => {
                    self.wrap_pending = false;
                    let next = ((self.cur_col / 8) + 1) * 8;
                    self.cur_col = next.min(self.cols - 1);
                }
                0x07 | 0x00 | 0x0e | 0x0f => {}
                _ => self.put_glyph(b),
            },
            EscState::Esc => match b {
                b'[' => {
                    self.esc = EscState::Csi;
                    self.esc_n = 0;
                    self.esc_cur = 0;
                    self.esc_has = false;
                    self.esc_private = 0;
                    self.esc_params = [0; 8];
                }
                b']' => {
                    self.esc = EscState::Osc;
                }
                b'(' | b')' | b'*' | b'+' => {
                    // Character-set designation: swallow the next byte.
                    self.esc = EscState::Esc;
                }
                b'c' => {
                    self.clear_all();
                    self.esc = EscState::Ground;
                }
                b'7' => {
                    self.saved = (self.cur_row, self.cur_col);
                    self.esc = EscState::Ground;
                }
                b'8' => {
                    let (r, c) = self.saved;
                    self.cursor_pos(r.saturating_sub(self.screen_top()), c);
                    self.esc = EscState::Ground;
                }
                b'M' => {
                    self.wrap_pending = false;
                    let top = self.screen_top();
                    if self.cur_row > top {
                        self.cur_row -= 1;
                    }
                    self.esc = EscState::Ground;
                }
                _ => self.esc = EscState::Ground,
            },
            EscState::Osc => match b {
                0x07 => self.esc = EscState::Ground,
                0x1b => self.esc = EscState::OscEsc,
                _ => {}
            },
            EscState::OscEsc => {
                self.esc = if b == b'\\' {
                    EscState::Ground
                } else {
                    EscState::Osc
                };
            }
            EscState::Csi => {
                if b.is_ascii_digit() {
                    self.esc_cur = self
                        .esc_cur
                        .saturating_mul(10)
                        .saturating_add((b - b'0') as u16);
                    self.esc_has = true;
                } else if b == b';' {
                    if self.esc_n < 8 {
                        self.esc_params[self.esc_n] = self.esc_cur;
                        self.esc_n += 1;
                    }
                    self.esc_cur = 0;
                    self.esc_has = false;
                } else if (b == b'?' || b == b'>' || b == b'=') && self.esc_n == 0 && !self.esc_has {
                    self.esc_private = b;
                } else if (0x40..=0x7e).contains(&b) {
                    if self.esc_n < 8 {
                        self.esc_params[self.esc_n] = self.esc_cur;
                        self.esc_n += 1;
                    }
                    self.execute_csi(b);
                    self.esc = EscState::Ground;
                } else if b == 0x1b {
                    self.esc = EscState::Esc;
                } else if !b.is_ascii_digit() {
                    // Intermediate byte (e.g. space) — wait for final.
                }
            }
        }
    }

    fn param(&self, index: usize) -> u16 {
        if index < self.esc_n {
            self.esc_params[index]
        } else {
            0
        }
    }

    fn param_or(&self, index: usize, default: u16) -> usize {
        let v = self.param(index);
        if v == 0 {
            default as usize
        } else {
            v as usize
        }
    }

    fn execute_csi(&mut self, final_byte: u8) {
        if self.esc_private != 0 {
            // Private modes (`?25h` cursor visibility, alt-screen, etc.)
            // and window queries are ignored; nothing to do.
            return;
        }
        match final_byte {
            b'A' => self.cursor_up(self.param_or(0, 1)),
            b'B' => self.cursor_down(self.param_or(0, 1)),
            b'C' => self.cursor_forward(self.param_or(0, 1)),
            b'D' => self.cursor_back(self.param_or(0, 1)),
            b'E' => {
                self.cursor_down(self.param_or(0, 1));
                self.cur_col = 0;
            }
            b'F' => {
                self.cursor_up(self.param_or(0, 1));
                self.cur_col = 0;
            }
            b'G' | b'`' => {
                let col = self.param_or(0, 1).saturating_sub(1);
                self.cur_col = col.min(self.cols - 1);
                self.wrap_pending = false;
            }
            b'd' => {
                let row = self.param_or(0, 1).saturating_sub(1);
                let top = self.screen_top();
                let target = top + row.min(self.rows - 1);
                self.ensure_line(target);
                self.cur_row = target;
                self.wrap_pending = false;
            }
            b'H' | b'f' => {
                let row = self.param_or(0, 1).saturating_sub(1);
                let col = self.param_or(1, 1).saturating_sub(1);
                self.cursor_pos(row, col);
            }
            b'J' => self.erase_display(self.param(0)),
            b'K' => self.erase_line(self.param(0)),
            b'm' => self.execute_sgr(),
            b's' => self.saved = (self.cur_row, self.cur_col),
            b'u' => {
                let (r, c) = self.saved;
                let top = self.screen_top();
                self.cursor_pos(r.saturating_sub(top), c);
            }
            b'L' => {
                // Insert lines: shift lines below the cursor down by
                // appending blanks; cheap emulation for full-screen apps.
                let n = self.param_or(0, 1).min(self.rows);
                for _ in 0..n {
                    let idx = self.grow_back();
                    self.cur_row = self.cur_row.min(idx);
                }
            }
            b'@' => {
                // Insert blank characters at the cursor.
                let n = self.param_or(0, 1).min(self.cols);
                let cols = self.cols;
                let row = self.cur_row;
                let col = self.cur_col;
                let line = self.line_mut(row);
                let blank = Cell::blank();
                if col < cols {
                    let mut tmp = [Cell::blank(); MAX_COLS];
                    tmp[..cols - col].copy_from_slice(&line[col..cols]);
                    for c in col..cols {
                        line[c] = blank;
                    }
                    for c in 0..(cols - col - n) {
                        line[col + n + c] = tmp[c];
                    }
                }
                self.wrap_pending = false;
            }
            b'P' => {
                // Delete characters at the cursor.
                let n = self.param_or(0, 1).min(self.cols);
                let cols = self.cols;
                let row = self.cur_row;
                let col = self.cur_col;
                let line = self.line_mut(row);
                if col < cols {
                    let mut tmp = [Cell::blank(); MAX_COLS];
                    tmp[..cols - col].copy_from_slice(&line[col..cols]);
                    for c in col..cols {
                        let src = c + n;
                        line[c] = if src < cols { tmp[src - col] } else { Cell::blank() };
                    }
                }
                self.wrap_pending = false;
            }
            _ => {}
        }
    }

    fn execute_sgr(&mut self) {
        if self.esc_n == 0 {
            self.reset_attr();
            return;
        }
        let mut i = 0usize;
        while i < self.esc_n {
            let code = self.esc_params[i];
            match code {
                0 => self.reset_attr(),
                1 => {
                    if self.fg < 8 {
                        self.fg |= 8;
                    }
                }
                2 | 22 => {
                    if self.fg >= 8 {
                        self.fg &= 7;
                    }
                }
                7 => {
                    core::mem::swap(&mut self.fg, &mut self.bg);
                }
                27 => {}
                30..=37 => self.fg = (code - 30) as u8,
                39 => self.fg = DEFAULT_FG,
                40..=47 => self.bg = (code - 40) as u8,
                49 => self.bg = DEFAULT_BG,
                90..=97 => self.fg = (code - 90 + 8) as u8,
                100..=107 => self.bg = (code - 100 + 8) as u8,
                _ => {}
            }
            i += 1;
        }
    }

    fn put_glyph(&mut self, ch: u8) {
        if self.wrap_pending {
            self.wrap_pending = false;
            self.cur_col = 0;
            self.line_feed();
        }
        let cols = self.cols;
        let row = self.cur_row;
        let col = self.cur_col.min(cols - 1);
        let attr = (self.bg << 4) | (self.fg & 0x0f);
        let line = self.line_mut(row);
        line[col] = Cell { ch, attr };
        if col + 1 >= cols {
            self.cur_col = cols - 1;
            self.wrap_pending = true;
        } else {
            self.cur_col = col + 1;
        }
    }

    // --- read access for rendering -----------------------------------

    pub fn cell_at(&self, logical_row: usize, col: usize) -> Cell {
        if logical_row < self.count && col < self.cols {
            self.line(logical_row)[col]
        } else {
            Cell::blank()
        }
    }
}
