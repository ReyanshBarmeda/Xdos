//! Linear framebuffer from Multiboot2 tag 8, plus the low-level drawing
//! primitives used by the boot console, splash screen and GUI.
//!
//! `Fb` is a plain `Copy` snapshot of the framebuffer description and a
//! few pre-validated colour-layout fields. Callers fetch it once with
//! `info()` and then draw through it without taking any locks per pixel.
//! Direct RGB modes at 16, 24 and 32 bits per pixel are supported, using
//! the channel positions reported by the bootloader — which is what makes
//! the same kernel render on QEMU's 32bpp surface and VirtualBox/BIOS
//! 24bpp VBE modes.

use crate::boot_info;
use crate::font::VGA_FONT_8X16;
use crate::println;
use crate::sync::Mutex;
use core::sync::atomic::{AtomicBool, Ordering};

pub use crate::boot_info::FramebufferInfo;

/// Height in pixels reserved for the legacy text-console title bar while
/// boot messages are still being printed. The desktop GUI replaces the
/// whole screen after the boot splash.
pub const TOP_INSET: u32 = 24;

const CONSOLE_COLS: u32 = 80;
const CONSOLE_ROWS: u32 = 25;

/// Standard 16-colour VGA palette as 0x00RRGGBB.
const VGA_PALETTE: [u32; 16] = [
    0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xAA5500, 0xAAAAAA, 0x555555,
    0x5555FF, 0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
];

static CONSOLE_MIRROR: AtomicBool = AtomicBool::new(true);

/// Whether `println!` output should also be rendered into the graphical
/// console. Turned off once the desktop owns the screen so kernel log
/// lines cannot paint over windows.
pub fn set_console_mirror(on: bool) {
    CONSOLE_MIRROR.store(on, Ordering::Relaxed);
}

pub fn console_mirror_enabled() -> bool {
    CONSOLE_MIRROR.load(Ordering::Relaxed)
}

/// Snapshot of the linear framebuffer. All methods are safe to call on
/// unsupported modes: they simply do nothing.
#[derive(Clone, Copy)]
pub struct Fb {
    pub addr: u64,
    pub width: u32,
    pub height: u32,
    pub pitch: u32,
    pub bpp: u8,
    pub red_pos: u8,
    pub red_size: u8,
    pub green_pos: u8,
    pub green_size: u8,
    pub blue_pos: u8,
    pub blue_size: u8,
    pub supported: bool,
}

impl Fb {
    fn from_info(info: &FramebufferInfo) -> Fb {
        let bytes_pp = (info.bpp as u32).div_ceil(8);
        let min_pitch = u64::from(info.width) * u64::from(bytes_pp);
        let channel_ok = |pos: u8, size: u8, bpp: u8| {
            size >= 1 && size <= 8 && pos < bpp && u16::from(pos) + u16::from(size) <= u16::from(bpp)
        };
        let supported = matches!(info.bpp, 16 | 24 | 32)
            && info.width >= 320
            && info.height >= 200
            && info.pitch >= min_pitch
            && channel_ok(info.red_pos, info.red_size, info.bpp)
            && channel_ok(info.green_pos, info.green_size, info.bpp)
            && channel_ok(info.blue_pos, info.blue_size, info.bpp);

        Fb {
            addr: info.addr,
            width: info.width,
            height: info.height,
            pitch: info.pitch as u32,
            bpp: info.bpp,
            red_pos: info.red_pos,
            red_size: info.red_size,
            green_pos: info.green_pos,
            green_size: info.green_size,
            blue_pos: info.blue_pos,
            blue_size: info.blue_size,
            supported,
        }
    }

