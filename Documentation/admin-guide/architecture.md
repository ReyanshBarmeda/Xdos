Xdos architecture
==================

This guide describes how Xdos boots, which subsystems exist, how the
Zeybros layer uses them, how graphics and input work, and where the
current limits are. Xdos (`kernel/`) is the only kernel in the tree;
Zeybros (`zeybros/`) is the OS and userland layer that runs in ring 3.
The 0.6.0 kernel contains no GUI toolkit, compositor, apps, shell,
console mirror or GUI font.


Boot sequence
-------------

1. **GRUB2 boot menu** - `distro/grub.cfg` plus the generated theme in
   `distro/theme/` (1024x768 PNG background, 9-slice menu pixmaps,
   countdown progress bar, `Unifont Regular 16` text). The menu offers
   *Xdos OS 0.6.0 - Graphical Desktop*, *Reboot* and *Shut Down* and times
   out after 5 seconds. GRUB loads the kernel as a Multiboot2 image, loads
   `/boot/zeybros.initrd` as `module2`, and supplies a 1024x768 linear
   framebuffer with the nearest colour depth the firmware supports
   (`depth = 0` in the header).
2. **`kernel/boot/boot.S`** - GRUB loads this at 1 MiB in 32-bit protected
   mode. It stashes the Multiboot2 info pointer from `ebx` (CPUID clobbers
   `ebx`, so this happens first), verifies Multiboot2/CPUID/long-mode
   support, builds the initial page tables, enables PAE + long mode +
   paging and far-jumps to 64-bit code. The page tables contain:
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
   IPC -> driver framework -> PCI scan -> drivers -> mouse -> framebuffer ->
   display backbuffer -> input queue -> network stub -> `sti`.
5. **Post-init** - runs the boot self-test (breakpoint exception, heap
   allocate/drop/re-allocate, heap page translation, timer tick check), then
   spawns the two ring-3 programs from the boot initrd: `/bin/zeybros-smoke`
   as pid 2 (the 207-check ABI self-test) and `/bin/zeybros-desktop` as
   pid 3 (Zeybros Desktop 0.1.0). It logs
   `2 tasks spawned, handing off to scheduler` and calls `scheduler::start()`,
   which masks interrupts, publishes the first task and switches; the first
   task's trampoline enables interrupts with `sti`. Every task owns a 16 KiB
   kernel stack (guard page after it) and a 16-byte-aligned FPU state saved
   with `FXSAVE64`/`FXRSTOR64`; `activate_task()` points TSS.RSP0, the
   SYSCALL kernel-stack slot and CR3 at the incoming task before each
   switch. Ring-3 spawns clone the shared kernel entries from the root L4
   snapshot, never from the current CR3. There is no boot splash, no
   in-kernel fallback shell and no counter tasks. If `/bin/zeybros-desktop`
   cannot open a usable display it prints
   `zeybros-desktop: no usable display (error N)` and exits 1.


What works
----------

