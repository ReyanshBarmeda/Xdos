//! 2D drawing for Zeybros graphical programs.
//!
//! Everything is drawn straight into a 32bpp XRGB8888 surface through a
//! lightweight `Canvas` that clips in local coordinates. Drawing never
//! allocates, so compositors and apps can repaint damaged regions cheaply.

#![no_std]

mod font;

pub use font::VGA_FONT_8X16;

/// 0x00RRGGBB colour.
pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    ((r as u32) << 16) | ((g as u32) << 8) | (b as u32)
}

/// Blend two 0x00RRGGBB colours; `t` is 0..=256 (0 = `a`, 256 = `b`).
pub fn mix(a: u32, b: u32, t: u32) -> u32 {
    let t = t.min(256);
    let inv = 256 - t;
    let blend = |shift: u32| -> u32 {
        let ca = (a >> shift) & 0xff;
        let cb = (b >> shift) & 0xff;
        ((ca * inv + cb * t) >> 8).min(255)
    };
    (blend(16) << 16) | (blend(8) << 8) | blend(0)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }

    pub const fn empty() -> Rect {
        Rect { x: 0, y: 0, w: 0, h: 0 }
    }

    pub fn is_empty(&self) -> bool {
        self.w <= 0 || self.h <= 0
    }

    pub fn right(&self) -> i32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }

    pub fn contains(&self, px: i32, py: i32) -> bool {
        px >= self.x && py >= self.y && px < self.x + self.w && py < self.y + self.h
    }

    pub fn intersect(&self, other: Rect) -> Rect {
        let x0 = self.x.max(other.x);
        let y0 = self.y.max(other.y);
        let x1 = self.right().min(other.right());
        let y1 = self.bottom().min(other.bottom());
        if x1 <= x0 || y1 <= y0 {
            Rect::empty()
        } else {
            Rect::new(x0, y0, x1 - x0, y1 - y0)
        }
    }

    pub fn inset(&self, dx: i32, dy: i32) -> Rect {
        Rect::new(self.x + dx, self.y + dy, self.w - 2 * dx, self.h - 2 * dy)
    }
}

/// A writable XRGB8888 pixel buffer (`0x00RRGGBB` per pixel, one u32 per
/// pixel, rows `stride` pixels apart).
pub struct Surface {
    base: *mut u32,
    width: i32,
    height: i32,
    stride: i32,
}

impl Surface {
    /// Wrap a pixel buffer. The caller must keep the memory mapped and
    /// valid for the lifetime of the surface.
    ///
    /// # Safety
    /// `base` must be valid for writes covering `stride * height` pixels.
    pub unsafe fn from_raw(base: *mut u32, width: i32, height: i32, stride: i32) -> Surface {
        Surface {
            base,
            width,
            height,
            stride,
        }
    }

    pub fn width(&self) -> i32 {
        self.width
    }

    pub fn height(&self) -> i32 {
        self.height
    }

    pub fn stride(&self) -> i32 {
        self.stride
    }

    pub fn bounds(&self) -> Rect {
        Rect::new(0, 0, self.width, self.height)
    }

    /// Write one pixel with the colour masked to XRGB8888. Out-of-bounds
    /// writes are ignored.
    #[inline]
    pub fn put_pixel(&self, x: i32, y: i32, rgb: u32) {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return;
        }
        let offset = y as usize * self.stride as usize + x as usize;
        unsafe {
            self.base.add(offset).write(rgb & 0x00ff_ffff);
        }
    }

    /// Fill a horizontal run of pixels with an already-masked
    /// `0x00RRGGBB` colour. Clips defensively.
    #[inline]
    pub fn fill_span(&self, x: i32, y: i32, len: i32, v: u32) {
        if len <= 0 || y < 0 || y >= self.height {
            return;
        }
        let x0 = x.max(0);
        let x1 = (x + len).min(self.width);
        if x0 >= x1 {
            return;
        }
        let v = v & 0x00ff_ffff;
        let mut p = unsafe {
            self.base
                .add(y as usize * self.stride as usize + x0 as usize)
        };
        let mut n = (x1 - x0) as usize;
        // Repeating the pixel across both halves of a u64 halves the store
        // count on the hot path.
        let v64 = (v as u64) | ((v as u64) << 32);
        while n >= 2 {
            unsafe {
                (p as *mut u64).write_unaligned(v64);
                p = p.add(2);
            }
            n -= 2;
        }
        if n == 1 {
            unsafe {
                p.write(v);
            }
        }
    }

    /// Fill a rectangle with an 0x00RRGGBB colour, clipped to the surface.
    pub fn fill_rect(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = x.saturating_add(w).min(self.width);
        let y1 = y.saturating_add(h).min(self.height);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let v = color & 0x00ff_ffff;
        for yy in y0..y1 {
            self.fill_span(x0, yy, x1 - x0, v);
        }
    }

    pub fn clear(&self, color: u32) {
        self.fill_rect(0, 0, self.width, self.height, color);
    }
}

