#!/usr/bin/env python3
"""Generate the GRUB boot-menu theme assets for Xdos.

Pure Python standard library (zlib + struct) so it runs anywhere without
Pillow. Outputs 24-bit PNG backgrounds and RGBA 9-slice pixmaps into
boot/grub/theme/.

Usage: python tools/gen-grub-theme.py
"""
import os
import struct
import zlib

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
OUT = os.path.join(ROOT, "boot", "grub", "theme")
FONT_PATH = os.path.join(ROOT, "assets", "vga8x16.bin")

W, H = 1024, 768


def rgb(hex_value):
    return ((hex_value >> 16) & 0xFF, (hex_value >> 8) & 0xFF, hex_value & 0xFF)


def mix(a, b, t):
    """Blend two RGB tuples; t is 0..=256."""
    t = max(0, min(256, t))
    inv = 256 - t
    return (
        (a[0] * inv + b[0] * t) >> 8,
        (a[1] * inv + b[1] * t) >> 8,
        (a[2] * inv + b[2] * t) >> 8,
    )


def png_chunk(tag, data):
    return (
        struct.pack(">I", len(data))
        + tag
        + data
        + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
    )


def write_png(path, width, height, rows, alpha=False):
    """rows: list of bytes objects, one per row (RGB or RGBA)."""
    color_type = 6 if alpha else 2
    raw = bytearray()
    for row in rows:
        raw.append(0)  # filter type 0
        raw.extend(row)
    data = b"\x89PNG\r\n\x1a\n"
    data += png_chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, color_type, 0, 0, 0))
    data += png_chunk(b"IDAT", zlib.compress(bytes(raw), 9))
    data += png_chunk(b"IEND", b"")
    with open(path, "wb") as f:
        f.write(data)


