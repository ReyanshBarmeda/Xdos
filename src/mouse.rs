//! PS/2 auxiliary device (mouse) — polled 3-byte packets.
//!
//! The controller is enabled for streaming but the aux IRQ (IRQ12) is
//! left masked; the desktop loop drains packets from the controller
//! status port on every frame instead. This keeps input handling simple
//! and avoids taking locks in another interrupt handler.

use crate::cpu::{inb, io_wait, outb};
use crate::println;
use crate::sync::Mutex;

const DATA: u16 = 0x60;
const STATUS: u16 = 0x64;
const CMD: u16 = 0x64;
const AUX_DATA_BIT: u8 = 0x20;

#[derive(Clone, Copy, Debug, Default)]
pub struct MouseState {
    pub x: i32,
    pub y: i32,
    /// Bit 0 = left, bit 1 = right, bit 2 = middle.
    pub buttons: u8,
}

struct Inner {
    packet: [u8; 3],
    idx: usize,
}

static MOUSE: Mutex<Inner> = Mutex::new(Inner {
    packet: [0; 3],
    idx: 0,
});
static STATE: Mutex<MouseState> = Mutex::new(MouseState {
    x: 0,
    y: 0,
    buttons: 0,
});

unsafe fn wait_write() {
    for _ in 0..100_000 {
        if inb(STATUS) & 2 == 0 {
            return;
        }
    }
}

unsafe fn write_cmd(b: u8) {
    wait_write();
    outb(CMD, b);
}

unsafe fn write_data(b: u8) {
    wait_write();
    outb(DATA, b);
}

pub fn init() {
    unsafe {
        write_cmd(0xA8); // enable aux port
        write_cmd(0x20); // read controller configuration byte
        io_wait();
        let status = inb(DATA);
        write_cmd(0x60); // write configuration byte: enable aux clock/IRQ
        write_data(status | 2);
        write_cmd(0xD4); // next byte goes to the mouse
        write_data(0xF4); // enable streaming
        // Drain the ACK (0xFA) and any stray buttons/status bytes so the
        // first three-byte packet seen by poll() is aligned.
        for _ in 0..100_000 {
            let st = inb(STATUS);
            if st & 1 != 0 && st & AUX_DATA_BIT != 0 {
                let _ = inb(DATA);
            } else if st & 1 == 0 {
                break;
            }
        }
    }
    println!("[ ok ] PS/2 mouse enabled (polled)");
}

pub fn poll() {
    unsafe {
        loop {
            let status = inb(STATUS);
            // Bit 0: controller has a byte for us. Bit 5: that byte came
            // from the auxiliary (mouse) port rather than the keyboard.
            // Leave keyboard bytes for the IRQ1 handler.
            if status & 1 == 0 || status & AUX_DATA_BIT == 0 {
                break;
            }
            let b = inb(DATA);
            let mut inner = MOUSE.lock();
            if inner.idx == 0 && b & 0x08 == 0 {
                // First byte of a PS/2 packet always has bit 3 set; drop
                // stray bytes instead of misaligning every later packet.
                continue;
            }
            let idx = inner.idx;
            inner.packet[idx] = b;
            inner.idx += 1;
            if inner.idx == 3 {
                inner.idx = 0;
                let flags = inner.packet[0];
                let dx = inner.packet[1] as i8 as i32;
                let dy = inner.packet[2] as i8 as i32;
                let mut st = STATE.lock();
                st.x += dx;
                st.y -= dy;
                st.buttons = flags & 0x07;
            }
        }
    }
}

pub fn state() -> MouseState {
    *STATE.lock()
}

/// Keep the pointer inside the screen so relative motion can never lose
/// the cursor off an edge.
pub fn clamp(max_x: i32, max_y: i32) -> MouseState {
    let mut st = STATE.lock();
    if max_x >= 0 {
        st.x = st.x.clamp(0, max_x);
    }
    if max_y >= 0 {
        st.y = st.y.clamp(0, max_y);
    }
    *st
}

/// Warp the pointer to an absolute position (used when the desktop starts).
pub fn set_position(x: i32, y: i32) {
    let mut st = STATE.lock();
    st.x = x;
    st.y = y;
}
