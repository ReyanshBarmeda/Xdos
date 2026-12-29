//! PS/2 auxiliary device (mouse) — polled packets, with IntelliMouse
//! wheel support.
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
    /// Accumulated wheel movement (positive = up) since last `take_wheel`.
    pub wheel: i32,
}

struct Inner {
    packet: [u8; 4],
    idx: usize,
    /// IntelliMouse mode: four-byte packets with a wheel nibble.
    wheel: bool,
}

static MOUSE: Mutex<Inner> = Mutex::new(Inner {
    packet: [0; 4],
    idx: 0,
    wheel: false,
});
static STATE: Mutex<MouseState> = Mutex::new(MouseState {
    x: 0,
    y: 0,
    buttons: 0,
    wheel: 0,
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

/// Wait for one byte from the auxiliary (mouse) port.
unsafe fn read_aux_byte() -> u8 {
    for _ in 0..200_000 {
        let st = inb(STATUS);
        if st & 1 != 0 {
            if st & AUX_DATA_BIT != 0 {
                return inb(DATA);
            }
            // Stray keyboard byte: discard and keep waiting.
            let _ = inb(DATA);
        }
    }
    0
}

/// Send one command byte to the auxiliary (mouse) device and wait for
/// its response byte (usually ACK 0xFA). Commands that send more than
/// one byte (0xF2 get-id: ACK then device id) must read the rest with
/// [`read_aux_byte`].
unsafe fn mouse_cmd(b: u8) -> u8 {
    write_cmd(0xD4);
    write_data(b);
    read_aux_byte()
}

unsafe fn drain_aux(limit: usize) {
    for _ in 0..limit {
        let st = inb(STATUS);
        if st & 1 != 0 && st & AUX_DATA_BIT != 0 {
            let _ = inb(DATA);
        } else {
            break;
        }
    }
}

pub fn init() {
    let wheel;
    unsafe {
        write_cmd(0xA8); // enable aux port
        write_cmd(0x20); // read controller configuration byte
        io_wait();
        let status = inb(DATA);
        write_cmd(0x60); // write configuration byte: enable aux clock/IRQ
        write_data(status | 2);
        io_wait();
        drain_aux(64);

        // Reset to defaults, then the IntelliMouse "magic" sample-rate
        // sequence (200, 100, 80) so wheel mice switch to 4-byte packets.
        let _ = mouse_cmd(0xF6);
        let _ = mouse_cmd(0xF3);
        let _ = mouse_cmd(200);
        let _ = mouse_cmd(0xF3);
        let _ = mouse_cmd(100);
        let _ = mouse_cmd(0xF3);
        let _ = mouse_cmd(80);
        let _ = mouse_cmd(0xF2); // ACK
        let id = read_aux_byte(); // device id: 3/4 = IntelliMouse wheel
        wheel = id == 3 || id == 4;
        {
            let mut inner = MOUSE.lock();
            inner.wheel = wheel;
            inner.idx = 0;
        }
        let _ = mouse_cmd(0xF4); // enable streaming
        // Drain the ACK and any stray status bytes so the first packet
        // seen by poll() is aligned.
        io_wait();
        drain_aux(64);
    }
    println!(
        "[ ok ] PS/2 mouse enabled (polled, IntelliMouse wheel: {})",
        if wheel { "yes" } else { "no" }
    );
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
            let need = if inner.wheel { 4 } else { 3 };
            if inner.idx == need {
                inner.idx = 0;
                let flags = inner.packet[0];
                let dx = inner.packet[1] as i8 as i32;
                let dy = inner.packet[2] as i8 as i32;
                let wheel = if need == 4 {
                    let raw = (inner.packet[3] & 0x0f) as i8;
                    ((raw << 4) >> 4) as i32
                } else {
                    0
                };
                let mut st = STATE.lock();
                st.x += dx;
                st.y -= dy;
                st.buttons = flags & 0x07;
                st.wheel = st.wheel.saturating_add(wheel);
            }
        }
    }
}

pub fn state() -> MouseState {
    *STATE.lock()
}

/// Return and clear the accumulated wheel movement since the last call.
pub fn take_wheel() -> i32 {
    let mut st = STATE.lock();
    let w = st.wheel;
    st.wheel = 0;
    w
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
