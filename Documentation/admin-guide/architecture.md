Xdos architecture
=================

This guide describes how Xdos boots, which subsystems exist, how graphics
and input work, and where the current limits are.


Boot sequence
-------------

1. **GRUB2 boot menu** - `distro/grub.cfg` plus the generated theme in
   `distro/theme/` (1024x768 PNG background, 9-slice menu/selection/
   terminal-box pixmaps, countdown progress bar, `Unifont Regular 16` text).
   The menu offers *Xdos OS 0.5.0 - Graphical Desktop*, *Reboot* and
   *Shut Down* and times out after 5 seconds. GRUB loads the kernel as a
   Multiboot2 image, loads `/boot/zeybros.initrd` as `module2`, and supplies
   a 1024x768 linear framebuffer with the nearest colour depth the firmware
   supports (`depth = 0` in the header).
2. **`kernel/boot/boot.S`** - GRUB loads this at 1 MiB in 32-bit protected mode.
   It stashes the Multiboot2 info pointer from `ebx` (CPUID clobbers `ebx`,
   so this happens first), verifies Multiboot2/CPUID/long-mode support,
   builds the initial page tables, enables PAE + long mode + paging and
   far-jumps to 64-bit code. The page tables contain:
   - a low 1 GiB identity map with 2 MiB pages (supervisor-only; keeps the
     kernel image at 1 MiB addressable during early boot), and
   - a 64 GiB higher-half direct map of physical memory at
     `PHYS_MAP_BASE = 0xFFFF_8000_0000_0000` (64 x 1 GiB L3 entries, 512
     NX 2 MiB pages each, built with 32-bit writes before long mode).

   If a prerequisite fails, the error path configures COM1 (115200 8N1)
   and prints `XDOS-BOOT-ERROR: code <c> - <description>` (code 0 missing
   Multiboot2 magic, 1 no CPUID, 2 long mode unavailable, with a VirtualBox
   hint) in addition to the legacy VGA text write.
3. **`kernel/boot/long_mode_start.S`** - reloads segment registers, puts the
   Multiboot2 pointer in `rdi`, calls `kernel_main`.
4. **`kernel/src/lib.rs`** - brings up subsystems in dependency order: GDT (the
   IDT references its selectors) -> IDT (so faults are reportable) -> PIC
   (remap before enabling interrupts) -> PIT -> memory (parses the
   Multiboot2 memory map and modules, reserves initrd module pages, snapshots
   the kernel root L4, pre-creates the shared task-stack L3 slot) -> heap ->
   syscalls -> VFS -> initrd mount (validates and writes `XINITRD1` files) ->
   IPC -> driver framework -> PCI scan -> mouse -> framebuffer -> display
   backbuffer -> input queue -> GUI init (only in `compat`) -> network stub ->
   `sti`.
5. **Post-init** - runs the boot self-test, then draws the graphical boot
   splash (`gui::boot_splash`, `compat` only) for about 1.1 seconds. If the
   initrd mounted `/bin/zeybros-smoke`, it spawns that ring-3 ELF as pid 2.
   In the default `compat` profile, if `framebuffer::usable()` is true it
   spawns the `desktop` task; otherwise it spawns the line-oriented `shell`
   task as a VGA text-mode fallback. Two counter tasks (`counter-A`,
   `counter-B`) are always spawned to prove preemptive switching on serial.
   The `minimal` profile skips the splash, desktop, shell and counter tasks
   and spawns only the smoke task. Then `scheduler::start()` masks
   interrupts, publishes the first task and switches; the first task's
   trampoline enables interrupts with `sti`. Every task owns a 16 KiB
   kernel stack (guard page after it) and a 16-byte-aligned FPU state saved
   with `FXSAVE64`/`FXRSTOR64`; `activate_task()` points TSS.RSP0, the
   SYSCALL kernel-stack slot and CR3 at the incoming task before each
   switch. Ring-3 spawns clone the shared kernel entries from the root L4
   snapshot, never from the current CR3.


What works
----------