| Subsystem | File | Notes |
|---|---|---|
| Boot to long mode | `kernel/boot/boot.S` | Multiboot2, CPUID checks, low 1 GiB identity map + 64 GiB higher-half direct map, PAE + long mode, COM1 boot-error diagnostics |
| GRUB theme | `distro/grub.cfg`, `distro/theme/`, `tools/gen-grub-theme.py` | Branded BIOS + UEFI menu, logo, countdown bar, 0.6.0 version text |
| GDT + TSS | `kernel/src/gdt.rs` | Ring-0/ring-3 segments, double-fault IST stack; TSS RSP0 is updated per task (`set_kernel_stack`) |
| Interrupts (IDT) | `kernel/src/interrupts.rs` | Divide-by-zero, breakpoint, invalid opcode, GPF, page fault, double fault; ring-3 faults terminate only the faulting process; timer IRQ wakes `Input` and `Timer` waiters |
| PIC remapping | `kernel/src/pic.rs` | Moves IRQs off the exception vectors to 0x20-0x2F |
| Timer | `kernel/src/pit.rs` | PIT at 100 Hz; uptime counter, `sleep_ms`, preemption tick |
| Keyboard | `kernel/src/keyboard.rs` | PS/2 scancode set 1, shift/caps/ctrl/alt, arrow-key (E0) decoding, Ctrl combinations, nav/edit keys, held-key tracking, press and release events in a key ring buffer |
| Mouse | `kernel/src/mouse.rs` | Polled PS/2 aux-port packets, IntelliMouse negotiation (4-byte wheel packets), bounds-clamped position/buttons and wheel accumulation |
| RTC | `kernel/src/rtc.rs` | Polled CMOS MC146818 wall clock (`date`, `time`, file timestamps, desktop panel clock, `SYS_CLOCK`, Win32 `GetSystemTime`) |
| Physical memory | `kernel/src/memory.rs` | Multiboot2 memory map parsing, bitmap frame allocator over up to 64 GiB (16,777,216 frames, 2 MiB `.bss` bitmap), `phys_to_virt` direct-map aliasing, alloc **and** free |
| Virtual memory | `kernel/src/memory.rs`, `kernel/src/address_space.rs` | 4 KiB page mapper over the direct map, table walking, translation, `user_range_ok`, owned-frame address spaces with teardown and `KernelReserved` guard |
| Kernel heap | `kernel/src/allocator.rs` | Fixed 2 MiB linked-list allocator with coalescing; `Box`, `Vec`, `String` all work |
| Output | `kernel/src/vga_buffer.rs`, `kernel/src/serial.rs` | `println!` writes the VGA text buffer and mirrors to COM1; `serial_println!` writes COM1 only |
| Framebuffer | `kernel/src/boot_info.rs`, `kernel/src/framebuffer.rs` | Multiboot2 framebuffer tag parsing, direct-map alias for the physical framebuffer, 16/24/32 bpp direct-RGB encoding, fast span/rect fills for `display_present` |
| Display backbuffer | `kernel/src/display.rs` | Shared XRGB8888 backbuffer (`width*height*4`, 3072 KiB at 1024x768, refcounted frames mapped at `0x0000_4000_0000_0000`), `display_info`/`display_map`/`display_present` with up to 256 clipped damage rectangles |
| Input queue | `kernel/src/input.rs` | 256-entry `InputEvent` queue (keys with modifiers and a release flag, pointer moves, buttons, wheel), woken by keyboard IRQ and timer polling, `input_read` blocks on `WaitReason::Input` or `CALL_NONBLOCK` |
| Filesystem | `kernel/src/vfs/` | Hierarchical in-memory ramfs: case-insensitive dirs, attributes, RTC timestamps, wildcards, 16 MiB volume stats, seeded `/home/admin` (`Documents/welcome.txt`, `readme.txt`, `notes.txt`, `hello.exe`), `/etc/motd`, `/tmp`, `/bin` plus legacy `/readme.txt`/`/motd.txt`; dev fixtures only with Cargo feature `test-fixtures` |
| Boot initrd | `kernel/src/vfs/initrd.rs`, `kernel/src/boot_info.rs`, `tools/make-initrd.py` | Multiboot2 module tags, `XINITRD1` archive validation (bounds, canonical absolute paths, duplicates) and mount into ramfs before scheduling; v0.6.0 release initrd is 228,118 bytes with `/bin/zeybros-smoke` and `/bin/zeybros-desktop` |
| Handles | `kernel/src/handle.rs` | Per-process handle table: 0/1/2 (keyboard stdin, COM1 serial, VGA console), ramfs files with per-handle offset, channel endpoints; dup into `spawn` stdio; refcounted release |
| Channels | `kernel/src/channel.rs` | Full-duplex byte channels, 64 KiB queue per direction, blocking sends/receives or `CALL_NONBLOCK` (`-EAGAIN`), EOF after peer close and `-EPIPE` on send, freed when both sides close |
| IPC | `kernel/src/ipc.rs` | 32-slot message queue plus channels above |
| Scheduler | `kernel/src/scheduler.rs`, `kernel/src/task.rs`, `kernel/boot/context_switch.S` | Round-robin preemptive kernel and user tasks, per-task CR3, 16 KiB kernel stacks and FPU state, blocked tasks (`WaitReason::Child`/`Channel`/`Input`/`Timer`) with `wake_blocked_on`/`wake_all_blocked`, `REAP_QUEUE`/`reap_pending`, exit statuses (`128+sig` on kill, 139 on fault), `block_current`, `with_current_process` |
| PCI | `kernel/src/pci.rs` | 32-bit config-space scan and device list |
| Driver framework | `kernel/src/driver/`, `kernel/src/net/` | Driver registration hooks called from `kernel_main`; networking is still a stub with no NIC bound |
| Syscalls | `kernel/src/syscall.rs`, `kernel/boot/syscall_entry.S`, `zeybros/abi/` | `syscall`/`sysret` entry with per-task kernel stack and full argument restore; native ABI (non-negative or `-errno`) plus 50 Win syscalls `0x100`-`0x131`; `zeybros-abi` is the canonical number/type source |
| PE32+ loader | `kernel/src/pe.rs` | Sparse AMD64 console `.exe` loader, base relocations, 50-import IAT patcher, user API thunk page (`STUB_STRIDE = 48`, up to six Win64 arguments), per-process command-line page |
| Win64 shim | `kernel/src/win32.rs`, `kernel/src/syscall.rs`, `kernel/src/process.rs` | Exit-status handoff and default-console fallback; Win32 console I/O follows the process handle table (channel/file/serial/VGA), plus per-process Win32 state (last error, cwd, module path, environment map, console modes/text attribute, file and find handles), process heap and `VirtualAlloc`/`VirtualFree` for the 50 `KERNEL32.DLL` functions |
| ELF / processes | `kernel/src/elf.rs`, `kernel/src/process.rs`, `kernel/src/address_space.rs` | Bounds-checked two-pass ELF64 loader with merged W^X page permissions, PE32+ loading through the same `spawn` path, per-process private page tables cloning the kernel root L4, 1 MiB stack, `mmap`/`mprotect`/`munmap` incl. `PROT_NONE`, shared-frame refcounting and teardown |
| Zeybros ABI | `zeybros/abi/` | `zeybros-abi`: syscall numbers, errno values, flags and `#[repr(C)]` types (`DisplayInfo`, `DamageRect`, `InputEvent`, `ClockInfo`, `StatInfo`, `ChannelPair`, `StdioHandles`); the only userland crate linked into `xdos` |
| Zeybros runtime | `zeybros/runtime/` | `entry!` startup shim, typed syscall wrappers, anonymous-mapping heap allocator, path/file helpers, time and build-stamp helpers, display/input helpers, and `Command`/`Child`/`Output` over channel-backed stdio |
| Zeybros graphics | `zeybros/gfx/` | `Surface`, clipped `Canvas`, shapes and the 8x16 CP437 bitmap font compiled from `assets/vga8x16.bin` |
| Zeybros shell | `zeybros/shell/` | `Session` ring-3 command interpreter with built-ins and child-process launching |
| Zeybros apps | `zeybros/apps/` | Terminal, Files, Notepad, Calculator, About, Snake, Pong, Tic-Tac-Toe and 2048 |
| Zeybros Desktop | `zeybros/desktop/` | `zeybros-desktop` 0.1.0: ring-3 compositor and window manager (pid 3), own `linker.ld` |
| Smoke test | `zeybros/smoke/` | `zeybros-smoke`: 207-check `no_std` ring-3 ELF self-test packed in the initrd and spawned as pid 2 |


