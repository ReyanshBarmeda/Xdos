//! Linear framebuffer from Multiboot2 tag 8.
//!
//! `Fb` is a plain `Copy` snapshot of the framebuffer description and its
//! pre-validated colour layout. The display path fetches it with `info()`,
//! encodes XRGB8888 backbuffer pixels with `encode()` and writes them to
//! the hardware buffer with `write_pixel_encoded()`. Direct RGB modes at
//! 16, 24 and 32 bits per pixel are supported, using the channel positions
//! reported by the bootloader - which is what makes the same kernel render
//! on QEMU's 32bpp surface and VirtualBox/BIOS 24bpp VBE modes.

use crate::boot_info;
use crate::println;
use crate::sync::Mutex;

pub use crate::boot_info::FramebufferInfo;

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
}

static FB: Mutex<Option<Fb>> = Mutex::new(None);

pub fn init_from_boot() {
    let info = boot_info::get().framebuffer;
    let Some(raw) = info else {
        *FB.lock() = None;
        println!("[warn] no linear framebuffer (text mode only)");
        return;
    };

    // The firmware gives us a physical address. The boot direct map
    // already covers all of physical memory up to 64 GiB, so use the
    // high-half alias instead of installing low 1:1 mappings that would
    // collide with user address space.
    let physical_addr = raw.addr;
    let mut mapped = raw;
    mapped.addr = crate::memory::phys_to_virt(physical_addr);

    let fb = Fb::from_info(&mapped);
    let supported = fb.supported;
    *FB.lock() = Some(fb);

    if supported {
        println!(
            "[ ok ] framebuffer {}x{} @ {:#x} pitch {} bpp {}",
            raw.width, raw.height, physical_addr, raw.pitch, raw.bpp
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

/// Panic-path escape hatch: drop the framebuffer lock so the panic handler
/// can still read the framebuffer description if the fault happened while
/// the lock was held.
pub unsafe fn force_unlock() {
    FB.force_unlock();
}
