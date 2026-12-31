//! PS/2 keyboard driver (scancode set 1).
//!
//! The controller raises IRQ1 whenever a key is pressed or released, and
//! the scancode is read from port 0x60. Bit 7 set means "release"; an
//! `0xE0` prefix introduces an extended key such as the arrow keys.
//!
//! Decoded key events (key plus Ctrl/Alt/Shift state) go into a small
//! ring buffer rather than being printed from the handler, so consuming
//! input stays the caller's decision. The driver also tracks which keys
//! are currently held, which lets interactive apps read continuous input
//! (e.g. moving a paddle).

use crate::cpu::{inb, without_interrupts};
use crate::sync::Mutex;

const PS2_DATA_PORT: u16 = 0x60;

/// One decoded key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Char(u8),
    Enter,
    Backspace,
    Tab,
    Escape,
    Up,
    Down,
    Left,
    Right,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
}

/// A key together with the modifier state at the time it changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    /// True when the key was released rather than pressed.
    pub released: bool,
}

impl KeyEvent {
    pub const fn plain(key: Key) -> KeyEvent {
        KeyEvent {
            key,
            ctrl: false,
            alt: false,
            shift: false,
            released: false,
        }
    }
}

/// Unshifted characters for scancode set 1, indexed by scancode.
/// A zero byte means "no printable character for this key".
const SCANCODE_MAP: [u8; 58] = [
    0, 0, // 0x00 none, 0x01 escape
    b'1', b'2', b'3', b'4', b'5', b'6', b'7', b'8', b'9', b'0', b'-', b'=', 0x08, // backspace
    b'\t', b'q', b'w', b'e', b'r', b't', b'y', b'u', b'i', b'o', b'p', b'[', b']', b'\n', // enter
    0,    // left control
    b'a', b's', b'd', b'f', b'g', b'h', b'j', b'k', b'l', b';', b'\'', b'`', 0, // left shift
    b'\\', b'z', b'x', b'c', b'v', b'b', b'n', b'm', b',', b'.', b'/', 0, // right shift
    b'*', 0, // left alt
    b' ', // space
];

/// Shifted characters, same indexing.
const SCANCODE_MAP_SHIFTED: [u8; 58] = [
    0, 0, b'!', b'@', b'#', b'$', b'%', b'^', b'&', b'*', b'(', b')', b'_', b'+', 0x08, b'\t',
    b'Q', b'W', b'E', b'R', b'T', b'Y', b'U', b'I', b'O', b'P', b'{', b'}', b'\n', 0, b'A', b'S',
    b'D', b'F', b'G', b'H', b'J', b'K', b'L', b':', b'"', b'~', 0, b'|', b'Z', b'X', b'C', b'V',
    b'B', b'N', b'M', b'<', b'>', b'?', 0, b'*', 0, b' ',
];

const SCANCODE_LEFT_CTRL: u8 = 0x1D;
const SCANCODE_LEFT_SHIFT: u8 = 0x2A;
const SCANCODE_RIGHT_SHIFT: u8 = 0x36;
const SCANCODE_LEFT_ALT: u8 = 0x38;
const SCANCODE_CAPS_LOCK: u8 = 0x3A;
const EXTENDED_PREFIX: u8 = 0xE0;
const PAUSE_PREFIX: u8 = 0xE1;
const RELEASE_FLAG: u8 = 0x80;

const BUFFER_CAPACITY: usize = 128;

struct KeyboardState {
    caps_lock: bool,
    extended: bool,
    /// Bytes remaining in a multi-byte sequence (the Pause key sends
    /// `E1 1D 45 E1 9D C5`); skipped so they cannot be misread as keys.
    skip_bytes: u8,
    /// Currently held normal scancodes (bit index = scancode 0..0x7F).
    down: [bool; 128],
    /// Currently held extended scancodes.
    ext_down: [bool; 128],
    /// Character produced when a normal key was pressed, so the matching
    /// release reports the same key even if Shift or Caps Lock changed.
    pressed_char: [u8; 128],
    buffer: [KeyEvent; BUFFER_CAPACITY],
    head: usize,
    tail: usize,
}

impl KeyboardState {
    const fn new() -> Self {
        KeyboardState {
            caps_lock: false,
            extended: false,
            skip_bytes: 0,
            down: [false; 128],
            ext_down: [false; 128],
            pressed_char: [0; 128],
            buffer: [KeyEvent::plain(Key::Char(0)); BUFFER_CAPACITY],
            head: 0,
            tail: 0,
        }
    }

