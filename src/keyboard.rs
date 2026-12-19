//! PS/2 keyboard driver (scancode set 1).
//!
//! The controller raises IRQ1 whenever a key is pressed or released, and
//! the scancode is read from port 0x60. Bit 7 set means "release"; an
//! `0xE0` prefix introduces an extended key such as the arrow keys.
//!
//! Decoded key events go into a small ring buffer rather than being
//! printed from the handler, so consuming input stays the caller's
//! decision. The driver also tracks which keys are currently held, which
//! lets interactive apps read continuous input (e.g. moving a paddle).

use crate::cpu::{inb, without_interrupts};
use crate::sync::Mutex;

const PS2_DATA_PORT: u16 = 0x60;

/// One decoded key event.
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

const SCANCODE_LEFT_SHIFT: u8 = 0x2A;
const SCANCODE_RIGHT_SHIFT: u8 = 0x36;
const SCANCODE_CAPS_LOCK: u8 = 0x3A;
const EXTENDED_PREFIX: u8 = 0xE0;
const PAUSE_PREFIX: u8 = 0xE1;
const RELEASE_FLAG: u8 = 0x80;

const BUFFER_CAPACITY: usize = 128;

struct KeyboardState {
    shift_pressed: bool,
    caps_lock: bool,
    extended: bool,
    /// Bytes remaining in a multi-byte sequence (the Pause key sends
    /// `E1 1D 45 E1 9D C5`); skipped so they cannot be misread as keys.
    skip_bytes: u8,
    /// Currently held normal scancodes (bit index = scancode 0..0x7F).
    down: [bool; 128],
    /// Currently held extended scancodes.
    ext_down: [bool; 128],
    buffer: [Key; BUFFER_CAPACITY],
    head: usize,
    tail: usize,
}

impl KeyboardState {
    const fn new() -> Self {
        KeyboardState {
            shift_pressed: false,
            caps_lock: false,
            extended: false,
            skip_bytes: 0,
            down: [false; 128],
            ext_down: [false; 128],
            buffer: [Key::Char(0); BUFFER_CAPACITY],
            head: 0,
            tail: 0,
        }
    }

    fn push(&mut self, key: Key) {
        let next = (self.head + 1) % BUFFER_CAPACITY;
        // Drop the event if the buffer is full rather than overwriting
        // unread input.
        if next != self.tail {
            self.buffer[self.head] = key;
            self.head = next;
        }
    }

    fn pop(&mut self) -> Option<Key> {
        if self.head == self.tail {
            return None;
        }
        let key = self.buffer[self.tail];
        self.tail = (self.tail + 1) % BUFFER_CAPACITY;
        Some(key)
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

    // Track physical key state for continuous-input queries.
    if extended {
        kb.ext_down[code as usize] = !released;
    } else {
        kb.down[code as usize] = !released;
    }

    if extended {
        if released {
            return;
        }
        match code {
            0x48 => kb.push(Key::Up),
            0x50 => kb.push(Key::Down),
            0x4B => kb.push(Key::Left),
            0x4D => kb.push(Key::Right),
            0x1C => kb.push(Key::Enter), // keypad enter
            0x35 => kb.push(Key::Char(b'/')), // keypad slash
            _ => {}
        }
        return;
    }

    match code {
        SCANCODE_LEFT_SHIFT | SCANCODE_RIGHT_SHIFT => {
            kb.shift_pressed = !released;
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

    if released {
        return;
    }

    match code {
        0x01 => {
            kb.push(Key::Escape);
            return;
        }
        0x0E => {
            kb.push(Key::Backspace);
            return;
        }
        0x0F => {
            kb.push(Key::Tab);
            return;
        }
        0x1C => {
            kb.push(Key::Enter);
            return;
        }
        _ => {}
    }

    let index = code as usize;
    if index >= SCANCODE_MAP.len() {
        return;
    }

    let mut ch = if kb.shift_pressed {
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
        kb.push(Key::Char(ch));
    }
}

/// Read one buffered key event, if any.
pub fn pop_key() -> Option<Key> {
    without_interrupts(|| KEYBOARD.lock().pop())
}

/// Read one buffered character, if any. Navigation keys are skipped.
/// Returns `None` when no character key is waiting.
pub fn pop_char() -> Option<u8> {
    loop {
        match pop_key()? {
            Key::Char(ch) => return Some(ch),
            Key::Enter => return Some(b'\n'),
            Key::Tab => return Some(b'\t'),
            Key::Backspace => return Some(0x08),
            _ => continue,
        }
    }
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
        Key::Escape => (false, 0x01),
        Key::Backspace => (false, 0x0E),
        Key::Tab => (false, 0x0F),
        Key::Enter => (false, 0x1C),
        Key::Char(ch) => match char_scancode(ch) {
            Some(code) => (false, code),
            None => return false,
        },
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