Rendering and output
--------------------

### Kernel output and framebuffer selection

`println!` writes to the VGA text buffer at `0xb8000` and mirrors every byte
to COM1, so headless runs capture the boot log. The kernel does not draw
text into the linear framebuffer and has no boot splash or framebuffer
console in 0.6.0; after hand-off COM1 carries kernel process exit/fault
lines plus the serial output of ring-3 programs.

The Multiboot2 header requests 1024x768 with depth 0 (no preference).
GRUB/BIOS VBE and GRUB/UEFI GOP both select the nearest available mode. On
QEMU BIOS the kernel receives a 1024x768, 24 bpp VBE surface at
`0xfd000000` with a 3072-byte pitch; on QEMU UEFI (q35 + OVMF) it receives
a 1024x768, 24 bpp GOP surface at `0x80000000` with a 3072-byte pitch.
32 bpp modes (pitch 4096) and 16 bpp direct-RGB modes are also supported;
the channel positions and sizes from the Multiboot2 framebuffer tag are
honoured, so BGR and RGB orderings both work.

`Fb::encode` has fast paths for the two common byte-per-channel layouts
(32 bpp and 24 bpp, R/G/B or B/G/R) and for RGB565. `display_present`
converts XRGB8888 pixels with `Fb::encode` and writes spans with
`Fb::fill_span_encoded`: 32 bpp spans are written two pixels at a time with
64-bit stores, 24 bpp spans with overlapping 4-byte stores (so three store
instructions cover a pixel), and 16 bpp spans with 64-bit stores of four
pixels. `display::init` allocates the shared backbuffer once after the
framebuffer is known; a missing or unsupported framebuffer leaves the
backbuffer disabled and `display_info` fails, which makes the ring-3
desktop exit with its no-display error.

### Desktop compositor

`zeybros-desktop` runs as a ring-3 process. At startup `Display::open`
reads `display_info`, maps the shared XRGB8888 backbuffer with
`display_map`, and logs
`zeybros-desktop: display <w>x<h> stride <stride> (build N (hash))`.
The desktop loop draws into `zeybros-gfx`'s `Surface`/`Canvas` (software
compositing, row-span circles, clipped primitives), presents damaged
rectangles with `display_present` (`present_all` for a full repaint), polls
`input_read` non-blocking, and sleeps about 8 ms per idle iteration with
`SYS_SLEEP`. The composition order is: vertical-gradient wallpaper with
decorative rings and the watermark logo, desktop icons, the 32-pixel top
panel (Zeybros start button, taskbar buttons, clock), the start menu when
open, then the software cursor with a drop shadow.

The window stack doubles as z-order; clicking, launching or restoring a
window moves it to the top. One window per `AppId` is kept: launching an
open app restores and focuses it. Windows can be dragged by the title bar,
minimized to the taskbar, maximized/restored (the square button or a
double-click on the title bar) and closed; the panel clock comes from
`SYS_CLOCK`. There is no vsync and no hardware acceleration, so full-screen
redraws remain expensive under pure TCG emulation.

### Terminal, shell and filesystem

The Terminal app (`zeybros/apps/src/terminal.rs`) renders a scrollback
console in the ring-3 desktop and submits each line to
`zeybros-shell::Session::execute`. `zeybros-shell` is a small command
interpreter:

- **Built-ins:** `help`, `ver`/`version`/`about`, `echo`, `pwd`, `cd`,
  `ls`/`dir`, `cat`/`type`, `mkdir`/`md`, `rmdir`/`rd`, `rm`/`del`/`erase`,
  `touch`, `mv`/`move`/`rename`/`ren`, `write FILE TEXT...`, `date`, `time`,
  `uptime`, `sleep MS`, `clear`/`cls`, `exit`/`quit`. `ver` prints
  `Zeybros 0.1.0 - build N (hash)` and
  `Xdos kernel, x86_64, ring-3 userland`.
- **Programs:** any other command name is resolved in the session's cwd
  and `/bin`, appending `.exe` when it has no extension, and launched with
  `zeybros_runtime::process::Command`: three channel pairs are created,
  one endpoint of each is passed to the child through `SYS_SPAWN` as
  handles 0/1/2, the child is waited for while the parent drains
  stdout/stderr non-blockingly, and the captured bytes are printed after
  the child exits. Non-zero statuses append `[exit N]`.
- **Line editor:** arrows, Home/End/Delete, Up/Down history, Ctrl+L/C/U,
  PageUp/PageDown and mouse-wheel scrollback; `exit` closes the window.