| Subsystem | File | Notes |
|---|---|---|
| Boot to long mode | `kernel/boot/boot.S` | Multiboot2, CPUID checks, low 1 GiB identity map + 64 GiB higher-half direct map, PAE + long mode, COM1 boot-error diagnostics |
| GRUB theme | `distro/grub.cfg`, `distro/theme/`, `tools/gen-grub-theme.py` | Branded BIOS + UEFI menu, logo, countdown bar |
| GDT + TSS | `kernel/src/gdt.rs` | Ring-0/ring-3 segments, double-fault IST stack; TSS RSP0 is updated per task (`set_kernel_stack`) |
| Interrupts (IDT) | `kernel/src/interrupts.rs` | Divide-by-zero, breakpoint, invalid opcode, GPF, page fault, double fault; ring-3 faults terminate only the faulting process |
| PIC remapping | `kernel/src/pic.rs` | Moves IRQs off the exception vectors to 0x20-0x2F |
| Timer | `kernel/src/pit.rs` | PIT at 100 Hz; uptime counter, `sleep_ms`, preemption tick |
| Keyboard | `kernel/src/keyboard.rs` | PS/2 scancode set 1, shift/caps/ctrl/alt, arrow-key (E0) decoding, Ctrl combinations, nav/edit keys, held-key tracking, key ring buffer |
| Mouse | `kernel/src/mouse.rs` | Polled PS/2 aux-port packets, IntelliMouse negotiation (4-byte wheel packets), bounds-clamped position/buttons and wheel accumulation |
| RTC | `kernel/src/rtc.rs` | Polled CMOS MC146818 wall clock (`date`, `time`, file timestamps, desktop clock, `%DATE%`/`%TIME%`) |
| Physical memory | `kernel/src/memory.rs` | Multiboot2 memory map parsing, bitmap frame allocator over up to 64 GiB (16,777,216 frames, 2 MiB `.bss` bitmap), `phys_to_virt` direct-map aliasing, alloc **and** free |
| Virtual memory | `kernel/src/memory.rs`, `kernel/src/address_space.rs` | 4 KiB page mapper over the direct map, table walking, translation, `user_range_ok`, owned-frame address spaces with teardown and `KernelReserved` guard |
| Kernel heap | `kernel/src/allocator.rs` | Fixed 2 MiB linked-list allocator with coalescing; `Box`, `Vec`, `String` all work |
| Output | `kernel/src/vga_buffer.rs`, `kernel/src/serial.rs`, `kernel/src/framebuffer.rs` | `println!` to VGA text + framebuffer console + COM1; `serial_println!` to COM1 only |
| Framebuffer | `kernel/src/boot_info.rs`, `kernel/src/framebuffer.rs` | Multiboot2 framebuffer tag parsing, direct-map alias for the physical framebuffer, 16/24/32 bpp direct-RGB encoding, fast span/rect fills |
| Framebuffer console | `kernel/src/framebuffer.rs`, `kernel/src/font.rs` | 80x25 boot console below a boot title bar, mirrored until the splash starts |
| GUI toolkit | `kernel/src/gui/draw.rs` | `Canvas` with clipping, rects/rounded rects, gradients, lines, circles, text and the Xdos logo |
| Boot splash + cursor | `kernel/src/gui/mod.rs` | Progress splash, 12x19 arrow cursor with drop shadow, launch queue |
| Desktop compositor | `kernel/src/gui/desktop.rs` | Wallpaper, icons, panel/start menu, window manager, event loop |
| Applications/games | `kernel/src/apps/` | Terminal (Windows-style dark console), Files (VFS v2 browser), Notepad (VFS v2 editor), Calculator, About; Snake, Pong, Tic-Tac-Toe, 2048 |
| Terminal/console | `kernel/src/console.rs`, `kernel/src/apps/terminal.rs` | CP437 cell grid, 1000-line scrollback, VT CSI subset, selection/clipboard, resize, line editor, history, Tab completion, wheel/scrollbar, async job polling and Ctrl+C cancel |
| Shell | `kernel/src/cmd/` (`mod`, `parser`, `exec`, `io`, `job`, `builtins`), `kernel/src/shell.rs` | cmd.exe-style parser, pipelines/chains/redirection, env/cwd/errorlevel, built-ins, wildcards, batch files, async kernel-worker jobs; text fallback uses same engine |
| Filesystem | `kernel/src/vfs/` | Hierarchical in-memory ramfs v2: case-insensitive dirs, attributes, RTC timestamps, wildcards, 16 MiB volume stats, seeded `/home/admin` (`Documents/`, `readme.txt`, `notes.txt`, `hello.exe`), `/etc/motd`, `/tmp`, `/bin`; dev fixtures only with Cargo feature `test-fixtures` |
| Boot initrd | `kernel/src/vfs/initrd.rs`, `kernel/src/boot_info.rs`, `tools/make-initrd.py` | Multiboot2 module tags, `XINITRD1` archive validation (bounds, canonical absolute paths, duplicates) and mount into ramfs before GUI init; release initrd 24,182 bytes, `/bin/zeybros-smoke` |
| Handles | `kernel/src/handle.rs` | Per-process handle table: 0/1/2 (keyboard stdin, COM1 serial, VGA console), ramfs files with per-handle offset, channel endpoints, display; dup into `spawn` stdio; refcounted release |
| Channels | `kernel/src/channel.rs` | Full-duplex byte channels, 64 KiB queue per direction, blocking sends/receives or `CALL_NONBLOCK` (`-EAGAIN`), EOF after peer close and `-EPIPE` on send, freed when both sides close |
| Display | `kernel/src/display.rs` | Shared XRGB8888 backbuffer (`width*height*4`, 3072 KiB at 1024x768, refcounted frames mapped at `0x0000_4000_0000_0000`), `display_info`/`display_map`/`display_present` with up to 256 clipped damage rectangles |
| Input | `kernel/src/input.rs` | 256-entry `InputEvent` queue (keys with modifiers, pointer move, buttons, wheel), woken by keyboard IRQ and timer polling, `input_read` blocks on `WaitReason::Input` or `CALL_NONBLOCK` |
| IPC | `kernel/src/ipc.rs` | 32-slot message queue plus channels above |
| Scheduler | `kernel/src/scheduler.rs`, `kernel/src/task.rs`, `kernel/boot/context_switch.S` | Round-robin preemptive kernel **and** user tasks, per-task CR3, 16 KiB kernel stacks and FPU state, blocked tasks (`WaitReason::Child`/`Channel`/`Input`) with `wake_blocked_on`/`wake_all_blocked`, `REAP_QUEUE`/`reap_pending`, exit statuses (`128+sig` on kill, 139 on fault), `block_current`, `with_current_process` |
| PCI | `kernel/src/pci.rs` | 32-bit config-space scan and device list |
| Syscalls | `kernel/src/syscall.rs`, `kernel/boot/syscall_entry.S`, `zeybros/abi/` | `syscall`/`sysret` entry with per-task kernel stack and full argument restore; native ABI (non-negative or `-errno`) plus 50 Win syscalls `0x100`-`0x131`; `zeybros-abi` is the canonical number/type source |
| PE32+ loader | `kernel/src/pe.rs` | Sparse AMD64 console `.exe` loader, base relocations, 50-import IAT patcher, user API thunk page (`STUB_STRIDE = 48`, up to six Win64 arguments), per-process command-line page |
| Win64 shim | `kernel/src/win32.rs`, `kernel/src/process.rs` | Live stdout/stderr sinks for Terminal jobs or captured pipe/redirect buffers, live stdin, exit status, per-process Win32 state (last error, cwd, module path, environment map, console modes/text attribute, file and find handles) plus process heap and `VirtualAlloc`/`VirtualFree` state for the 50 `KERNEL32.DLL` functions |
| ELF / processes | `kernel/src/elf.rs`, `kernel/src/process.rs`, `kernel/src/address_space.rs` | Bounds-checked two-pass ELF64 loader with merged W^X page permissions, PE32+ loading through `spawn`, per-process private page tables cloning the kernel root L4, 1 MiB stack, `mmap`/`mprotect`/`munmap` incl. `PROT_NONE`, shared-frame refcounting and teardown |
| Zeybros layer | `zeybros/abi/`, `zeybros/smoke/` | `zeybros-abi`: syscall numbers, errno, flags, `DisplayInfo`/`DamageRect`/`InputEvent`/`ChannelPair`/`StdioHandles`; `zeybros-smoke`: 103-check `no_std` ring-3 ELF self-test packed in the initrd and spawned as pid 2 |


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
visible app at most about every 30 ms. Windows can be dragged by the title
bar, minimized to the taskbar, maximized/restored and closed; the active
title comes from the app's `window_title` (so the shell `title` command
updates both window and taskbar). Games return `true` from `update` when
their state changes, which marks the desktop dirty. The 32-pixel panel has
the Xdos Start button, taskbar buttons and a wall clock from the CMOS RTC;
when only the clock second changes the loop repaints only the panel strip.
When no redraw is pending the loop executes `hlt`.

### Terminal, shell and filesystem

`kernel/src/console.rs` is a CP437 cell-grid console: `Console` holds up to 1000
lines of scrollback, a cursor, current attribute and selection/clipboard
hooks, and interprets a VT CSI subset (erase, cursor movement, colors,
scroll regions etc.). It treats bare `\n`, `0x0b`, `0x0c` as CRLF, `\r` as
carriage return, backspace as cursor-left and tab as the next 8-column stop,
so built-in and PE output streams correctly across arbitrary chunk
boundaries. `TerminalApp` paints the dark Windows-style console, owns a line
editor with history, Tab completion over built-ins/apps/cwd/PATH files and
folders, mouse selection, Shift+Insert/Ctrl+V paste, wheel/PageUp/PageDown
scrollback, scrollbar and resize handling. Submitted commands spawn a kernel
worker task through `cmd::job::spawn_job`; the worker clones the shared
`ShellSession`, executes the line and writes the updated env/cwd/title back.
`Job` holds the output (512 KiB cap), live stdin queue, cancel/done flags and
exit result. The Terminal drains output each frame, forwards keystrokes as
raw input while a job is active (Enter sends CRLF, Backspace sends `0x08`,
Ctrl+C calls `Job::cancel`), and keeps the desktop responsive. `exit` closes
the Terminal via the job result; cancelling a PE job calls
`scheduler::kill_user_process(pid)` and records exit code 130.