#[derive(Clone, Copy)]
pub struct Canvas<'a> {
    pub fb: &'a Surface,
    pub ox: i32,
    pub oy: i32,
    /// Clip rectangle in canvas-local coordinates.
    pub clip: Rect,
}

impl<'a> Canvas<'a> {
    /// Canvas whose local origin is (ox, oy) in surface coordinates and
    /// whose content area is `width x height`, clipped to `clip_surface`.
    pub fn new(
        fb: &'a Surface,
        ox: i32,
        oy: i32,
        width: i32,
        height: i32,
        clip_surface: Rect,
    ) -> Canvas<'a> {
        let screen = fb.bounds();
        let area = Rect::new(ox, oy, width, height).intersect(screen);
        let visible = area.intersect(clip_surface);
        let clip = if visible.is_empty() {
            Rect::empty()
        } else {
            Rect::new(visible.x - ox, visible.y - oy, visible.w, visible.h)
        };
        Canvas { fb, ox, oy, clip }
    }

    /// Full-surface root canvas clipped to `clip_surface`.
    pub fn root(fb: &'a Surface, clip_surface: Rect) -> Canvas<'a> {
        Canvas::new(fb, 0, 0, fb.width(), fb.height(), clip_surface)
    }

    /// Restrict this canvas to a sub-rectangle (same local coordinates).
    pub fn sub(&self, rect: Rect) -> Canvas<'a> {
        Canvas {
            fb: self.fb,
            ox: self.ox,
            oy: self.oy,
            clip: self.clip.intersect(rect),
        }
    }

    pub fn with_clip(&self, clip: Rect) -> Canvas<'a> {
        Canvas {
            fb: self.fb,
            ox: self.ox,
            oy: self.oy,
            clip,
        }
    }

    #[inline]
    pub fn put_pixel(&self, x: i32, y: i32, color: u32) {
        if self.clip.contains(x, y) {
            self.fb.put_pixel(self.ox + x, self.oy + y, color);
        }
    }

    pub fn fill_rect(&self, x: i32, y: i32, w: i32, h: i32, color: u32) {
        let r = Rect::new(x, y, w, h).intersect(self.clip);
        if !r.is_empty() {
            self.fb
                .fill_rect(self.ox + r.x, self.oy + r.y, r.w, r.h, color);
        }
    }

    pub fn clear(&self, color: u32) {
        self.fill_rect(self.clip.x, self.clip.y, self.clip.w, self.clip.h, color);
    }

    pub fn fill_encoded(&self, x0: i32, y: i32, x1: i32, v: u32) {
        let xa = x0.max(self.clip.x);
        let xb = x1.min(self.clip.right());
        if xa < xb && y >= self.clip.y && y < self.clip.bottom() {
            self.fb.fill_span(self.ox + xa, self.oy + y, xb - xa, v);
        }
    }

    /// Vertical gradient from `top` to `bottom` over the full height `h`.
    pub fn vgradient(&self, x: i32, y: i32, w: i32, h: i32, top: u32, bottom: u32) {
        let r = Rect::new(x, y, w, h).intersect(self.clip);
        if r.is_empty() {
            return;
        }
        let span = (h - 1).max(1);
        for yy in r.y..r.bottom() {
            let t = (((yy - y) as u32) * 256) / (span as u32);
            let color = mix(top, bottom, t.min(256));
            self.fb.fill_rect(self.ox + r.x, self.oy + yy, r.w, 1, color);
        }
    }

    pub fn round_rect(&self, x: i32, y: i32, w: i32, h: i32, r: i32, color: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        let r = r.max(0).min(w / 2).min(h / 2);
        if r == 0 {
            self.fill_rect(x, y, w, h, color);
            return;
        }
        self.fill_rect(x + r, y, w - 2 * r, h, color);
        self.fill_rect(x, y + r, r, h - 2 * r, color);
        self.fill_rect(x + w - r, y + r, r, h - 2 * r, color);
        // Quarter-circle corners, tested in doubled fixed-point space.
        let limit = 4 * r * r;
        let two_r = 2 * r;
        for py in 0..r {
            for px in 0..r {
                let dx = two_r - 2 * px - 1;
                let dy = two_r - 2 * py - 1;
                if dx * dx + dy * dy <= limit {
                    self.put_pixel(x + px, y + py, color);
                    self.put_pixel(x + w - 1 - px, y + py, color);
                    self.put_pixel(x + px, y + h - 1 - py, color);
                    self.put_pixel(x + w - 1 - px, y + h - 1 - py, color);
                }
            }
        }
    }

    /// Rounded rectangle border: `border` pixels thick, interior filled
    /// with `inner`.
    pub fn round_rect_outline(
        &self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        r: i32,
        border: i32,
        border_color: u32,
        inner: u32,
    ) {
        self.round_rect(x, y, w, h, r, border_color);
        if w > 2 * border && h > 2 * border {
            self.round_rect(
                x + border,
                y + border,
                w - 2 * border,
                h - 2 * border,
                (r - border).max(0),
                inner,
            );
        }
    }

    pub fn rect_outline(&self, x: i32, y: i32, w: i32, h: i32, thickness: i32, color: u32) {
        let t = thickness.max(1);
        self.fill_rect(x, y, w, t, color);
        self.fill_rect(x, y + h - t, w, t, color);
        self.fill_rect(x, y, t, h, color);
        self.fill_rect(x + w - t, y, t, h, color);
    }

    pub fn hline(&self, x: i32, y: i32, w: i32, color: u32) {
        self.fill_rect(x, y, w, 1, color);
    }

    pub fn vline(&self, x: i32, y: i32, h: i32, color: u32) {
        self.fill_rect(x, y, 1, h, color);
    }

    #[inline]
    fn fill_row(&self, x0: i32, x1: i32, y: i32, color: u32) {
        if y < self.clip.y || y >= self.clip.bottom() {
            return;
        }
        let xa = x0.max(self.clip.x);
        let xb = x1.min(self.clip.right() - 1);
        if xa <= xb {
            self.fb
                .fill_rect(self.ox + xa, self.oy + y, xb - xa + 1, 1, color);
        }
    }

    pub fn circle_fill(&self, cx: i32, cy: i32, r: i32, color: u32) {
        if r <= 0 {
            return;
        }
        let y0 = (cy - r).max(self.clip.y);
        let y1 = (cy + r).min(self.clip.bottom() - 1);
        let rr = (r as i64) * (r as i64);
        for yy in y0..=y1 {
            let dy = (yy - cy) as i64;
            let rem = rr - dy * dy;
            if rem < 0 {
                continue;
            }
            let dx = isqrt_i64(rem) as i32;
            self.fill_row(cx - dx, cx + dx, yy, color);
        }
    }

    pub fn circle_outline(&self, cx: i32, cy: i32, r: i32, thickness: i32, color: u32) {
        if r <= 0 || thickness <= 0 {
            return;
        }
        let inner = (r - thickness).max(0);
        let y0 = (cy - r).max(self.clip.y);
        let y1 = (cy + r).min(self.clip.bottom() - 1);
        let rr = (r as i64) * (r as i64);
        let ri = (inner as i64) * (inner as i64);
        for yy in y0..=y1 {
            let dy = (yy - cy) as i64;
            let outer_rem = rr - dy * dy;
            if outer_rem < 0 {
                continue;
            }
            let outer_d = isqrt_i64(outer_rem) as i32;
            // Pixels strictly inside the inner circle (d^2 < ri) are the
            // hole; split the row into a left and a right span around it.
            let hole_rem = ri - 1 - dy * dy;
            if inner > 0 && hole_rem >= 0 {
                let inner_d = isqrt_i64(hole_rem) as i32;
                self.fill_row(cx - outer_d, cx - inner_d - 1, yy, color);
                self.fill_row(cx + inner_d + 1, cx + outer_d, yy, color);
            } else {
                self.fill_row(cx - outer_d, cx + outer_d, yy, color);
            }
        }
    }

    pub fn line(&self, mut x0: i32, mut y0: i32, x1: i32, y1: i32, thickness: i32, color: u32) {
        let t = thickness.max(1);
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            if t == 1 {
                self.put_pixel(x0, y0, color);
            } else {
                self.fill_rect(x0 - t / 2, y0 - t / 2, t, t, color);
            }
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    // -----------------------------------------------------------------
    // Text
    // -----------------------------------------------------------------

    pub fn text_width(&self, s: &str, scale: i32) -> i32 {
        s.len() as i32 * 8 * scale.max(1)
    }

    pub fn glyph(&self, x: i32, y: i32, byte: u8, fg: u32, bg: Option<u32>, scale: i32) {
        let scale = scale.max(1);
        let gw = 8 * scale;
        let gh = 16 * scale;
        let gx0 = x.max(self.clip.x);
        let gy0 = y.max(self.clip.y);
        let gx1 = (x + gw).min(self.clip.right());
        let gy1 = (y + gh).min(self.clip.bottom());
        if gx0 >= gx1 || gy0 >= gy1 {
            return;
        }
        if let Some(bg) = bg {
            self.fill_rect(x, y, gw, gh, bg);
        }
        let glyph = &VGA_FONT_8X16[(byte as usize & 0xff) * 16..(byte as usize & 0xff) * 16 + 16];
        let fg_enc = fg & 0x00ff_ffff;
        for gy in 0..16i32 {
            let bits = glyph[gy as usize];
            if bits == 0 {
                continue;
            }
            let py0 = y + gy * scale;
            let py1 = py0 + scale;
            let yy0 = py0.max(gy0);
            let yy1 = py1.min(gy1);
            if yy0 >= yy1 {
                continue;
            }
            for bit in 0..8i32 {
                if bits & (0x80 >> bit) == 0 {
                    continue;
                }
                let px0 = x + bit * scale;
                let px1 = px0 + scale;
                let xx0 = px0.max(gx0);
                let xx1 = px1.min(gx1);
                if xx0 >= xx1 {
                    continue;
                }
                for yy in yy0..yy1 {
                    self.fb
                        .fill_span(self.ox + xx0, self.oy + yy, xx1 - xx0, fg_enc);
                }
            }
        }
    }

    /// Draw a single line of text with transparent background. Returns
    /// the x coordinate just past the last glyph.
    pub fn text(&self, mut x: i32, y: i32, s: &str, color: u32, scale: i32) -> i32 {
        let scale = scale.max(1);
        for &b in s.as_bytes() {
            if b == b'\n' {
                // Newlines are handled by callers that split lines.
                continue;
            }
            self.glyph(x, y, b, color, None, scale);
            x += 8 * scale;
        }
        x
    }

    pub fn text_bg(&self, mut x: i32, y: i32, s: &str, fg: u32, bg: u32, scale: i32) -> i32 {
        let scale = scale.max(1);
        for &b in s.as_bytes() {
            self.glyph(x, y, b, fg, Some(bg), scale);
            x += 8 * scale;
        }
        x
    }

    pub fn text_centered(&self, cx: i32, y: i32, s: &str, color: u32, scale: i32) {
        let w = self.text_width(s, scale);
        self.text(cx - w / 2, y, s, color, scale);
    }

    pub fn text_centered_bg(&self, cx: i32, y: i32, s: &str, fg: u32, bg: u32, scale: i32) {
        let w = self.text_width(s, scale);
        self.text_bg(cx - w / 2, y, s, fg, bg, scale);
    }
}

/// Integer floor square root for non-negative inputs (Newton iteration).
fn isqrt_i64(n: i64) -> i64 {
    if n <= 0 {
        return 0;
    }
    let mut x = n;
    let mut y = (x + 1) / 2;
    while y < x {
        x = y;
        y = (x + n / x) / 2;
    }
    x
}

/// The Xdos badge: rounded square with a bold diagonal X.
pub fn draw_logo(c: &Canvas, x: i32, y: i32, size: i32, accent: u32, badge_bg: u32) {
    if size < 8 {
        c.fill_rect(x, y, size, size, accent);
        return;
    }
    let border = (size / 14).max(1);
    let radius = (size / 5).max(2);
    c.round_rect_outline(x, y, size, size, radius, border, accent, badge_bg);
    let pad = size / 4;
    let len = size - 2 * pad;
    let thick = (size / 7).max(2);
    let steps = (len - thick).max(1);
    let mut i = 0;
    while i <= steps {
        c.fill_rect(x + pad + i, y + pad + i, thick, thick, accent);
        c.fill_rect(x + pad + len - thick - i, y + pad + i, thick, thick, accent);
        i += 1;
    }
}