class Image:
    def __init__(self, width, height):
        self.w = width
        self.h = height
        self.buf = bytearray(width * height * 3)

    def set(self, x, y, color):
        if 0 <= x < self.w and 0 <= y < self.h:
            i = (y * self.w + x) * 3
            self.buf[i] = color[0]
            self.buf[i + 1] = color[1]
            self.buf[i + 2] = color[2]

    def fill_rect(self, x, y, w, h, color):
        x0 = max(0, x)
        y0 = max(0, y)
        x1 = min(self.w, x + w)
        y1 = min(self.h, y + h)
        if x1 <= x0 or y1 <= y0:
            return
        row = bytes(color) * (x1 - x0)
        for yy in range(y0, y1):
            i = (yy * self.w + x0) * 3
            self.buf[i : i + len(row)] = row

    def hline(self, x, y, w, color):
        self.fill_rect(x, y, w, 1, color)

    def vline(self, x, y, h, color):
        self.fill_rect(x, y, 1, h, color)

    def vgradient(self, top, bottom):
        for y in range(self.h):
            t = (y * 256) // max(1, self.h - 1)
            color = mix(top, bottom, t)
            self.fill_rect(0, y, self.w, 1, color)

    def circle_outline(self, cx, cy, r, thickness, color):
        x0 = max(0, cx - r)
        x1 = min(self.w - 1, cx + r)
        y0 = max(0, cy - r)
        y1 = min(self.h - 1, cy + r)
        rr = r * r
        inner = max(0, r - thickness)
        ri = inner * inner
        for yy in range(y0, y1 + 1):
            dy = yy - cy
            dy2 = dy * dy
            for xx in range(x0, x1 + 1):
                dx = xx - cx
                d = dx * dx + dy2
                if ri <= d <= rr:
                    self.set(xx, yy, color)

    def rounded_rect(self, x, y, w, h, r, color):
        r = max(0, min(r, w // 2, h // 2))
        if r == 0:
            self.fill_rect(x, y, w, h, color)
            return
        self.fill_rect(x + r, y, w - 2 * r, h, color)
        self.fill_rect(x, y + r, r, h - 2 * r, color)
        self.fill_rect(x + w - r, y + r, r, h - 2 * r, color)
        for py in range(r):
            for px in range(r):
                dx = 2 * (r - px) - 1
                dy = 2 * (r - py) - 1
                if dx * dx + dy * dy <= 4 * r * r:
                    self.set(x + px, y + py, color)
                    self.set(x + w - 1 - px, y + py, color)
                    self.set(x + px, y + h - 1 - py, color)
                    self.set(x + w - 1 - px, y + h - 1 - py, color)

    def draw_logo(self, x, y, size, accent, badge_bg):
        border = max(1, size // 14)
        radius = max(2, size // 5)
        self.rounded_rect(x, y, size, size, radius, accent)
        self.rounded_rect(
            x + border,
            y + border,
            size - 2 * border,
            size - 2 * border,
            max(0, radius - border),
            badge_bg,
        )
        pad = size // 4
        length = size - 2 * pad
        thick = max(2, size // 7)
        steps = max(1, length - thick)
        for i in range(steps + 1):
            self.fill_rect(x + pad + i, y + pad + i, thick, thick, accent)
            self.fill_rect(x + pad + length - thick - i, y + pad + i, thick, thick, accent)

    def rows(self):
        return [bytes(self.buf[y * self.w * 3 : (y + 1) * self.w * 3]) for y in range(self.h)]


def load_font():
    with open(FONT_PATH, "rb") as f:
        data = f.read()
    if len(data) < 256 * 16:
        raise SystemExit("vga8x16.bin is too small")
    return data


FONT = None


def draw_glyph(img, x, y, ch, scale, color):
    data = FONT[(ord(ch) & 0xFF) * 16 : (ord(ch) & 0xFF) * 16 + 16]
    for gy in range(16):
        bits = data[gy]
        if bits == 0:
            continue
        for gx in range(8):
            if bits & (0x80 >> gx):
                img.fill_rect(x + gx * scale, y + gy * scale, scale, scale, color)


def draw_text(img, x, y, text, scale, color):
    for ch in text:
        draw_glyph(img, x, y, ch, scale, color)
        x += 8 * scale


def draw_text_centered(img, cx, y, text, scale, color):
    width = len(text) * 8 * scale
    draw_text(img, cx - width // 2, y, text, scale, color)


def make_background():
    img = Image(W, H)
    top = rgb(0x060B17)
    bottom = rgb(0x0F1E36)
    img.vgradient(top, bottom)

    # Subtle rings echoing the kernel splash and desktop wallpaper.
    for y in range(H):
        pass
    ring_base = mix(top, bottom, 205)
    img.circle_outline(860, 665, 265, 3, mix(ring_base, rgb(0x38BDF8), 42))
    img.circle_outline(860, 665, 212, 2, mix(ring_base, rgb(0x38BDF8), 26))
    img.circle_outline(860, 665, 160, 1, mix(ring_base, rgb(0x38BDF8), 20))
    tl_base = mix(top, bottom, 90)
    img.circle_outline(90, 80, 190, 2, mix(tl_base, rgb(0x38BDF8), 24))
    img.circle_outline(90, 80, 138, 1, mix(tl_base, rgb(0x38BDF8), 18))

    # Brand block: logo, Xdos wordmark and tagline.
    logo_size = 104
    logo_x = (W - logo_size) // 2
    logo_y = 42
    img.draw_logo(logo_x, logo_y, logo_size, rgb(0x38BDF8), rgb(0x0C1B30))

    title_y = logo_y + logo_size + 10
    draw_text_centered(img, W // 2, title_y, "Xdos", 4, rgb(0xF8FAFC))
    # Accent underline bar.
    img.fill_rect(W // 2 - 70, title_y + 78, 140, 3, rgb(0x38BDF8))
    tag_y = title_y + 92
    draw_text_centered(
        img, W // 2, tag_y, "x86_64  |  Rust no_std  |  Version 0.3.2", 1, rgb(0x7DD3FC)
    )
    draw_text_centered(
        img, W // 2, tag_y + 22, "GRAPHICAL DESKTOP  |  APPS  |  GAMES", 1, rgb(0x64748B)
    )

    # Subtle footer strip branding (theme labels sit above this).
    draw_text_centered(
        img, W // 2, H - 28, "GRUB2  +  Multiboot2  bootloader", 1, rgb(0x475569)
    )
    return img


def corner_inside(sx, sy, radius):
    """Single rounded corner at the origin; the far edges stay straight."""
    if radius <= 0 or sx >= radius or sy >= radius:
        return True
    return (sx - radius) ** 2 + (sy - radius) ** 2 <= radius * radius


def make_slice_sheet(prefix, fill, border, radius=8, border_w=2, size=16):
    """Write 9-slice RGBA pixmaps for a rounded, bordered panel."""
    names = ("c", "n", "s", "e", "w", "nw", "ne", "sw", "se")
    for name in names:
        touches_n = name in ("n", "nw", "ne")
        touches_s = name in ("s", "sw", "se")
        touches_w = name in ("w", "nw", "sw")
        touches_e = name in ("e", "ne", "se")
        is_corner = name in ("nw", "ne", "sw", "se")
        rows = []
        for y in range(size):
            row = bytearray()
            for x in range(size):
                px = x + 0.5
                py = y + 0.5
                if is_corner:
                    sx = size - px if touches_e else px
                    sy = size - py if touches_s else py
                    inside = corner_inside(sx, sy, radius)
                    if not inside:
                        row.extend((0, 0, 0, 0))
                        continue
                    inner = (
                        sx >= border_w
                        and sy >= border_w
                        and corner_inside(sx, sy, max(0, radius - border_w))
                    )
                    row.extend(fill if inner else border)
                else:
                    on_border = (
                        (touches_n and py < border_w)
                        or (touches_s and py > size - border_w)
                        or (touches_w and px < border_w)
                        or (touches_e and px > size - border_w)
                    )
                    row.extend(border if on_border else fill)
            rows.append(bytes(row))
        write_png(os.path.join(OUT, "%s_%s.png" % (prefix, name)), size, size, rows, alpha=True)


def main():
    global FONT
    os.makedirs(OUT, exist_ok=True)
    FONT = load_font()

    bg = make_background()
    write_png(os.path.join(OUT, "background.png"), W, H, bg.rows())

    make_slice_sheet(
        "menu",
        fill=(10, 20, 36, 238),
        border=(43, 74, 114, 255),
        radius=5,
        border_w=2,
        size=12,
    )
    make_slice_sheet(
        "select",
        fill=(20, 58, 96, 242),
        border=(56, 189, 248, 255),
        radius=3,
        border_w=2,
        size=6,
    )
    make_slice_sheet(
        "terminal_box",
        fill=(6, 12, 24, 246),
        border=(56, 189, 248, 255),
        radius=5,
        border_w=2,
        size=12,
    )
    print("wrote GRUB theme assets to", OUT)


if __name__ == "__main__":
    main()