`kernel/src/cmd/` implements the cmd.exe-style shell for both the Terminal and the
text fallback in `kernel/src/shell.rs`:

- **parser/tokenizer (`parser.rs`)** - quotes, `^` escapes, `%VAR%`
  expansion (dynamic `CD`, `DATE`, `TIME`, `RANDOM`, `ERRORLEVEL`, `PROMPT`),
  operators `| & && || > >> < 2> 2>> 2>&1`, and redirection attachment.
- **execution/IO (`exec.rs`, `io.rs`)** - executable resolution built-in ->
  cwd -> `PATH` -> `.exe`/`.bat`/`.cmd`, unknown-command message, buffered
  pipes/redirections (512 KiB cap), wildcard expansion, PE streaming via
  `win32` sinks and interactive stdin; `Sink` is `Job`/`Buffer`/`Null`,
  `Stdin` is `Buffer`/`Job`.
- **built-ins (`builtins.rs`)** - `help cls ver echo cd dir type copy move
  ren del mkdir rmdir attrib tree find sort more where title color prompt
  pause exit start date time vol whoami hostname systeminfo tasklist cmd`,
  `set`, `set /a` with compound assignments, `set /p`, plus Xdos aliases
  `ls cat run apps games mem sysinfo uname uptime ticks logo` and bare app
  names. `ver` prints `Xdos [Version 0.5.0]`; `systeminfo`/`tasklist` report
  VFS, memory, RTC and scheduler task state.
- **batch (`mod.rs`)** - `@echo off`, `%0`-`%9`, `%*`, `%~` modifiers, `if
  [not] exist|defined|errorlevel|a==b` (with `/i` and `else (...)`), `for`,
  `for /d`, `for /f`, `goto :label`, `call :label`/batch, `shift`,
  `setlocal`/`endlocal`, `pause`, `exit /b` (returns from a called label
  with its code in `ERRORLEVEL`) and `%ERRORLEVEL%`.
- **filesystem (`kernel/src/vfs/`)** - hierarchical in-memory ramfs v2 with
  case-insensitive lookup, `/` separators, `.`/`..`, home contraction,
  create/write/append/truncate, mkdir/rmdir, copy/move/delete, stat/list,
  wildcard matching, attributes (`R`/`H`/`S`/`A`), RTC timestamps, 16 MiB
  volume stats and label `XDOS` (serial `5844-4F53`). Files and Notepad use
  this API for browsing, preview, editing and saving. ramfs resets on
  reboot; there is no persistent disk yet.

### Applications

Every app implements the `App` trait (`default_size`, `draw`, `on_key`,
`on_mouse`, `update`). Terminal is described above; the text fallback in
`kernel/src/shell.rs` delegates to the same `kernel/src/cmd` engine synchronously. Files
browses VFS v2 folders, previews files (showing `hello.exe` at 2,560 bytes)
and supports creating folders/files; Notepad edits and saves
`/home/admin/notes.txt` or new files; Calculator supports mouse and keyboard
input; About shows version 0.5.0, display, RTC uptime/clock and memory
information. Snake, Pong, Tic-Tac-Toe and 2048 each run a small state machine
in their `update`/key/mouse handlers and draw with `Canvas`.

### Input

The PS/2 keyboard IRQ handler decodes scancode set 1, including the `0xE0`
prefixes for arrow/navigation keys, and tracks shift, caps lock, ctrl/alt
and held arrow/WASD keys for game movement and editor shortcuts. The PS/2
mouse is polled once per desktop loop iteration; at boot `mouse::init`
resets the device, runs the IntelliMouse sample-rate magic (200/100/80),
reads the device ID via `0xF2` (handling the ACK and any stray byte) and
switches to four-byte wheel packets for IDs 3/4 (logging `IntelliMouse
wheel: yes`). Packets update `(x, y)` clamped to the framebuffer, button
state and accumulated wheel ticks (`take_wheel`), which the Terminal uses
for scrollback. The software cursor is drawn by the compositor with a
one-pixel drop shadow so it stays visible over both dark and light areas.


Zeybros layer, native ABI and boot initrd
-----------------------------------------

Since 0.5.0 the repository separates the only kernel (**Xdos**, `kernel/`)
from the OS/userland layer (**Zeybros**, `zeybros/`). `zeybros/abi`
(`zeybros-abi`) owns the syscall numbers, error codes, flags and `#[repr(C)]`
types shared by both sides; `zeybros/smoke` (`zeybros-smoke`) is a `no_std`
ring-3 ELF at `0x40000000` linked with its own `linker.ld`, stripped and
packed into the initrd as `/bin/zeybros-smoke`. The kernel links only
`zeybros-abi`; no runtime, desktop or app crate is linked into `xdos`.

Native syscalls return a non-negative result or `-errno` and use the same
register convention as the Win32 thunks (`rax` = number, args in
`rdi`/`rsi`/`rdx`/`r10`/`r8`/`r9`). The table lives in
`zeybros/abi/src/syscall.rs` and `kernel/src/syscall.rs`:

| Area | Calls |
|---|---|
| Process | `write`(1), `read`(2), `yield`(3), `open`(5), `close`(6), `getpid`(39), `spawn`(56), `exit`(60), `wait`(61), `kill`(62) |
| Memory | `mmap`(9), `mprotect`(10), `munmap`(11) |
| IPC | `ipc_send`(24), `ipc_recv`(25), `channel_create`(64), `channel_send`(65), `channel_recv`(66) |
| Display | `display_info`(0x200), `display_map`(0x201), `display_present`(0x202) |
| Input | `input_read`(0x203) |
| Win32 thunks | `0x100`-`0x131` (unchanged 50 `KERNEL32.DLL` APIs) |

- **Handles (`kernel/src/handle.rs`):** each process owns a handle table.
  Handles 0, 1 and 2 are created by default as keyboard stdin, COM1 serial
  and the VGA console. `open` allocates the lowest free handle for a ramfs
  file with its own offset; `close` releases it and double-close returns
  `-EBADF`. `spawn` accepts an optional `StdioHandles` struct to duplicate
  parent handles (for example channel endpoints) into the child's 0/1/2.
- **Processes (`kernel/src/process.rs`, `kernel/src/scheduler.rs`):**
  `spawn` takes `(path, argv, envp, stdio, flags)` and loads either an
  ELF64 or a PE32+ image through the native path. `wait` blocks on
  `WaitReason::Child`, reaps one exited child and stores its status
  (`u32`: normal exit code, `128 + sig` for kill, 139 for a ring-3 fault);
  `kill` accepts `SIGKILL`/`SIGTERM` and also works on the current process;
  `exit` retires with an arbitrary status. A user process can therefore
  spawn, wait on and kill children of its own.
- **Channels (`kernel/src/channel.rs`):** `channel_create` returns two
  endpoint handles. Each direction has a 64 KiB queue; `channel_send` and
  `channel_recv` block on `WaitReason::Channel` or return `-EAGAIN` with
  `CALL_NONBLOCK`. When every handle of one endpoint closes, the peer can
  drain queued bytes and then reads EOF (0) while sends fail with `-EPIPE`;
  the object is freed when both endpoints are closed.
