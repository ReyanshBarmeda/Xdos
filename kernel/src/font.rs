//! Embedded 8x16 bitmap font for rendering the VGA text console into a
//! linear framebuffer.
//!
//! Data is `assets/vga8x16.bin`: IBM VGA/MCGA 8x16 font (CP437, 256
//! glyphs, 16 bytes each, one byte per scanline, MSB = leftmost pixel),
//! taken from the "vga-text-mode-fonts" collection:
//! https://github.com/viler-int10h/vga-text-mode-fonts (FONTS/PC-IBM/VGA8.F16).

pub static VGA_FONT_8X16: &[u8; 4096] = include_bytes!("../../assets/vga8x16.bin");
