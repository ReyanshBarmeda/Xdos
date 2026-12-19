# Xdos release history

| Release | Date | Status | ISO | SHA-256 |
|---|---|---|---|---|
| **v0.2.1** | 2026-12-19 | **Current / fixed patch** | `xdos-v0.2.1.iso` (21,284,864 bytes) | `6a3505c6b8628a42f3e3a50e30707fc932e508630551c9b28fbb6c09897dec5a` |
| v0.2.0 | 2026-12-19 | Previous fixed release (superseded by v0.2.1) | `xdos-v0.2.0.iso` (21,293,056 bytes) | `2fb6d66471f74511d2e38c40899f8cf1cedecd0b28ccbb5ab116fc6b9b327133` |
| v0.1.0 | 2026-12-17 | **FAILED - unbootable in VirtualBox, do not use** | `xdos-v0.1.0.iso` (12,068,864 bytes) | `a618a9815d2ca9426e744fecae23b729bc3e33e53baec81dbbc5153243e4492d` |

GitHub releases: <https://github.com/ReyanshBarmeda/Xdos/releases>

Release rule: after a patch, cut a new release with the next patch version
and its own release notes, ISO checksum, and problem/fix description.


## v0.2.1 - Rendering Performance Patch (current, fixed)

**Status:** current release. Patch release on top of v0.2.0; supersedes
v0.2.0 and the failed v0.1.0.

**Download:** [xdos-v0.2.1.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.2.1/xdos-v0.2.1.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.2.1>)

```
Size:   21,284,864 bytes
SHA256: 6a3505c6b8628a42f3e3a50e30707fc932e508630551c9b28fbb6c09897dec5a
```

Built from tag `v0.2.1` on `main` with `rustc 1.102.0-nightly`.

### Problems in the previous release (fixed here)

1. **Slow redraws under software emulation (v0.2.0 performance problem).**
   `Canvas::circle_fill` and `Canvas::circle_outline` tested every pixel in
   the bounding square of each circle, and window/start-menu shadows filled
   the entire window-sized shadow rectangle before the opaque frame covered
   almost all of it. On TCG (no KVM) the wallpaper rings, splash logo,
   menus and window dragging were heavier than necessary.
   *Fix:* circles now compute integer row extents (Newton integer square
   root) and emit one clipped horizontal span per row; `draw_shadow` paints
   only the visible 4-pixel right strip and 5-pixel bottom strip of the
   offset shadow.
2. **Stale 0.2.0 version/branding strings.** The kernel/UI still identified
   itself as 0.2.0 in the GRUB menu and generated theme background, boot
   splash, desktop watermark, start menu header, About window, Terminal
   banner, shell `VERSION`, and ramfs `motd.txt`.
   *Fix:* all strings and the generated GRUB theme were updated to 0.2.1
   (`python3 tools/gen-grub-theme.py` regenerates `background.png`).
3. **Release notes did not state the old problems clearly enough.** The
   release markdown now explains what was broken in v0.1.0 (unbootable in
   VirtualBox, no branding/desktop) and in v0.2.0 (rendering overdraw and
   stale labels), and what this release changes.

### Major fixes carried from v0.2.0 (still included)

v0.1.0 was **FAILED** because it was unbootable in VirtualBox and showed no
visible bootloader branding, logo or desktop. Its Multiboot2 header
requested a 0x0 framebuffer, so GRUB chose a firmware-default mode while
the kernel assumed a 1280x800 32 bpp surface; there was no GRUB theme, no
splash, and no desktop/apps. v0.2.0 addressed those root causes:

- **Branded GRUB2 boot menu** - generated 1024x768 dark blue/cyan theme
  with Xdos logo, framed menu rows, countdown progress bar, and *Xdos OS
  0.2.1 - Graphical Desktop* / *Reboot* / *Shut Down* entries.
- **Kernel boot splash** - Xdos logo, tagline and progress bar drawn before
  the desktop starts.
- **Graphical desktop** - wallpaper with logo watermark, desktop icons,
  top panel with Start button, taskbar buttons and uptime clock, start
  menu, window manager (focus, drag, minimize, restore, close), and a
  software mouse cursor.
- **Nine apps and games** - Terminal, Files, Notepad, Calculator, About
  Xdos, Snake, Pong, Tic-Tac-Toe (minimax CPU), and 2048.
- **Framebuffer compatibility** - requests 1024x768 with depth 0 (firmware
  chooses depth) and supports 16/24/32 bpp direct-RGB modes using the
  Multiboot2 channel layout. QEMU BIOS/VBE gives 1024x768 @ `0xfd000000`,
  pitch 3072, 24 bpp; QEMU UEFI/GOP gives 1024x768 @ `0x80000000`,
  pitch 3072, 24 bpp. This covers VirtualBox's standard BIOS/VBE 24 bpp
  modes as well.
- **Input** - PS/2 scancode-set-1 keyboard with extended (`0xE0`) arrow
  keys and held-key tracking for games; polled PS/2 mouse for the desktop
  cursor and window controls.