- **Memory:** `mmap(addr, len, prot, flags, fd, offset)` supports anonymous
  `MAP_PRIVATE`/`MAP_SHARED`, optional `MAP_FIXED`, `PROT_READ`/`WRITE`/
  `EXEC`/`NONE`, up to 128 MiB per call, with hints/searches in
  `0x0000_0200_0000_0000`-`0x0000_0F00_0000_0000`. File-backed mappings
  return `-ENODEV`. `mprotect` updates permissions (including `PROT_NONE`,
  which clears `PAGE_USER` while keeping the frame owned) and `munmap`
  releases ranges. Shared frames are reference-counted in
  `memory::shared_frames` and freed by `AddressSpace::drop` through
  `release_frame`; private pages return straight to the frame allocator.
- **Display (`kernel/src/display.rs`):** one shared XRGB8888 backbuffer
  (`width * height * 4` bytes, 768 frames / 3072 KiB at 1024x768) is
  allocated once at boot. `display_info` returns geometry and format;
  `display_map` maps the backbuffer read/write at fixed user VA
  `0x0000_4000_0000_0000` (idempotent); `display_present` clips up to 256
  damage rectangles (an empty list presents the whole screen), converts
  XRGB8888 to the boot framebuffer's format and blits. It requires a mapped
  backbuffer. The temporary in-kernel desktop still draws directly to the
  framebuffer and does not use the backbuffer yet.
- **Input (`kernel/src/input.rs`):** the keyboard IRQ handler and the timer
  mouse poller push into a 256-entry `InputEvent` queue (key codes with
  modifier bits, pointer moves, button press/release, wheel). `input_read`
  drains it, blocks on `WaitReason::Input` when empty, or returns `-EAGAIN`
  with `CALL_NONBLOCK`; wakeups come from the keyboard IRQ and timer ticks.
- **Scheduling:** `TaskState::Blocked` with `WaitReason::Child`, `Channel`
  and `Input` removes a task from the ready queue; `wake_blocked_on` and
  `wake_all_blocked` resume it. Every switch and block saves/restores the
  task's x87/SSE state (`FXSAVE64`/`FXRSTOR64`).
- **L4 fix (`kernel/src/memory.rs`, `kernel/src/address_space.rs`):**
  `memory::init` captures `KERNEL_ROOT_L4` from the boot CR3 before any
  address-space switch and pre-creates the shared kernel L3 table for the
  task-stack region (`0x5555_5555_0000`, L4 index `0xAA`). `AddressSpace::new`
  copies kernel entries from that root rather than whatever CR3 is active,
  so a child spawned from ring 3 no longer inherits private high mappings or
  faults on its kernel stack.

**Boot initrd:** GRUB loads `/boot/zeybros.initrd` as Multiboot2 `module2`.
`boot_info.rs` parses up to four module tags; `memory::init` reserves their
physical ranges before the frame allocator runs. `kernel/src/vfs/initrd.rs`
validates the `XINITRD1` header, entry count, payload bounds, canonical
absolute paths, non-empty paths, UTF-8 and duplicates before writing a single
file into ramfs. `tools/make-initrd.py` builds the archive; the release
initrd is 24,182 bytes containing `/bin/zeybros-smoke`. Boot logs
`[ ok ] initrd: 1 files (23 KiB) mounted`.

**Profiles:** the `xdos` package has `compat` (default) and `minimal`
features. `compat` compiles the temporary in-kernel desktop, apps, games,
shell, command layer and counter tasks; `minimal` compiles all of them out
(`build-windows.ps1 iso -Minimal`, `--no-default-features --features
xdos/minimal`) and boots only the kernel, native ABI, display/input, initrd
and smoke test. `compat` + `minimal` together is a compile error;
`test-fixtures` is an independent dev-only add-on. The smoke suite
(`zeybros/smoke/src/main.rs`) runs 103 checks over getpid/write/read,
open/read/close, mmap/mprotect/munmap, display info/map/damage validation,
non-blocking input, same-process channels, `--echo` child over channel
stdio, exit status 7, spawning the PE32+ `/home/admin/hello.exe` child,
killing a yielding child (status 137) and a deliberate ring-3 page fault in
a `--fault` child (status 139, logged while the suite continues).


PE32+ `.exe` loader and ring-3 user mode
----------------------------------------

The shell command `run <file.exe>` (or typing the `.exe` name directly, or
`start`/`call`) reads the file from ramfs and hands it to `run_pe`
(`kernel/src/cmd/exec.rs`). `run_pe` builds the Win32 startup state from the
shell's cwd, environment and forwarded arguments (`WinStartup`), attaches
live `ConsoleSink`s for stdout/stderr (forwarding to the Terminal job when
unredirected, or to buffered sinks for pipes/redirection), marks stdin as
live for an interactive Terminal (or a buffered byte source for `<`/pipes),
and runs inside a Terminal command worker task. The worker loops with `hlt`,
checking `win32::done()` and job cancellation (Ctrl+C calls
`scheduler::kill_user_process(pid)` and records exit code 130). Win32 input
syscalls read the shared stdin queue: buffered sources return bytes then
EOF; live Terminal input blocks with interrupts enabled and `hlt` until a
newline (or full buffer) is available, one line per read, and Ctrl+C retires
the process with exit code 130. The desktop and kernel tasks keep running
and painting throughout; user tasks are timer-preempted too. `spawn_pe`,
`reap_pending` and the scheduler teardown paths keep earlier dead processes
freed, and process teardown closes its Win32 file and find handles.

- **Address space (`kernel/src/address_space.rs`)**: `AddressSpace::new` allocates
  a fresh L4, copies the shared kernel entries from the root L4 captured at
  `memory::init` (`memory::kernel_root_l4()`, never the currently active
  CR3), allocates a private
  copy of the low 512 GiB L3 and copies only `L3[0]` (the low 1 GiB
  supervisor identity map) into it, and sets `PAGE_USER` on L4[0]. Every
  mapping allocates private intermediate tables and user data frames, all
  recorded in `owned_frames` (L4, private L3, intermediate tables, leaf
  frames). `MapError::KernelReserved` (and `ParentIsHugePage` in the low
  1 GiB) prevents the user mapper from modifying shared kernel tables, huge
  pages or high-half mappings. `Drop` unmaps and returns every owned frame
  to the frame allocator; `free_user_page` / `free_user_range` unmap and
  free individual owned pages for `VirtualFree`. Temporary address-space
  copies (`write_bytes`, `read_bytes`, `zero_bytes`, `PE` loading) go
  through `with_active`, which disables interrupts and loads the target CR3
  briefly. `write_cr3` is deliberately compiled without `options(nomem)`
  (see `kernel/src/cpu.rs`) so the compiler cannot move memory accesses across a
  CR3 switch; `read_cr3` keeps `nomem`.
- **PE loading (`kernel/src/pe.rs`)**: validates the DOS `MZ` header, PE signature,
  AMD64 machine (`0x8664`), PE32+ optional header (`0x020B`), console
  subsystem (CUI, 3), page-multiple section alignment, `SizeOfImage` (<= 1
  GiB), up to 96 sections, at most 128 MiB of mapped bytes, an entry point
  inside the image, and usable headers. Mapping is **sparse**: only pages
  covered by the headers or a section's virtual span are backed; virtual
  gaps between sections are never mapped. Pages get user permissions and
  `NX` unless an executable section overlaps them. Headers and raw section
  data are copied in, and zero-fill (`.bss`/virtual-tail) bytes are
  eagerly zero-mapped within the mapped-byte cap.
