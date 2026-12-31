//! Access to the kernel's shared display backbuffer.

use zeybros_abi::types::{DamageRect, DisplayInfo, DISPLAY_FORMAT_XRGB8888};

/// An open mapping of the 32bpp XRGB8888 display backbuffer.
pub struct Display {
    pub info: DisplayInfo,
    base: *mut u32,
}

impl Display {
    /// Map the display; fails with `-ENODEV` when no framebuffer exists
    /// or the format is not XRGB8888.
    pub fn open() -> Result<Display, i64> {
        let info = crate::sys::display_info()?;
        if info.format != DISPLAY_FORMAT_XRGB8888 || info.width == 0 || info.height == 0 {
            return Err(-zeybros_abi::syscall::ENODEV);
        }
        let base = crate::sys::display_map()? as *mut u32;
        Ok(Display { info, base })
    }

    /// Raw pointer to the first pixel of the backbuffer.
    pub fn base(&self) -> *mut u32 {
        self.base
    }

    pub fn width(&self) -> i32 {
        self.info.width as i32
    }

    pub fn height(&self) -> i32 {
        self.info.height as i32
    }

    pub fn stride(&self) -> i32 {
        self.info.stride as i32
    }

    /// Flush the whole backbuffer to the physical display.
    pub fn present_all(&self) -> i64 {
        let r = DamageRect {
            x: 0,
            y: 0,
            width: self.width(),
            height: self.height(),
        };
        crate::sys::display_present(&[r])
    }

    /// Flush only the given screen rectangles.
    pub fn present(&self, rects: &[DamageRect]) -> i64 {
        crate::sys::display_present(rects)
    }
}