- **Limits:** no pipes, redirections, quotes, wildcards, environment
  variables, batch scripts, command chaining or Tab completion; child stdin
  is closed and there is no Ctrl+C cancellation of a running child; the
  Terminal waits synchronously for the child, so the desktop neither
  repaints the Terminal nor processes its input until the child exits.

The filesystem (`kernel/src/vfs/`) is a hierarchical in-memory ramfs with
case-insensitive lookup, `/` separators, `.`/`..`, home contraction for
`/home/admin`, create/write/append/truncate, mkdir/rmdir,
rename/unlink, stat/list, wildcard matching, attributes (`R`/`H`/`S`/`A`),
RTC timestamps, 16 MiB volume stats and label `XDOS` (serial `5844-4F53`).
The release kernel seeds `/home/admin` (`Documents/welcome.txt`,
`readme.txt`, `notes.txt`, `hello.exe`), `/etc/motd`, `/tmp`, `/bin`, and
the legacy root `readme.txt`/`motd.txt`; the boot initrd adds
`/bin/zeybros-smoke` and `/bin/zeybros-desktop`. Files, Notepad and the
Terminal all go through the native file syscalls; ramfs resets on reboot
and there is no disk driver yet.

### Applications and games

Every app lives in `zeybros/apps` and is drawn by the desktop through
`zeybros-gfx`. **Terminal** is described above. **Files** browses ramfs
folders, previews files (showing `hello.exe` at 2,560 bytes) and supports
creating folders/files; the empty-folder preview hint reads
`Folder - press Enter to open`. **Notepad** edits and saves
`/home/admin/notes.txt` or new files. **Calculator** supports mouse and
keyboard input. **About** shows Zeybros version 0.1.0, the embedded build
number and hash, the RTC clock, display geometry, input and app/game
information. **Snake** (arrows/WASD), **Pong** (mouse paddle; click or keys
to serve), **Tic-Tac-Toe** (click a cell or press 1-9, `R` restarts, minimax
CPU) and **2048** (arrows/WASD, `R` or New Game) are the four games; each
draws with `Surface` and updates on desktop input events.

### Input

The PS/2 keyboard IRQ handler decodes scancode set 1, including the `0xE0`
prefixes for arrow/navigation keys, tracks shift, caps lock, ctrl/alt and
held keys, and pushes both press and release `KeyEvent`s. The kernel
`input` module converts queued key events and polled mouse changes into
`InputEvent` records: `INPUT_KEY` with a key code, modifier bits and a
release flag; `INPUT_POINTER_MOVE`; button press/release; and wheel ticks.
The Zeybros runtime (`input::from_input`) decodes these into its own
`KeyEvent` type for the desktop and apps. The PS/2 mouse is polled when
`input_read` runs; `mouse::init` resets the device, runs the IntelliMouse
sample-rate magic (200/100/80), reads the device ID via `0xF2` and switches
to four-byte wheel packets for IDs 3/4 (logging `IntelliMouse
wheel: yes`). Packets update `(x, y)` clamped to the framebuffer, button
state and accumulated wheel ticks. The desktop draws the cursor itself in
software and sleeps between polls, so blocked `input_read` callers are
woken by the 100 Hz timer (`WaitReason::Input`) to sample the mouse.


Zeybros layer, native ABI and boot initrd
-----------------------------------------

The repository separates the only kernel (**Xdos**, `kernel/`) from the
OS/userland layer (**Zeybros**, `zeybros/`). The workspace has eight
members: `kernel` (`xdos`), `zeybros/abi` (`zeybros-abi`), `zeybros/runtime`
(`zeybros-runtime`), `zeybros/gfx` (`zeybros-gfx`), `zeybros/shell`
(`zeybros-shell`), `zeybros/apps` (`zeybros-apps`), `zeybros/desktop`
(`zeybros-desktop`) and `zeybros/smoke` (`zeybros-smoke`). Every crate is
`no_std` and has zero crates.io dependencies. The kernel links only
`zeybros-abi`; no runtime, graphics, shell, app or desktop crate is linked
into `xdos`.

- **`zeybros-abi`** owns the syscall numbers, errno values, flags and
  `#[repr(C)]` types shared by both sides.
- **`zeybros-runtime`** supplies `entry!` (emits `_start`, aligns the
  stack, calls `main` and exits with its return value), typed syscall
  wrappers, an anonymous-mapping heap allocator (one mapping tried at
  16 MiB, 4 MiB then 1 MiB), filesystem and path helpers, clock/build
  helpers (`build::stamp()`, `build::commit_count()`,
  `build::commit_hash()`), display mapping/presentation, input decoding,
  and `Command`/`Child`/`Output` over channels.
- **`zeybros-gfx`** provides `Surface`, a clipped `Canvas` with filled and
  rounded rectangles, outlines, lines, circles and the 8x16 CP437 font.
- **`zeybros-shell`** provides the `Session` command interpreter.
- **`zeybros-apps`** holds the nine apps and games.
- **`zeybros-desktop`** is the compositor/window manager binary: `main.rs`
  (using `entry!`), `desktop.rs` and `cursor.rs`.
- **`zeybros-smoke`** is the ring-3 ABI self-test packed into the initrd.

`zeybros-smoke` and `zeybros-desktop` link at `0x40000000` with their own
`linker.ld` scripts (above the low 1 GiB supervisor identity map and well
below the stack at 2 GiB) and are built as separate ELFs.