- **Base relocations and image base**: `IMAGE_REL_BASED_ABS`, `HIGH`,
  `LOW`, `HIGHLOW` and `DIR64` entries (up to 1,000,000 fixups) in the base
  relocation directory are applied when the image is relocated. The loader
  keeps the preferred base when it is page-aligned, at least 4 GiB, keeps
  the whole image inside the user half and does not collide with the fixed
  user regions (stack, API thunk page, process heap). Otherwise it relocates
  to `DEFAULT_RELOCATED_BASE = 0x1_4000_0000`; if the image has no usable
  relocation table (`IMAGE_FILE_RELOCS_STRIPPED` or missing directory) the
  load fails with `RelocationRequired`. The shell appends
  `, relocated from 0x... (N fixups)` to the PE metadata line.
- **Imports and thunks**: only `KERNEL32.DLL` is accepted, and only
  hint/name imports (ordinals are rejected) of the 50 supported functions
  (up to 64 import descriptors, 256 imports per DLL). The exact list is in
  [`RELEASE.md`](../../RELEASE.md) and in `WIN_APIS` (`kernel/src/pe.rs`). A user
  page at `STUB_BASE = 0x70000000` holds 50 48-byte x86_64 thunks
  (`STUB_STRIDE = 48`) that marshal up to six Win64 arguments into Xdos
  syscall registers (`rax` = syscall number, `rdi`/`rsi`/`rdx`/`r10`/`r8`/
  `r9` = args 1-6) and issue `syscall`: the 5th and 6th stack arguments
  (`[rsp+0x28]`, `[rsp+0x30]` at function entry) are loaded into scratch
  registers (`r11`, `rax`) before `rcx`/`rdx`/`r8`/`r9` are shifted through
  `rdi`/`rsi`, so all argument registers are preserved across the call. The
  loader patches the image's IAT entries to point at these stubs and maps a
  second page at `CMDLINE_BASE = 0x70001000` for the per-process command
  line (`GetCommandLineA` at `0x70001000`, `GetCommandLineW` at
  `0x70001800`, each up to 2 KiB including the NUL). The fixed-region
  collision check treats `[STUB_BASE, STUB_BASE + 2 * PAGE_SIZE)`
  (`0x70000000`-`0x70002000`) as reserved. `run_pe` writes
  `"<absolute module path>" <args...>` there before the process starts.
- **Stack and entry**: a **1 MiB user stack** is mapped at
  `[0x7FF00000, 0x80000000)` (256 pages, top 2 GiB, above the kernel's
  1 GiB identity map). `entry_rsp = stack_top - 8`, giving the
  `RSP % 16 == 8` alignment Win64 functions expect at entry.
- **Ring 3 and syscalls**: the user task has `TaskKind::User` and its
  private CR3. Its trampoline loads the CR3 and data segments and `iretq`s
  to `0x33:entry` with `0x2B` stack segment. On `syscall`, SFMASK clears
  IF and `kernel/boot/syscall_entry.S` stashes the user RSP in
  `SYSCALL_SCRATCH_RSP`, loads `SYSCALL_KERNEL_STACK_TOP` (the task's own
  kernel stack), builds the syscall frame there, saves all argument
  registers, calls `syscall_dispatch`, restores the argument registers and
  user `rcx`/`r11`/RSP, and returns with `sysretq` (CS `0x33`, SS `0x2B`).
  `SYSCALL_SCRATCH_RSP` is safe because IF is cleared for the first
  instructions and no other context can run on this CPU until the task is
  switched back in.
- **Per-task kernel stacks and preemption**: every `Task` owns a 16 KiB
  kernel stack (4 pages plus an unmapped guard page) at
  `TASK_STACK_REGION_BASE` and stores `kernel_stack_top`. Before every
  switch (in `scheduler::start`, `on_timer_tick` and when preempting user
  tasks), `activate_task()` points `TSS.RSP0`, the
  `SYSCALL_KERNEL_STACK_TOP` slot and CR3 at the incoming task.
  `on_timer_tick` no longer skips `TaskKind::User`: user tasks take part in
  the 100 Hz round-robin, their interrupt frame is pushed on their own
  kernel stack via TSS RSP0, and resuming them returns through `iretq`.
  `sys_yield` enables interrupts before `hlt` because SYSCALL masked IF.
- **Fault isolation**: handlers for `#DE`, `#UD`, `#GP`, `#PF` and `#DF`
  check the interrupted CS RPL (`is_user_frame`). Kernel-mode faults still
  panic; ring-3 faults call `terminate_user_fault`, which logs
  `[xdos] user process fault (pid N, task 'name'): <reason> at rip 0x...`
  to COM1, records exit code 139 via `win32::finish`, and calls
  `exit_current_user()`. Only the faulting process dies; the waiting shell
  prints exit code 139 and the captured output, and the desktop continues.
- **Exiting and reaping**: the exiting task runs on its own CR3 and kernel
  stack, which must not be freed underneath it. `exit_current_user()` queues
  `(Process, kernel_stack_base)` in `REAP_QUEUE`, loads the next task's
  kernel stack/CR3 and switches via `xdos_exit_to_next` /
  `context_switch`; it never returns to the exiting process.
  `reap_pending()` runs with interrupts disabled from `shell::execute`,
  `syscall_dispatch`, `exit_current_user` and spawn paths (always after the
  dying task has switched off its CR3 and stack), drops the `Process`
  (`Box::from_raw`, running `AddressSpace::drop` and freeing all owned
  frames) and unmaps the task's kernel stack pages. Kernel-stack allocation
  rolls back partially mapped pages on failure; a failed `spawn_user_process`
  drops the `Process` box so nothing leaks.