- **Shell/VFS** - shared shell (`help`, `apps`, `games`, `run <name>`,
  `ls`, `cat`, `echo`, `clear`, `sysinfo`, `uname`, `whoami`, `uptime`,
  `ticks`, `mem`, `logo`, `version`) and ramfs seeded with `readme.txt`,
  `motd.txt`, `notes.txt`.
- **Fallback** - VGA text-mode shell if no usable linear framebuffer is
  present.

### Verification (v0.2.1)

| Environment | Firmware / framebuffer | Result |
|---|---|---|
| QEMU BIOS (i440FX) | VBE 1024x768, 24 bpp, `0xfd000000`, pitch 3072 | GRUB theme menu (0.2.1 label/logo), splash, desktop (0.2.1 watermark), start menu, Terminal launch, span-drawn circles and strip shadows verified via screenshots; serial boot log clean through scheduler |
| QEMU UEFI (q35 + OVMF) | GOP 1024x768, 24 bpp, `0x80000000`, pitch 3072 | GRUB theme menu (0.2.1), boot log clean through scheduler, desktop startup verified |
| VirtualBox | BIOS | **Not run** - VirtualBox was not available in the build/test environment |

The v0.2.0 checks (all nine apps/games, window drag/minimize/restore/close,
taskbar focus, terminal commands, ticking clock, self-test, interleaving
serial counters) carry forward unchanged apart from the circle/shadow
rendering patch. VirtualBox itself could not be executed here; report the
VirtualBox version, VM display settings and serial log if an issue remains.

### Boot it

QEMU BIOS:

```
qemu-system-x86_64 -cdrom xdos-v0.2.1.iso -m 256M
```

QEMU UEFI (q35 + OVMF):

```
cp /usr/share/qemu/edk2-i386-vars.fd ovmf-vars.fd
qemu-system-x86_64 -machine q35 -m 256M \
    -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
    -drive if=pflash,format=raw,file=ovmf-vars.fd \
    -cdrom xdos-v0.2.1.iso -net none
```

VirtualBox (BIOS): create a 64-bit VM, attach `xdos-v0.2.1.iso` to the
optical drive, keep the default PS/2 mouse, and start the VM.


## v0.2.0 - Graphical Desktop (previous fixed release)

**Status:** previous fixed release, superseded by v0.2.1. Kept for history.

**Download:** [xdos-v0.2.0.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.2.0/xdos-v0.2.0.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.2.0>)

```
Size:   21,293,056 bytes
SHA256: 2fb6d66471f74511d2e38c40899f8cf1cedecd0b28ccbb5ab116fc6b9b327133
```

Built from tag `v0.2.0` (`fd8d8e3`) on `main`.

### Problem in v0.1.0 that v0.2.0 fixed

- **v0.1.0 was unbootable in VirtualBox** and had no visible bootloader
  branding/logo/desktop. Multiboot2 header requested a 0x0 framebuffer (GRUB
  default mode vs. kernel's 1280x800 32 bpp assumption), no GRUB theme,
  no splash, no desktop/apps. v0.2.0 asked for 1024x768 with depth 0,
  added 16/24/32 bpp direct-RGB support, a themed GRUB menu, boot splash,
  desktop compositor, window manager, nine apps/games, shell/VFS seeds,
  arrow keys and mouse support.

### Problem in v0.2.0 fixed by v0.2.1

- Per-pixel circle tests and full-rectangle shadows made redraws heavy
  under TCG, and version/branding strings still said 0.2.0. See the v0.2.1
  section above for the patch.

### Verification (v0.2.0)

- QEMU BIOS: 1024x768x24 (plus earlier 800x600x24 and 1024x768x32 checks);
  verified GRUB theme menu, splash, desktop, start menu, all 9 apps/games,
  window drag/minimize/restore/close, taskbar focus, terminal commands and
  ticking clock.
- QEMU UEFI (q35 + OVMF): GOP 1024x768x24; theme menu, splash and desktop
  rendered; boot log clean.
- VirtualBox: not available in the test environment; not run directly.


## v0.1.0 - FAILED (unbootable in VirtualBox)

**Status: FAILED - DO NOT USE. Superseded by v0.2.1.**

The v0.1.0 release was built and tested only under QEMU. Users reported it
was **unbootable in VirtualBox** and showed no visible bootloader branding,
logo or desktop. The release is retained only for history and is marked as
failed in its GitHub release notes
(<https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.1.0>).

- Tag: `v0.1.0` (commit `623359eb4db714f3cc9589679b1f05f5cab803ec`)
- Asset: `xdos-v0.1.0.iso`, 12,068,864 bytes
- SHA-256: `a618a9815d2ca9426e744fecae23b729bc3e33e53baec81dbbc5153243e4492d`
- Problem: unbootable in VirtualBox; no GRUB theme/logo, no boot splash,
  no graphical desktop/apps, and framebuffer handling assumed QEMU's
  1280x800 32 bpp mode. What it contained: 0.1.0 long-mode boot stub, basic
  framebuffer console, polled mouse cursor, scheduler, ramfs, IPC, PCI
  scan and self-test.

Use [v0.2.1](#v021---rendering-performance-patch-current-fixed) instead.