Native syscalls return a non-negative result or `-errno` and use the same
register convention as the Win32 thunks (`rax` = number, args in
`rdi`/`rsi`/`rdx`/`r10`/`r8`/`r9`). The table lives in
`zeybros/abi/src/syscall.rs` and `kernel/src/syscall.rs`:

| Area | Calls |
|---|---|
| Process | `write`(1), `read`(2), `yield`(3), `open`(5), `close`(6), `getpid`(39), `spawn`(56), `exit`(60), `wait`(61), `kill`(62) |
| Memory | `mmap`(9), `mprotect`(10), `munmap`(11) |
| IPC | `ipc_send`(24), `ipc_recv`(25), `channel_create`(64), `channel_send`(65), `channel_recv`(66) |
| Display and input | `display_info`(0x200), `display_map`(0x201), `display_present`(0x202), `input_read`(0x203) |
| Clock, files and sleep | `clock`(0x204), `open_flags`(0x205), `stat`(0x206), `readdir`(0x207), `mkdir`(0x208), `unlink`(0x209), `rmdir`(0x20A), `rename`(0x20B), `sleep`(0x20C) |
| Win32 thunks | `0x100`-`0x131` (50 `KERNEL32.DLL` APIs) |

- **Handles (`kernel/src/handle.rs`):** each process owns a handle table.
  Handles 0, 1 and 2 are created by default as keyboard stdin, COM1 serial
  and the VGA console. `open` allocates the lowest free handle for a ramfs
  file with its own offset; `open_flags(path, flags)` adds
  `O_RDONLY`/`O_WRONLY`/`O_RDWR` plus `O_CREAT`, `O_TRUNC` and `O_APPEND`.
  `read`/`write` operate on file handles from their current offset.
  `close` releases a handle and double-close returns `-EBADF`. `spawn`
  accepts an optional `StdioHandles` struct to duplicate parent handles
  (for example channel endpoints or files) into the child's 0/1/2.
- **Metadata and directories:** `stat` fills a `StatInfo` (kind, size,
  attributes, RTC modification time); `readdir(path, index, buf, len)`
  iterates directory entries by index and returns `-ERANGE` for a short
  buffer; `mkdir`, `unlink`, `rmdir` and `rename` create and remove ramfs
  entries.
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
- **Clock and sleep:** `clock(info_ptr)` fills a `ClockInfo` with monotonic
  PIT uptime and the RTC wall clock. `sleep(ms)` records the deadline at
  `uptime + ms` and loops on `scheduler::block_current(WaitReason::Timer)`;
  the timer interrupt calls `wake_blocked_on(WaitReason::Timer)` on every
  tick, so the task wakes at 100 Hz until the deadline passes.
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
  backbuffer. `zeybros-desktop` is the only presenter in release images.
- **Input (`kernel/src/input.rs`):** the keyboard IRQ handler and the timer
  mouse poller push into a 256-entry `InputEvent` queue (key codes with
  modifier bits and a release flag, pointer moves, button press/release,
  wheel). `input_read` drains it, blocks on `WaitReason::Input` when empty,
  or returns `-EAGAIN` with `CALL_NONBLOCK`; wakeups come from the keyboard
  IRQ and timer ticks.
- **Scheduling:** `TaskState::Blocked` with `WaitReason::Child`, `Channel`,
  `Input` and `Timer` removes a task from the ready queue; `wake_blocked_on`
  and `wake_all_blocked` resume it. Every switch and block saves/restores
  the task's x87/SSE state (`FXSAVE64`/`FXRSTOR64`).
- **L4 fix (`kernel/src/memory.rs`, `kernel/src/address_space.rs`):**
  `memory::init` captures `KERNEL_ROOT_L4` from the boot CR3 before any
  address-space switch and pre-creates the shared kernel L3 table for the
  task-stack region (`0x5555_5555_0000`, L4 index `0xAA`). `AddressSpace::new`
  copies kernel entries from that root rather than whatever CR3 is active,
  so a child spawned from ring 3 no longer inherits private high mappings or
  faults on its kernel stack.

**Kernel features:** the `xdos` package has no default features and one
optional feature, `test-fixtures`, which embeds the eleven development
regression `.exe`s. The `compat` and `minimal` profiles and the `-Minimal`
build switch were removed in 0.6.0 along with the in-kernel GUI, apps,
games, shell, command layer, console mirror and counter tasks; there is
nothing left to compile out.

**Smoke suite:** `zeybros/smoke/src/main.rs` runs 207 checks over
`getpid` and unknown syscalls, `write` argument validation,
`open`/`read`/`close`, `open_flags` create/write/truncate/append, `stat`,
`readdir`, `mkdir`/`unlink`/`rmdir`/`rename`, `mmap`/`mprotect`/`munmap`
(including `PROT_NONE` and protecting the display range), display
info/map/damage clipping, non-blocking input, `clock` (wall clock and
monotonic uptime) and `sleep`, same-process channels, `--echo` child over
channel stdio with status 7, envp and argument passing, spawning the
PE32+ `/home/admin/hello.exe` child, killing a yielding child (status
137), and a deliberate ring-3 page fault in a `--fault` child (status 139,
logged while the suite continues). It ends with
`[zeybros-smoke] PASS checks=207 passed=207 failed=0`.