- **Win syscalls (`kernel/src/syscall.rs`, `kernel/src/process.rs`)**:
  - `0x100 GetStdHandle(which)`: matches the low 32 bits of `-11` (stdout
    -> 1), `-10` (stderr -> 2), `-12` (stdin -> 0).
  - `0x101 WriteFile(handle, buf, len, written_ptr)`: for console handles
    1/2 (and `WriteFile` to stdin fails), validates `[buf, buf+len)` with
    `security::verify_user_buffer` (a real page-table walk in
    `memory::user_range_ok`), caps len at 16 MiB, streams bytes in 16 KiB
    chunks to COM1 and the active `win32` sink (live Terminal job output or a
    pipe/redirect capture buffer, each capped at 256/512 KiB), validates and
    stores the `u32` byte count through `written_ptr` when non-null, and
    returns the count. For a file handle it writes at the current position
    (zero-filling a gap past EOF, failing with `ERROR_DISK_FULL` past the
    16 MiB volume) and advances the position.
  - `0x102 ExitProcess(code)` / `SYS_EXIT`: `win32::finish` records the
    exit code and sets the done flag, then `exit_current_user()` retires
    the task.
  - `0x103 GetProcessHeap()` -> opaque handle `WIN32_PROCESS_HEAP = 1`
    for user callers (0 otherwise).
  - `0x104 HeapAlloc(heap, flags, bytes)`: requires the process heap handle;
    accepts flags `0` or `HEAP_ZERO_MEMORY` (`0x8`), rounds sizes to 16
    bytes, allocates first-fit from the coalescing free list or bumps the
    heap frontier in `[0x90000000, 0xC0000000)` (768 MiB), lazily maps
    only needed pages writable/NX, zeroes pages on `HEAP_ZERO_MEMORY`,
    rolls back on failure and returns 0 (NULL) on errors.
  - `0x105 HeapFree(heap, flags, ptr)`: `flags` must be 0; removes `ptr`
    from the live-block map, returns the block to the free list and
    coalesces adjacent free blocks with the same sort order. Freed blocks
    stay mapped until the process exits.
  - `0x106 VirtualAlloc(addr, size, alloc_type, protect)`: supports
    `MEM_RESERVE` and/or `MEM_COMMIT` (plus ignored `MEM_WRITE_WATCH`);
    page-aligns the size; reserve is capped at 1 GiB per call and commit at
    128 MiB per call. With `addr == NULL` a fresh reservation is found
    starting at `0x2000_0000_0000` (skipping existing reservations and
    mapped pages) and optionally committed. With an explicit address the
    range must be page-aligned, at least 4 GiB and inside the user limit;
    `MEM_RESERVE` requires a fresh non-overlapping range (rejecting overlap
    with existing mappings, reservations **and** the process heap
    `[0x90000000, 0xC0000000)`), while `MEM_COMMIT` without reserve must
    lie inside an existing reservation. `PAGE_*` protections map to
    writable/executable/NX combinations (READONLY, READWRITE/WRITECOPY,
    EXECUTE/EXECUTE_READ, EXECUTE_READWRITE/EXECUTE_WRITECOPY). Returns the
    base address or 0.
  - `0x107 VirtualFree(addr, size, free_type)`: `MEM_DECOMMIT` requires a
    page-aligned range inside a reservation and unmaps/frees those owned
    user pages while keeping the reservation; `MEM_RELEASE` requires
    `size == 0` and `addr` equal to a reservation base, then unmaps/frees
    its pages and removes the reservation.
  - `0x108 WriteConsoleA(handle, buf, chars, written_ptr, reserved)` and
    `0x109 WriteConsoleW(handle, buf, chars, written_ptr, reserved)`:
    console-only output (handles 1/2) for the live sink; `A` caps at 1 MiB
    bytes and streams 16 KiB chunks; `W` decodes up to 512 Ki UTF-16 code
    units to UTF-8, streams in chunks, and writes the count in characters.
    Both store the count through `written_ptr` when non-null and return 1
    (0 with `ERROR_INVALID_HANDLE` for other handles).
  - `0x10A ReadFile(handle, buf, len, read_ptr, overlapped)`,
    `0x10B ReadConsoleA(handle, buf, len, read_ptr, reserved)`: handle 0
    reads stdin (console handles 1/2 are invalid for reads; file handles read
    from the current position and advance it, returning 0 bytes at EOF).
    Console input is capped at 64 KiB per call; file reads are capped at the
    16 MiB volume size; the destination range is validated in full. A live
    Terminal stdin blocks under a lock-free wait loop
    (`enable_interrupts(); hlt()`) until a newline or full buffer arrives,
    returning one line per call; a redirected/pipe Buffer stdin returns
    bytes and then 0 (EOF). Read-only/closed handles fail with
    `ERROR_ACCESS_DENIED` (5) / `ERROR_INVALID_HANDLE` (6).
  - `0x10C GetConsoleMode` / `0x10D SetConsoleMode`: per-process input and
    output mode words (defaults `0x0007` / `0x0003`); console handles only.
  - `0x10E GetConsoleScreenBufferInfo`: writes the 22-byte
    `CONSOLE_SCREEN_BUFFER_INFO` (80x25 window, maximum 80x25, cursor at
    0,0, current attribute). `0x10F SetConsoleTextAttribute`: stores the
    per-process attribute and, only when stdout is a live Terminal, writes
    an SGR foreground/background sequence; the shell resets the attribute on
    process exit.
  - `0x110 GetCommandLineA` / `0x111 GetCommandLineW`: pointers to the
    per-process command line (`CMDLINE_A` / `CMDLINE_W`, 2 KiB each).
    `0x112/0x113 GetEnvironmentVariableA/W` and `0x114/0x115
    SetEnvironmentVariableA/W`: case-insensitive lookup in the process's
    environment map (setting a NULL value deletes; missing lookup returns 0
    with `ERROR_ENVVAR_NOT_FOUND` = 203 and reports the required size in the
    buffer case). `0x116/0x117 GetCurrentDirectoryA/W` and `0x118/0x119
    SetCurrentDirectoryA/W`: relative paths resolve against the process cwd;
    getters return the required length including NUL when the buffer is too
    small; setting requires an existing directory. `0x11A GetModuleFileNameA`:
    copies the full ramfs path, truncating to `nSize - 1` plus NUL and
    setting `ERROR_INSUFFICIENT_BUFFER` (122) on truncation. `0x11B/0x11C
    GetStartupInfoA/W`: zeroed 104-byte `STARTUPINFO` with `cb = 104`.
    `0x11D/0x11E GetCurrentProcessId/GetCurrentThreadId`: the PID.
  - `0x11F CreateFileA` / `0x120 CreateFileW`: resolve against the process
    cwd, accept read access (`GENERIC_READ`/`FILE_READ_DATA`) and write
    access (`GENERIC_WRITE`/`FILE_WRITE_DATA`/`FILE_APPEND_DATA`) with
    dispositions `CREATE_NEW` (1), `CREATE_ALWAYS` (2), `OPEN_EXISTING` (3),
    `OPEN_ALWAYS` (4) and `TRUNCATE_EXISTING` (5). Share mode, security
    attributes, flags and template are ignored; directories opened as files
    fail with `ERROR_ACCESS_DENIED` (5). File handles start at `0x100`, are
    allocated per process and closed on exit. `0x121 SetFilePointer(handle,
    dist_low, dist_high_ptr, method)`: a signed 32-bit `LONG` distance when
    `dist_high_ptr` is NULL, otherwise the 64-bit low/high value; methods
    `FILE_BEGIN` (0), `FILE_CURRENT` (1), `FILE_END` (2); negative results
    fail with `ERROR_NEGATIVE_SEEK` (131). `0x122 GetFileSize(handle,
    high_ptr)` fills the high dword when requested. `0x123 CloseHandle`:
    closes file and find handles; console handles 0..2 are accepted as
    no-ops; stale handles fail with `ERROR_INVALID_HANDLE` (6). `0x124
    GetFileAttributesA`: folders get `FILE_ATTRIBUTE_DIRECTORY` (0x10) plus
    any ramfs `R`/`H`/`S` bits (mapped to `0x1`/`0x2`/`0x4`); files get the
    ramfs `R`/`H`/`S`/`A` bits (`0x1`/`0x2`/`0x4`/`0x20`) or
    `FILE_ATTRIBUTE_NORMAL` (0x80) when none are set. `0x125 DeleteFileA`
    deletes files only (directories fail `ERROR_ACCESS_DENIED`); `0x126
    CreateDirectoryA` creates one level and sets `ERROR_ALREADY_EXISTS`
    (183) when the target exists. `0x127 FindFirstFileA`, `0x128
    FindNextFileA`, `0x129 FindClose`: snapshot matching cwd-relative
    wildcard patterns (`*.*` and `*` both mean `*`), fill the 320-byte
    `WIN32_FIND_DATAA` (attributes at 0, three FILETIMEs derived from the RTC
    modification time, 64-bit size, name at offset 44), use find handles
    starting at `0x10000000`, return `ERROR_FILE_NOT_FOUND` (2) on no match,
    `ERROR_NO_MORE_FILES` (18) on exhaustion and `ERROR_INVALID_HANDLE` on a
    stale handle.
  - `0x12A GetLastError` / `0x12B SetLastError`: per-process error code.
    `0x12C GetTickCount` / `0x12D GetTickCount64`: PIT uptime milliseconds
    (low 32 bits / full 64 bits). `0x12E QueryPerformanceCounter`: raw
    `rdtsc` stored through the pointer. `0x12F Sleep(ms)`: interruptible
    `hlt` loop against PIT uptime (Ctrl+C can retire the process). `0x130
    GetSystemTime` / `0x131 GetLocalTime`: 16-byte `SYSTEMTIME` from the
    CMOS RTC including the weekday; both return the RTC reading (no timezone
    conversion).