    fn shift(&self) -> bool {
        self.down[SCANCODE_LEFT_SHIFT as usize] || self.down[SCANCODE_RIGHT_SHIFT as usize]
    }

    fn ctrl(&self) -> bool {
        self.down[SCANCODE_LEFT_CTRL as usize] || self.ext_down[SCANCODE_LEFT_CTRL as usize]
    }

    fn alt(&self) -> bool {
        self.down[SCANCODE_LEFT_ALT as usize] || self.ext_down[SCANCODE_LEFT_ALT as usize]
    }

    fn event(&self, key: Key, released: bool) -> KeyEvent {
        KeyEvent {
            key,
            ctrl: self.ctrl(),
            alt: self.alt(),
            shift: self.shift(),
            released,
        }
    }

    fn push(&mut self, key: Key, released: bool) {
        let event = self.event(key, released);
        let next = (self.head + 1) % BUFFER_CAPACITY;
        // Drop the event if the buffer is full rather than overwriting
        // unread input.
        if next != self.tail {
            self.buffer[self.head] = event;
            self.head = next;
        }
    }

    fn pop(&mut self) -> Option<KeyEvent> {
        if self.head == self.tail {
            return None;
        }
        let ev = self.buffer[self.tail];
        self.tail = (self.tail + 1) % BUFFER_CAPACITY;
        Some(ev)
    }
}

static KEYBOARD: Mutex<KeyboardState> = Mutex::new(KeyboardState::new());

/// Called from the IRQ1 handler.
///
/// The scancode byte must be read from port 0x60 on every interrupt even
/// if we do nothing with it, or the controller will not send another.
pub fn on_key_interrupt() {
    let scancode = unsafe { inb(PS2_DATA_PORT) };

    // Interrupts are already disabled (interrupt gate), so taking the
    // lock directly is safe here.
    let mut kb = KEYBOARD.lock();

    if kb.skip_bytes > 0 {
        kb.skip_bytes -= 1;
        return;
    }
    if scancode == PAUSE_PREFIX {
        kb.skip_bytes = 5;
        kb.extended = false;
        return;
    }
    if scancode == EXTENDED_PREFIX {
        kb.extended = true;
        return;
    }

    let released = scancode & RELEASE_FLAG != 0;
    let code = scancode & !RELEASE_FLAG;
    let extended = kb.extended;
    kb.extended = false;

    // Track physical key state for modifiers and continuous-input queries.
    if extended {
        kb.ext_down[code as usize] = !released;
    } else {
        kb.down[code as usize] = !released;
    }

    // Shift, Ctrl and Alt are tracked as held state; no events for them.
    if !extended {
        match code {
            SCANCODE_LEFT_SHIFT | SCANCODE_RIGHT_SHIFT | SCANCODE_LEFT_CTRL | SCANCODE_LEFT_ALT => {
                return;
            }
            SCANCODE_CAPS_LOCK => {
                if !released {
                    kb.caps_lock = !kb.caps_lock;
                }
                return;
            }
            _ => {}
        }
    } else if code == SCANCODE_LEFT_CTRL || code == SCANCODE_LEFT_ALT {
        return;
    }

    if let Some(key) = named_key(code, extended) {
        kb.push(key, released);
        return;
    }
    if extended {
        return;
    }
    let index = code as usize;
    if index >= SCANCODE_MAP.len() {
        return;
    }
    if released {
        // Reuse the character chosen when the key went down so the release
        // pairs with the press even if Shift or Caps Lock changed since.
        let ch = kb.pressed_char[index];
        if ch != 0 {
            kb.pressed_char[index] = 0;
            kb.push(Key::Char(ch), true);
        }
        return;
    }

    let shift = kb.shift();
    let mut ch = if shift {
        SCANCODE_MAP_SHIFTED[index]
    } else {
        SCANCODE_MAP[index]
    };

    // Caps lock affects letters only, and inverts whatever shift did.
    if kb.caps_lock {
        if ch.is_ascii_lowercase() {
            ch = ch.to_ascii_uppercase();
        } else if ch.is_ascii_uppercase() {
            ch = ch.to_ascii_lowercase();
        }
    }

    if ch != 0 && (0x20..0x7f).contains(&ch) {
        kb.pressed_char[index] = ch;
        kb.push(Key::Char(ch), false);
    }
}