**Boot initrd:** GRUB loads `/boot/zeybros.initrd` as Multiboot2 `module2`.
`boot_info.rs` parses up to four module tags; `memory::init` reserves their
physical ranges before the frame allocator runs. `kernel/src/vfs/initrd.rs`
validates the `XINITRD1` header, entry count, payload bounds, canonical
absolute paths, non-empty paths, UTF-8 and duplicates before writing a single
file into ramfs. `tools/make-initrd.py build/zeybros.initrd
/bin/zeybros-smoke=build/zeybros-smoke
/bin/zeybros-desktop=build/zeybros-desktop` builds the archive; the v0.6.0
release initrd is 228,118 bytes with two files, `/bin/zeybros-smoke` and
`/bin/zeybros-desktop`. Boot logs
`[ ok ] initrd: 2 files (222 KiB) mounted`.

**Build identity:** `kernel/src/build.rs` and
`zeybros/runtime/src/build.rs` compile in the real git commit count and
short hash supplied by the build scripts (`XDOS_BUILD_COUNT`/
`XDOS_BUILD_HASH` and `ZEYBROS_BUILD_COUNT`/`ZEYBROS_BUILD_HASH`, read from
`git rev-list --count HEAD` and `git rev-parse --short=7 HEAD`, falling
back to `0`/`unknown` outside git). Both sides expose `commit_count()`,
`commit_hash()` and `stamp()` rendering `build N (hash)`; the boot banner,
Terminal banner, `ver` and About all show the same stamp.


PE32+ `.exe` loader and ring-3 user mode
----------------------------------------

The kernel has no shell of its own. PE32+ programs are launched from ring 3
by Zeybros: the Terminal resolves a program name and `Command::new(&path)`
creates channel pairs for stdin/stdout/stderr, passes one endpoint of each
as `StdioHandles` to `SYS_SPAWN`, waits for exit while draining the output
channels, and prints the captured bytes. `SYS_SPAWN` reads the image from
ramfs and hands it to `Process::spawn_native`, which dispatches on the
magic (`\x7fELF` or `MZ`). For a PE image `spawn_native` builds the command
line `"<absolute module path>" <args...>` and a `WinStartup` block from the
spawn arguments (`argv`, an environment map parsed from `envp`, cwd `/`,
default attribute `0x07`), installs the supplied stdio handles as the
child's handles 0..2, and schedules the new ring-3 process with its own
address space. The parent keeps running; the scheduler switches between it
and the child at 100 Hz while the parent blocks in channel reads or `wait`.
A PE child's console calls are dispatched from `kernel/src/syscall.rs`
through the child's handle table: a channel endpoint sends bytes to the
parent (`ERROR_BROKEN_PIPE` if the parent closed its end), a file handle
writes into ramfs, and the default serial/VGA handles fall back to COM1 and
the VGA text buffer. `spawn_pe`, `reap_pending` and the scheduler teardown
paths keep earlier dead processes freed, and process teardown closes its
Win32 file and find handles.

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
  load fails with `RelocationRequired`. The Terminal's `[exit N]` line
  reports the non-zero status for an image the loader rejects.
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
  (`0x70000000`-`0x70002000`) as reserved. `Process::spawn_native` writes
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
  `on_timer_tick` includes `TaskKind::User`: user tasks take part in the
  100 Hz round-robin, their interrupt frame is pushed on their own kernel
  stack via TSS RSP0, and resuming them returns through `iretq`. `sys_yield`
  enables interrupts before `hlt` because SYSCALL masked IF.
- **Fault isolation**: handlers for `#DE`, `#UD`, `#GP`, `#PF` and `#DF`
  check the interrupted CS RPL (`is_user_frame`). Kernel-mode faults still
  panic; ring-3 faults call `terminate_user_fault`, which logs
  `[xdos] user process fault (pid N, task 'name'): <reason> at rip 0x...`
  to COM1, records exit code 139 via `win32::finish`, and calls
  `exit_current_user()`. Only the faulting process dies; the parent sees
  status 139 and the desktop continues.
- **Exiting and reaping**: the exiting task runs on its own CR3 and kernel
  stack, which must not be freed underneath it. `exit_current_user()` queues
  `(Process, kernel_stack_base)` in `REAP_QUEUE`, loads the next task's
  kernel stack/CR3 and switches via `xdos_exit_to_next` /
  `context_switch`; it never returns to the exiting process.
  `reap_pending()` runs with interrupts disabled from `syscall_dispatch`,
  `exit_current_user` and spawn paths (always after the dying task has
  switched off its CR3 and stack), drops the `Process` (`Box::from_raw`,
  running `AddressSpace::drop` and freeing all owned frames) and unmaps the
  task's kernel stack pages. Kernel-stack allocation rolls back partially
  mapped pages on failure; a failed `spawn_native` drops the `Process` box
  and releases any supplied stdio handles so nothing leaks.