    /// Encode an 8-bit-per-channel 0x00RRGGBB colour into a hardware pixel.
    #[inline]
    pub fn encode(&self, rgb: u32) -> u32 {
        // Fast paths for the two byte-per-channel layouts that cover
        // virtually all BIOS VBE and UEFI GOP framebuffers.
        if self.red_pos == 16
            && self.green_pos == 8
            && self.blue_pos == 0
            && self.red_size == 8
            && self.green_size == 8
            && self.blue_size == 8
        {
            return rgb & 0x00ff_ffff;
        }
        if self.red_pos == 11
            && self.green_pos == 5
            && self.blue_pos == 0
            && self.red_size == 5
            && self.green_size == 6
            && self.blue_size == 5
        {
            return (((rgb >> 19) & 0x1f) << 11) | (((rgb >> 10) & 0x3f) << 5) | ((rgb >> 3) & 0x1f);
        }
        let r = ((rgb >> 16) & 0xff) as u32;
        let g = ((rgb >> 8) & 0xff) as u32;
        let b = (rgb & 0xff) as u32;
        let conv = |value: u32, pos: u8, size: u8| -> u32 {
            if size >= 8 {
                value << pos
            } else {
                ((value >> (8 - size)) & ((1u32 << size) - 1)) << pos
            }
        };
        conv(r, self.red_pos, self.red_size)
            | conv(g, self.green_pos, self.green_size)
            | conv(b, self.blue_pos, self.blue_size)
    }

    /// Write one already-encoded pixel. Bounds must be valid.
    #[inline]
    pub unsafe fn write_pixel_encoded(&self, x: u32, y: u32, v: u32) {
        let ptr = (self.addr as *mut u8)
            .add(y as usize * self.pitch as usize + x as usize * (self.bpp as usize >> 3));
        match self.bpp {
            32 => (ptr as *mut u32).write_unaligned(v),
            24 => {
                ptr.write(v as u8);
                ptr.add(1).write((v >> 8) as u8);
                ptr.add(2).write((v >> 16) as u8);
            }
            16 => (ptr as *mut u16).write_unaligned(v as u16),
            _ => {}
        }
    }

    /// Draw one pixel, clipped to the screen.
    #[inline]
    pub fn put_pixel(&self, x: i32, y: i32, rgb: u32) {
        if !self.supported || x < 0 || y < 0 || x >= self.width as i32 || y >= self.height as i32 {
            return;
        }
        let v = self.encode(rgb);
        unsafe { self.write_pixel_encoded(x as u32, y as u32, v) };
    }

    /// Fill a horizontal run of already-encoded pixels. Clips defensively;
    /// hot callers (Canvas) already clip before calling.
    #[inline]
    pub fn fill_span_encoded(&self, x: i32, y: i32, len: i32, v: u32) {
        if !self.supported || len <= 0 || y < 0 || y >= self.height as i32 {
            return;
        }
        let x0 = x.max(0);
        let x1 = (x + len).min(self.width as i32);
        if x0 >= x1 {
            return;
        }
        let w = x1 - x0;
        let row = unsafe { (self.addr as *mut u8).add(y as usize * self.pitch as usize) };
        match self.bpp {
            32 => {
                // Repeating the encoded pixel across both halves of a u64
                // halves the number of store instructions on the hot path.
                let mut p = unsafe { row.add(x0 as usize * 4) };
                let v64 = (v as u64) | ((v as u64) << 32);
                let mut n = w as usize;
                while n >= 2 {
                    unsafe {
                        (p as *mut u64).write_unaligned(v64);
                        p = p.add(8);
                    }
                    n -= 2;
                }
                if n == 1 {
                    unsafe { (p as *mut u32).write_unaligned(v) };
                }
            }
            24 => {
                // For every pixel except the last, a single 4-byte store is
                // safe: its 4th byte lands on the next pixel and is
                // overwritten right after. The final pixel is written byte
                // by byte so we never touch memory past the span.
                let mut p = unsafe { row.add(x0 as usize * 3) };
                let mut n = w;
                while n > 1 {
                    unsafe {
                        (p as *mut u32).write_unaligned(v);
                        p = p.add(3);
                    }
                    n -= 1;
                }
                unsafe {
                    p.write(v as u8);
                    p.add(1).write((v >> 8) as u8);
                    p.add(2).write((v >> 16) as u8);
                }
            }
            16 => {
                let mut p = unsafe { row.add(x0 as usize * 2) };
                let v16 = v as u16;
                let v64 = (v16 as u64)
                    | ((v16 as u64) << 16)
                    | ((v16 as u64) << 32)
                    | ((v16 as u64) << 48);
                let mut n = w as usize;
                while n >= 4 {
                    unsafe {
                        (p as *mut u64).write_unaligned(v64);
                        p = p.add(8);
                    }
                    n -= 4;
                }
                while n > 0 {
                    unsafe {
                        (p as *mut u16).write_unaligned(v16);
                        p = p.add(2);
                    }
                    n -= 1;
                }
            }
            _ => {}
        }
    }

