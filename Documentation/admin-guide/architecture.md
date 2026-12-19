Xdos kernel architecture
========================

This guide describes how Xdos boots, which subsystems exist, how graphics
and input work, and where the current limits are.


Boot sequence
-------------

1. **GRUB2 boot menu** - `grub.cfg` plus the generated theme in
   `boot/grub/theme/` (1024x768 PNG background, 9-slice menu/selection/
   terminal-box pixmaps, countdown progress bar, `Unifont Regular 16` text).
   The menu offers *Xdos OS 0.2.1 - Graphical Desktop*, *Reboot* and
   *Shut Down* and times out after 5 seconds. GRUB loads the kernel as a
   Multiboot2 image and supplies a 1024x768 linear framebuffer with the
   nearest colour depth the firmware supports (`depth = 0` in the header).
2. **`boot/boot.S`** - GRUB loads this at 1 MiB in 32-bit protected mode.
   It stashes the Multiboot2 info pointer from `ebx` (CPUID clobbers `ebx`,
   so this happens first), verifies Multiboot2/CPUID/long-mode support,
   identity-maps the first 1 GiB with 2 MiB pages, enables PAE + long mode +
   paging, and far-jumps to 64-bit code.
3. **`boot/long_mode_start.S`** - reloads segment registers, puts the
   Multiboot2 pointer in `rdi`, calls `kernel_main`.
4. **`src/lib.rs`** - brings up subsystems in dependency order: GDT (the
   IDT references its selectors) -> IDT (so faults are reportable) -> PIC
   (remap before enabling interrupts) -> PIT -> frame allocator -> heap ->
   syscalls -> VFS -> IPC -> driver framework -> PCI scan -> mouse ->
   framebuffer -> GUI init -> network stub -> `sti`.
5. **Post-init** - runs the boot self-test, then draws the graphical boot
   splash (`gui::boot_splash`) for about 1.1 seconds. If
   `framebuffer::usable()` is true it spawns the `desktop` task; otherwise
   it spawns the line-oriented `shell` task as a VGA text-mode fallback.
   Two counter tasks (`counter-A`, `counter-B`) are always spawned to prove
   preemptive switching on serial, then `scheduler::start()` hands off.


What works
----------

| Subsystem | File | Notes |
|---|---|---|
| Boot to long mode | `boot/boot.S` | Multiboot2, CPUID checks, 1 GiB identity map, PAE + long mode |
| GRUB theme | `grub.cfg`, `boot/grub/theme/`, `tools/gen-grub-theme.py` | Branded BIOS + UEFI menu, logo, countdown bar |
| GDT + TSS | `src/gdt.rs` | Includes an IST stack so stack overflow panics instead of rebooting |
| Interrupts (IDT) | `src/interrupts.rs` | Divide-by-zero, breakpoint, invalid opcode, GPF, page fault, double fault |
| PIC remapping | `src/pic.rs` | Moves IRQs off the exception vectors to 0x20-0x2F |
| Timer | `src/pit.rs` | PIT at 100 Hz; uptime counter and `sleep_ms` |
| Keyboard | `src/keyboard.rs` | PS/2 scancode set 1, shift + caps lock, arrow-key (E0) decoding, held-key tracking, key ring buffer |
| Mouse | `src/mouse.rs` | Polled PS/2 aux-port packets, bounds-clamped position and button state |
| Physical memory | `src/memory.rs` | Multiboot2 memory map parsing, bitmap frame allocator (alloc **and** free) |
| Virtual memory | `src/memory.rs` | 4 KiB page mapper, table walking, address translation |
| Kernel heap | `src/allocator.rs` | Linked-list allocator with coalescing; `Box`, `Vec`, `String` all work |
| Output | `src/vga_buffer.rs`, `src/serial.rs`, `src/framebuffer.rs` | `println!` to VGA text + framebuffer console + COM1; `serial_println!` to COM1 only |
| Framebuffer | `src/boot_info.rs`, `src/framebuffer.rs` | Multiboot2 framebuffer tag parsing, 16/24/32 bpp direct-RGB encoding, fast span/rect fills |
| Framebuffer console | `src/framebuffer.rs`, `src/font.rs` | 80x25 boot console below a boot title bar, mirrored until the splash starts |
| GUI toolkit | `src/gui/draw.rs` | `Canvas` with clipping, rects/rounded rects, gradients, lines, circles, text and the Xdos logo |
| Boot splash + cursor | `src/gui/mod.rs` | Progress splash, 12x19 arrow cursor with drop shadow, launch queue |
| Desktop compositor | `src/gui/desktop.rs` | Wallpaper, icons, panel/start menu, window manager, event loop |
| Applications/games | `src/apps/` | Terminal, Files, Notepad, Calculator, About; Snake, Pong, Tic-Tac-Toe, 2048 |
| Shell | `src/shell.rs` | Shared command engine for the desktop Terminal and text fallback |
| Scheduler | `src/scheduler.rs`, `src/task.rs` | Round-robin preemptive tasks with context switch |
| PCI | `src/pci.rs` | 32-bit config-space scan and device list |
| Filesystem | `src/vfs/` | In-memory ramfs mounted at `/`, seeded with `readme.txt`, `motd.txt`, `notes.txt` |
| IPC | `src/ipc.rs` | 32-slot message queue |
| Syscalls | `src/syscall.rs`, `boot/syscall_entry.S` | `syscall`/`sysret` entry; ring-3 GDT segments ready |
| ELF / processes | `src/elf.rs`, `src/process.rs`, `src/address_space.rs` | ELF loader and per-process page-table scaffolding |