- **Win syscalls (`kernel/src/syscall.rs`, `kernel/src/process.rs`)**:
  - `0x100 GetStdHandle(which)`: matches the low 32 bits of `-11` (stdout
    -> 1), `-10` (stderr -> 2), `-12` (stdin -> 0).
  - `0x101 WriteFile(handle, buf, len, written_ptr, overlapped)`: console
    handles 1/2 send bytes through `win_console_write`, which dispatches on
    the process handle table: `Channel` sends to the endpoint
    (`ERROR_BROKEN_PIPE` if closed), `File` writes into ramfs at the
    handle offset, `Serial` writes COM1 and `Vga` writes the VGA console;
    the default binding uses `win32.rs`. Input is capped at 16 MiB, validated
    with `user_ok` (a real page-table walk) and streamed in 16 KiB chunks;
    the byte count is stored through `written_ptr` when non-null and the
    call returns 1. Handle 0 fails with `ERROR_INVALID_HANDLE`; other
    handles are file handles created by `CreateFileA/W` and write at the
    current position (zero-filling a gap past EOF, failing with
    `ERROR_DISK_FULL` past the 16 MiB volume) and advance the position.
  - `0x102 ExitProcess(code)` / `SYS_EXIT`: records the exit status and
    retires the task through `exit_current_user()`.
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
    console-only output (handles 1/2) routed through `win_console_write`
    like `WriteFile`; `A` caps at 1 MiB bytes and streams 16 KiB chunks;
    `W` decodes up to 512 Ki UTF-16 code units to UTF-8, streams in chunks,
    and writes the count in characters. Both store the count through
    `written_ptr` when non-null and return 1 (0 with
    `ERROR_INVALID_HANDLE` for other handles).
  - `0x10A ReadFile(handle, buf, len, read_ptr, overlapped)`,
    `0x10B ReadConsoleA(handle, buf, len, read_ptr, reserved)`: handle 0
    reads stdin through `win_console_read`, which follows the handle table:
    a `Channel` endpoint receives until data or EOF (0 on close), a `File`
    reads at its offset, and the default console binding waits for bytes
    from the kernel keyboard queue. Console reads are capped at 64 KiB and
    file reads at the 16 MiB volume size; the destination is validated in
    full. Handles 1/2 fail with `ERROR_INVALID_HANDLE` for reads. Other
    handles are Win32 file handles read from the current position (0 bytes
    at EOF). Read-only/closed handles fail with `ERROR_ACCESS_DENIED` (5) /
    `ERROR_INVALID_HANDLE` (6).
  - `0x10C GetConsoleMode` / `0x10D SetConsoleMode`: per-process input and
    output mode words (defaults `0x0007` / `0x0003`); console handles only.
  - `0x10E GetConsoleScreenBufferInfo`: writes the 22-byte
    `CONSOLE_SCREEN_BUFFER_INFO` (80x25 window, maximum 80x25, cursor at
    0,0, current attribute). `0x10F SetConsoleTextAttribute`: stores the
    per-process attribute (`win_text_attr`); raw bytes are passed through,
    no SGR escape stream is generated.
  - `0x110 GetCommandLineA` / `0x111 GetCommandLineW`: pointers to the
    per-process command line (`CMDLINE_A` / `CMDLINE_W`, 2 KiB each).
    `0x112/0x113 GetEnvironmentVariableA/W` and `0x114/0x115
    SetEnvironmentVariableA/W`: case-insensitive lookup in the process's
    environment map seeded from `envp` at `spawn` (setting a NULL value
    deletes; missing lookup returns 0 with `ERROR_ENVVAR_NOT_FOUND` = 203
    and reports the required size in the buffer case). `0x116/0x117
    GetCurrentDirectoryA/W` and `0x118/0x119 SetCurrentDirectoryA/W`:
    relative paths resolve against the process cwd (starts at `/` for PE
    images); getters return the required length including NUL when the
    buffer is too small; setting requires an existing directory. `0x11A
    GetModuleFileNameA`: copies the full ramfs path, truncating to
    `nSize - 1` plus NUL and setting `ERROR_INSUFFICIENT_BUFFER` (122) on
    truncation. `0x11B/0x11C GetStartupInfoA/W`: zeroed 104-byte
    `STARTUPINFO` with `cb = 104`. `0x11D/0x11E
    GetCurrentProcessId/GetCurrentThreadId`: the PID.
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
    `hlt` loop against PIT uptime (a parent's `SYS_KILL` can retire the
    process). `0x130 GetSystemTime` / `0x131 GetLocalTime`: 16-byte
    `SYSTEMTIME` from the CMOS RTC including the weekday; both return the
    RTC reading (no timezone conversion).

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
its per-call cap (no demand paging or swap). The ring-3 shell runs one
child program at a time per Terminal and closes the child's stdin, so
interactive stdin-consuming `.exe` programs cannot be driven from the
Terminal yet. The bundled `hello.exe` is built by `tools/make-demo-exe.py`
as a freestanding 2,560-byte PE32+ console image at `0x140000000` with three
imports. The eleven regression fixtures (`reloc.exe`, `bigbss.exe`,
`memapi.exe`, `crash.exe`, `spin.exe`, `console.exe`, `stdin.exe`,
`envcwd.exe`, `fileapi.exe`, `find.exe`, `clock.exe`) are built by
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
  - Zeybros ELF images (`zeybros-smoke`, `zeybros-desktop`): linked at
    `0x4000_0000` (1 GiB), above the supervisor identity window;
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
    below the backbuffer at `0x80`), capped at 128 MiB per call. The Zeybros
    runtime heap is the first such anonymous mapping (16 MiB preferred,
    falling back to 4 MiB then 1 MiB).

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
  verified for v0.6.0; VirtualBox was verified for v0.4.1 and not re-run
  for v0.6.0). There is no memory hotplug, NUMA or high-memory remapping.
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
  separate (the Zeybros runtime heap and the Win32 heap arena, both backed
  by anonymous frames), but there is no swap or demand paging and
  `VirtualAlloc` commits eagerly within its 128 MiB per-call limit.