/// Map scancodes for non-character keys whose meaning does not depend on
/// Shift or Caps Lock. Shared by presses and releases.
fn named_key(code: u8, extended: bool) -> Option<Key> {
    if extended {
        return match code {
            0x47 => Some(Key::Home),
            0x48 => Some(Key::Up),
            0x49 => Some(Key::PageUp),
            0x4B => Some(Key::Left),
            0x4D => Some(Key::Right),
            0x4F => Some(Key::End),
            0x50 => Some(Key::Down),
            0x51 => Some(Key::PageDown),
            0x52 => Some(Key::Insert),
            0x53 => Some(Key::Delete),
            0x1C => Some(Key::Enter), // keypad enter
            0x35 => Some(Key::Char(b'/')), // keypad slash
            _ => None,
        };
    }
    match code {
        0x01 => Some(Key::Escape),
        0x0E => Some(Key::Backspace),
        0x0F => Some(Key::Tab),
        0x1C => Some(Key::Enter),
        0x3B => Some(Key::F1),
        0x3C => Some(Key::F2),
        0x3D => Some(Key::F3),
        0x3E => Some(Key::F4),
        0x3F => Some(Key::F5),
        0x40 => Some(Key::F6),
        0x41 => Some(Key::F7),
        0x42 => Some(Key::F8),
        0x43 => Some(Key::F9),
        0x44 => Some(Key::F10),
        0x57 => Some(Key::F11),
        0x58 => Some(Key::F12),
        _ => None,
    }
}

/// Read one buffered key event with its modifier state and press/release
/// flag, if any.
pub fn pop_event() -> Option<KeyEvent> {
    without_interrupts(|| KEYBOARD.lock().pop())
}

/// Read one buffered key press, if any (modifiers and releases discarded).
pub fn pop_key() -> Option<Key> {
    loop {
        let ev = pop_event()?;
        if !ev.released {
            return Some(ev.key);
        }
    }
}

/// Read one buffered character, if any. Navigation, modified and released
/// keys are skipped. Returns `None` when no character key is waiting.
pub fn pop_char() -> Option<u8> {
    loop {
        let ev = pop_event()?;
        if ev.released || ev.ctrl || ev.alt {
            continue;
        }
        match ev.key {
            Key::Char(ch) => return Some(ch),
            Key::Enter => return Some(b'\n'),
            Key::Tab => return Some(b'\t'),
            Key::Backspace => return Some(0x08),
            _ => continue,
        }
    }
}

/// Whether Ctrl is held right now.
pub fn ctrl_held() -> bool {
    without_interrupts(|| {
        let kb = KEYBOARD.lock();
        kb.ctrl()
    })
}

/// Whether Shift is held right now.
pub fn shift_held() -> bool {
    without_interrupts(|| {
        let kb = KEYBOARD.lock();
        kb.shift()
    })
}

/// Whether Caps Lock is toggled on.
pub fn caps_lock() -> bool {
    without_interrupts(|| KEYBOARD.lock().caps_lock)
}

/// Map a character (case-insensitive for letters) back to its scancode.
fn char_scancode(ch: u8) -> Option<u8> {
    let lower = ch.to_ascii_lowercase();
    for (i, &mapped) in SCANCODE_MAP.iter().enumerate() {
        if mapped == ch {
            return Some(i as u8);
        }
        if mapped.is_ascii_alphabetic() && mapped.to_ascii_lowercase() == lower {
            return Some(i as u8);
        }
    }
    None
}

/// Whether `key` is currently held down. Useful for games and other
/// interactive apps that need continuous movement.
pub fn held(key: Key) -> bool {
    let (extended, code) = match key {
        Key::Up => (true, 0x48),
        Key::Down => (true, 0x50),
        Key::Left => (true, 0x4B),
        Key::Right => (true, 0x4D),
        Key::Home => (true, 0x47),
        Key::End => (true, 0x4F),
        Key::PageUp => (true, 0x49),
        Key::PageDown => (true, 0x51),
        Key::Insert => (true, 0x52),
        Key::Delete => (true, 0x53),
        Key::Escape => (false, 0x01),
        Key::Backspace => (false, 0x0E),
        Key::Tab => (false, 0x0F),
        Key::Enter => (false, 0x1C),
        Key::Char(ch) => match char_scancode(ch) {
            Some(code) => (false, code),
            None => return false,
        },
        _ => return false,
    };
    without_interrupts(|| {
        let kb = KEYBOARD.lock();
        if extended {
            kb.ext_down[code as usize]
        } else {
            kb.down[code as usize]
        }
    })
}