    /// Fill a rectangle with a pre-encoded pixel value.
    pub fn fill_rect_encoded(&self, x: i32, y: i32, w: i32, h: i32, v: u32) {
        if !self.supported || w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = x.saturating_add(w).min(self.width as i32);
        let y1 = y.saturating_add(h).min(self.height as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        for yy in y0..y1 {
            self.fill_span_encoded(x0, yy, x1 - x0, v);
        }
    }

    /// Fill a rectangle with an 0x00RRGGBB colour, clipped to the screen.
    pub fn fill_rect(&self, x: i32, y: i32, w: i32, h: i32, rgb: u32) {
        if !self.supported {
            return;
        }
        let v = self.encode(rgb);
        self.fill_rect_encoded(x, y, w, h, v);
    }

    pub fn clear(&self, rgb: u32) {
        self.fill_rect(0, 0, self.width as i32, self.height as i32, rgb);
    }
}

static FB: Mutex<Option<Fb>> = Mutex::new(None);

pub fn init_from_boot() {
    let info = boot_info::get().framebuffer;
    let Some(raw) = info else {
        *FB.lock() = None;
        println!("[warn] no linear framebuffer (text mode only)");
        return;
    };

    map_framebuffer(&raw);
    let fb = Fb::from_info(&raw);
    if fb.supported {
        fb.clear(0x000000);
    }
    *FB.lock() = Some(fb);

    if fb.supported {
        // Boot messages printed before this point only reached the VGA
        // text shadow. Repaint the whole buffer now that the framebuffer
        // is mapped so those lines are visible too.
        crate::vga_buffer::repaint();
        println!(
            "[ ok ] framebuffer {}x{} @ {:#x} pitch {} bpp {}",
            raw.width, raw.height, raw.addr, raw.pitch, raw.bpp
        );
    } else {
        println!(
            "[warn] framebuffer {}x{} bpp {} not supported (need 16/24/32bpp direct RGB)",
            raw.width, raw.height, raw.bpp
        );
    }
}

/// Snapshot the framebuffer parameters, or `None` when no linear
/// framebuffer was provided by the bootloader.
pub fn info() -> Option<Fb> {
    *FB.lock()
}

/// True when a framebuffer exists and its pixel format is drawable.
pub fn usable() -> bool {
    info().map(|fb| fb.supported).unwrap_or(false)
}

/// Panic-path escape hatch: drop the framebuffer lock so the panic
/// handler's console output can render even if the fault happened while
/// the lock was held.
pub unsafe fn force_unlock() {
    FB.force_unlock();
}

/// The linear framebuffer lives wherever the firmware put it (often well
/// above the 1 GiB boot identity map), so map it 1:1 before anyone draws.
/// Pages that are already mapped (a framebuffer below 1 GiB) are skipped.
fn map_framebuffer(fb: &FramebufferInfo) {
    use crate::memory::{self, PAGE_NO_EXECUTE, PAGE_PRESENT, PAGE_WRITABLE};
    let bytes = fb.pitch.saturating_mul(u64::from(fb.height));
    let start = fb.addr & !(memory::PAGE_SIZE - 1);
    let end = fb.addr.saturating_add(bytes);
    let mut virt = start;
    while virt < end {
        let _ = memory::map_page(virt, virt, PAGE_PRESENT | PAGE_WRITABLE | PAGE_NO_EXECUTE);
        virt += memory::PAGE_SIZE;
    }
}

/// Render one cell of the 80x25 boot text console into the linear
/// framebuffer, below `TOP_INSET`. `attr` is the raw VGA colour byte.
pub fn console_cell(col: usize, row: usize, byte: u8, attr: u8) {
    let Some(fb) = info() else {
        return;
    };
    if !fb.supported {
        return;
    }
    let (col, row) = (col as u32, row as u32);
    if col >= CONSOLE_COLS || row >= CONSOLE_ROWS || fb.height <= TOP_INSET {
        return;
    }
    let cell_w = fb.width / CONSOLE_COLS;
    let cell_h = (fb.height - TOP_INSET) / CONSOLE_ROWS;
    if cell_w == 0 || cell_h == 0 {
        return;
    }

    let fg = fb.encode(VGA_PALETTE[(attr & 0x0f) as usize]);
    let bg = fb.encode(VGA_PALETTE[(attr >> 4) as usize]);
    let x0 = col * cell_w;
    let y0 = TOP_INSET + row * cell_h;
    let glyph = &VGA_FONT_8X16[byte as usize * 16..byte as usize * 16 + 16];
    let span = cell_w.min(fb.width.saturating_sub(x0));
    if span == 0 {
        return;
    }

    for dy in 0..cell_h {
        let y = y0 + dy;
        if y >= fb.height {
            break;
        }
        fb.fill_span_encoded(x0 as i32, y as i32, span as i32, bg);
        let bits = glyph[(dy * 16 / cell_h) as usize];
        if bits == 0 {
            continue;
        }
        for bit in 0..8u32 {
            if bits & (0x80 >> bit) != 0 {
                let dx0 = bit * span / 8;
                let dx1 = (bit + 1) * span / 8;
                if dx1 > dx0 {
                    fb.fill_span_encoded(x0 as i32 + dx0 as i32, y as i32, (dx1 - dx0) as i32, fg);
                }
            }
        }
    }
}

/// Move the rendered text console up by one character cell in a single
/// overlapping copy, then blank the bottom row.
pub fn scroll_console_up() {
    let Some(fb) = info() else {
        return;
    };
    if !fb.supported || fb.width == 0 || fb.height <= TOP_INSET {
        return;
    }
    let cell_h = (fb.height - TOP_INSET) / CONSOLE_ROWS;
    if cell_h == 0 {
        return;
    }
    let pitch = fb.pitch as usize;
    let top = TOP_INSET as usize * pitch;
    let shift = cell_h as usize * pitch;
    let total = (fb.height as usize - TOP_INSET as usize) * pitch;
    if shift >= total {
        return;
    }
    let base = fb.addr as *mut u8;
    unsafe {
        core::ptr::copy(base.add(top + shift), base.add(top), total - shift);
        let blank = fb.encode(0x000000);
        let blank_start = fb.height as usize - cell_h as usize;
        for y in blank_start..fb.height as usize {
            fb.fill_span_encoded(0, y as i32, fb.width as i32, blank);
        }
    }
}

/// Legacy helper retained for callers that just want one pixel on screen.
pub fn put_pixel(x: u32, y: u32, rgb: u32) {
    if let Some(fb) = info() {
        fb.put_pixel(x as i32, y as i32, rgb);
    }
}

/// Legacy helper retained for callers that want a rectangle on screen.
pub fn fill_rect(x: u32, y: u32, w: u32, h: u32, rgb: u32) {
    if let Some(fb) = info() {
        fb.fill_rect(x as i32, y as i32, w as i32, h as i32, rgb);
    }
}