**Limitations:** the loader remains a freestanding console loader, not a
Win32/NT subsystem. There is no TLS, SEH, threads, dynamic DLL loading,
registry, GUI Win32 or process-creation API, and no APIs from DLLs other
than `KERNEL32.DLL`; imports must be by name and limited to the 50 functions
above (the exact table is in `WIN_APIS` in `kernel/src/pe.rs` and
[`RELEASE.md`](../../RELEASE.md)). File and directory support is limited to
the listed APIs over the in-memory ramfs (no wide `DeleteFileW`/
`GetFileAttributesW`/`FindFirstFileW`/`CreateDirectoryW`, no move/copy, no
directory handles, no file locking); `GetConsoleScreenBufferInfo` is a
static 80x25 view and console modes are stored but input stays
line-buffered; `GetSystemTime`/`GetLocalTime` share the RTC reading. Heap
blocks are recycled in-process but their pages are returned to the frame
allocator only at process exit; `VirtualAlloc` commits pages eagerly within
its per-call cap (no demand paging or swap). Only one user process runs at a
time from the shell (although it is preempted by kernel tasks). The bundled
`hello.exe` is built by `tools/make-demo-exe.py` as a freestanding
2,560-byte PE32+ console image at `0x140000000` with three imports. The
eleven regression fixtures (`reloc.exe`, `bigbss.exe`, `memapi.exe`,
`crash.exe`, `spin.exe`, `console.exe`, `stdin.exe`, `envcwd.exe`,
`fileapi.exe`, `find.exe`, `clock.exe`) are built by
`tools/make-test-exes.py` and embedded only in `-TestFixtures` development
builds. Full Windows applications (Chrome, VS Code, games, etc.) are far
beyond this loader.


Memory layout
-------------

- **Low identity map:** `0x0`-`0x4000_0000` (first 1 GiB) is mapped 1:1
  with 2 MiB supervisor-only, writable huge pages by `kernel/boot/boot.S` so the
  kernel image at 1 MiB stays addressable during early boot and the kernel
  can run at low addresses. These huge pages are never split for user
  mappings (`ParentIsHugePage`).
- **Higher-half direct map:** `0xFFFF_8000_0000_0000`-`0xFFFF_8010_0000_0000`
  (64 GiB) maps all physical memory with 2 MiB NX huge pages;
  `memory::phys_to_virt(phys)` returns `PHYS_MAP_BASE + phys`. Page-table
  frames, allocated/zeroed frames and the framebuffer are accessed through
  this window rather than their physical addresses.
- **Frame allocator bitmap:** 16,777,216 bits = 2 MiB, stored in `.bss` so
  it does not grow the kernel ELF; `memory::init` resets it to all-used and
  then frees the usable Multiboot2 regions up to `MAX_PHYS_ADDR` (64 GiB).
  Boot page tables for the direct map (one 4 KiB PDPT plus 64 x 4 KiB L2
  tables) also live in `.bss`.
- **Kernel heap:** fixed 2 MiB window mapped at boot at `0x4444_4444_0000`.
- **Kernel task stacks:** 16 KiB (4 pages) plus one unmapped guard page per
  task in a supervisor-only region based at `0x5555_5555_0000`; allocated
  on demand, freed after the task has been switched off its stack. The L3
  entry for this region (L4 index `0xAA`) is pre-created in the shared
  kernel root at boot (`ensure_kernel_l4_entry`) so every address space
  reaches the same stacks.
- **Shared display backbuffer:** `0x0000_4000_0000_0000` (L4 index `0x80`),
  1024x768x4 = 3 MiB, mapped read/write into ring-3 processes by
  `SYS_DISPLAY_MAP`; frames are reference-counted.
- **User mappings** live below `0x8000_0000_0000` in each process's private
  low L3 copy:
  - API thunk page: `0x7000_0000` (1.75 GiB, one page, 50 48-byte stubs);
  - per-process command-line page: `0x7000_1000`-`0x7000_2000`
    (`GetCommandLineA` at `0x7000_1000`, `GetCommandLineW` at `0x7000_1800`,
    2 KiB each);
  - user stack: `0x7FF0_0000`-`0x8000_0000` (1 MiB, 256 pages, top 2 GiB);
  - process heap: `0x9000_0000`-`0xC000_0000` (768 MiB arena, lazily mapped);
  - PE image: preferred base when usable (`>= 0x1_0000_0000`), otherwise
    the relocated default `0x1_4000_0000`;
  - `VirtualAlloc` reservations: explicit page-aligned user addresses
    (`>= 0x1_0000_0000`), or NULL-base search starting at
    `0x2000_0000_0000` and growing upward below `0x8000_0000_0000`;
  - native `mmap` hints/`MAP_FIXED` and the anonymous search live in
    `0x0000_0200_0000_0000`-`0x0000_0F00_0000_0000` (L4 indices `0x40`-`0x78`,
    below the backbuffer at `0x80`), capped at 128 MiB per call.

  The 1-2 GiB range between the kernel identity window and the stack is
  available for normal 4 KiB user mappings (the API thunk page lives
  there). The low 1 GiB stays covered by supervisor huge pages and is not
  available to user space.


Known limitations
-----------------

- **Memory is addressable up to 64 GiB, not beyond.** The boot direct map
  and frame allocator cover 64 GiB of physical memory; RAM above that is
  ignored. Usable RAM is bounded by the firmware memory map and test
  machine (256 MiB and 2 GiB in QEMU BIOS, 256 MiB in QEMU UEFI were
  verified for v0.5.0; VirtualBox was verified for v0.4.1).
  There is no memory hotplug, NUMA or high-memory remapping.
- **`active_level4_table()` hands out `&'static mut` repeatedly**, which is
  technically aliasing UB. It is a pragmatic bring-up shortcut and works in
  practice, but it is not sound and is tracked as technical debt.
- **No APIC, no SMP.** The PIC and PIT are single-core legacy hardware.
  Multiprocessing needs the APIC and IO-APIC. All cores (one, currently)
  run with interrupts disabled inside address-space `with_active` sections.