Rendering and output
--------------------

### Framebuffer selection and pixel formats

The Multiboot2 header requests 1024x768 with depth 0 (no preference).
GRUB/BIOS VBE and GRUB/UEFI GOP both select the nearest available mode. On
QEMU BIOS the kernel receives a 1024x768, 24 bpp VBE surface at
`0xfd000000` with a 3072-byte pitch; on QEMU UEFI (q35 + OVMF) it receives
a 1024x768, 24 bpp GOP surface at `0x80000000` with a 3072-byte pitch.
32 bpp modes (pitch 4096) and 16 bpp direct-RGB modes are also supported;
the channel positions and sizes from the Multiboot2 framebuffer tag are
honoured, so BGR and RGB orderings both work.

`Fb::encode` has fast paths for the two common byte-per-channel layouts
(32 bpp and 24 bpp, R/G/B or B/G/R) and for RGB565. `Fb::fill_span_encoded`
writes 32 bpp spans two pixels at a time with 64-bit stores, 24 bpp spans
with overlapping 4-byte stores (so three store instructions cover a pixel),
and 16 bpp spans with 64-bit stores of four pixels. Higher-level drawing
uses `Canvas`, which carries the framebuffer, a clip rectangle and pixel
helpers.

### Boot console and splash

Before the desktop exists, `println!` output is drawn by a linear
framebuffer text console. In graphics mode the legacy VGA text aperture at
`0xb8000` cannot be read back (it returns `0xff`), so the console writer
keeps a 4000-byte RAM shadow of the 80x25 text grid. Every printed cell is
rendered with the embedded 8x16 CP437 font. Scrolling lifts the rendered
console by one cell row in an overlapping copy and repaints only the new
bottom row. `println!` also mirrors to COM1 so serial logs carry the same
boot lines.

When the desktop is about to start, `gui::boot_splash()` calls
`framebuffer::set_console_mirror(false)` so later kernel log lines can no
longer scribble over the screen. The splash clears the screen, draws the
Xdos logo, a tagline and a progress bar for roughly 1.1 seconds, then
returns and the desktop task takes ownership of the whole framebuffer.

### Desktop compositor

`Desktop::draw` composes the full screen in software in this order:
vertical-gradient wallpaper with decorative rings and a watermark logo,
desktop icons, non-minimised windows back-to-front, the 32-pixel top panel
(Start button, taskbar buttons, `UP hh:mm:ss` clock), the start menu when
open, and finally the mouse cursor. The window stack doubles as z-order;
clicking, launching or restoring a window moves it to the top. `Canvas`
clipping (`put_pixel`, fills, text, rounded rectangles, circles) keeps
window contents inside their client area. The shell-frame shadow and 3D
window frame are drawn by `draw_window`. Since 0.2.1, `circle_fill` and
`circle_outline` compute integer row extents with a Newton integer square
root and emit one clipped horizontal span per row instead of testing every
pixel of the bounding square; `draw_shadow` paints only the visible 4-pixel
right and 5-pixel bottom strips of the offset shadow, because the opaque
frame covers the rest. This removes most of the shadow overdraw and makes
wallpaper rings/start-menu polish much cheaper to redraw.

Each window wraps a boxed `App` (single instance per `AppId`; launching an
already-open app restores and focuses it). The desktop loop polls the
keyboard and mouse, dispatches mouse presses/releases and key events to the
focused window (or to the panel/icons/start menu), drains the launch queue
used by the Terminal's `run` command, and calls `update(now_ms)` on each
visible app at most about every 30 ms. Games return `true` from `update`
when their state changes, which marks the desktop dirty. A clock-second
change normally only repaints the panel strip rather than invalidating
every window. When no redraw is pending the loop executes `hlt`.

