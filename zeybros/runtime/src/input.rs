//! Keyboard and pointer event polling plus decoded key types.

use zeybros_abi::types::*;

/// A decoded key press or release, independent of the raw ABI codes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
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

impl Key {
    /// Decode an ABI key code (`InputEvent::code` for `INPUT_KEY`).
    pub fn from_code(code: u32) -> Option<Key> {
        Some(match code {
            KEY_ENTER => Key::Enter,
            KEY_BACKSPACE => Key::Backspace,
            KEY_TAB => Key::Tab,
            KEY_ESCAPE => Key::Escape,
            KEY_UP => Key::Up,
            KEY_DOWN => Key::Down,
            KEY_LEFT => Key::Left,
            KEY_RIGHT => Key::Right,
            KEY_HOME => Key::Home,
            KEY_END => Key::End,
            KEY_PAGE_UP => Key::PageUp,
            KEY_PAGE_DOWN => Key::PageDown,
            KEY_INSERT => Key::Insert,
            KEY_DELETE => Key::Delete,
            KEY_F1 => Key::F1,
            KEY_F2 => Key::F2,
            KEY_F3 => Key::F3,
            KEY_F4 => Key::F4,
            KEY_F5 => Key::F5,
            KEY_F6 => Key::F6,
            KEY_F7 => Key::F7,
            KEY_F8 => Key::F8,
            KEY_F9 => Key::F9,
            KEY_F10 => Key::F10,
            KEY_F11 => Key::F11,
            KEY_F12 => Key::F12,
            0x20..=0x7e => Key::Char(code as u8),
            _ => return None,
        })
    }
}

/// A key change together with the modifier state at the time it happened.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeyEvent {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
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

    /// Decode an `INPUT_KEY` event; returns `None` for other event kinds
    /// or unknown key codes.
    pub fn from_input(ev: &InputEvent) -> Option<KeyEvent> {
        if ev.kind != INPUT_KEY {
            return None;
        }
        let key = Key::from_code(ev.code)?;
        Some(KeyEvent {
            key,
            ctrl: ev.flags & INPUT_MOD_CTRL != 0,
            alt: ev.flags & INPUT_MOD_ALT != 0,
            shift: ev.flags & INPUT_MOD_SHIFT != 0,
            released: ev.value == 0,
        })
    }
}

/// Read up to `events.len()` pending events. When `nonblock` is true the
/// call returns `-EAGAIN` instead of blocking if nothing is queued.
pub fn read(events: &mut [InputEvent], nonblock: bool) -> i64 {
    crate::sys::input_read(events, nonblock)
}

/// Read one batch of events, sleeping briefly when none are queued so the
/// caller can poll without spinning at full speed.
pub fn wait(events: &mut [InputEvent], timeout_ms: u64) -> usize {
    let n = crate::sys::input_read(events, true);
    if n > 0 {
        return n as usize;
    }
    if timeout_ms > 0 {
        crate::sys::sleep_ms(timeout_ms);
    }
    0
}
