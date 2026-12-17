//! Linear framebuffer from Multiboot2 tag 8.

use crate::boot_info;
use crate::font::VGA_FONT_8X16;
use crate::println;
use crate::sync::Mutex;

pub use crate::boot_info::FramebufferInfo;

/// Height in pixels of the GUI title bar at the top of the screen. The
/// text console is rendered below it so console output never paints
/// over the compositor chrome.
pub const TOP_INSET: u32 = 24;

/// Text console geometry, matching the 80x25 VGA text buffer that
/// `vga_buffer.rs` writes to in parallel.
const CONSOLE_COLS: u32 = 80;
const CONSOLE_ROWS: u32 = 25;

/// Standard 16-color VGA palette as 0x00RRGGBB.
const VGA_PALETTE: [u32; 16] = [
    0x000000, 0x0000AA, 0x00AA00, 0x00AAAA, 0xAA0000, 0xAA00AA, 0xAA5500, 0xAAAAAA, 0x555555,
    0x5555FF, 0x55FF55, 0x55FFFF, 0xFF5555, 0xFF55FF, 0xFFFF55, 0xFFFFFF,
];

struct State {
    info: Option<FramebufferInfo>,
}

static FB: Mutex<State> = Mutex::new(State { info: None });

pub fn init_from_boot() {
    let info = boot_info::get().framebuffer;
    if let Some(fb) = info {
        map_framebuffer(&fb);
    }
    FB.lock().info = info;
    if let Some(fb) = info {
        // Boot messages printed before this point only reached the VGA
        // text buffer (0xb8000). Repaint the whole buffer now that the
        // framebuffer is mapped so those lines are visible too.
        crate::vga_buffer::repaint();
        println!(
            "[ ok ] framebuffer {}x{} @ {:#x} pitch {} bpp {}",
            fb.width,
            fb.height,
            fb.addr,
            fb.pitch,
            fb.bpp
        );
    } else {
        println!("[warn] no linear framebuffer (text mode only)");
    }
}

pub fn info() -> Option<FramebufferInfo> {
    FB.lock().info
}

/// Panic-path escape hatch: drop the framebuffer lock so the panic
/// handler's console output can render into the framebuffer even if the
/// fault happened while `console_cell` or `fill_rect` held it.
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

/// Write a 32-bit RGB pixel (0x00RRGGBB). No-op if FB missing or bpp != 32.
pub fn put_pixel(x: u32, y: u32, rgb: u32) {
    let Some(fb) = info() else {
        return;
    };
    if fb.bpp != 32 || x >= fb.width || y >= fb.height {
        return;
    }
    let offset = fb.pitch * y as u64 + x as u64 * 4;
    unsafe {
        *((fb.addr + offset) as *mut u32) = rgb;
    }
}

/// Render one cell of the 80x25 VGA text console into the linear
/// framebuffer, in the region below `TOP_INSET`. `attr` is the raw VGA
/// colour attribute byte (low nibble foreground, high nibble background).
///
/// The glyph is scaled to fill the available area: for the usual
/// 1280x800 boot framebuffer each 8x16 glyph becomes a 16x31 pixel cell,
/// so all 80 columns and 25 rows fit below the title bar.
pub fn console_cell(col: usize, row: usize, byte: u8, attr: u8) {
    let Some(fb) = info() else {
        return;
    };
    let (col, row) = (col as u32, row as u32);
    if fb.bpp != 32
        || col >= CONSOLE_COLS
        || row >= CONSOLE_ROWS
        || fb.width == 0
        || fb.height <= TOP_INSET
    {
        return;
    }
    let cell_w = fb.width / CONSOLE_COLS;
    let cell_h = (fb.height - TOP_INSET) / CONSOLE_ROWS;
    if cell_w == 0 || cell_h == 0 {
        return;
    }

    let fg = VGA_PALETTE[(attr & 0x0f) as usize];
    let bg = VGA_PALETTE[(attr >> 4) as usize];
    let x0 = col * cell_w;
    let y0 = TOP_INSET + row * cell_h;
    let glyph = &VGA_FONT_8X16[byte as usize * 16..byte as usize * 16 + 16];
    let base = fb.addr as *mut u8;

    for dy in 0..cell_h {
        let y = y0 + dy;
        if y >= fb.height {
            break;
        }
        // Glyph row sampled (nearest-neighbour) into cell_h rows.
        let bits = glyph[(dy * 16 / cell_h) as usize];
        let row_ptr = unsafe { base.add(fb.pitch as usize * y as usize) };
        for dx in 0..cell_w {
            let x = x0 + dx;
            if x >= fb.width {
                break;
            }
            let sx = dx * 8 / cell_w;
            let on = (bits >> (7 - sx)) & 1 != 0;
            let rgb = if on { fg } else { bg };
            unsafe {
                (row_ptr.add(x as usize * 4) as *mut u32).write_volatile(rgb);
            }
        }
    }
}

/// Move the rendered text console up by one character cell in a single
/// overlapping copy, so only the bottom row needs to be repainted.
pub fn scroll_console_up() {
    let Some(fb) = info() else {
        return;
    };
    if fb.bpp != 32 || fb.width == 0 || fb.height <= TOP_INSET {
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
        // Destination is below the source, so copying forward lifts each
        // scanline by exactly `cell_h` rows without clobbering unread data.
        core::ptr::copy(base.add(top + shift), base.add(top), total - shift);
    }
}

pub fn fill_rect(x: u32, y: u32, w: u32, h: u32, rgb: u32) {
    for dy in 0..h {
        for dx in 0..w {
            put_pixel(x + dx, y + dy, rgb);
        }
    }
}
