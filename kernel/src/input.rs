//! Input event queue for Zeybros ring-3 consumers.
//!
//! Keyboard scancode events come from `keyboard::pop_event`; pointer state
//! comes from the polled PS/2 mouse driver. `pump` converts changes since the
//! previous call into ABI [`InputEvent`] records and appends them to a bounded
//! queue. `SYS_INPUT_READ` drains the queue, blocking on `WaitReason::Input`
//! when it is empty and the caller did not pass `CALL_NONBLOCK`.

use crate::keyboard::{self, Key, KeyEvent};
use crate::mouse;
use crate::sync::Mutex;
use alloc::collections::VecDeque;
use zeybros_abi::types::*;

const CAPACITY: usize = 256;

struct InputState {
    queue: VecDeque<InputEvent>,
    mouse_seen: bool,
    last_x: i32,
    last_y: i32,
    last_buttons: u8,
}

impl InputState {
    const fn new() -> Self {
        InputState {
            queue: VecDeque::new(),
            mouse_seen: false,
            last_x: 0,
            last_y: 0,
            last_buttons: 0,
        }
    }

    fn push(&mut self, ev: InputEvent) {
        if self.queue.len() >= CAPACITY {
            self.queue.pop_front();
        }
        self.queue.push_back(ev);
    }
}

static INPUT: Mutex<InputState> = Mutex::new(InputState::new());

fn key_code(key: Key) -> u32 {
    match key {
        Key::Char(ch) => match ch {
            b'\n' | b'\r' => KEY_ENTER,
            b'\t' => KEY_TAB,
            0x08 => KEY_BACKSPACE,
            0x1B => KEY_ESCAPE,
            other => other as u32,
        },
        Key::Enter => KEY_ENTER,
        Key::Backspace => KEY_BACKSPACE,
        Key::Tab => KEY_TAB,
        Key::Escape => KEY_ESCAPE,
        Key::Up => KEY_UP,
        Key::Down => KEY_DOWN,
        Key::Left => KEY_LEFT,
        Key::Right => KEY_RIGHT,
        Key::Insert => KEY_INSERT,
        Key::Delete => KEY_DELETE,
        Key::Home => KEY_HOME,
        Key::End => KEY_END,
        Key::PageUp => KEY_PAGE_UP,
        Key::PageDown => KEY_PAGE_DOWN,
        Key::F1 => KEY_F1,
        Key::F2 => KEY_F2,
        Key::F3 => KEY_F3,
        Key::F4 => KEY_F4,
        Key::F5 => KEY_F5,
        Key::F6 => KEY_F6,
        Key::F7 => KEY_F7,
        Key::F8 => KEY_F8,
        Key::F9 => KEY_F9,
        Key::F10 => KEY_F10,
        Key::F11 => KEY_F11,
        Key::F12 => KEY_F12,
    }
}

fn key_event_to_abi(ev: KeyEvent) -> InputEvent {
    let mut flags = 0u16;
    if ev.shift {
        flags |= INPUT_MOD_SHIFT;
    }
    if ev.ctrl {
        flags |= INPUT_MOD_CTRL;
    }
    if ev.alt {
        flags |= INPUT_MOD_ALT;
    }
    if keyboard::caps_lock() {
        flags |= INPUT_MOD_CAPS;
    }
    InputEvent {
        kind: INPUT_KEY,
        flags,
        code: key_code(ev.key),
        value: if ev.released { 0 } else { 1 },
        x: 0,
        y: 0,
        reserved: 0,
    }
}

fn button_code(bit: u8) -> Option<u32> {
    match bit {
        0 => Some(BUTTON_LEFT),
        1 => Some(BUTTON_RIGHT),
        2 => Some(BUTTON_MIDDLE),
        _ => None,
    }
}

/// Pull pending keys and mouse state changes into the queue. Safe to call
/// from syscall context with interrupts masked.
pub fn pump() {
    while let Some(ev) = keyboard::pop_event() {
        let abi = key_event_to_abi(ev);
        INPUT.lock().push(abi);
    }

    mouse::poll();
    // Keep the pointer inside the display when one is available.
    let st = match crate::display::info() {
        Some(info) if info.width > 0 && info.height > 0 => {
            mouse::clamp(info.width as i32 - 1, info.height as i32 - 1)
        }
        _ => mouse::state(),
    };
    let wheel = mouse::take_wheel();
    let mut input = INPUT.lock();
    if !input.mouse_seen {
        input.mouse_seen = true;
        input.last_x = st.x;
        input.last_y = st.y;
        input.last_buttons = st.buttons;
    } else if st.x != input.last_x || st.y != input.last_y {
        input.push(InputEvent {
            kind: INPUT_POINTER_MOVE,
            flags: 0,
            code: 0,
            value: 0,
            x: st.x,
            y: st.y,
            reserved: 0,
        });
        input.last_x = st.x;
        input.last_y = st.y;
    }
    let changed = st.buttons ^ input.last_buttons;
    if changed != 0 {
        for bit in 0..3u8 {
            if changed & (1 << bit) == 0 {
                continue;
            }
            let Some(code) = button_code(bit) else {
                continue;
            };
            let pressed = st.buttons & (1 << bit) != 0;
            input.push(InputEvent {
                kind: INPUT_POINTER_BUTTON,
                flags: 0,
                code,
                value: if pressed { 1 } else { 0 },
                x: st.x,
                y: st.y,
                reserved: 0,
            });
        }
        input.last_buttons = st.buttons;
    }
    if wheel != 0 {
        input.push(InputEvent {
            kind: INPUT_POINTER_WHEEL,
            flags: 0,
            code: 0,
            value: wheel,
            x: st.x,
            y: st.y,
            reserved: 0,
        });
    }
}

/// Pump new input and move up to `max` queued events into `out`.
pub fn drain(out: &mut alloc::vec::Vec<InputEvent>, max: usize) {
    pump();
    let mut input = INPUT.lock();
    while out.len() < max {
        let Some(ev) = input.queue.pop_front() else {
            break;
        };
        out.push(ev);
    }
}