### Applications

Every app implements the `App` trait (`default_size`, `draw`, `on_key`,
`on_mouse`, `update`). Terminal and the text fallback share `src/shell.rs`
with commands for help, listing apps/games, launching by name, reading the
ramfs (`ls`, `cat`), `echo`, `clear`, and system information (`sysinfo`,
`uname`, `whoami`, `uptime`, `ticks`, `mem`, `logo`, `version`). Files
browses the seeded ramfs and previews file contents; Notepad edits and
saves `/notes.txt`; Calculator supports mouse and keyboard keys; About
shows version, display and memory information. Snake, Pong, Tic-Tac-Toe
and 2048 each run a small state machine in their `update`/key/mouse
handlers and draw with `Canvas`.

### Input

The PS/2 keyboard IRQ handler decodes scancode set 1, including the `0xE0`
prefixes for arrow keys, and tracks shift, caps lock and held arrow/WASD
keys for game movement. The PS/2 mouse is polled once per desktop loop
iteration; packets update `(x, y)` clamped to the framebuffer and the left
button state. The software cursor is drawn by the compositor with a
one-pixel drop shadow so it stays visible over both dark and light areas.


Memory layout
-------------

- The boot stub identity-maps the first 1 GiB using 2 MiB huge pages, so
  physical addresses equal virtual addresses inside that window and
  page-table frames can be dereferenced directly.
- The frame allocator is a bitmap covering up to 1 GiB (262144 frames,
  32 KiB of bitmap).
- The kernel heap is a fixed 1 MiB window mapped at boot.


Known limitations
-----------------

- **1 GiB memory ceiling.** The frame allocator only manages memory inside
  the boot identity map, because page tables are dereferenced directly at
  their physical addresses. Going beyond this means extending the boot
  mapping or moving to a higher-half kernel with a physical-memory offset
  mapping.
- **`active_level4_table()` hands out `&'static mut` repeatedly**, which is
  technically aliasing UB. It is the usual hobby-kernel shortcut and works
  in practice, but it is not sound.
- **No APIC, no SMP.** The PIC and PIT are single-core legacy hardware.
  Multiprocessing needs the APIC and IO-APIC.
- **Keyboard is US layout** and decodes scancode set 1 only. Arrow keys
  and their held state are supported; there is no full international
  layout or AltGr handling.
- **Mouse is polled, not interrupt-driven**, and uses raw PS/2 counts
  without acceleration, scaling or scroll-wheel support. It is a PS/2
  mouse only (no USB HID or virtio input).
- **The heap is fixed at 1 MiB** and cannot grow.
- **Software compositor only.** Everything is rendered to a single linear
  framebuffer with no hardware acceleration, double buffering or vsync:
  full-screen redraws are expensive under pure emulation (TCG), and screen
  tearing is possible. Clock ticks avoid full redraws, app updates are
  throttled, and 0.2.1 added span-based circles plus visible-strip-only
  shadows, which keeps the desktop usable.
- **Clock is uptime, not wall time.** The panel shows `UP hh:mm:ss` from
  the PIT; there is no RTC driver or timezone support.
- **In-memory filesystem.** ramfs and Notepad contents are lost on reboot;
  there is no disk driver or persistent storage.
- **Framebuffer mode is firmware-selected.** Xdos requests 1024x768 with
  no depth preference and supports 16/24/32 bpp direct-RGB modes; other
  resolutions are handled by clipping/window-size limits, but the layout
  and theme were tuned for 1024x768. Unsupported or absent linear
  framebuffers fall back to the text-mode shell.


Next steps
----------

The natural order from here:

1. **Ring-3 entry** - `iretq` into mapped flat binaries at `0x0040_0000`
   (`src/userland.rs`), then per-process page tables for real user tasks.
2. **Persistent storage** - a block driver and simple on-disk filesystem on
   top of the ramfs VFS layer.
3. **More hardware** - bind the e1000 NIC found by PCI, PS/2 mouse IRQs,
   RTC wall clock, and USB/virtio input.
4. **Graphics polish** - damaged-rectangle-only compositing, double
   buffering, more scalable fonts and theme assets.

Adding C modules is also straightforward whenever you want them: a `build.rs`
using the `cc` crate compiles `csrc/*.c` freestanding, and Rust calls in
through `extern "C"`.