- **Process heap pages are not freed individually.** `HeapFree` recycles
  blocks inside the 768 MiB arena; mapped pages return to the frame
  allocator only when the process exits.
- **Software compositor only.** Zeybros Desktop composes and blits in
  software with no hardware acceleration or vsync. It presents damaged
  rectangles through `SYS_DISPLAY_PRESENT`, keeps span-based circles,
  throttles app updates and sleeps about 8 ms between idle input polls with
  `SYS_SLEEP`, but full-screen redraws remain expensive under pure
  emulation (TCG) and screen tearing is possible.
- **Desktop window manager limits.** One window per app; windows can be
  dragged, minimized, maximized/restored and closed, but not resized
  arbitrarily; there is no clipboard or text selection; the compositor
  does not repaint while the Terminal waits for a child program.
- **Native ABI gaps.** `mmap` is anonymous-only (file-backed mappings return
  `-ENODEV`); `MAP_SHARED` anonymous mappings currently use private backing
  until file-backed mappings land. `spawn` supports stdio handle
  redirection, argv/envp and ELF64 or PE32+ images, but there is no
  filesystem handle passing beyond stdio, no `exec`-in-place, no signals
  beyond `SIGKILL`/`SIGTERM`, and no process groups or sessions.
- **CMOS RTC wall clock, no timezone or NTP.** The desktop panel clock,
  `date`/`time` and `SYS_CLOCK` read the CMOS MC146818 RTC (polled); there
  is no timezone conversion, daylight-saving handling or network time sync.
- **In-memory filesystem.** ramfs is hierarchical (folders, attributes,
  RTC timestamps, 16 MiB volume statistics) but lives only in RAM, so files
  and Notepad contents reset on reboot; there is no disk driver or
  persistent storage yet.
- **Framebuffer mode is firmware-selected.** Xdos requests 1024x768 with
  no depth preference and supports 16/24/32 bpp direct-RGB modes; other
  resolutions are handled by clipping/window-size limits, but the layout
  and theme were tuned for 1024x768. Since 0.6.0 there is no text-mode
  fallback shell in the kernel: without a usable framebuffer `zeybros-desktop`
  prints `zeybros-desktop: no usable display (error N)` on COM1 and exits.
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
  line-buffered on the default console; `GetSystemTime`/`GetLocalTime` share
  the RTC reading; several wide/advanced file APIs (`DeleteFileW`,
  `GetFileAttributesW`, `FindFirstFileW`, `CreateDirectoryW`, `MoveFile*`,
  `CopyFile*`, `RemoveDirectory*`, file times, directory handles) are
  absent. Chrome, VS Code and similar applications will not run; the
  ring-3 Files app and Terminal shell, plus the Win32 file APIs over ramfs,
  cover basic file management.
- **No disk or USB storage.** Files live in ramfs seeded at build time
  (including `assets/exe/hello.exe` embedded with `include_bytes!`), so
  other `.exe` files can only be tried by embedding/adding them to ramfs.
  Anything a PE writes through the Win32 file APIs lands in the 16 MiB
  in-memory ramfs and is lost on reboot. Regression fixtures are gated
  behind the `test-fixtures` Cargo feature and must not be included in
  release images.
- **The ring-3 shell runs one child `.exe` at a time.** `Command::output`
  creates channels, spawns the child, drains stdout/stderr and waits for
  exit; the Terminal prints the captured output only after the child
  exits, child stdin is closed, and there is no Ctrl+C cancellation or job
  control. The shell has no pipes, redirections, wildcards, environment
  variables, batch scripts, command chaining or Tab completion. Native
  ring-3 processes can `spawn` multiple children, `wait` on them and `kill`
  them (demonstrated by `zeybros-smoke`); the Win32 process-creation API is
  absent. There is still no SMP.


Next steps
----------

The natural order from here:

1. **Liquid Glass redesign (v0.7.0)** - cached software blur, aurora
   mint/cyan/indigo palette, anti-aliased open-licensed UI font atlas
   (Terminal keeps CP437 VGA font), traffic-light window controls, centered
   titles, resize/snap.
2. **More user-mode ABI** - file-backed `mmap`, `MAP_SHARED` backing,
   signals beyond KILL/TERM, the remaining wide Win32 file APIs
   (`DeleteFileW`, `GetFileAttributesW`, `FindFirstFileW`/`FindNextFileW`,
   `CreateDirectoryW`), file management/directory handles, then
   threads/TLS and SEH, grow the `KERNEL32`/`ucrtbase` surface beyond the
   current 50 functions, named imports from more DLLs and a simple DLL
   loader. Real Windows apps remain far out of scope, but more small PE
   programs can be supported incrementally.
3. **Persistent storage** - a block driver and simple on-disk filesystem on
   top of the ramfs VFS layer, so `.exe` files and user data can be loaded
   from disk instead of being embedded.
4. **More hardware** - bind the e1000 NIC found by PCI, PS/2 mouse IRQs,
   RTC update interrupts, and USB/virtio input.
5. **Memory and graphics polish** - grow the kernel heap beyond 2 MiB,
   return freed runtime-heap pages early, damaged-rectangle-only
   compositing driven by per-window dirty regions, vsync where available.

Adding C modules is also straightforward whenever you want them: a `build.rs`
using the `cc` crate compiles `csrc/*.c` freestanding, and Rust calls in
through `extern "C"`.
