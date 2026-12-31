//! Plain-old-data types shared between the Xdos kernel and Zeybros
//! userland. Fixed layout (`#[repr(C)]`), no pointers, no padding
//! surprises; every field is documented with its unit.

/// Pixel format of the display backbuffer: one `u32` per pixel holding
/// `0x00RRGGBB` (the top byte is ignored on present).
pub const DISPLAY_FORMAT_XRGB8888: u32 = 1;

/// `SYS_DISPLAY_INFO` result.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct DisplayInfo {
    /// Width of the backbuffer and physical display, in pixels.
    pub width: u32,
    /// Height of the backbuffer and physical display, in pixels.
    pub height: u32,
    /// Distance between the start of consecutive rows, in pixels.
    pub stride: u32,
    /// One of the `DISPLAY_FORMAT_*` constants.
    pub format: u32,
}

/// A damaged rectangle in display coordinates. Negative or overflowing
/// rectangles are clipped by the kernel.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct DamageRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

/// `SYS_CLOCK` result: monotonic uptime together with the wall-clock date
/// and time read from the RTC.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ClockInfo {
    /// Milliseconds since boot (monotonic).
    pub uptime_ms: u64,
    /// Wall-clock year (for example 2026).
    pub year: u16,
    /// Month, 1..=12.
    pub month: u8,
    /// Day of month, 1..=31.
    pub day: u8,
    /// Hour, 0..=23.
    pub hour: u8,
    /// Minute, 0..=59.
    pub minute: u8,
    /// Second, 0..=59.
    pub second: u8,
    /// Reserved for future expansion; always 0.
    pub reserved: u8,
}

/// Regular file (`StatInfo::kind`).
pub const FILE_KIND_FILE: u32 = 1;
/// Directory (`StatInfo::kind`).
pub const FILE_KIND_DIR: u32 = 2;

/// `SYS_STAT` result: metadata and last-modified time of a path.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct StatInfo {
    /// File size in bytes (0 for directories).
    pub size: u64,
    /// Filesystem attribute bits.
    pub attrs: u32,
    /// One of `FILE_KIND_*`.
    pub kind: u32,
    /// Last-modified year.
    pub year: u16,
    /// Last-modified month, 1..=12.
    pub month: u8,
    /// Last-modified day of month, 1..=31.
    pub day: u8,
    /// Last-modified hour, 0..=23.
    pub hour: u8,
    /// Last-modified minute, 0..=59.
    pub minute: u8,
    /// Last-modified second, 0..=59.
    pub second: u8,
    /// Reserved for future expansion; always 0.
    pub reserved: u8,
}

// --- Input events ----------------------------------------------------
pub const INPUT_KEY: u16 = 1;
pub const INPUT_POINTER_MOVE: u16 = 2;
pub const INPUT_POINTER_BUTTON: u16 = 3;
pub const INPUT_POINTER_WHEEL: u16 = 4;

// Modifier bits carried in `InputEvent::flags` for key events.
pub const INPUT_MOD_SHIFT: u16 = 1 << 0;
pub const INPUT_MOD_CTRL: u16 = 1 << 1;
pub const INPUT_MOD_ALT: u16 = 1 << 2;
pub const INPUT_MOD_CAPS: u16 = 1 << 3;

// Key codes. Printable ASCII keys use their code point directly (with
// Shift applied); control keys use their ASCII control code; the rest
// start at `KEY_NONASCII`.
pub const KEY_BACKSPACE: u32 = 0x08;
pub const KEY_TAB: u32 = 0x09;
pub const KEY_ENTER: u32 = 0x0D;
pub const KEY_ESCAPE: u32 = 0x1B;
pub const KEY_UP: u32 = 0x100;
pub const KEY_DOWN: u32 = 0x101;
pub const KEY_LEFT: u32 = 0x102;
pub const KEY_RIGHT: u32 = 0x103;
pub const KEY_HOME: u32 = 0x104;
pub const KEY_END: u32 = 0x105;
pub const KEY_PAGE_UP: u32 = 0x106;
pub const KEY_PAGE_DOWN: u32 = 0x107;
pub const KEY_INSERT: u32 = 0x108;
pub const KEY_DELETE: u32 = 0x109;
pub const KEY_F1: u32 = 0x110;
pub const KEY_F2: u32 = 0x111;
pub const KEY_F3: u32 = 0x112;
pub const KEY_F4: u32 = 0x113;
pub const KEY_F5: u32 = 0x114;
pub const KEY_F6: u32 = 0x115;
pub const KEY_F7: u32 = 0x116;
pub const KEY_F8: u32 = 0x117;
pub const KEY_F9: u32 = 0x118;
pub const KEY_F10: u32 = 0x119;
pub const KEY_F11: u32 = 0x11A;
pub const KEY_F12: u32 = 0x11B;

// Pointer button codes carried in `InputEvent::code` for
// `INPUT_POINTER_BUTTON`; `InputEvent::value` is 1 on press, 0 on release.
pub const BUTTON_LEFT: u32 = 1;
pub const BUTTON_RIGHT: u32 = 2;
pub const BUTTON_MIDDLE: u32 = 3;

/// One input event produced by `SYS_INPUT_READ`.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct InputEvent {
    /// `INPUT_*`
    pub kind: u16,
    /// Modifier bits (`INPUT_MOD_*`) for key events, otherwise 0.
    pub flags: u16,
    /// Key code, button code, or unused for move/wheel.
    pub code: u32,
    /// 1/0 for key and button events; wheel notches for wheel events.
    pub value: i32,
    /// Pointer position in display pixels for pointer events, else 0.
    pub x: i32,
    /// Pointer position in display pixels for pointer events, else 0.
    pub y: i32,
    /// Reserved for future expansion; always 0.
    pub reserved: u32,
}

/// Handle pair filled in by `SYS_CHANNEL_CREATE`: both endpoints are
/// full-duplex; bytes sent on one are received on the other.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct ChannelPair {
    pub a: u64,
    pub b: u64,
}

/// Standard stream handles passed as `stdio_ptr` to `SYS_SPAWN`. The
/// kernel duplicates them into the child's handles 0, 1 and 2.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct StdioHandles {
    pub stdin: u64,
    pub stdout: u64,
    pub stderr: u64,
}