- **Keyboard is US layout** and decodes scancode set 1 only. Arrow keys
  and their held state are supported; there is no full international
  layout or AltGr handling.
- **Mouse is polled, not interrupt-driven**, and uses raw PS/2 counts
  without acceleration or scaling. IntelliMouse wheel packets are decoded
  and scroll the Terminal, but there is no USB HID or virtio input.
- **The kernel heap is fixed at 2 MiB** and cannot grow. Process memory is
  separate (process heap arena and `VirtualAlloc`), but there is no swap or
  demand paging and `VirtualAlloc` commits eagerly within its 128 MiB
  per-call limit.
- **Process heap pages are not freed individually.** `HeapFree` recycles
  blocks inside the 768 MiB arena; mapped pages return to the frame
  allocator only when the process exits.
- **Software compositor only.** Everything is rendered in software with no
  hardware acceleration or vsync. Since 0.5.0 the kernel owns a shared
  XRGB8888 backbuffer for ring-3 clients (`display_map`/`display_present`),
  but the temporary in-kernel desktop still draws directly to the single
  linear framebuffer, so full-screen redraws remain expensive under pure
  emulation (TCG) and screen tearing is possible. Clock ticks avoid full
  redraws, app updates are throttled, and span-based circles plus
  visible-strip-only shadows keep the desktop usable. Porting the compositor
  to Zeybros ring 3 is the next milestone.
- **Native ABI gaps.** `mmap` is anonymous-only (file-backed mappings return
  `-ENODEV`); `MAP_SHARED` anonymous mappings currently use private backing
  until file-backed mappings land. `spawn` supports stdio handle
  redirection, argv/envp and ELF64 or PE32+ images, but there is no
  filesystem handle passing beyond stdio, no `exec`-in-place, no signals
  beyond `SIGKILL`/`SIGTERM`, and no process groups or sessions.
- **CMOS RTC wall clock, no timezone or NTP.** The panel and `date`/`time`
  read the CMOS MC146818 RTC (polled); there is no timezone conversion,
  daylight-saving handling or network time sync.
- **In-memory filesystem.** ramfs v2 is hierarchical (folders, attributes,
  RTC timestamps, 16 MiB volume statistics) but lives only in RAM, so files
  and Notepad contents reset on reboot; there is no disk driver or
  persistent storage yet.
- **Framebuffer mode is firmware-selected.** Xdos requests 1024x768 with
  no depth preference and supports 16/24/32 bpp direct-RGB modes; other
  resolutions are handled by clipping/window-size limits, but the layout
  and theme were tuned for 1024x768. Unsupported or absent linear
  framebuffers fall back to the text-mode shell.
- **Minimal `.exe` compatibility only.** The PE32+ loader handles
  freestanding console executables up to 1 GiB `SizeOfImage` / 128 MiB
  mapped bytes / 96 sections, with ABS/HIGH/LOW/HIGHLOW/DIR64 relocations
  and 50 `KERNEL32.DLL` imports by name (console I/O, modes and text
  attributes, startup/command line, environment, cwd, module name, files
  and directories, wildcard search, last error, clock/sleep, and heap/
  `VirtualAlloc`; see [`RELEASE.md`](../../RELEASE.md) for the exact API
  table and limits). It is not Wine or a Win32/NT subsystem: there is no
  DLL loader or any non-`KERNEL32.DLL` API, no ordinal imports, no threads,
  TLS, SEH, GUI (`user32`), registry, networking/Winsock, CRT or userland
  process-creation ABI; console modes are stored but stdin stays
  line-buffered; `GetSystemTime`/`GetLocalTime` share the RTC reading;
  several wide/advanced file APIs (`DeleteFileW`, `GetFileAttributesW`,
  `FindFirstFileW`, `CreateDirectoryW`, `MoveFile*`, `CopyFile*`,
  `RemoveDirectory*`, file times, directory handles) are absent. Chrome,
  VS Code and similar applications will not run; the built-in Files app and
  cmd-style shell, plus the Win32 file APIs over ramfs, cover basic file
  management.
- **No disk or USB storage.** Files live in ramfs seeded at build time
  (including `assets/exe/hello.exe` embedded with `include_bytes!`), so
  other `.exe` files can only be tried by embedding/adding them to ramfs.
  Anything a PE writes through the Win32 file APIs lands in the 16 MiB
  in-memory ramfs and is lost on reboot. Regression fixtures are gated
  behind the `test-fixtures` Cargo feature and must not be included in
  release images.
- **The desktop is still in-kernel in the `compat` profile.** The 0.5.0
  workspace enforces the kernel/userland source boundary (`zeybros-abi` is
  the only userland crate linked into `xdos`) and the `minimal` profile
  proves the kernel boots without any GUI, but the temporary desktop, apps
  and shell still live in `kernel/src/gui`, `apps`, `cmd` and `console`
  under the default profile. They move to a ring-3 Zeybros Desktop
  compositor in the next release.
- **Legacy shell runs one `.exe` at a time.** The cmd.exe-style shell still
  runs one PE job to completion before starting the next, and the Win32
  process-creation API is absent. Native ring-3 processes, however, can
  `spawn` multiple children, `wait` on them and `kill` them (demonstrated
  by `zeybros-smoke`). There is still no SMP.


Next steps
----------

The natural order from here:

1. **Zeybros Desktop in ring 3 (v0.6.0)** - port the compositor and window
   manager, top panel, dock/start menu and built-in apps out of
   `kernel/src/{gui,apps,cmd,console}` into a single ring-3 Zeybros process
   using the 0.5.0 ABI (`display_map`/`display_present`, `input_read`,
   `spawn` for PE `.exe` apps, channels for IPC), and drop the temporary
   in-kernel desktop from release images.
2. **Liquid Glass redesign (v0.7.0)** - cached software blur, aurora
   mint/cyan/indigo palette, anti-aliased open-licensed UI font atlas
   (Terminal keeps CP437 VGA font), traffic-light window controls, centered
   titles, resize/snap.
3. **More user-mode ABI** - file-backed `mmap`, `MAP_SHARED` backing,
   signals beyond KILL/TERM, the remaining wide Win32 file APIs
   (`DeleteFileW`, `GetFileAttributesW`, `FindFirstFileW`/`FindNextFileW`,
   `CreateDirectoryW`), file management/directory handles, then
   threads/TLS and SEH, grow the `KERNEL32`/`ucrtbase` surface beyond the
   current 50 functions, named imports from more DLLs and a simple DLL
   loader. Real Windows apps remain far out of scope, but more small PE
   programs can be supported incrementally.
4. **Persistent storage** - a block driver and simple on-disk filesystem on
   top of the ramfs VFS layer, so `.exe` files and user data can be loaded
   from disk instead of being embedded.
5. **More hardware** - bind the e1000 NIC found by PCI, PS/2 mouse IRQs,
   RTC update interrupts, and USB/virtio input.
6. **Memory and graphics polish** - grow the kernel heap beyond 2 MiB,
   return freed process-heap pages early, damaged-rectangle-only
   compositing in the ring-3 compositor, vsync where available.

Adding C modules is also straightforward whenever you want them: a `build.rs`
using the `cc` crate compiles `csrc/*.c` freestanding, and Rust calls in
through `extern "C"`.
