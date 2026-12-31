//! Shared XRGB8888 display backbuffer for Zeybros ring-3 compositors.
//!
//! The kernel allocates one 4 KiB frame per 1024 pixels (`width * height *
//! 4` bytes total) and keeps a reference in the shared-frame table. A user
//! process maps those same physical frames read/write with `SYS_DISPLAY_MAP`;
//! `SYS_DISPLAY_PRESENT` copies damaged rectangles from the backbuffer into
//! the boot framebuffer, converting the colour layout on the way.

use crate::address_space::AddressSpace;
use crate::framebuffer::Fb;
use crate::memory::{self, MapError, PAGE_SIZE};
use crate::sync::Mutex;
use alloc::vec::Vec;
use zeybros_abi::types::{DamageRect, DisplayInfo, DISPLAY_FORMAT_XRGB8888};

/// Fixed user virtual address where the backbuffer is mapped. 64 TiB sits
/// below the kernel task-stack region and clear of the stack, Win32 virtual
/// search area and ELF/PE image bases.
pub const BACKBUFFER_VA: u64 = 0x0000_4000_0000_0000;

struct DisplayState {
    enabled: bool,
    info: DisplayInfo,
    /// Physical base address of each 4 KiB backbuffer frame. The kernel
    /// holds one shared-frame reference for every entry.
    frames: Vec<u64>,
}

impl DisplayState {
    const fn disabled() -> Self {
        DisplayState {
            enabled: false,
            info: DisplayInfo {
                width: 0,
                height: 0,
                stride: 0,
                format: DISPLAY_FORMAT_XRGB8888,
            },
            frames: Vec::new(),
        }
    }
}

static DISPLAY: Mutex<DisplayState> = Mutex::new(DisplayState::disabled());

/// Allocate the shared backbuffer once, after the framebuffer is known.
pub fn init() {
    let Some(fb) = crate::framebuffer::info() else {
        *DISPLAY.lock() = DisplayState::disabled();
        return;
    };
    if !fb.supported || fb.width == 0 || fb.height == 0 {
        *DISPLAY.lock() = DisplayState::disabled();
        return;
    }
    let info = DisplayInfo {
        width: fb.width,
        height: fb.height,
        stride: fb.width,
        format: DISPLAY_FORMAT_XRGB8888,
    };
    let total_bytes = fb.width as u64 * fb.height as u64 * 4;
    let frame_count = total_bytes.div_ceil(PAGE_SIZE) as usize;
    let mut frames = Vec::with_capacity(frame_count);
    for _ in 0..frame_count {
        let Some(phys) = memory::allocate_frame() else {
            for f in frames {
                memory::release_frame(f);
            }
            *DISPLAY.lock() = DisplayState::disabled();
            crate::serial_println!("[warn] display backbuffer allocation failed");
            return;
        };
        // The kernel keeps the first reference; each process mapping adds
        // another one via `AddressSpace::map_shared_page`.
        memory::share_frame(phys);
        frames.push(phys);
    }
    let mut state = DISPLAY.lock();
    state.enabled = true;
    state.info = info;
    state.frames = frames;
    drop(state);
    crate::println!(
        "[ ok ] display backbuffer {}x{} XRGB8888 ({} KiB, {} frames)",
        info.width,
        info.height,
        total_bytes / 1024,
        frame_count
    );
}

pub fn info() -> Option<DisplayInfo> {
    let state = DISPLAY.lock();
    if state.enabled {
        Some(state.info)
    } else {
        None
    }
}

/// Number of bytes a process maps for the backbuffer (page rounded).
pub fn mapping_size(info: DisplayInfo) -> u64 {
    (info.width as u64 * info.height as u64 * 4).div_ceil(PAGE_SIZE) * PAGE_SIZE
}

/// Map the shared backbuffer into `aspace` at [`BACKBUFFER_VA`]. On failure
/// only pages actually mapped by this call are rolled back.
pub fn map_backbuffer(aspace: &mut AddressSpace) -> Result<u64, MapError> {
    let frames = {
        let state = DISPLAY.lock();
        if !state.enabled {
            return Err(MapError::InvalidAddress);
        }
        state.frames.clone()
    };
    // Refuse to disturb an existing mapping in the destination range.
    for (i, _) in frames.iter().enumerate() {
        let virt = BACKBUFFER_VA + i as u64 * PAGE_SIZE;
        if aspace.is_user_page_mapped(virt) {
            return Err(MapError::AlreadyMapped);
        }
    }
    let mut mapped = 0usize;
    for (i, &phys) in frames.iter().enumerate() {
        let virt = BACKBUFFER_VA + i as u64 * PAGE_SIZE;
        if let Err(e) = aspace.map_shared_page(virt, phys, true, false) {
            if mapped > 0 {
                aspace.free_user_range(BACKBUFFER_VA, mapped as u64 * PAGE_SIZE);
            }
            return Err(e);
        }
        mapped += 1;
    }
    Ok(BACKBUFFER_VA)
}

/// Clip a signed damage rectangle to the display bounds. Returns
/// `(x0, y0, x1, y1)` in half-open pixel coordinates.
fn clip_rect(r: DamageRect, width: u32, height: u32) -> Option<(u32, u32, u32, u32)> {
    if r.width <= 0 || r.height <= 0 {
        return None;
    }
    let x0 = r.x.max(0) as i64;
    let y0 = r.y.max(0) as i64;
    let x1 = (r.x as i64 + r.width as i64).clamp(0, width as i64);
    let y1 = (r.y as i64 + r.height as i64).clamp(0, height as i64);
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    Some((x0 as u32, y0 as u32, x1 as u32, y1 as u32))
}

/// Copy the damaged rectangles (or the whole screen when `rects` is empty)
/// from the shared backbuffer into the physical framebuffer.
pub fn present(rects: &[DamageRect]) -> Result<(), i64> {
    let (info, frames) = {
        let state = DISPLAY.lock();
        if !state.enabled {
            return Err(-zeybros_abi::syscall::ENODEV);
        }
        (state.info, state.frames.clone())
    };
    let Some(fb) = crate::framebuffer::info() else {
        return Err(-zeybros_abi::syscall::ENODEV);
    };
    if !fb.supported {
        return Err(-zeybros_abi::syscall::ENODEV);
    }
    if rects.is_empty() {
        let full = DamageRect {
            x: 0,
            y: 0,
            width: info.width as i32,
            height: info.height as i32,
        };
        copy_rect(&fb, &info, &frames, full);
    } else {
        for &r in rects {
            copy_rect(&fb, &info, &frames, r);
        }
    }
    Ok(())
}

fn copy_rect(fb: &Fb, info: &DisplayInfo, frames: &[u64], rect: DamageRect) {
    let Some((x0, y0, x1, y1)) = clip_rect(rect, info.width, info.height) else {
        return;
    };
    for y in y0..y1 {
        let row = y * info.stride;
        for x in x0..x1 {
            let pixel = row + x;
            let frame_index = (pixel / 1024) as usize;
            let Some(&phys) = frames.get(frame_index) else {
                return;
            };
            let in_frame = (pixel % 1024) as usize;
            let rgb = unsafe {
                (memory::phys_to_virt(phys) as *const u32)
                    .add(in_frame)
                    .read()
            };
            let encoded = fb.encode(rgb & 0x00ff_ffff);
            unsafe {
                fb.write_pixel_encoded(x, y, encoded);
            }
        }
    }
}
