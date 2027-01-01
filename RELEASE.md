# Xdos release history

| Release | Date | Status | ISO | SHA-256 |
|---|---|---|---|---|
| **v0.6.0** | 2027-01-02 | **Current release** | `xdos-v0.6.0.iso` (28,887,040 bytes) | `59328fefd321d60b0093c4f42e5210c0cdedc879753909856f8ac99c4c98fcab` |
| v0.5.0 | 2026-12-31 | Previous release (superseded by v0.6.0) | `xdos-v0.5.0.iso` (35,434,496 bytes) | `543fa9c1694228e5857b94bb560de4ccc682d663ae9f3622dfe25df5cc384dca` |
| v0.4.1 | 2026-12-26 | Previous feature release (superseded by v0.6.0) | `xdos-v0.4.1.iso` (33,751,040 bytes) | `840fe80400785226405626ac080b51bb10d34295f8b0c56920fc239b3ae6c236` |
| v0.4.0 | 2026-12-25 | Previous feature release (superseded by v0.6.0) | `xdos-v0.4.0.iso` (31,522,816 bytes) | `24babb96b6d0951301ef986b5e5abeae73358325409f26d28530854467c7998e` |
| v0.3.2 | 2026-12-21 | Previous feature release (superseded by v0.6.0) | `xdos-v0.3.2.iso` (24,745,984 bytes) | `52df53adf0c1c8d7806bd698da456d969e37d2c2dea32aa3494b327e8836ba49` |
| v0.3.1 | 2026-12-19 | Previous feature release (superseded by v0.6.0) | `xdos-v0.3.1.iso` (21,716,992 bytes) | `e93341b8e6133f8da912f30c9cfa16f60f5a09148393297d522ce36ee854e73b` |
| v0.3.0 | 2026-12-19 | Previous feature release (superseded by v0.6.0) | `xdos-v0.3.0.iso` (21,716,992 bytes) | `587180d2c0a6dff6a9db5a8ae962236e3d3347b7bc3da18e539de21973279629` |
| v0.2.1 | 2026-12-19 | Previous fixed patch (superseded by v0.6.0) | `xdos-v0.2.1.iso` (21,284,864 bytes) | `6a3505c6b8628a42f3e3a50e30707fc932e508630551c9b28fbb6c09897dec5a` |
| v0.2.0 | 2026-12-19 | Previous fixed release (superseded by v0.6.0) | `xdos-v0.2.0.iso` (21,293,056 bytes) | `2fb6d66471f74511d2e38c40899f8cf1cedecd0b28ccbb5ab116fc6b9b327133` |
| v0.1.0 | 2026-12-17 | **FAILED - unbootable in VirtualBox, do not use** | `xdos-v0.1.0.iso` (12,068,864 bytes) | `a618a9815d2ca9426e744fecae23b729bc3e33e53baec81dbbc5153243e4492d` |

GitHub releases: <https://github.com/ReyanshBarmeda/Xdos/releases>

Release rule: after every patch, cut a new release with its own version,
release notes, ISO checksum, and explicit problem/fix description.


## v0.6.0 - Zeybros Desktop in Ring 3 (current release)

**Status:** current release. Userland and desktop release on top of v0.5.0;
supersedes v0.5.0, v0.4.1, v0.4.0, v0.3.2, v0.3.1, v0.3.0, v0.2.1, v0.2.0
and the failed v0.1.0. Xdos is now a lean kernel with no in-kernel desktop,
applications, shell, console or GUI toolkit. Zeybros 0.1.0 supplies the
ring-3 ABI crate, runtime, graphics toolkit, command interpreter,
applications, games and compositor.

**Download:** [xdos-v0.6.0.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.6.0/xdos-v0.6.0.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.6.0>)

```
Size:   28,887,040 bytes
SHA256: 59328fefd321d60b0093c4f42e5210c0cdedc879753909856f8ac99c4c98fcab
```

Built from commit `aef5a4c` (build 108) on `main` with
`rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)` without `-TestFixtures`.
The `v0.6.0` tag adds only the release documentation and refreshed
screenshots on top of that commit, so the kernel banner, Terminal and About
window report `build 108 (aef5a4c)`. The release initrd is 228,118 bytes
with two files (`/bin/zeybros-smoke` and `/bin/zeybros-desktop`); the kernel
contains `hello.exe` and none of the eleven regression fixture names.
`grub-mkrescue` does not produce byte-identical ISOs across runs; the size
and digest above identify the published asset.

### Problems in v0.5.0 (fixed in this release)

1. **The desktop, apps, shell and GUI toolkit were still linked into the
   kernel.** v0.5.0 kept them behind the default `compat` profile and only
   proved a GUI-less boot with `minimal`; the temporary desktop still drew
   straight to the framebuffer and never used the new shared backbuffer.
   *Fix:* `kernel/src/gui/`, `kernel/src/apps/`, `kernel/src/cmd/`,
   `kernel/src/console.rs`, `kernel/src/shell.rs` and `kernel/src/font.rs`
   are deleted, along with the `compat`/`minimal` Cargo features, the
   `-Minimal` build switch, the framebuffer console mirror and the boot
   splash. The kernel's only feature is the dev-only `test-fixtures`.
   `kernel_main` now spawns just two ring-3 programs from the initrd,
   `/bin/zeybros-smoke` (pid 2) and `/bin/zeybros-desktop` (pid 3), logs
   `2 tasks spawned, handing off to scheduler` and never returns to kernel
   code. The kernel package still links only `zeybros-abi`.
2. **There was no ring-3 runtime, drawing library, shell, app suite or
   desktop.** *Fix:* six new `no_std` + `alloc` crates join `zeybros-abi`
   and `zeybros-smoke` in the workspace:
   - `zeybros-runtime` - `entry!` start glue with a 16-byte aligned stack,
     typed syscall wrappers, a heap allocator, filesystem and path helpers,
     `SYS_CLOCK`-based time helpers, display helpers, keyboard `Key`/`KeyEvent`
     decoding, and child-process `Command`/`Child`/`Output` over channels;
   - `zeybros-gfx` - `Canvas` over the mapped backbuffer with clipping,
     filled and rounded rectangles, lines, circles and the 8x16 bitmap font;
   - `zeybros-shell` - the ring-3 `Session` command interpreter;
   - `zeybros-apps` - Terminal, Files, Notepad, Calculator, About, Snake,
     Pong, Tic-Tac-Toe and 2048;
   - `zeybros-desktop` - the compositor and window manager;
   - `zeybros-runtime/src/build.rs` - compile-time build identity.
   `Makefile` (`desktop`, `userland` targets) and `build-windows.ps1` build
   `zeybros-desktop` as a stripped ELF, and `tools/make-initrd.py` packs
   `/bin/zeybros-smoke` and `/bin/zeybros-desktop` into the boot initrd
   (228,118 bytes, 2 files).
3. **The native ABI lacked the calls a ring-3 shell and desktop need.**
   *Fix:* added `SYS_OPEN_FLAGS` (`O_RDONLY`/`O_WRONLY`/`O_RDWR`,
   `O_CREAT`, `O_TRUNC`, `O_APPEND`), write support for file handles in
   `SYS_WRITE`, `SYS_STAT` (kind, size, attributes, RTC modification time),
   `SYS_READDIR` (indexed names, `-ERANGE` on short buffers), `SYS_MKDIR`,
   `SYS_UNLINK`, `SYS_RMDIR`, `SYS_RENAME`, `SYS_SLEEP` (a blocked task with
   a timer wait reason) and `SYS_CLOCK` (monotonic PIT uptime and RTC wall
   clock in one `ClockInfo`). ABI numbers live in `zeybros-abi`, and the
   `zeybros-smoke` suite grew from **103 to 207 checks** covering every new
   call, error path and flag combination.
4. **The 0.5.0 display and input syscalls had no ring-3 consumer.**
   *Fix:* `zeybros-desktop` maps the shared XRGB8888 backbuffer through
   `SYS_DISPLAY_MAP` at `0x0000_4000_0000_0000`, polls `SYS_INPUT_READ`
   non-blocking and sleeps between frames with `SYS_SLEEP`, and presents
   only damaged regions through `SYS_DISPLAY_PRESENT`. It draws the
   wallpaper, a 4-column desktop icon grid, a 32-pixel panel with the
   "Zeybros" start button, taskbar buttons and a `SYS_CLOCK` wall clock, a
   9-item start menu (Terminal, Files, Notepad, Calculator, About, then a
   GAMES header with Snake, Pong, Tic-Tac-Toe and 2048), draggable window
   frames with minimize/maximize/restore/close buttons and double-click
   title maximize, and the software cursor. One window per app is kept;
   launching an open app restores and focuses it.
5. **Key releases were dropped by the keyboard driver and input queue.**
   The PS/2 handler only queued make codes, so ring-3 apps could not tell
   key-down from key-up. *Fix:* the keyboard queues release events with a
   press/release flag, `kernel/src/input.rs` forwards releases as value-0
   key events, and `zeybros-runtime` decodes scancodes into `KeyEvent`
   (`key`, modifiers, `released`); apps ignore releases unless they need
   them. The pointer is also placed at the display centre once the display
   mode is known.
6. **Running PE32+ `.exe` programs from ring 3 did not capture their
   output.** Win32 console calls still went through the old in-kernel
   console shim, which had no connection to a ring-3 parent's pipes.
   *Fix:* Win32 console I/O now follows the process handle table. Handles
   0/1/2 created by `SYS_SPAWN` with `StdioHandles` bind channel, file,
   serial or VGA endpoints; `win_console_write` sends console output to the
   bound handle (channel sends return `ERROR_BROKEN_PIPE` on a closed peer)
   and `win_console_read` receives from a bound channel/file. The kernel's
   `win32.rs` shim is reduced to exit-status handoff and default-console
   fallback. In `zeybros-runtime::process`, `Command::spawn` creates three
   channels, passes one endpoint of each to the child, closes the parent's
   copies so EOF propagates, and `Child::wait_with_output` closes child
   stdin and drains stdout/stderr with non-blocking polls while waiting, so
   chatty children cannot fill a pipe. Typing `hello.exe` in the Terminal
   now prints `Hello from a PE32+ Windows executable running on Xdos!`
   inside the Terminal window.
7. **Build identity was invisible.** *Fix:* kernel `build.rs` and
   `zeybros/runtime/src/build.rs` embed the real `git rev-list --count HEAD`
   and `git rev-parse --short=7 HEAD` (or `XDOS_BUILD_COUNT`/
   `XDOS_BUILD_HASH`, also accepted as `ZEYBROS_*`). The boot banner logs
   `[xdos] Xdos 0.6.0 - build 108 (aef5a4c)`, Terminal opens with
   `Zeybros Terminal 0.1.0 (build 108 (aef5a4c))`, `ver` prints
   `Zeybros 0.1.0 - build 108 (aef5a4c)` plus
   `Xdos kernel, x86_64, ring-3 userland`, the About app shows
   `Version 0.1.0 | build 108 (aef5a4c) | x86_64`, and the desktop startup
   log line ends with the same stamp.
8. **The 0.5.0 Terminal was an in-kernel cmd.exe clone and could not
   outlive the kernel GUI.** *Fix (with a deliberate scope change):* the
   Terminal app is now a ring-3 window backed by `zeybros-shell::Session`.
   It supports line editing, command history (Up/Down), Ctrl+L/C/U,
   mouse-wheel and PageUp/PageDown scrollback and programs run as ring-3
   children. Built-ins are `help`, `ver`/`version`/`about`, `echo`, `pwd`,
   `cd`, `ls`/`dir`, `cat`/`type`, `mkdir`/`md`, `rmdir`/`rd`,
   `rm`/`del`/`erase`, `touch`, `mv`/`move`/`rename`/`ren`, `write`, `date`,
   `time`, `uptime`, `sleep MS`, `clear`/`cls` and `exit`/`quit`; any other
   word is resolved in the session's cwd or `/bin` (with `.exe` appended
   when there is no extension) and executed with piped stdio. The old
   cmd.exe batch language, `%VAR%` expansion, pipelines, redirection,
   wildcards, `set`, `run`/`start`/`call`, Tab completion and kernel job
   cancellation are **not** carried over yet; see the limits below.
9. **Two app layout bugs surfaced in the first ring-3 screenshots.**
   Files showed the hint `Folder - press Enter or click again to open` even
   though a single click only selects folders (the second click or Enter is
   what opens them), and 2048 drew a two-line caption that overlapped its
   title and score boxes at the default window width. *Fix:* the Files
   hint reads `Folder - press Enter to open`, and the overlapping 2048
   caption was removed so the title and SCORE/BEST boxes breathe.

### What is in v0.6.0

- **Layered stack:** Xdos 0.6.0 (`kernel/`, package `xdos`) is the only
  kernel: memory, interrupts, preemptive scheduling, drivers, VFS, PE32+
  loader, Win32 thunks, native ABI and ring-3 supervision, with no GUI,
  apps, shell or console mirror. Zeybros 0.1.0 (`zeybros/`) is the OS and
  userland layer: `zeybros-abi`, `zeybros-smoke` (207 checks),
  `zeybros-runtime`, `zeybros-gfx`, `zeybros-shell`, `zeybros-apps` and
  `zeybros-desktop`.
- **Native ABI (each call returns a non-negative value or `-errno`):**

  | Area | Calls |
  |---|---|
  | Process | `write` (1), `read` (2), `yield` (3), `open` (5), `close` (6), `getpid` (39), `spawn` (56), `exit` (60), `wait` (61), `kill` (62) |
  | Memory | `mmap` (9), `mprotect` (10), `munmap` (11): anonymous mappings, `PROT_*`, `MAP_SHARED`/`MAP_PRIVATE`/`MAP_FIXED`/`MAP_ANONYMOUS`, up to 128 MiB per call |
  | IPC | `ipc_send` (24), `ipc_recv` (25), `channel_create` (64), `channel_send` (65), `channel_recv` (66) |
  | Display and input | `display_info` (`0x200`), `display_map` (`0x201`), `display_present` (`0x202`), `input_read` (`0x203`) |
  | Clock, files and sleep | `clock` (`0x204`), `open_flags` (`0x205`), `stat` (`0x206`), `readdir` (`0x207`), `mkdir` (`0x208`), `unlink` (`0x209`), `rmdir` (`0x20A`), `rename` (`0x20B`), `sleep` (`0x20C`) |
  | Win32 thunks | `0x100`-`0x131` (50 `KERNEL32.DLL` APIs) |

- **Boot initrd:** Multiboot2 `module2` `/boot/zeybros.initrd` holds
  `/bin/zeybros-smoke` and `/bin/zeybros-desktop` (228,118 bytes). Boot logs
  `initrd: 2 files (222 KiB) mounted`, `zeybros-smoke spawned as pid 2`,
  `zeybros-desktop spawned as pid 3`, and the self-test prints
  `[zeybros-smoke] PASS checks=207 passed=207 failed=0`.
- **Zeybros Desktop 0.1.0:** ring-3 compositor with wallpaper, 4-column
  icon grid, "Zeybros" start menu with 5 apps and a GAMES section of 4
  games, taskbar buttons, draggable/minimizable/maximizable/closable
  windows, RTC clock, software cursor, and the nine apps: Terminal, Files,
  Notepad, Calculator, About, Snake, Pong, Tic-Tac-Toe and 2048.
- **Zeybros Terminal 0.1.0:** interactive ring-3 terminal with line
  editing, history, Ctrl+L/C/U, scrollback and a small command interpreter;
  runs `hello.exe` and other ELF/PE32+ programs as ring-3 children with
  piped stdio.
- **Carried forward from v0.5.0/v0.4.1:** 50 `KERNEL32.DLL` imports, the
  sparse relocatable PE32+ loader, 64 GiB direct map and frame allocator,
  preemptible ring-3 processes with FPU state and fault isolation (exit code
  139), per-process handle tables, 64 KiB channels, `mmap`/`mprotect`/
  `munmap`, hierarchical ramfs with RTC timestamps, `hello.exe`, and the
  eleven regression fixtures behind `test-fixtures` for dev builds.
- **Limits:**
  - The ring-3 Terminal runs one program at a time and prints its captured
    stdout/stderr after it exits; child stdin is closed, so interactive
    stdin-consuming `.exe` programs (such as the `stdin.exe` fixture) cannot
    be driven from the Terminal yet, and there is no Ctrl+C cancellation of
    a running child.
  - The shell is intentionally small: there are no pipes, redirections,
    wildcards, environment variables, batch scripts, command chaining or Tab
    completion. `write FILE TEXT` replaces the file with one line.
  - The desktop hosts one window per app, has no window resizing beyond
    minimize/maximize/restore, no clipboard or text selection, and no live
    redraw while a child program is running (the Terminal blocks while its
    child executes).
  - `mmap` is anonymous-only; `MAP_SHARED` anonymous mappings use private
    backing; the kernel heap is fixed at 2 MiB; ramfs is in-memory only
    (16 MiB) and resets on reboot.
  - Still not Wine: real Windows applications do not run; only freestanding
    console PE32+ programs using the 50 `KERNEL32.DLL` APIs are supported.

### v0.6.0 verification matrix

Verified for **v0.6.0** with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`
from the release tree:

- **Release build (`build-windows.ps1 iso`, no `-TestFixtures`)**: exit 0;
  `[build] commit aef5a4c, count 108`; initrd is 228,118 bytes (2 files,
  `/bin/zeybros-smoke` and `/bin/zeybros-desktop`); ISO is 28,887,040 bytes
  with SHA-256
  `59328fefd321d60b0093c4f42e5210c0cdedc879753909856f8ac99c4c98fcab`.
  `build/xdos.bin` contains `Xdos 0.6.0`, `Welcome to Xdos 0.6.0`,
  `hello.exe`, `zeybros-smoke` and `zeybros-desktop`, and contains no
  `0.5.0` string and none of the eleven fixture `.exe` names.
  `distro/grub.cfg` says `Xdos OS 0.6.0  -  Graphical Desktop` and the
  GRUB theme background was regenerated with `Version 0.6.0` (QEMU
  screendump of the menu confirms it).
- **QEMU BIOS (i440FX + VGA VBE), 256M, release ISO**: GRUB boots to the
  kernel; serial log shows `[xdos] Xdos 0.6.0 - build 108 (aef5a4c)`,
  `frame allocator: 261628 KiB usable, 4016 KiB in use`, `VFS (ramfs)
  mounted (7 files, ...)`, `initrd: 2 files (222 KiB) mounted`, `framebuffer
  1024x768 @ 0xfd000000 pitch 3072 bpp 24`, `display backbuffer 1024x768
  XRGB8888 (3072 KiB, 768 frames)`, `zeybros-smoke spawned as pid 2`,
  `zeybros-desktop spawned as pid 3`, `2 tasks spawned, handing off to
  scheduler`, `zeybros-desktop: display 1024x768 stride 1024 (build 108
  (aef5a4c))`, the smoke PE child prints its hello line and exits 0, the
  deliberate smoke `--fault` child logs a ring-3 page fault and the suite
  continues to `[zeybros-smoke] PASS checks=207 passed=207 failed=0`, then
  exits 0. No panic or double fault. Screendump shows the Zeybros 0.1.0
  desktop (`Zeybros 0.1.0` / `Xdos kernel | ring 3` watermark) with nine
  icons, taskbar and clock.
- **QEMU BIOS, 2G, release ISO**: `frame allocator: 2096636 KiB usable, 4016
  KiB in use`, VFS 7 files, initrd 2 files (222 KiB), `1024x768 @
  0xfd000000 pitch 3072 bpp 24`, both processes spawned, desktop reports its
  display line, smoke `PASS checks=207 passed=207 failed=0`.
- **QEMU UEFI (q35 + OVMF), 256M, release ISO**: GOP framebuffer
  `1024x768 @ 0x80000000 pitch 3072 bpp 24`, `frame allocator: 255756 KiB
  usable, 4020 KiB in use`, 5 PCI devices, initrd 2 files (222 KiB), both
  processes spawned, desktop starts (screendump confirms the Zeybros 0.1.0
  desktop) and smoke `PASS checks=207 passed=207 failed=0`.
- **Interactive QEMU BIOS run (monitor-driven PS/2 mouse and keyboard on
  the release ISO):** clicking the Terminal icon opens the Terminal; typing
  `ver` prints `Zeybros 0.1.0 - build 108 (aef5a4c)` and
  `Xdos kernel, x86_64, ring-3 userland`; typing `hello.exe` prints `Hello
  from a PE32+ Windows executable running on Xdos!` inside the Terminal;
  `ls` lists `Documents` and three files (`hello.exe`, `notes.txt`,
  `readme.txt`) with `1 dir(s), 3 file(s)`. Clicking the Zeybros start
  button opens the full 9-item start menu with the GAMES section. Launching
  About, Files and 2048 works (About reports `Version 0.1.0 | build 108
  (aef5a4c)` and the 2027-01-01 RTC clock; Files previews `Documents` with
  the corrected hint; arrow keys change the 2048 board and score). A
  separate run opened Tic-Tac-Toe from its desktop icon. Screenshots from
  these runs are in `assets/screenshots/`.
- **Development fixtures build (`build-windows.ps1 iso -TestFixtures`)**:
  built and booted during the release cycle; kernel and userland built,
  initrd 2 files (228,118 bytes), smoke `PASS checks=207 passed=207
  failed=0`. The fixture `.exe` programs themselves were not re-driven
  interactively and this dev image is not the published asset.
- **Not tested for v0.6.0:** VirtualBox, the `Makefile` Linux build path,
  and interactive runs of Snake, Pong, Notepad or Calculator (their code
  builds and is included in the desktop, but only Tic-Tac-Toe, 2048, Files,
  About and Terminal were opened in QEMU).

### Upgrading / running

Boot the ISO in QEMU (or VirtualBox) as before:

```sh
qemu-system-x86_64 -cdrom xdos-v0.6.0.iso -m 256M
qemu-system-x86_64 -cdrom xdos-v0.6.0.iso -m 2G
```

The release image boots straight into the ring-3 Zeybros Desktop; COM1
carries the kernel boot log, the desktop startup line and the 207-check
smoke result. Release ISOs must be built without `-TestFixtures`; that
switch only exists for development images with the eleven regression
fixtures. The `compat`/`minimal` profiles and `-Minimal` switch from 0.5.0
no longer exist.


## v0.5.0 - Zeybros Ring-3 ABI, Boot Initrd and ABI Self-Test (superseded by v0.6.0)

**Status:** previous release, superseded by v0.6.0. Kernel-foundation release
on top of v0.4.1; superseded by the ring-3 Zeybros Desktop release. The
in-kernel desktop described below was removed in v0.6.0.

**Download:** [xdos-v0.5.0.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.5.0/xdos-v0.5.0.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.5.0>)

```
Size:   35,434,496 bytes
SHA256: 543fa9c1694228e5857b94bb560de4ccc682d663ae9f3622dfe25df5cc384dca
```

Built from tag `v0.5.0` on `main` with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`
without `-TestFixtures` (the release kernel contains `hello.exe` and none of
the eleven regression fixture names). `grub-mkrescue` does not produce
byte-identical ISOs across runs; the size and digest above identify the
published asset.

### Problems in v0.4.1 (fixed in this release)

1. **The desktop, apps, shell and GUI lived in the kernel, and there was no
   enforced kernel/userland boundary.** Every GUI subsystem was linked
   directly into `xdos`, so Zeybros had no real layer above the kernel.
   *Fix:* the repository is now a Cargo workspace that separates `kernel/`
   (the only Xdos kernel), `zeybros/abi/` (`zeybros-abi`: syscall numbers,
   errno values and shared `#[repr(C)]` types) and `zeybros/smoke/` (a ring-3
   ELF). The kernel now has two profile features: `compat` (default) keeps
   the temporary in-kernel desktop, shell and command layer so the existing
   desktop and Win32 `.exe` experience still boots; `minimal` compiles them
   out entirely so only the kernel, the native ABI, the initrd loader and the
   ring-3 self-test boot. `build-windows.ps1 -Minimal` selects it. No crate
   outside `kernel/` and `zeybros-abi` is linked into the kernel image.
2. **Native syscalls used one global VFS descriptor table and had no
   process, handle or IPC model.** Two processes could not own independent
   file descriptors, there was no native `spawn`/`wait`/`kill`, no way to
   pass data between processes and no consistent error convention.
   *Fix:* native syscalls now return a non-negative result or `-errno`.
   Each process has its own handle table (`kernel/src/handle.rs`): handles 0,
   1 and 2 default to keyboard stdin, COM1 serial and the VGA console; opened
   files are per-process handles with their own offsets; `SYS_CLOSE`
   releases them. Added `SYS_SPAWN` (path, argv, envp, optional
   `StdioHandles` redirection, flags), `SYS_WAIT` (blocks on
   `WaitReason::Child`, reaps one child, stores the exit status),
   `SYS_KILL` (`SIGKILL`/`SIGTERM`, status `128 + sig`, self-kill supported
   for user tasks) and `SYS_YIELD`. `SYS_SPAWN` loads both ELF64 and PE32+
   images through the same native path, and the shell's Win32 `.exe` path is
   unchanged.
3. **There was no IPC between processes.** Added full-duplex byte channels
   (`kernel/src/channel.rs`): `SYS_CHANNEL_CREATE` returns two endpoint
   handles, each direction has its own queue of up to 64 KiB, sends/receives
   block on `WaitReason::Channel` or return `-EAGAIN` with `CALL_NONBLOCK`,
   closing every handle on one side lets the peer drain queued data and then
   read EOF (0) while sends fail with `-EPIPE`, and the channel is freed when
   both sides are closed. Handles are duplicated into `SYS_SPAWN` stdio so a
   parent can talk to a child over channels.
4. **A ring-3 compositor had no way to draw or read input.** The framebuffer
   and PS/2 devices were only reachable from kernel code. *Fix:* new
   `kernel/src/display.rs` allocates one shared XRGB8888 backbuffer
   (`width * height * 4` bytes, 768 frames / 3072 KiB at 1024x768),
   reference-counts its frames in `memory`, and exposes `SYS_DISPLAY_INFO`,
   `SYS_DISPLAY_MAP` (maps it read/write at fixed user VA
   `0x0000_4000_0000_0000`, idempotent) and `SYS_DISPLAY_PRESENT` (up to 256
   clipped damage rectangles, empty list presents the full screen, converts
   XRGB8888 through the boot framebuffer's format, requires a mapped
   backbuffer). New `kernel/src/input.rs` turns keyboard events and polled
   mouse state into a 256-entry `InputEvent` queue (keys with modifier bits,
   pointer moves, buttons, wheel) drained by `SYS_INPUT_READ`, which blocks
   on `WaitReason::Input` and is woken by the keyboard IRQ and the timer tick
   (mouse polling). New ABI types live in `zeybros/abi/src/types.rs`.
5. **GRUB could only load the kernel; there was no way to ship ring-3
   programs.** *Fix:* `boot_info.rs` parses up to four Multiboot2 module
   tags, `memory::init` reserves their physical ranges before the allocator
   hands out frames, and `kernel/src/vfs/initrd.rs` parses and validates an
   `XINITRD1` archive (magic, entry count, bounds, canonical absolute paths,
   no duplicates) before mounting it into ramfs. `tools/make-initrd.py` packs
   files into the archive; `distro/grub.cfg` adds
   `module2 /boot/zeybros.initrd zeybros.initrd`; `Makefile` and
   `build-windows.ps1` build `zeybros-smoke` and `build/zeybros.initrd`
   (24,182 bytes, one file `/bin/zeybros-smoke`). Mounting is logged as
   `[ ok ] initrd: N files (K KiB) mounted`.
6. **Spawning a ring-3 process from another ring-3 process double-faulted.**
   `AddressSpace::new()` cloned the *active* L4 table, so a child spawned
   from user mode inherited the parent's private high mappings (and aliased
   its page tables), and the kernel task-stack L4 slot was missing from user
   address spaces, so switching to the child's kernel stack faulted on
   `RSP = 0x5555_5555_3fc8`.
   *Fix:* `memory::init` snapshots the kernel root L4 physical address before
   anything changes CR3; `AddressSpace::new()` copies kernel entries from that
   root instead of CR3. `memory::ensure_kernel_l4_entry()` pre-creates the
   shared L3 table for the task-stack region (`0x5555_5555_0000`, L4 index
   `0xAA`) before any process exists, so every process maps its kernel stacks
   through the same shared kernel table. Shared user frames
   (`map_shared_page`, `shared_frames`) are reference-counted and released in
   `Drop`.
7. **Ring-3 ELF segments ignored W^X and some loader arithmetic could
   overflow.** The old ELF loader mapped all segments with only the executable
   bit considered and never made data pages writable-only, so code/data
   permissions were wrong. *Fix:* `kernel/src/elf.rs` now does a bounds-checked
   two-pass load: collects every page covered by `PT_LOAD` segments, merges
   `PF_W`/`PF_X` per page, maps pages writable while copying file bytes and
   zeroing `.bss`, then applies the final permissions through
   `AddressSpace::set_user_page_perms`. `mprotect`/`PROT_NONE` are supported
   by `alloc_user_page_prot`/`set_user_page_prot` (`PROT_NONE` keeps the page
   present but drops `PAGE_USER` so ring 3 faults while the kernel still owns
   and frees the frame).
8. **Preemption did not preserve x87/SSE state, and blocking syscalls had no
   scheduler state.** *Fix:* every `Task` owns a 16-byte-aligned `FpuState`
   saved with `FXSAVE64` and restored with `FXRSTOR64` around context switches
   and blocking (`kernel/src/cpu.rs`, `task.rs`, `scheduler.rs`). Added
   `TaskState::Blocked` with `WaitReason::Child`, `Channel` and `Input`, a
   blocked list, `wake_blocked_on(reason)` and `wake_all_blocked()`; blocked
   user tasks are removed from the round-robin queue and resumed when their
   event arrives.
9. **The new ABI had no ring-3 test.** Added `zeybros/smoke`: a `no_std`
   ELF (custom `linker.ld`, loaded at `0x40000000`, stripped, no debug info)
   packed into the initrd and spawned as pid 2 at boot when present. Its
   **103 checks** cover `getpid`, serial/VGA `write` and bad-handle errors,
   `open`/`read`/`close` (including `-ENOENT`, `-EISDIR`, double-close),
   `mmap`/`mprotect`/`munmap` (MAP_FIXED, overlap, PROT_NONE), display
   info/map/backbuffer access/present/damage validation, non-blocking
   `input_read`, same-process channels (partial and non-blocking I/O, EOF,
   `-EPIPE`), a spawned `--echo` child over redirected channel stdio, exit
   status 7, spawning the PE32+ `/home/admin/hello.exe` child, killing a
   yielding child (status 137), and a deliberate ring-3 page fault in a
   `--fault` child (status 139, logged by the kernel while the suite
   continues). It prints `[zeybros-smoke] PASS checks=103 passed=103 failed=0`
   and exits 0.

### What is in v0.5.0

- **Layered architecture:** Xdos (`kernel/`) is the only kernel; Zeybros
  (`zeybros/`) is the OS/userland layer. `zeybros-abi` owns syscall numbers,
  errors and shared types; `zeybros-smoke` is the first ring-3 program; the
  Zeybros Desktop compositor arrives in the next release.
- **Native ABI (all return non-negative or `-errno`):**

  | Area | Syscalls |
  |---|---|
  | Process | `write` (1), `read` (2), `yield` (3), `open` (5), `close` (6), `getpid` (39), `spawn` (56), `exit` (60), `wait` (61), `kill` (62) |
  | Memory | `mmap` (9), `mprotect` (10), `munmap` (11): anonymous mappings, `PROT_READ`/`WRITE`/`EXEC`/`NONE`, `MAP_SHARED`/`MAP_PRIVATE`/`MAP_FIXED`/`MAP_ANONYMOUS`, up to 128 MiB per call, hint or search in `0x0000_0200_0000_0000`-`0x0000_0F00_0000_0000` |
  | IPC | `ipc_send` (24), `ipc_recv` (25), `channel_create` (64), `channel_send` (65), `channel_recv` (66) |
  | Display | `display_info` (`0x200`), `display_map` (`0x201`), `display_present` (`0x202`) |
  | Input | `input_read` (`0x203`) |
  | Win32 thunks | unchanged `0x100`-`0x131` (50 `KERNEL32.DLL` APIs) |

- **Boot initrd:** `module2` loads `zeybros.initrd` (`XINITRD1`), validated
  and mounted into ramfs before `gui::init`; `boot_info` reserves module
  pages in the frame allocator. `tools/make-initrd.py` builds the archive.
- **Build profiles:** `compat` (default) keeps the temporary in-kernel
  desktop; `minimal` (`--no-default-features --features xdos/minimal`,
  `build-windows.ps1 -Minimal`) removes the desktop, apps, shell and command
  layer and boots the kernel + ABI + smoke test only; `test-fixtures` remains
  the dev-only fixture switch.
- **Kernel correctness work:** kernel-root L4 snapshot and shared task-stack
  L3 slot, per-process handles, blocked/wake scheduler states, FPU context
  switching, shared-frame reference counting, `PROT_NONE`/`mprotect` page
  permission updates, bounds-checked W^X ELF loader, `display`/`input`
  subsystems, `XINITRD1` validation.
- **Unchanged from v0.4.1:** the default `compat` desktop, apps, games,
  Terminal/shell/VFS, 50 Win32 APIs, `hello.exe`, GRUB theme (regenerated
  with Version 0.5.0), splash, counter tasks, and the 11 regression fixtures
  (only under `test-fixtures`).
- **Limits:** `mmap` is anonymous-only (file-backed returns `-ENODEV`);
  `MAP_SHARED` anonymous mappings are currently private backing until
  file-backed mappings land; the display has one shared backbuffer and the
  in-kernel desktop does not use it yet; the smoke suite adds a few lines and
  a deliberate child fault to the boot serial log when the initrd is
  present. The in-kernel GUI is still compiled in the default `compat`
  profile; the Zeybros ring-3 desktop port is next (v0.6.0).

### v0.5.0 verification matrix

Verified for **v0.5.0** with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`
from the final release tree:

- **Release build (`build-windows.ps1 iso`, no `-TestFixtures`)**: kernel and
  `zeybros-smoke` build cleanly; initrd is 24,182 bytes (1 file,
  `/bin/zeybros-smoke`); ISO is 35,434,496 bytes with SHA-256
  `543fa9c1694228e5857b94bb560de4ccc682d663ae9f3622dfe25df5cc384dca`.
  `build/xdos.bin` contains `Xdos [Version 0.5.0]`, `Xdos 0.5.0` and
  `Version 0.5.0`, contains no `0.4.1` string, and contains none of the
  eleven fixture `.exe` names; `hello.exe` is present. `distro/grub.cfg`
  menuentry says `Xdos OS 0.5.0 - Graphical Desktop` and
  `distro/theme/background.png` shows `Version 0.5.0`.
- **QEMU BIOS (i440FX + VGA VBE), 256M, final release ISO**: GRUB boots to
  the kernel; serial log: `initrd: 1 files (23 KiB) mounted`, `framebuffer
  1024x768 @ 0xfd000000 pitch 3072 bpp 24`, `display backbuffer 1024x768
  XRGB8888 (3072 KiB, 768 frames)`, `GUI compositor: desktop, windows, 9
  apps/games`, `zeybros-smoke spawned as pid 2`, `4 tasks spawned, handing
  off to scheduler`, `[zeybros-smoke] PASS checks=103 passed=103 failed=0`,
  no panic or double fault. Screendump after boot shows the desktop with the
  `Xdos 0.5.0` watermark and cursor.
- **QEMU BIOS, 2G, release ISO**: `frame allocator: 2096636 KiB usable, 4252
  KiB in use`, VFS 7 files, initrd mounted, display backbuffer 3072 KiB,
  desktop compositor, `[zeybros-smoke] PASS checks=103 passed=103 failed=0`;
  clean boot otherwise.
- **QEMU UEFI (q35 + OVMF), 256M, release ISO**: GOP framebuffer `1024x768
  @ 0x80000000 pitch 3072 bpp 24`, `frame allocator: 255756 KiB usable, 4232
  KiB in use`, 5 PCI devices, initrd mounted, `[zeybros-smoke] PASS
  checks=103 passed=103 failed=0`; clean boot.
- **Minimal profile (`build-windows.ps1 iso -Minimal`, QEMU BIOS 256M)**:
  boots with `minimal profile: no in-kernel desktop, apps or shell`, `1
  tasks spawned`, initrd mounted, display backbuffer present, and
  `[zeybros-smoke] PASS checks=103 passed=103 failed=0`; no GUI compositor.
- **Fixtures build (`build-windows.ps1 iso -TestFixtures`, QEMU BIOS 256M)**:
  VFS mounts 18 files, initrd mounted, compat desktop boots, and
  `[zeybros-smoke] PASS checks=103 passed=103 failed=0`. (The fixture
  executables themselves were not re-driven interactively for this release;
  their APIs are covered by the unchanged v0.4.1 code and the smoke suite's
  `/home/admin/hello.exe` spawn.)
- **Not tested for this release:** VirtualBox, interactive Terminal/GUI
  input automation, and the `Makefile` Linux build path (the Windows/WSL
  `build-windows.ps1` path and the final ISO were used).

### Upgrading / running

Boot the ISO in QEMU or VirtualBox as in v0.4.1:

```sh
qemu-system-x86_64 -cdrom xdos-v0.5.0.iso -m 256M
qemu-system-x86_64 -cdrom xdos-v0.5.0.iso -m 2G
```

The default `compat` image boots the same desktop as v0.4.1 (now branded
0.5.0); the ring-3 smoke test runs automatically as pid 2 and its output is
on COM1. To build the kernel-only `minimal` profile use
`.\build-windows.ps1 iso -Minimal`; always rebuild a release ISO without
`-Minimal` and without `-TestFixtures` for publishing.


## v0.4.1 - Win32 Console and File APIs for PE32+ Programs (superseded by v0.6.0)

**Status:** previous feature release, superseded by v0.6.0. Feature release
on top of v0.4.0; supersedes v0.4.0, v0.3.2, v0.3.1, v0.3.0, v0.2.1, v0.2.0
and the failed v0.1.0. v0.5.0 builds on it with the Zeybros kernel/userland
split, native ABI, initrd and ring-3 self-test.

**Download:** [xdos-v0.4.1.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.4.1/xdos-v0.4.1.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.4.1>)

```
Size:   33,751,040 bytes
SHA256: 840fe80400785226405626ac080b51bb10d34295f8b0c56920fc239b3ae6c236
```

Built from tag `v0.4.1` on `main` with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`
without `-TestFixtures` (the release kernel contains `hello.exe` and none of
the eleven regression fixture names). `grub-mkrescue` does not produce
byte-identical ISOs across runs; the size and digest above identify the
published asset.

### Problems in v0.4.0 (fixed in this release)

1. **PE32+ programs could only write to stdout, allocate memory and exit.**
   The v0.4.0 loader exposed eight `KERNEL32.DLL` imports (`GetStdHandle`,
   `WriteFile`, `ExitProcess`, `GetProcessHeap`, `HeapAlloc`, `HeapFree`,
   `VirtualAlloc`, `VirtualFree`). A Windows console program could not read
   from stdin, inspect or change console modes and text attributes, or use
   the console APIs. The API thunk generator (`make_stub`) also only
   marshalled four arguments, so functions with a fifth or sixth stack
   argument (`WriteConsoleA/W`, `CreateFileA/W`) could not be called at all.
   *Fix:* the PE API table in `src/pe.rs` now has **50 `KERNEL32.DLL`
   imports** mapped to syscalls `0x100`-`0x131`, and `make_stub` builds
   48-byte thunks that marshal up to six Win64 arguments: the 5th and 6th
   stack arguments are loaded into scratch registers before the first four
   (`RCX`, `RDX`, `R8`, `R9`) are shifted through `rdi`/`rsi`, with all
   argument registers restored on return (verified live by `console.exe`'s
   five-argument `WriteConsoleA` and `fileapi.exe`'s six-argument
   `CreateFileA/W`). New console APIs: `WriteConsoleA` (8-bit bytes),
   `WriteConsoleW` (UTF-16 decoded to UTF-8), `ReadConsoleA`, `ReadFile` on
   stdin, `GetConsoleMode`/`SetConsoleMode` (per-process modes, defaults
   input `0x0007` / output `0x0003`), `GetConsoleScreenBufferInfo` (80x25
   window, cursor at 0,0, current attribute, 22-byte layout) and
   `SetConsoleTextAttribute` (records the attribute per process and emits the
   matching ANSI SGR foreground/background colors only when stdout is a live
   Terminal; redirected or piped output stays raw bytes, and the attribute is
   reset to default when the process exits). `GetStdHandle` continues to map
   stdout/stderr/stdin to console handles 1/2/0; `WriteFile` handle 2 streams
   to COM1 and the stderr sink.
2. **`.exe` programs had no arguments, environment, working directory,
   module path or live stdin.** v0.4.0 started every PE with an empty stdin
   buffer, no command-line arguments, no environment and no cwd or module
   path, so a console program could not read its arguments, locate its own
   image or run interactively.
   *Fix:* `Process` now owns per-process Win32 state (`src/process.rs`):
   last-error code, working directory, module path, a case-insensitive
   environment map, console modes, text attribute, file handles and find
   handles. `run_pe` (`src/cmd/exec.rs`) receives the argument list from
   direct execution, `run`, `start` and `call`; it builds
   `"<absolute module path>" <args...>` into a private command-line page at
   `0x7000_1000` (`GetCommandLineA` at `0x7000_1000`, `GetCommandLineW` at
   `0x7000_1800`, each capped at 2 KiB including the NUL), seeds the process
   from the shell's cwd and environment (`WinStartup`) and attaches the live
   Terminal as stdin. `read_console_input` blocks with interrupts enabled and
   `hlt` until a complete line is available (or the buffer fills), returning
   one line per read; redirected/pipe stdin still returns buffered bytes and
   EOF, and Ctrl+C retires the process with exit code 130. New APIs:
   `GetCommandLineA/W`, `GetEnvironmentVariableA/W`,
   `SetEnvironmentVariableA/W` (NULL value deletes; lookup is
   case-insensitive), `GetCurrentDirectoryA/W`, `SetCurrentDirectoryA/W`
   (relative paths resolve against the process cwd; target must be an
   existing directory), `GetModuleFileNameA` (full ramfs path; truncates to
   `nSize - 1` plus NUL and sets `ERROR_INSUFFICIENT_BUFFER`),
   `GetStartupInfoA/W` (zeroed 104-byte `STARTUPINFO` with `cb = 104`),
   `GetCurrentProcessId` and `GetCurrentThreadId` (the PID).
3. **There were no Win32 file, directory, search or clock/error APIs.** A PE
   could not open, create, read, write, seek, size, close, stat or delete
   files, create folders, enumerate wildcard matches, or query last error,
   tick counts, sleep and wall-clock time.
   *Fix:* a per-process Win32 file layer on top of VFS v2:
   - `CreateFileA/W` resolves relative to the process cwd and accepts read
     access (`GENERIC_READ`/`FILE_READ_DATA`) and write access
     (`GENERIC_WRITE`/`FILE_WRITE_DATA`/`FILE_APPEND_DATA`) with the five
     standard dispositions: `CREATE_NEW` (fails `ERROR_FILE_EXISTS` if
     present), `CREATE_ALWAYS` (truncates/creates; readonly rejected on
     write), `OPEN_EXISTING` (`ERROR_FILE_NOT_FOUND`; directories fail
     `ERROR_ACCESS_DENIED`), `OPEN_ALWAYS` (creates if missing) and
     `TRUNCATE_EXISTING` (requires write access). Share, security and flags
     parameters are ignored. File handles start at `0x100`.
   - `ReadFile` reads from the current position and advances it (0 bytes at
     EOF; stdin handles 0 go to the console path; stdout/stderr handles fail
     with `ERROR_INVALID_HANDLE`); `WriteFile` works on console handles 1/2
     and on file handles, writing at the current position, zero-filling if
     the position is past EOF, and failing with `ERROR_DISK_FULL` past the
     16 MiB volume; `SetFilePointer` takes a signed 32-bit `LONG` offset when
     no high pointer is supplied or a 64-bit low/high distance otherwise,
     supports `FILE_BEGIN`/`FILE_CURRENT`/`FILE_END`, and fails
     `ERROR_NEGATIVE_SEEK` on a negative result; `GetFileSize` fills the high
     dword when requested; `CloseHandle` closes file and find handles (and
     accepts console pseudo-handles 0..2 as a no-op); `GetFileAttributesA`
     returns `FILE_ATTRIBUTE_DIRECTORY` `0x10` (plus any ramfs `R`/`H`/`S`
     bits) for folders, the ramfs `R`/`H`/`S`/`A` bits mapped to
     `0x1`/`0x2`/`0x4`/`0x20` for files, or `FILE_ATTRIBUTE_NORMAL` `0x80`
     for unmarked files; `DeleteFileA` deletes files only; `CreateDirectoryA`
     creates one directory level and sets `ERROR_ALREADY_EXISTS` if it
     exists.
   - `FindFirstFileA`/`FindNextFileA`/`FindClose` resolve a pattern against
     the cwd, snapshot matching entries with the VFS wildcard matcher
     (`*.*` and `*` both mean `*`), and fill a 320-byte `WIN32_FIND_DATAA`:
     attributes, three FILETIMEs derived from the RTC modification time, a
     64-bit file size, and the name at offset 44. Find handles start at
     `0x10000000`. No match gives `ERROR_FILE_NOT_FOUND`, exhaustion gives
     `ERROR_NO_MORE_FILES` (18), a stale handle gives
     `ERROR_INVALID_HANDLE` (6).
   - `GetLastError`/`SetLastError`, `GetTickCount`/`GetTickCount64` (PIT
     uptime milliseconds, low 32 bits or full 64 bits),
     `QueryPerformanceCounter` (raw `rdtsc`), `Sleep` (interruptible
     `hlt` loop against PIT uptime; Ctrl+C can retire the process) and
     `GetSystemTime`/`GetLocalTime` (16-byte `SYSTEMTIME` from the CMOS RTC,
     including the weekday; no timezone conversion).
   - Win32 error codes used across these APIs: `2` file not found, `3` path
     not found, `5` access denied, `6` invalid handle, `18` no more files,
     `80` file exists, `87` invalid parameter, `112` disk full, `122`
     insufficient buffer, `123` invalid name, `131` negative seek, `145`
     directory not empty, `183` already exists, `203` environment variable
     not found, `267` directory. All user pointers and lengths are validated
     with `security::verify_user_buffer` before access.
4. **No fixtures covered the console/file APIs, and version/docs/screenshots
   still said 0.4.0.** The five v0.4.0 regression fixtures only exercised base
   relocations, large `.bss`, heap/`VirtualAlloc`, fault isolation and
   preemption.
   *Fix:* `tools/make-test-exes.py` adds six PE32+ fixtures (Python standard
   library only, embedded in ramfs only with `-TestFixtures`):
   `console.exe` (5,120 bytes; `WriteFile`, five-argument `WriteConsoleA`,
   UTF-16 `WriteConsoleW`, `GetConsoleMode`/`SetConsoleMode`,
   `GetConsoleScreenBufferInfo`, `SetConsoleTextAttribute`,
   `GetStartupInfoA/W`, `GetCurrentProcessId`/`GetCurrentThreadId`,
   `GetLastError`), `stdin.exe` (3,584 bytes; `ReadFile` and `ReadConsoleA`
   from redirected and live Terminal stdin), `envcwd.exe` (8,192 bytes;
   `GetCommandLineA/W`, `Get/SetEnvironmentVariableA/W`,
   `Get/SetCurrentDirectoryA/W`, `GetModuleFileNameA`), `fileapi.exe` (7,680
   bytes; `CreateFileA/W`, `ReadFile`, `WriteFile`, `SetFilePointer`,
   `GetFileSize`, `CloseHandle`, `GetFileAttributesA`, `DeleteFileA`,
   `CreateDirectoryA`), `find.exe` (5,632 bytes; `FindFirstFileA`,
   `FindNextFileA`, `FindClose`) and `clock.exe` (4,096 bytes;
   `GetTickCount`/`GetTickCount64`, `QueryPerformanceCounter`, `Sleep`,
   `GetSystemTime`/`GetLocalTime`, `SetLastError`/`GetLastError`). Bugs
   uncovered during bring-up were in the test programs, not Xdos (wide
   strings must be compared as UTF-16 code units, short reads must use
   word-sized loads, and comparisons after `cmp` must not call
   flag-clobbering load helpers); all fixtures were fixed and re-verified.
   Version strings, GRUB label and theme background, About, shell `ver`/`%V`,
   seeded ramfs README/MOTD, README/admin docs and all nine screenshots were
   regenerated for 0.4.1 (`Cargo.toml`, `Cargo.lock`, `grub.cfg`,
   `src/cmd/mod.rs`, `src/apps/about.rs`, `src/gui/desktop.rs`,
   `src/gui/mod.rs`, `src/vfs/ramfs.rs`, `tools/gen-grub-theme.py`).

### What is in v0.4.1

- **Real Win32 console APIs** - `WriteConsoleA/W`, `ReadConsoleA`,
  stdin `ReadFile`, `GetConsoleMode`/`SetConsoleMode`,
  `GetConsoleScreenBufferInfo`, `SetConsoleTextAttribute` with ANSI color on
  the live Terminal and clean reset on exit.
- **Per-process Win32 startup and environment** - `GetCommandLineA/W` (quoted
  module path plus arguments at `0x7000_1000`), `GetStartupInfoA/W`,
  `GetCurrentProcessId`/`GetCurrentThreadId`, `Get/SetEnvironmentVariableA/W`,
  `Get/SetCurrentDirectoryA/W`, `GetModuleFileNameA`.
- **Win32 files, directories and wildcard search** - `CreateFileA/W`,
  `ReadFile`, `WriteFile`, `SetFilePointer`, `GetFileSize`, `CloseHandle`,
  `GetFileAttributesA`, `DeleteFileA`, `CreateDirectoryA`,
  `FindFirstFileA`/`FindNextFileA`/`FindClose` with `WIN32_FIND_DATAA`
  (attributes, RTC FILETIMEs, size, name).
- **Last error, ticks, sleep and wall clock** - `GetLastError`/`SetLastError`,
  `GetTickCount`/`GetTickCount64`, `QueryPerformanceCounter`, `Sleep`,
  `GetSystemTime`/`GetLocalTime`.
- **Live Terminal stdin for PE programs** - blocking line-buffered
  `ReadFile(stdin)`/`ReadConsoleA` with Ctrl+C cancellation (exit code 130),
  alongside redirected/pipe stdin and raw-byte capture for redirected output.
- **50 `KERNEL32.DLL` imports** mapped to syscalls `0x100`-`0x131`, with
  up-to-six-argument Win64 thunks (`STUB_STRIDE = 48`).
- **Carries v0.4.0** - Windows-style dark Terminal, cmd.exe-style shell with
  batch language and pipelines, hierarchical in-memory VFS v2 with RTC
  timestamps, draggable/maximizable windows, IntelliMouse wheel.
- **Carries v0.3.2/v0.3.0** - 64 GiB direct map and frame allocator,
  per-task kernel stacks, preemptible ring-3 tasks, fault isolation (exit
  code 139), sparse/relocatable PE32+ loader up to 1 GiB image / 128 MiB
  mapped / 96 sections, 1 MiB user stack, 768 MiB process heap,
  `VirtualAlloc`/`VirtualFree`, COM1 boot diagnostics, 16/24/32 bpp
  framebuffer support with text-mode fallback, branded GRUB2 theme and boot
  splash.
- **Feature-gated regression fixtures** - eleven fixtures total
  (`reloc.exe`, `bigbss.exe`, `memapi.exe`, `crash.exe`, `spin.exe`,
  `console.exe`, `stdin.exe`, `envcwd.exe`, `fileapi.exe`, `find.exe`,
  `clock.exe`); embedded only with `-TestFixtures`, never in release ISOs.
  Release kernels embed only `hello.exe`.

### Win32 API compatibility (v0.4.1)

Only `KERNEL32.DLL` imports are accepted, **by name** (hint/name imports; no
ordinals), up to 64 import descriptors and 256 imports per DLL. The 50
implemented functions are:

| Area | APIs |
|---|---|
| Console output | `GetStdHandle`, `WriteFile`, `WriteConsoleA`, `WriteConsoleW`, `GetConsoleMode`, `SetConsoleMode`, `GetConsoleScreenBufferInfo`, `SetConsoleTextAttribute` |
| Console input | `ReadFile` (stdin), `ReadConsoleA` |
| Process and startup | `ExitProcess`, `GetCommandLineA`, `GetCommandLineW`, `GetStartupInfoA`, `GetStartupInfoW`, `GetCurrentProcessId`, `GetCurrentThreadId`, `GetModuleFileNameA` |
| Environment | `GetEnvironmentVariableA`, `GetEnvironmentVariableW`, `SetEnvironmentVariableA`, `SetEnvironmentVariableW` |
| Directories | `GetCurrentDirectoryA`, `GetCurrentDirectoryW`, `SetCurrentDirectoryA`, `SetCurrentDirectoryW` |
| Memory | `GetProcessHeap`, `HeapAlloc`, `HeapFree`, `VirtualAlloc`, `VirtualFree` |
| Files | `CreateFileA`, `CreateFileW`, `ReadFile`, `WriteFile`, `SetFilePointer`, `GetFileSize`, `CloseHandle`, `GetFileAttributesA`, `DeleteFileA`, `CreateDirectoryA` |
| Search | `FindFirstFileA`, `FindNextFileA`, `FindClose` |
| Errors and clock | `GetLastError`, `SetLastError`, `GetTickCount`, `GetTickCount64`, `QueryPerformanceCounter`, `Sleep`, `GetSystemTime`, `GetLocalTime` |

(`ReadFile` and `WriteFile` serve both console and file handles.)

**Implemented semantics and limits:**

- All handle-based paths resolve relative names against the process's own
  cwd through VFS v2 (case-insensitive, `/` separators). Changing the PE's
  cwd or environment affects only that process; changes do not leak back to
  the shell.
- `CreateFileA/W` supports read/write access and the five dispositions listed
  above; share mode, security attributes, creation flags and templates are
  ignored. Opening a directory as a file fails with `ERROR_ACCESS_DENIED`
  (no directory handles). File handles and find handles are per-process;
  they are also closed when the process exits.
- `WriteFile`/`WriteConsoleA` accept at most 16 MiB / 1 MiB per call and
  stream in 16 KiB chunks (`WriteConsoleW` accepts up to 512 Ki UTF-16 code
  units). Console input (`ReadFile(stdin)`/`ReadConsoleA`) reads at most
  64 KiB per call; file reads are capped at the 16 MiB volume; every
  destination range is validated in full. Captured pipe/redirect output and
  stderr are capped by the shell's existing buffers.
- `SetConsoleTextAttribute` only affects rendering on a live Terminal
  (ANSI SGR `30-37`/`90-97` and `40-47`/`100-107`); the shell resets SGR on
  process exit. `GetConsoleScreenBufferInfo` is a static 80x25 view, not a
  live cursor/cell buffer.
- `GetCommandLineA`/`W` reflect only the arguments passed to the `.exe`
  invocation (quoted absolute module path first); there is no `argv[0]`
  rewriting or `STARTUPINFO` field population beyond `cb`. `GetModuleFileNameA`
  ignores `hModule`. `GetEnvironmentVariableA/W` expose a snapshot of the
  shell environment at launch. `GetCurrentDirectoryA/W` returns the exact
  required size including NUL when the buffer is too small.
- `GetLocalTime` and `GetSystemTime` both return the CMOS RTC reading; there
  is no timezone/DST handling. `QueryPerformanceCounter` is the raw TSC and
  `GetTickCount*` wraps with PIT uptime; `Sleep` blocks in `hlt` and can be
  interrupted by Ctrl+C.
- The `A` variants use UTF-8 bytes in this implementation (the shell and
  VFS strings are UTF-8); the `W` variants encode/decode UTF-16.

**Not implemented (still missing):** DLL loading of any kind; all APIs from
DLLs other than `KERNEL32.DLL`; ordinal imports; wide file-management APIs
other than `CreateFileW` (`DeleteFileW`/`GetFileAttributesW`/`FindFirstFileW`/
`FindNextFileW`/`CreateDirectoryW`/`RemoveDirectoryW`/`MoveFileW`/`CopyFileW`
are absent); `MoveFile*`, `CopyFile*`, `RemoveDirectory*`, `GetFullPathName*`,
`GetTempPath*`, `GetFileTime`/`SetFileTime`, `GetFileInformationByHandle`,
`FlushFileBuffers`, `SetEndOfFile`, `GetFileType`, `ReadConsoleW`,
`ReadConsoleInput*`, `GetConsoleCP`/`SetConsoleCP`, `GetEnvironmentStrings*`,
`ExpandEnvironmentStrings*`, `GetCurrentProcess`/`GetCurrentThread`,
`DuplicateHandle`, `CreateProcess*`, `WaitForSingleObject`,
`GetExitCodeProcess`, threads, synchronization objects, TLS, SEH,
structured exception handling, the registry, GUI/user32, networking/Winsock,
and CRT runtimes (`ucrtbase`/MSVCRT). Real Windows applications and games
(Chrome, VS Code, CS 1.6, etc.) therefore still do not run.

### v0.4.1 verification matrix

All release-ISO checks below used the published 33,751,040-byte ISO unless
marked as a fixture build.

- **QEMU BIOS (i440FX + VGA VBE), 256M, release ISO:** serial log shows
  `frame allocator: 261628 KiB usable, 4152 KiB in use`, `kernel heap:
  2048 KiB mapped`, `VFS (ramfs) mounted (7 files, 12/25/2026)`, PCI list
  (6 devices), `PS/2 mouse enabled (polled, IntelliMouse wheel: yes)`,
  `framebuffer 1024x768 @ 0xfd000000 pitch 3072 bpp 24`, desktop 0.4.1 and
  scheduler ticks with no fault or panic. Screenshots captured for the GRUB
  menu (`Xdos OS 0.4.1 - Graphical Desktop`, themed background), desktop
  (0.4.1 watermark), start menu (0.4.1 header), Terminal, Files/Notepad/
  Calculator stack, About (Version 0.4.1, `x86_64 | Rust no_std`,
  `6292 KiB in use / 261628 KiB usable, 2048 KiB kernel heap`, `3 tasks, PIT
  100 Hz`), Tic-Tac-Toe and 2048. Terminal: `ver` prints
  `Xdos [Version 0.4.1]`; `dir /b` lists `Documents`, `hello.exe`,
  `notes.txt`, `readme.txt`; `hello.exe` prints
  `Hello from a PE32+ Windows executable running on Xdos!` and returns to
  the prompt; `mem` reports `physical memory: 261628 KiB usable, 6292 KiB in
  use (255336 KiB free)` and `heap: 2048 KiB mapped`.
- **QEMU BIOS, 2G, release ISO:** serial log shows `frame allocator:
  2096636 KiB usable, 4152 KiB in use`, `kernel heap: 2048 KiB mapped`, VFS
  7 files, framebuffer `1024x768 @ 0xfd000000 pitch 3072 bpp 24`, clean
  desktop boot and `[xdos] user process exited with code 0` for
  `hello.exe`; Terminal `mem` reports `2096636 KiB usable, 6292 KiB in use
  (2090344 KiB free)`, `heap: 2048 KiB mapped`.
- **QEMU UEFI (q35 + OVMF edk2), 256M, release ISO:** GOP framebuffer
  `1024x768 @ 0x80000000 pitch 3072 bpp 24`, allocator `255756 KiB usable,
  4156 KiB in use`, 5 PCI devices, VFS 7 files, mouse wheel yes. Desktop
  0.4.1 and UEFI Terminal (`ver` -> `Xdos [Version 0.4.1]`, `hello.exe` ->
  hello line, `mem` -> `255756 KiB usable, 6296 KiB in use (249460 KiB
  free)`) captured as screenshots; serial log has `Hello from a PE32+
  Windows executable running on Xdos!` and `[xdos] user process exited with
  code 0`, clean ticks, no panic.
- **VirtualBox 7.2.14 r174565, BIOS, 1024 MB RAM / 42 MB VRAM, VBoxVGA,
  release ISO:** serial log shows `frame allocator: 1048124 KiB usable, 4152 KiB in
  use`, `VFS (ramfs) mounted (7 files, 12/26/2026)`, 7 PCI devices,
  `PS/2 mouse enabled (polled, IntelliMouse wheel: yes)`, `framebuffer
  1024x768 @ 0xe0000000 pitch 4096 bpp 32`, and `[ ok ] self-test passed`;
  VirtualBox screenshot verified at 1024x768 showing the 0.4.1 desktop,
  taskbar, clock and watermark. Interactive Terminal runs were not driven
  inside VirtualBox.
- **Fixture build (QEMU BIOS 256M, `-TestFixtures`, dev ISO): 7 VFS files
  plus 11 fixtures (18 files), allocator `261628 KiB usable, 4196 KiB in
  use`.** All six new fixtures exited 0 and printed their `-ok` markers:
  - `console.exe`: `console-ok`, `w41-a` (WriteConsoleA), `wide-ok`
    (WriteConsoleW), `attr-green` rendered with the ANSI SGR emitted by
    `SetConsoleTextAttribute`, `console-ok`; console modes, screen buffer
    info and startup/process-id checks passed.
  - `envcwd.exe`: `cmda`, `cmdw`, `envA:hello-env`, `envW:wide-env`,
    `cwdA:/home/admin`, `mod:/home/admin/envcwd.exe`, `envcwd-ok`
    (command-line A/W, case-insensitive env lookup, cwd/module
    verification).
  - `fileapi.exe`: `file:hXllo-v041`, `fileapi-ok`; afterwards the shell
    `type f41.txt` printed `hXllo-v041` (seek + overwrite), `type f41w.txt`
    worked (wide `CreateFileW`), `type v41dir/inner.txt` printed `inner`
    (directory created by the PE) and `dir v41dir` listed 1 file
    `inner.txt`.
  - `find.exe`: `f41.txt`, `f41w.txt`, `notes.txt`, `readme.txt`,
    `readme.txt`, `welcome.txt`, `Documents` (patterns `*.txt`,
    `readme.tx?`, `Documents/*.txt`), `find-ok`.
  - `clock.exe`: `clock-ok` (tick counts, QPC, Sleep, system/local time,
    last-error set/get).
  - `stdin.exe < notes.txt`: exit 0, printed `stdin-a:` followed by the
    redirected notes text and `stdin-b:` followed by the remaining buffered
    bytes. Interactive live
    Terminal run: typed `alpha` Enter and `beta` Enter -> echoed, printed
    `stdin-a:alpha` and `stdin-b:beta`, exit 0. A second live run typed
    `part` then Ctrl+C -> prompt returned immediately and
    `echo %errorlevel%` printed `130`.
  - Regressions on the same build: `hello.exe`, `reloc.exe`, `bigbss.exe`
    and `memapi.exe` exit 0; `crash.exe` still logs `[xdos] user process
    fault (pid 37, task 'pe-exe'): page fault at 0x0 (protection violation,
    write) at rip 0x140001002` and the shell continues; `spin.exe` prints
    `spin-start` ... `spin-done` and exits 0.
- **Release-binary check:** `strings`-equivalent scan of `build/xdos.bin`
  (19,882,944 bytes) found `Xdos [Version 0.4.1]` and `hello.exe`, no
  `0.4.0`, and none of the eleven fixture names (`console.exe`, `stdin.exe`,
  `envcwd.exe`, `fileapi.exe`, `find.exe`, `clock.exe`, `reloc.exe`,
  `bigbss.exe`, `memapi.exe`, `crash.exe`, `spin.exe`).

### Scope and compatibility limits (please read)

- The loader remains a **freestanding PE32+/AMD64 console loader** for
  `KERNEL32.DLL`-only images, not Wine and not a Win32/NT subsystem. Image
  limits: `SizeOfImage` <= 1 GiB, <= 128 MiB mapped bytes, <= 96 sections,
  relocations ABS/HIGH/LOW/HIGHLOW/DIR64 (<= 1,000,000 fixups). No TLS, SEH,
  threads, DLL loading, process creation, registry, GUI, networking or CRT
  imports; imports must be by name (no ordinals) from `KERNEL32.DLL` and
  limited to the 50 functions listed above.
- **Chrome, VS Code, CS 1.6 and other real Windows applications/games do not
  run.** They need a DLL loader, thousands of Win32/NT APIs, threads/TLS/
  SEH, a GUI toolkit, networking, sound, drivers and far more memory and
  storage support than Xdos has today. Use the built-in Files app or the
  Terminal/PE file APIs (over ramfs) for basic file management.
- **No disk, USB, network or persistent storage driver.** Anything a PE
  writes with the Win32 file APIs lands in the in-memory ramfs (16 MiB
  volume) and resets on reboot. Arbitrary `.exe` files can only be supplied
  by embedding them in ramfs (`include_bytes!` in `src/vfs/ramfs.rs`), so
  real downloaded executables cannot be loaded yet.
- **One user process at a time, single CPU.** The shell runs one PE to
  completion before starting another; there is no `CreateProcess`, job
  object or multi-process shell. There is still no APIC/SMP, no hardware
  acceleration, a fixed 2 MiB kernel heap, no timezone/NTP and no swap.
- **Win32 fidelity is intentionally partial.** Console mode flags are stored
  but input remains line-buffered; console attributes are SGR on a live
  Terminal only; `GetSystemTime`/`GetLocalTime` return the same RTC value;
  no timezone/DST, no directory handles, no file sharing/locking, no file
  times beyond RTC mtime, no attributes setter, and handle tables are
  reclaimed only at process exit. See the API compatibility section above
  for the exact list.

### Boot it

QEMU BIOS:

```
qemu-system-x86_64 -cdrom xdos-v0.4.1.iso -m 256M
```

QEMU BIOS with 2 GiB:

```
qemu-system-x86_64 -cdrom xdos-v0.4.1.iso -m 2G
```

QEMU UEFI (q35 + OVMF):

```
cp /usr/share/qemu/edk2-i386-vars.fd ovmf-vars.fd
qemu-system-x86_64 -machine q35 -m 256M \
    -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
    -drive if=pflash,format=raw,file=ovmf-vars.fd \
    -cdrom xdos-v0.4.1.iso -net none
```

VirtualBox (BIOS, verified configuration): create a fresh 64-bit VM
(`Other_64`) with PAE/long mode enabled, 1024 MB RAM, 42 MB VRAM, VBoxVGA,
the default PS/2 mouse, attach `xdos-v0.4.1.iso` to the optical drive,
optionally route COM1 to a file, and start it:

```
VBoxManage createvm --name xdos --ostype Other_64 --register
VBoxManage modifyvm xdos --memory 1024 --vram 42 --graphicscontroller vboxvga \
    --x86-pae=on --x86-long-mode=on --boot1 dvd --boot2 none
VBoxManage storagectl xdos --name IDE --add ide
VBoxManage storageattach xdos --storagectl IDE --port 1 --device 0 \
    --type dvddrive --medium xdos-v0.4.1.iso
VBoxManage modifyvm xdos --uart1 0x3F8 4 --uartmode1 file /tmp/xdos-serial.log
VBoxManage startvm xdos --type headless
```

If VirtualBox shows a black screen, check COM1 for `XDOS-BOOT-ERROR: code 2`
(long mode disabled) and make sure no stale saved state is restored
(`VBoxManage discardstate xdos`).

In the desktop, open **Terminal** and type:

```
hello.exe
ver
dir /b
```

To build a development ISO that also embeds the eleven regression fixtures
(`console.exe`, `stdin.exe`, `envcwd.exe`, `fileapi.exe`, `find.exe`,
`clock.exe` plus the five older fixtures), use
`.\build-windows.ps1 iso -TestFixtures` (or `make` with Cargo feature
`test-fixtures`) and try for example:

```
console.exe
envcwd.exe
fileapi.exe
find.exe
clock.exe
stdin.exe < notes.txt
stdin.exe
```

Always rebuild a release ISO **without** `-TestFixtures` afterwards; the
release kernel embeds only `hello.exe`. Fixtures are rebuilt with
`python tools/make-test-exes.py`.


## v0.4.0 - Terminal, cmd.exe Shell and In-Memory Filesystem (superseded by v0.6.0)

**Status:** previous feature release, superseded by v0.6.0. Feature release
on top of v0.3.2; supersedes v0.3.2, v0.3.1, v0.3.0, v0.2.1, v0.2.0 and the
failed v0.1.0. v0.4.1 builds on it with real Win32 console, environment,
file, directory, find, error and clock APIs.

**Download:** [xdos-v0.4.0.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.4.0/xdos-v0.4.0.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.4.0>)

```
Size:   31,522,816 bytes
SHA256: 24babb96b6d0951301ef986b5e5abeae73358325409f26d28530854467c7998e
```

Built from tag `v0.4.0` on `main` with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`
without `-TestFixtures` (the release kernel contains `hello.exe` and none of
the five regression fixture names). `grub-mkrescue` does not produce
byte-identical ISOs across runs; the size and digest above identify the
published asset.

### Problems in v0.3.2 (fixed in this release)

1. **The Terminal was a plain framebuffer text panel, not a Windows-style
   console, and every command blocked the Terminal UI.** The old window had
   no scrollback grid, selection/clipboard, history, completion, mouse wheel
   or live command streaming; it printed through a simple cell writer and
   waited for a command to finish before reading the next line. A busy
   `.exe` could not coexist with a responsive shell prompt, and there was
   no way to interrupt a running command.
   *Fix:* `src/apps/terminal.rs` was rewritten around a new CP437 cell-grid
   `Console` (`src/console.rs`) with 1000 lines of scrollback, VT CSI subset,
   selection and clipboard, resize/blank-row trimming, block cursor, line
   editor with history, Tab completion (built-ins, apps, cwd/PATH files and
   directories), mouse selection, Shift+Insert and Ctrl+V paste, wheel and
   PageUp/PageDown scrolling, drag scrollbar and window resize. Each
   submitted command runs on a kernel worker task (`src/cmd/job.rs`,
   `spawn_kernel_thread` / `exit_current_kernel`) with a 512 KiB output cap;
   the desktop polls the job every frame, so the UI keeps painting and PE
   output streams live while the command runs. Ctrl+C cancels the job (and
   kills a running user process with exit code 130); closing the Terminal
   while a job runs requests cancellation. The text-mode shell fallback uses
   the same `src/cmd` engine synchronously.
2. **The shell had no env, quoting, pipelines, redirection, wildcards or
   batch language.** v0.3.2's shell only recognised a small hard-coded
   command table with a fixed `xdos>` prompt; it could not run `.bat`/`.cmd`
   scripts, expand variables, resolve executables on `PATH`, or chain
   commands.
   *Fix:* new `src/cmd/` module: parser/tokenizer with double quotes, `^`
   escapes and redirection operators `| & && || > >> < 2> 2>> 2>&1`;
   buffered pipeline/redirect sinks (512 KiB cap) and stdin providers
   (buffered file/batch or live job input with blocking line/byte reads);
   per-Terminal `ShellSession` with case-insensitive env (`PATH`, `HOME`,
   `USER`, `HOSTNAME`, `PROMPT`, `ERRORLEVEL`, dynamic `CD`, `DATE`, `TIME`,
   `RANDOM`), cwd, errorlevel, window title, color attribute and prompt.
   `%VAR%` expansion leaves undefined names/`%1` literal outside batch,
   matching cmd.exe. Command resolution is built-in -> cwd -> `PATH` ->
   `.exe`/`.bat`/`.cmd`, and unknown names print
   `'x' is not recognized as an internal or external command, operable
   program or batch file.` Built-ins: `help cls ver echo cd dir type copy
   move ren del mkdir rmdir attrib tree find sort more where title color
   prompt pause exit start date time vol whoami hostname systeminfo tasklist
   cmd`, plus Xdos aliases/extras `ls cat run apps games mem sysinfo uname
   uptime ticks logo`, bare app names, `set`, `set /a` and `set /p`.
   `set /a` supports expressions and compound assignments (`+= -= *= /= %=
   &= |= ^= <<= >>=`). Batch files support `@echo off`, `%0`-`%9`, `%*`,
   `%~` modifiers (`f d p n x`), `if [not] exist` / `defined` / `errorlevel`
   / string comparisons with `/i`, basic `for` and `for /d` / `for /f`,
   `goto :label`, `call :label` / `call file.bat`, `shift`, `setlocal` /
   `endlocal`, `pause`, `exit /b` and `%ERRORLEVEL%`. Wildcards `*`/`?` work
   in file built-ins; `ver` prints `Xdos [Version 0.4.0]`. Fixed during
   bring-up: `exit /b` inside a called label ended the whole batch instead
   of returning to the caller (now `pop_call` restores the saved PC/args and
   propagates the code to `ERRORLEVEL`); `%errorlevel%` written into a batch
   must be escaped as `%%errorlevel%%` when creating the file interactively,
   matching cmd.exe expansion order.
3. **The filesystem was a flat list of seeded files with no directories,
   timestamps, attributes or Windows path semantics.** Files/Notepad and the
   shell assumed fixed paths and there was no wall-clock source for file
   metadata.
   *Fix:* VFS v2 (`src/vfs/mod.rs`, `src/vfs/ramfs.rs`): hierarchical
   directories with `/` separators, case-insensitive lookup, canonical
   paths, `.`/`..`, home-contraction for `~`, read/write/append/truncate,
   mkdir_all/rmdir (non-empty rejection, `/s` recursive), copy/move/rename,
   delete, stat/list_dir, wildcard matching, Windows-style attributes
   (`R`/`H`/`S`/`A`), creation/modification timestamps, volume label
   `XDOS` and serial `5844-4F53`, 16 MiB configured volume statistics.
   `src/rtc.rs` adds a polled CMOS MC146818 RTC driver (`date`, `time`,
   `vol`, file times, dynamic `%DATE%`/`%TIME%` and desktop clock). ramfs is
   seeded with `/home/admin` (`Documents/welcome.txt`, `readme.txt`,
   `notes.txt`, `hello.exe`), `/etc/motd`, `/tmp`, `/bin` and legacy root
   `readme.txt`/`motd.txt`; the Files and Notepad apps now browse/edit/
   create folders and files through VFS v2. It remains in-memory and resets
   on reboot (persistent disks are still future work).
4. **Input and desktop window management were incomplete.** The PS/2 mouse
   was a three-byte packet device with no wheel; keyboard handling lacked
   the full navigation/edit set; the desktop could not drag or maximize
   windows, used an uptime-only panel clock and static labels, and did not
   forward job input or manage focus/title updates cleanly.
   *Fix:* IntelliMouse negotiation (sample-rate magic 200/100/80, `0xF2`
   get-id with correct ACK/id reading and stray-byte drain, 3/4 = 4-byte
   wheel packets) and wheel accumulation (`src/mouse.rs`), with a live log
   line `PS/2 mouse enabled (polled, IntelliMouse wheel: yes)`; the wheel
   scrolls the Terminal. Keyboard handling was expanded for modifiers,
   extended keys, Ctrl combinations and nav/edit keys. Desktop windows can
   now be dragged by the title bar, minimized, maximized/restored and
   closed; taskbar/window titles follow the shell `title` command; the
   panel clock uses the RTC and the version label is 0.4.0 (`src/gui/`).
   `Console` treats bare `\n`, `0x0b` and `0x0c` as CRLF, `\r` as column
   reset, backspace as cursor-left and tab as 8-column stops so streamed
   built-in/PE output renders correctly. `tasklist` lists scheduler tasks
   (desktop, counters, cmd jobs) with state/PID.
5. **Version and boot presentation still said 0.3.2 and the release notes
   had no Terminal/shell documentation.** Version strings in `Cargo.toml`,
   `Cargo.lock`, About, GUI, GRUB config and theme generator were stale;
   README/admin docs still described the old shell/VFS and the stale
   VirtualBox 512 MB/16 MB VM.
   *Fix:* all version strings, GRUB menu label/background, boot splash,
   seeded motd/readme, About window and docs now say 0.4.0; the verified
   VirtualBox VM is 1024 MB RAM / 42 MB VRAM; README/admin docs and
   screenshots were regenerated for the new Terminal, desktop, start menu,
   apps, About, games, GRUB menu and UEFI boot.

### What is in v0.4.0

- **Windows 10/11 dark Terminal** - app/window named `Terminal`, dark
  black/near-black console with CP437 glyphs, block cursor, `Xdos [Version
  0.4.0]` banner, Linux/macOS-style home prompt
  (`admin@xdos:~$ ` / `admin@xdos:~/Documents$ `) with custom cmd `PROMPT`
  codes (`$P $G $T $D $V $U $M $~`), scrollback, selection/clipboard,
  history, Tab completion, mouse wheel/Page keys and live async jobs.
- **cmd.exe-style shell engine** - full `src/cmd` parser/builtins/exec/io/
  job subsystem, `set`/`set /a`/`set /p`, batch language, pipes/chains/
  redirection, wildcards, env/cwd/errorlevel, app launch aliases.
- **Richer in-memory filesystem** - directories, case-insensitive paths,
  attributes, timestamps, volume info, RTC wall clock; Files and Notepad
  updated for folders/creation/editing.
- **Desktop input polish** - IntelliMouse wheel, extended keyboard,
  draggable/maximizable windows, RTC panel clock, taskbar/title sync,
  `tasklist`, cancelable jobs.
- **Carries v0.3.2** - 64 GiB direct map/frame allocator, per-task kernel
  stacks, preemptible ring-3 tasks, fault isolation (exit 139),
  sparse/relocatable PE32+ loader with 8 `KERNEL32.DLL` imports, heap and
  `VirtualAlloc` APIs, COM1 boot diagnostics, feature-gated fixtures.
- **Feature-gated regression fixtures** - unchanged: `reloc.exe`,
  `bigbss.exe`, `memapi.exe`, `crash.exe`, `spin.exe` are embedded only
  with `-TestFixtures`; release kernels embed only `hello.exe`.

### v0.4.0 verification matrix

- **QEMU BIOS (i440FX + VGA VBE), 256M, release ISO:** serial log shows
  `frame allocator: 261628 KiB usable, 4028 KiB in use`, `kernel heap:
  2048 KiB mapped`, `VFS (ramfs) mounted (7 files, 12/25/2026)`, PCI list,
  `PS/2 mouse enabled (polled, IntelliMouse wheel: yes)`, `framebuffer
  1024x768 @ 0xfd000000 pitch 3072 bpp 24`, desktop 0.4.0, self-test and
  scheduler ticks with no fault/panic. Desktop, start menu, GRUB menu,
  Terminal (`Xdos [Version 0.4.0]`, `ver` -> same, `dir /b`, `tree`,
  `hello.exe` -> hello line and prompt), Files/Notepad/Calculator stack,
  About (Version 0.4.0, 6168/6152 KiB in use / 261628 KiB usable, 2048 KiB
  heap), Tic-Tac-Toe and 2048 captured as screenshots.
- **QEMU UEFI (q35 + OVMF edk2), 256M, release ISO:** GOP framebuffer
  `1024x768 @ 0x80000000 pitch 3072 bpp 24`, allocator `255756 KiB usable,
  4032 KiB in use`, 5 PCI devices, mouse wheel yes, desktop 0.4.0 captured
  (`uefi-desktop.png`); Terminal `hello.exe` printed the hello line, COM1
  logged `Hello from a PE32+ Windows executable running on Xdos!` and
  `[xdos] user process exited with code 0` with clean boot log.
- **QEMU BIOS, 2G, release ISO:** serial log shows `frame allocator:
  2096636 KiB usable, 4028 KiB in use`, kernel heap 2048 KiB, VFS 7 files,
  mouse wheel yes, framebuffer 1024x768 @ 0xfd000000 bpp 24, desktop
  compositor, self-test pass and scheduler ticks with no fault/panic.
- **VirtualBox 7.2.14 r174565, BIOS, 1024 MB RAM / 42 MB VRAM, VBoxVGA,
  release ISO:** serial log shows `frame allocator: 1048124 KiB usable,
  4028 KiB in use`, `kernel heap: 2048 KiB mapped`, 7 PCI devices,
  `PS/2 mouse enabled (polled, IntelliMouse wheel: yes)`, `framebuffer
  1024x768 @ 0xe0000000 pitch 4096 bpp 32`, desktop 0.4.0 (screenshot
  verified; clean self-test/scheduler ticks, no panic).
- **Fixture build (QEMU BIOS 256M, `-TestFixtures`, prior dev iteration):**
  `reloc.exe` (relocated, `reloc-ok: base relocations applied`),
  `bigbss.exe` (`bss-ok`), `memapi.exe` (`heap-ok`, `heap2ok`, `valloc!`,
  `commit!`), `crash.exe` (fault log, exit 139, desktop/shell continue) and
  `spin.exe` (`spin-start`, `spin-done`, exit 0, UI responsive) verified
  in v0.4.0 development; `hello.exe` streams live and exits 0; repeated
  runs keep `mem` in use stable. Shell tests on that build verified
  `set /a` compound assignments, `%*`/`%~` modifiers, `if`/`else`/`/i`,
  `setlocal`/`endlocal`, `call :sub` + `exit /b` return/errorlevel,
  `cmd /c`, wildcards, `if errorlevel`, `set /p`, `pause`, `title`,
  `color`, `prompt`, history recall, mouse wheel scrolling, `start
  notepad`, `systeminfo`, `tasklist`, `date`/`time`/`vol` and file
  built-ins (`mkdir`, `cd`, `copy`, `ren`, `del`, `rmdir`, `sort`, `find`,
  `more`, `tree`, `attrib`).


## v0.3.2 - Memory, Preemption and PE Loader Patch (superseded by v0.6.0)

**Status:** previous feature release, superseded by v0.6.0. Feature and
stability patch on top of v0.3.1; supersedes v0.3.1, v0.3.0, v0.2.1,
v0.2.0 and the failed v0.1.0. v0.4.1 builds on it with real Win32 console
and file APIs for PE32+ programs.

**Download:** [xdos-v0.3.2.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.3.2/xdos-v0.3.2.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.2>)

```
Size:   24,745,984 bytes
SHA256: 52df53adf0c1c8d7806bd698da456d969e37d2c2dea32aa3494b327e8836ba49
```

Built from tag `v0.3.2` on `main` with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`.
`grub-mkrescue` does not produce byte-identical ISOs across runs; the size
and digest above identify the published asset (and are the values the
GitHub asset digest was verified against).

### Problems in v0.3.1 (fixed in this release)

1. **Physical memory was capped at 1 GiB and the framebuffer was mapped
   into the user half.** The boot stub identity-mapped only the first 1 GiB
   with 2 MiB pages, and every page-table/frame dereference assumed
   physical address == virtual address inside that window. `MAX_PHYS_ADDR`
   was 1 GiB with a 32 KiB bitmap. The framebuffer at `0xfd000000` (QEMU
   BIOS) or `0xe0000000` (VirtualBox) had to be mapped 1:1 page-by-page in
   the low half, where it could collide with user address space.
   *Fix:* `boot/boot.S` now also builds a **64 GiB higher-half direct map**
   at `PHYS_MAP_BASE = 0xFFFF_8000_0000_0000` using 2 MiB non-executable
   huge pages (64 L3 entries x 512 L2 entries; the L3/L2 entries are
   written as two 32-bit halves before long mode). `memory::phys_to_virt` translates
   physical addresses through this window; `PageTable::from_phys`,
   `allocate_zeroed_frame`, page-table zeroing and the framebuffer all use
   it. `MAX_PHYS_ADDR` is now 64 GiB (16,777,216 frames, 2 MiB bitmap in
   `.bss`, zero-initialised and reset fail-closed in `memory::init` from the
   firmware memory map). The low 1 GiB supervisor identity map remains for
   the kernel image and early boot only; the framebuffer no longer installs
   any low mappings. Boot `mem` reports 2,096,636 KiB usable under QEMU
   `-m 2G`.
2. **Ring-3 user tasks were not preempted and all tasks shared one
   privilege stack.** `scheduler::on_timer_tick` skipped `TaskKind::User`,
   so a busy `.exe` ran until it called `ExitProcess` and the shell/desktop
   waited unproductively. All tasks also shared the single 16 KiB TSS RSP0
   privilege stack and one syscall entry stack, so a user task interrupted
   or switched out while another ring-3 entry was in flight could corrupt
   saved interrupt frames.
   *Fix:* every task now has its **own 16 KiB kernel stack** (guard page;
   `Task::kernel_stack_top`; allocation rollback and release helpers).
   Before every switch `activate_task()` points TSS.RSP0, the
   `SYSCALL_KERNEL_STACK_TOP` slot and CR3 at the incoming task.
   `boot/syscall_entry.S` stashes the user RSP in `SYSCALL_SCRATCH_RSP`,
   moves to the task kernel stack, and saves the user RSP there. User tasks
   now participate in the same 100 Hz round-robin preemption as kernel
   tasks; `sys_yield` enables interrupts before `hlt` (SYSCALL masks IF on
   entry). A busy-looping `spin.exe` is preempted, the desktop stays
   responsive, and it later finishes normally.
3. **Ring-3 CPU faults panicked the whole kernel.** `#DE`, `#UD`, `#GP`,
   `#PF` and `#DF` taken from user mode called `panic!`, halting Xdos and
   leaving the waiting shell hung forever.
   *Fix:* `is_user_frame()` checks the interrupted CS RPL. User faults are
   routed to `terminate_user_fault()`, which logs
   `[xdos] user process fault (pid N, task 'name'): <reason> at rip 0x...`
   to COM1, records exit code 139 through `win32::finish`, and retires only
   that process via `exit_current_user()`; the waiting shell prints exit
   code 139 and captured output, and the desktop continues. Kernel-mode
   faults still panic.
4. **Address spaces, frames, process boxes and kernel stacks leaked, and
   teardown of a live process was unsafe.** `AddressSpace` did not track or
   free the private L3, intermediate page tables, user data frames or the
   `Process`; kernel stacks were never returned. Freeing them while the
   exiting task was still on its own CR3 or kernel stack would have
   faulted.
   *Fix:* `AddressSpace` records every frame it allocates in `owned_frames`
   (L4, private low L3, intermediate tables, user data frames) and frees
   them in `Drop`; `MapError::KernelReserved` rejects attempts to modify
   shared kernel tables or map the high half; `free_user_page` /
   `free_user_range` unmap and free owned user pages for `VirtualFree`.
   Exited or faulted user tasks push `(Process, kernel_stack_base)` onto
   `REAP_QUEUE`; `reap_pending()` runs with interrupts off from
   `shell::execute`, `syscall_dispatch`, `exit_current_user` and spawn
   paths, after the dying task has switched away, and drops the `Process`
   and releases the kernel stack. `mem` in use after runs is identical
   before and after (4,744 KiB on the release ISO under QEMU BIOS; 4,756 KiB
   on the fixture build across repeated `hello.exe`, `bigbss.exe`,
   `reloc.exe` and `memapi.exe` runs).
5. **`write_cr3` let the compiler move memory accesses across CR3
   switches.** It used `options(nomem, ...)`, so loads/stores (including
   the temporary-CR3 windows in `AddressSpace::with_active`) could be
   reordered around the page-table switch.
   *Fix:* `write_cr3` no longer declares `nomem` (it is now a compiler
   memory barrier); `read_cr3` keeps `nomem`.
6. **The PE32+ loader was too limited for real-world x64 images:** 32 MiB
   contiguous `SizeOfImage`, no base relocations (preferred base >= 4 GiB
   required), a 64 KiB user stack and only three `KERNEL32.DLL` imports
   (`GetStdHandle`, `WriteFile`, `ExitProcess`). There were no heap or
   `VirtualAlloc` APIs.
   *Fix:*
   - **Sparse image mapping:** `SizeOfImage` up to 1 GiB, up to 96
     sections, at most 128 MiB of mapped bytes. Only pages covered by the
     headers or section virtual spans are backed; gaps between sections are
     never mapped. Headers and raw section data are copied, and `.bss` /
     zero-fill tails are eagerly zero-filled within the mapped-byte cap.
     Non-executable pages get NX.
   - **Base relocations:** `IMAGE_REL_BASED_ABS`, `HIGH`, `LOW`,
     `HIGHLOW` and `DIR64` are applied (up to 1,000,000 fixups). The loader
     keeps the preferred base when it is a page-aligned user address (>= 4
     GiB) whose whole image fits the user half and does not collide with
     the stack, API thunk page or process heap; otherwise it relocates to
     `0x1_4000_0000` (and reports an error if relocations are stripped or
     unavailable). The shell reports
     `, relocated from 0x... (N fixups)`.
   - **8 `KERNEL32.DLL` imports** (by name, no ordinals):
     `GetStdHandle`, `WriteFile`, `ExitProcess`, `GetProcessHeap`,
     `HeapAlloc`, `HeapFree`, `VirtualAlloc`, `VirtualFree`, via user-mode
     thunks and syscalls `0x100`-`0x107`.
   - **Process heap:** `[0x90000000, 0xC0000000)` (768 MiB arena) with
     lazy per-page mapping, `HEAP_ZERO_MEMORY`, first-fit reuse and a
     sorted/coalescing free list; `HeapFree` returns blocks to the list.
   - **VirtualAlloc/VirtualFree:** per-process reservations, `MEM_RESERVE`
     up to 1 GiB per call, `MEM_COMMIT` up to 128 MiB per call, `PAGE_*`
     protection mapping (read-only/write/execute combinations), NULL-base
     search starting at `0x2000_0000_0000`; `MEM_DECOMMIT` frees pages and
     `MEM_RELEASE` requires size 0 and removes the reservation. Explicit
     `VirtualAlloc` ranges are rejected if they overlap existing mappings,
     reservations **or the process heap** (the heap is not a reservation,
     so this overlap check has its own guard).
   - **1 MiB user stack** at `[0x7FF00000, 0x80000000)` (previously 64 KiB),
     still entered with `RSP % 16 == 8`.
7. **Boot failures were invisible in graphics mode, and the VirtualBox
   failure was a VM configuration problem that was not diagnosed.** The
   boot stub wrote `ERR: code` only to VGA text memory (`0xb8000`), which
   GRUB has already replaced with a linear framebuffer, so a boot failure
   looked like a black screen. The earlier VirtualBox test VM used a DOS
   VM type with PAE and long mode disabled, 32 MB RAM and a stale saved
   state.
   *Fix:* the error path now configures COM1 (115200 8N1, polled) and
   prints `XDOS-BOOT-ERROR: code <c> - <description>`, including a hint for
   the long-mode case (`Other_64`, `--x86-pae=on --x86-long-mode=on`).
   VirtualBox was reconfigured as a fresh 64-bit VM (512 MB RAM, 16 MB
   VRAM, VBoxVGA, PAE and long mode on) and verified; see the matrix below.
8. **Regression tests were not reproducible and must not pollute release
   images.** Added `tools/make-test-exes.py` (standard library only),
   which builds `assets/exe/{reloc,bigbss,memapi,crash,spin}.exe`. They are
   embedded in ramfs only with Cargo feature `test-fixtures`, enabled by
   `build-windows.ps1 -TestFixtures`; the release ISO is built without it
   and contains only `hello.exe` (confirmed with `strings build/xdos.bin`).

### What is new in v0.3.2

- **64 GiB physical-memory direct map** (`PHYS_MAP_BASE
  0xFFFF_8000_0000_0000`) and a **64 GiB frame allocator**; page tables
  and the framebuffer are accessed through the direct map, not low 1:1
  mappings. The 1 GiB usability ceiling is gone.
- **Per-task 16 KiB kernel stacks** (TSS RSP0 + syscall stack switched on
  every context switch), **preemptible ring-3 user tasks** on the 100 Hz
  round-robin scheduler, and **ring-3 fault isolation** (faulting `.exe`
  exits with code 139; kernel and desktop keep running).
- **Address-space ownership and teardown:** `owned_frames` tracking,
  `Drop` frees all private page tables and user frames, deferred
  `REAP_QUEUE` / `reap_pending()` cleanup after switching off the exiting
  CR3 and kernel stack, allocation rollback on failures.
- **`write_cr3` memory-ordering fix** (no `nomem`).
- **Expanded PE32+ `.exe` loader:** sparse mapping up to 1 GiB image /
  128 MiB mapped / 96 sections, x64 base relocations, relocation to
  `0x140000000` when the preferred base is unusable, 1 MiB user stack,
  and 8 `KERNEL32.DLL` imports with syscalls `0x100`-`0x107`.
- **Process heap and virtual memory APIs:** `GetProcessHeap`, `HeapAlloc`,
  `HeapFree` over a 768 MiB heap arena; `VirtualAlloc`/`VirtualFree` with
  reserve/commit/decommit/release and protections.
- **Boot diagnostics on COM1** with `XDOS-BOOT-ERROR: code ...` messages.
- **VirtualBox verified** (7.2.14 r174565, BIOS, 1024x768x32) alongside
  QEMU BIOS 256M/2G and QEMU UEFI.
- **Regression fixtures** for relocations, large `.bss`, heap/VirtualAlloc,
  ring-3 faults and preemption, feature-gated out of release builds.
- Refreshed 0.3.2 version strings, GRUB theme background and all 9
  screenshots.

### Scope and compatibility limits (please read)

- The PE32+ loader is a **minimal freestanding console loader**, not Wine
  and not a Win32/NT compatibility layer. Supported images are PE32+/AMD64
  console (CUI) executables with `SizeOfImage` <= 1 GiB, <= 128 MiB of
  mapped bytes and <= 96 sections; imports only `KERNEL32.DLL` by name (no
  ordinals) from the 8 functions above; relocation types ABS/HIGH/LOW/
  HIGHLOW/DIR64 (up to 1,000,000 fixups). No TLS, SEH, threads,
  dynamic DLL loading, file APIs, registry, GUI Win32, networking or
  child-process creation.
- The process heap arena is 768 MiB and heap blocks are recycled through a
  free list; heap pages are not returned to the frame allocator until the
  process exits. `VirtualAlloc` reserves at most 1 GiB and commits at most
  128 MiB per call; reservations live only inside the process and are
  reclaimed at process exit.
- **Chrome, VS Code, CS 1.6 and other real Windows applications do not
  run.** They need a DLL loader, thousands of Win32/NT APIs, threads/TLS/
  SEH, a GUI toolkit, networking, sound, persistent storage and far more
  subsystems than Xdos has today. Use the built-in **Files** app for basic
  file management over ramfs.
- There is no disk or USB driver yet, so arbitrary `.exe` files can only
  be tried after being embedded in ramfs (`include_bytes!` in
  `src/vfs/ramfs.rs`).
- The frame allocator can manage up to 64 GiB through the direct map, but
  usable RAM is whatever the firmware memory map reports and the test
  machines provide (verified with 256 MiB and 2 GiB in QEMU and 512 MiB in
  VirtualBox). There is still a single CPU, no APIC/SMP, a fixed 1 MiB
  kernel heap, no hardware acceleration and no persistent storage.

### Verification (v0.3.2)

All release-ISO checks below used the published 24,745,984-byte ISO
unless marked as a fixture build.

| Environment | Firmware / framebuffer | Result |
|---|---|---|
| QEMU BIOS (i440FX), 256M | VBE 1024x768, 24 bpp, `0xfd000000`, pitch 3072; 261,628 KiB usable | GRUB theme menu with 0.3.2 label/tagline and background (screenshot), desktop with 0.3.2 watermark, start menu, all apps and games checked via screenshots. Terminal: `mem` reports 261628 KiB usable / 4744 KiB in use; `run missing.exe` reports `run: /missing.exe: no such file (try 'ls')`; `run hello.exe` reports PE32+ metadata (`0x140000000`, 16 KiB, entry `0x140001000`, 3 imports, pid 2), exit code 0 and the hello output; repeated runs succeed as pid 3 and pid 4; `mem` after the runs is still 4744 KiB in use. Serial log shows every hello output, `[xdos] user process exited with code 0`, continued ticks and no panic. |
| QEMU BIOS (i440FX), 2G | VBE 1024x768, 24 bpp, `0xfd000000`; 2,096,636 KiB usable | Boots through the 64 GiB direct map with the full 2 GiB reported; desktop 0.3.2; `mem` reports 2096636 KiB usable / 4744 KiB in use before and after `run hello.exe` (exit code 0, hello output); clean serial log. |
| QEMU UEFI (q35 + OVMF), 256M | GOP 1024x768, 24 bpp, `0x80000000`, pitch 3072; 255,756 KiB usable | Desktop 0.3.2 (screenshot); `mem` reports 255756 KiB usable / 4756 KiB in use before and after `run hello.exe` (exit code 0, hello output); clean serial log. |
| VirtualBox 7.2.14 r174565, BIOS | VBoxVGA 1024x768, 32 bpp, `0xe0000000`, pitch 4096; 512 MB RAM, 16 MB VRAM; 523,836 KiB usable | Fresh 64-bit VM (`Other/Unknown (64-bit)`, PAE + long mode on, VBoxVGA, COM1 to file). Booted through GRUB and self-test to the 0.3.2 desktop; screenshot verified at 1024x768 showing icons, taskbar, clock, watermark and cursor; serial log shows allocator/framebuffer/self-test and scheduler ticks, no panic or fault. Interactive Terminal runs were not driven inside VirtualBox. |
| Fixture build (QEMU BIOS, 256M, `-TestFixtures`) | 261,628 KiB usable | `reloc.exe` (preferred base `0x400000`) ran relocated and printed `reloc-ok: base relocations applied` (exit 0); `bigbss.exe` (72 MiB sparse image, 40 MiB `.bss`) printed `bss-ok` (exit 0); `memapi.exe` printed `heap-ok`, `heap2ok`, `valloc!`, `commit!` (exit 0); `crash.exe` was terminated with `[xdos] user process fault (pid 3, task 'pe-exe'): page fault at 0x0 (protection violation, write) at rip 0x140001002` and exit code 139, after which `hello.exe` ran as pid 4 with exit 0; `spin.exe` printed `spin-start`/`spin-done`, was preempted by the desktop (UI responsive during the ~10 s loop), and exited 0; repeated runs kept `mem` in use at 4756 KiB (4,744 KiB on the lean release ISO), showing teardown frees page tables, user frames, process boxes and kernel stacks. |

Screenshots under `assets/screenshots/` were regenerated from the 0.3.2
release ISO (GRUB menu at 0.3.2, desktop, start menu, Terminal with
`hello.exe`, apps, About 0.3.2, 2048, Tic-Tac-Toe, UEFI desktop). All nine
are 1024x768 PNGs. The release ISO was checked for fixture strings: none
of `reloc`/`bigbss`/`memapi`/`crash`/`spin` fixture names appear in
`build/xdos.bin` or the ramfs.

### Boot it

QEMU BIOS:

```
qemu-system-x86_64 -cdrom xdos-v0.3.2.iso -m 256M
```

QEMU BIOS with 2 GiB:

```
qemu-system-x86_64 -cdrom xdos-v0.3.2.iso -m 2G
```

QEMU UEFI (q35 + OVMF):

```
cp /usr/share/qemu/edk2-i386-vars.fd ovmf-vars.fd
qemu-system-x86_64 -machine q35 -m 256M \
    -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
    -drive if=pflash,format=raw,file=ovmf-vars.fd \
    -cdrom xdos-v0.3.2.iso -net none
```

VirtualBox (BIOS, verified configuration): create a 64-bit VM with PAE and
long mode enabled, at least 256 MB RAM (512 MB tested) and 16 MB VRAM, keep
the default PS/2 mouse and VBoxVGA graphics, attach `xdos-v0.3.2.iso` to
the optical drive, optionally route COM1 to a file, and start the VM:

```
VBoxManage createvm --name xdos --ostype Other_64 --register
VBoxManage modifyvm xdos --memory 512 --vram 16 --graphicscontroller vboxvga \
    --x86-pae=on --x86-long-mode=on --boot1 dvd --boot2 none
VBoxManage storagectl xdos --name IDE --add ide
VBoxManage storageattach xdos --storagectl IDE --port 1 --device 0 \
    --type dvddrive --medium xdos-v0.3.2.iso
VBoxManage modifyvm xdos --uart1 0x3F8 4 --uartmode1 file /tmp/xdos-serial.log
VBoxManage startvm xdos --type headless
```

If VirtualBox shows a black screen or refuses to start, check the COM1
log for `XDOS-BOOT-ERROR: code ...` (code 2 means long mode is disabled in
the VM) and make sure no stale saved state is restored
(`VBoxManage discardstate xdos`).

In the desktop, open **Terminal** and type:

```
run hello.exe
```

(To rebuild the demo executable: `python tools/make-demo-exe.py`; the
generated `assets/exe/hello.exe` is committed and embedded in the kernel.
Regression fixtures are rebuilt with `python tools/make-test-exes.py` and
are embedded only when building with `-TestFixtures`.)


## v0.3.1 - Positioning and Branding Patch (previous feature release, superseded by v0.6.0)

**Status:** previous feature release, superseded by v0.6.0. Positioning and
branding patch on top of v0.3.0; supersedes v0.3.0, v0.2.1, v0.2.0 and the
failed v0.1.0. Xdos is an independent x86_64 operating system project, not
a hobby kernel. v0.4.1 builds on it with the Terminal/shell/VFS work and
real Win32 console and file APIs for PE32+ programs.

**Download:** [xdos-v0.3.1.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.3.1/xdos-v0.3.1.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.1>)

```
Size:   21,716,992 bytes
SHA256: e93341b8e6133f8da912f30c9cfa16f60f5a09148393297d522ce36ee854e73b
```

Built from tag `v0.3.1` on `main` with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`.

> **Rebuild note:** the original v0.3.1 ISO asset was lost from the build
> environment after the tag was cut. The published v0.3.1 asset is an ISO
> rebuilt from tag `v0.3.1`; the size matches the recorded 21,716,992 bytes,
> and the SHA-256 above is the digest of the published asset. The digest
> originally recorded here when the tag was made was
> `6729fc03dae0b3d3528c0b67c99a2d00ade291cf924ba2118d44df14265965f1`;
> it no longer matches any asset because `grub-mkrescue` does not produce
> byte-identical ISOs across runs.

### Problems in the previous release (fixed here)

1. **Xdos still presented itself as a hobby kernel / hobby OS.** The
   project direction is now explicit: from this release onward Xdos is not
   a hobby kernel. v0.3.0 still carried the old framing in multiple places:
   - The About window description read "A hobby OS built from scratch with
     zero crates.io dependencies."
   - Ramfs `/readme.txt` said "Xdos is a small x86_64 hobby operating
     system written in Rust (no_std)."
   - `Documentation/admin-guide/architecture.md` called the
     `active_level4_table()` soundness shortcut "the usual hobby-kernel
     shortcut".
   - The README and `Documentation/admin-guide/README.md` described Xdos as
     a "kernel" project and the GitHub repository description/topics said
     "hobby kernel" and `hobby-os`.

   *Fix:*
   - About Xdos now reads **"An independent x86_64 operating system with
     zero crates.io dependencies."** (The first draft of the replacement
     was longer and was visibly clipped after "zero crates" in the 620 px
     About window; it was shortened and re-verified fully visible.)
   - Ramfs `/readme.txt` now says "Xdos is an independent x86_64 operating
     system written from scratch in Rust (no_std)."
   - `architecture.md` now calls the aliasing helper "a pragmatic bring-up
     shortcut" that "is not sound and is tracked as technical debt" instead
     of a hobby-kernel norm.
   - README and docs were rewritten to present Xdos as an independent
     operating system developed to real engineering standards (versioned
     releases, tagged builds, checksums, BIOS/UEFI verification, explicit
     problem/fix notes), without overstating its current capabilities.
   - GitHub repository description and topics were updated to remove
     "hobby kernel"/"hobby-os".
2. **Stale 0.3.0 version/branding strings.** After the positioning change
   the UI, theme, ramfs and docs still identified themselves as 0.3.0.
   *Fix:* bumped to 0.3.1 in `Cargo.toml`/`Cargo.lock`, `grub.cfg`,
   `tools/gen-grub-theme.py` (regenerated `boot/grub/theme/background.png`),
   the boot splash (`src/gui/mod.rs`), desktop watermark and start-menu
   header (`src/gui/desktop.rs`), About window, Terminal banner, shell
   `VERSION`, ramfs `motd.txt`, README and documentation. All screenshots
   were recaptured for 0.3.1 (including a new `about.png`).

### What is new in v0.3.1

- **Project positioning:** Xdos is documented and presented as an
  independent x86_64 operating system, not a hobby kernel or toy demo.
  About Xdos, ramfs readme/motd, README, docs and GitHub metadata now say
  so consistently. The new About line is "An independent x86_64 operating
  system with zero crates.io dependencies."
- **Refreshed 0.3.1 branding:** GRUB menu label/tagline and theme
  background, boot splash, desktop watermark, start menu header, About
  window, Terminal banner, shell `version` string, ramfs `motd.txt`, docs,
  release notes and screenshots.
- **Carries every v0.3.0 feature:** minimal PE32+ `.exe` loader
  (`src/pe.rs`), Win64 API thunk page and console syscalls `0x100`-`0x102`
  (`GetStdHandle`, `WriteFile`, `ExitProcess`), demo `assets/exe/hello.exe`
  (2,560 bytes, built by `tools/make-demo-exe.py`, embedded in ramfs),
  shell `run <file.exe>`, and the ring-3 / syscall / scheduler fixes that
  make user programs actually run.

### Scope and compatibility limits (please read)

Xdos is developed as a real OS project, and its current limits are stated
plainly rather than hidden:

- The PE32+ loader is a **minimal freestanding console loader**, not Wine
  and not a Win32/NT compatibility layer. Supported images must be at most
  32 MiB, linked at their preferred image base at or above 4 GiB with no
  base relocations, use the console (CUI) subsystem, import only
  `KERNEL32.DLL`, import only `GetStdHandle`, `WriteFile` and `ExitProcess`
  by name (no ordinals), and fit the 64 KiB user stack. DLL loading, TLS,
  SEH, threads, `VirtualAlloc`, file APIs, the registry, dynamic linking and
  graphical Win32 are not implemented.
- **Chrome, VS Code, CS 1.6 and other real Windows applications do not
  run.** They need a full DLL loader, thousands of Win32/NT APIs,
  process/thread and memory-management subsystems, a GUI toolkit,
  networking, sound, persistent storage and far more RAM than Xdos's
  1 GiB ceiling. For basic file management, use the built-in **Files** app,
  which browses the ramfs and previews files (including `/hello.exe`).
- There is no disk or USB driver yet, so arbitrary `.exe` files can only
  be tried after being embedded in ramfs (currently `include_bytes!` in
  `src/vfs/ramfs.rs`).
- **VirtualBox was not available in the build/test environment.** Only
  QEMU BIOS and QEMU UEFI (q35 + OVMF) were executed.

### Verification (v0.3.1)

| Environment | Firmware / framebuffer | Result |
|---|---|---|
| QEMU BIOS (i440FX) | VBE 1024x768, 24 bpp, `0xfd000000`, pitch 3072 | GRUB theme menu with 0.3.1 label/tagline, desktop with 0.3.1 watermark, start menu with 0.3.1 header, Terminal banner `Xdos Terminal 0.3.1`, `version` printing `Xdos 0.3.1`, `cat motd.txt` printing `Xdos 0.3.1`, `cat readme.txt` showing the independent-OS wording, Files, Notepad, Calculator, About Xdos (new description fully visible, not clipped), 2048 and Tic-Tac-Toe verified via screenshots. `run hello.exe` shows PE metadata (base `0x140000000`, 16 KiB, entry `0x140001000`, 3 imports, pid 2), exit code 0 and the hello output; `run missing.exe` reports `/missing.exe: no such file (try 'ls')`; a second `run hello.exe` succeeds as pid 3; the desktop and apps remain usable after the user task exits. Serial log shows both hello outputs, two `[xdos] user process exited with code 0` lines, continued counter ticks and no panic. |
| QEMU UEFI (q35 + OVMF) | GOP 1024x768, 24 bpp, `0x80000000`, pitch 3072 | Desktop with 0.3.1 watermark verified; Terminal shows 0.3.1 banner, `cat motd.txt` prints 0.3.1, and `run hello.exe` produces the hello output and exit code 0; serial log clean through scheduler. |
| VirtualBox | BIOS | **Not run** - VirtualBox was not available in the build/test environment |

Screenshots under `assets/screenshots/` were regenerated from the 0.3.1
build (GRUB menu, desktop, start menu, Terminal with `hello.exe`, apps,
About, 2048, Tic-Tac-Toe, UEFI desktop). The v0.3.1 BIOS run repeated the
v0.3.0 functional checks (missing `.exe` error, two sequential `hello.exe`
runs as pid 2 and pid 3, desktop usable after user exit) and they passed;
the UEFI run independently re-ran the `hello.exe` path. If a VirtualBox
issue remains, report the VirtualBox version, VM display settings and
serial log.

### Boot it

QEMU BIOS:

```
qemu-system-x86_64 -cdrom xdos-v0.3.1.iso -m 256M
```

QEMU UEFI (q35 + OVMF):

```
cp /usr/share/qemu/edk2-i386-vars.fd ovmf-vars.fd
qemu-system-x86_64 -machine q35 -m 256M \
    -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
    -drive if=pflash,format=raw,file=ovmf-vars.fd \
    -cdrom xdos-v0.3.1.iso -net none
```

VirtualBox (BIOS; untested in this environment): create a 64-bit VM, attach
`xdos-v0.3.1.iso` to the optical drive, keep the default PS/2 mouse, and
start the VM.

In the desktop, open **Terminal** and type:

```
run hello.exe
```

(To rebuild the demo executable: `python tools/make-demo-exe.py`; the
generated `assets/exe/hello.exe` is committed and embedded in the kernel.)


## v0.3.0 - PE32+ `.exe` Support (previous feature release, superseded by v0.6.0)

**Status:** previous feature release, superseded by v0.6.0. Kept for
history; v0.3.1 removed the "hobby kernel"/"hobby OS" framing and refreshed
0.3.1 branding, v0.3.2 added the 64 GiB direct map, preemptible ring-3
with fault isolation, address-space teardown and the expanded PE loader,
v0.4.0 added the Terminal/shell/VFS, and v0.4.1 adds real Win32 console and
file APIs for PE32+ programs.

**Download:** [xdos-v0.3.0.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.3.0/xdos-v0.3.0.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.0>)

```
Size:   21,716,992 bytes
SHA256: 587180d2c0a6dff6a9db5a8ae962236e3d3347b7bc3da18e539de21973279629
```

Built from tag `v0.3.0` on `main` with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`.

### Problems in v0.2.1 fixed by v0.3.0

1. **Xdos could not run `.exe` files.** v0.2.1 had no PE loader, no Win64
   API bridge, no sample executable in ramfs, and the shell's `run` command
   only accepted built-in app names. The request was to make Xdos support
   `.exe` programs "like Windows", with larger apps such as VS Code, Chrome
   or a file manager as the long-term idea. v0.3.0 added a minimal PE32+
   x86_64 loader, a three-function `KERNEL32.DLL` thunk layer, a `hello.exe`
   demo, and `run <file.exe>` in the shell.
2. **The ring-3 / user-mode foundation was incomplete and could not have run
   a real user program.** It had never been exercised end to end, and several
   pieces were broken:
   - `AddressSpace::new` shared the kernel's low 513 GiB L3 page table
     shallowly, the L4[0] entry lacked `PAGE_USER`, and newly allocated
     intermediate page-table entries lacked `PAGE_USER`, so ring-3 code
     could not access its own pages. The user stack top also sat inside the
     supervisor-only 1 GiB huge-page identity map, which the 4 KiB mapper
     cannot split.
     *Fix:* each address space gets a private copy of the low L3 and a
     `PAGE_USER` L4[0] pointer; intermediate entries carry `PAGE_USER`; the
     user stack moved to the top 64 KiB below 2 GiB (`0x80000000`).
   - The TSS `privilege_stack_table[0]` (RSP0) was zero, so any interrupt
     taken while in ring 3 (the 100 Hz PIT tick, for example) would fault.
     *Fix:* RSP0 now points at a dedicated 16 KiB kernel privilege stack.
   - The GDT user segment order, `usermode_entry.S` selectors and the
     `STAR` MSR setup disagreed about which selector was user data and which
     was user code, causing `SYSRET` to land on the wrong ring/segments.
     *Fix:* user data is at `0x28 | 3` (`0x2B`), user code at `0x30 | 3`
     (`0x33`), `STAR[63:48]` is derived from the data selector minus 8 so
     `SYSRET` produces `CS=0x33, SS=0x2B`, and `EFER.SCE` is enabled.
   - `boot/syscall_entry.S` loaded arguments from the wrong stack slots,
     restored `rcx`/`r11` in the wrong order, and did not restore
     `rdi/rsi/rdx/r10/r8/r9` after `syscall_dispatch`, corrupting user
     registers across every syscall. *Fix:* rewritten to marshal the six
     syscall arguments into the System V call and restore all argument
     registers plus the user RIP/RFLAGS before `sysretq`.
   - `sys_exit` printed and halted the entire kernel, and the scheduler
     refused to switch away from a `User` task or restore the kernel page
     table for kernel tasks (`cr3 == 0`). *Fix:* the scheduler records the
     boot kernel CR3, restores it when switching to a kernel task, and
     `exit_current_user()` retires the exiting task, drops its address space
     and resumes the next ready kernel task through a small trampoline that
     leaves the user stack before reloading CR3.
   - `security::verify_user_buffer` accepted a hard-coded range instead of
     checking the actual page tables. *Fix:* `memory::user_range_ok` walks
     the current L4-L1 entries and requires `PAGE_PRESENT | PAGE_USER` on
     every page of the buffer.
3. **Scheduler handoff race discovered during `.exe` testing.** `run
   hello.exe` exposes ring-3 execution to the PIT, and during repeated boot
   tests one boot stalled at "3 tasks spawned, handing off to scheduler":
   `scheduler::start()` ran with interrupts enabled while publishing
   `current`, so a timer IRQ in that window could deadlock on the scheduler
   lock or switch away using the boot stack as the task's saved stack.
   *Fix:* `scheduler::start()` now masks interrupts before touching
   `current` and keeps IRQs masked through the first `task::switch`; the
   first task's trampoline re-enables them with `sti` (resumed tasks return
   through their own `iretq`). Repeated BIOS and UEFI boots after the fix
   were clean.
4. **Stale 0.2.1 version/branding strings.** The GRUB menu label, generated
   theme background, boot splash tagline, desktop watermark, start menu
   header, About window, Terminal banner, shell `VERSION`, ramfs
   `motd.txt`, README and docs still identified the system as 0.2.1.
   *Fix:* bumped to 0.3.0 everywhere and regenerated the GRUB theme assets
   with `python3 tools/gen-grub-theme.py`.

### What was new in v0.3.0

- **Minimal PE32+ loader (`src/pe.rs`).** Validates MZ/PE signatures, the
  AMD64 machine type, PE32+ optional header, console subsystem (CUI),
  section alignment, size and image-base constraints; maps
  `[ImageBase, ImageBase + SizeOfImage)` into the process address space with
  user permissions (non-executable pages get NX), zero-fills pages, copies
  headers and section raw data, and validates the entry point. Import
  directory parsing walks the ILT/IAT and patches the IAT for supported
  `KERNEL32.DLL` functions.
- **Win64 API thunk page.** A user executable page at `0x70000000` holds
  hand-encoded x86_64 stubs for `GetStdHandle`, `WriteFile` and
  `ExitProcess` that translate Win64 arguments in `RCX/RDX/R8/R9` into Xdos
  syscall registers and execute `syscall`. The loader patches the `.exe`'s
  IAT to these stubs.
- **New Win console syscalls.** `0x100 GetStdHandle` maps Windows pseudo
  handle values (`-11` stdout, `-10` stderr, `-12` stdin), `0x101
  WriteFile` validates the buffer and optional byte-count pointer, writes
  the bytes to COM1 and the console capture buffer and stores
  `lpNumberOfBytesWritten`, and `0x102 ExitProcess` records the exit code
  and retires the user task so the desktop continues.
- **Demo `hello.exe`.** `tools/make-demo-exe.py` builds a 2,560-byte
  freestanding PE32+ console executable at the normal Windows x64 base
  `0x140000000`. It imports only `GetStdHandle`, `WriteFile` and
  `ExitProcess`, prints `Hello from a PE32+ Windows executable running on
  Xdos!`, and exits with code 0. It is embedded in ramfs at `/hello.exe`
  (no `mingw`/`zig` needed to build the kernel).
- **Shell `run <file.exe>`.** Loads a `.exe` from ramfs, reports image base,
  size, entry, import count and PID, waits for exit, prints the exit code
  and captured console output. Typing `hello.exe` directly also works.
  Missing files and unsupported PE images report an error in the Terminal.
- **Files and docs.** `hello.exe` is visible in the Files app (2,560 B) and
  `readme.txt` mentions `run hello.exe`. Documentation and screenshots
  were refreshed for 0.3.0.

### Verification (v0.3.0)

| Environment | Firmware / framebuffer | Result |
|---|---|---|
| QEMU BIOS (i440FX) | VBE 1024x768, 24 bpp, `0xfd000000`, pitch 3072 | GRUB theme menu with 0.3.0 label, splash, desktop (0.3.0 watermark), start menu, Terminal, Files, Notepad, Calculator, 2048, Tic-Tac-Toe verified via screenshots. `run hello.exe` shows PE metadata (base `0x140000000`, 16 KiB, entry `0x140001000`, 3 imports, pid 2), exit code 0, and the hello output; `run missing.exe` reports "no such file"; a second `run hello.exe` succeeds as pid 3; the desktop and apps remain usable after the user task exits. Serial log shows the hello line, `[xdos] user process exited with code 0`, continued counter ticks and no panic. |
| QEMU UEFI (q35 + OVMF) | GOP 1024x768, 24 bpp, `0x80000000`, pitch 3072 | GRUB theme menu (0.3.0), desktop and `run hello.exe` from Terminal verified; serial log shows the hello output, exit code 0 and clean boot through scheduler. |
| VirtualBox | BIOS | **Not run** - VirtualBox was not available in the build/test environment |


## v0.2.1 - Rendering Performance Patch (superseded by v0.6.0)

**Status:** previous fixed patch release, superseded by v0.6.0. Kept for
history; v0.3.0 added PE `.exe` support, v0.3.1 removed hobby-kernel
framing, v0.3.2 added the 64 GiB direct map, user-mode preemption and
fault isolation, teardown and the expanded PE loader, v0.4.0 added the
Terminal/shell/VFS, and v0.4.1 adds real Win32 console and file APIs for
PE32+ programs.

**Download:** [xdos-v0.2.1.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.2.1/xdos-v0.2.1.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.2.1>)

```
Size:   21,284,864 bytes
SHA256: 6a3505c6b8628a42f3e3a50e30707fc932e508630551c9b28fbb6c09897dec5a
```

Built from tag `v0.2.1` on `main` with `rustc 1.102.0-nightly`.

### Problems in v0.2.0 fixed by v0.2.1

1. **Slow redraws under software emulation.** `Canvas::circle_fill` and
   `Canvas::circle_outline` tested every pixel in the bounding square of
   each circle, and window/start-menu shadows filled the entire
   window-sized shadow rectangle before the opaque frame covered almost all
   of it. On TCG (no KVM) the wallpaper rings, splash logo, menus and window
   dragging were heavier than necessary.
   *Fix:* circles compute integer row extents (Newton integer square root)
   and emit one clipped horizontal span per row; `draw_shadow` paints only
   the visible 4-pixel right strip and 5-pixel bottom strip of the offset
   shadow.
2. **Stale 0.2.0 version/branding strings.** The kernel/UI still identified
   itself as 0.2.0 in the GRUB menu and generated theme background, boot
   splash, desktop watermark, start menu header, About window, Terminal
   banner, shell `VERSION`, and ramfs `motd.txt`.
   *Fix:* all strings and the generated GRUB theme were updated to 0.2.1.
3. **Release notes did not state older problems clearly enough.** The
   release markdown explains what was broken in v0.1.0 and v0.2.0.

### Verification (v0.2.1)

- QEMU BIOS (VBE 1024x768x24): theme menu, splash, desktop, start menu,
  apps/games, window manager, terminal commands, span-drawn circles and
  strip shadows verified via screenshots; serial boot log clean.
- QEMU UEFI (q35 + OVMF, GOP 1024x768x24): theme menu, boot log and desktop
  verified.
- VirtualBox: not run (unavailable in the test environment).


## v0.2.0 - Graphical Desktop (superseded by v0.6.0)

**Status:** previous fixed release, superseded by v0.6.0. Kept for history.

**Download:** [xdos-v0.2.0.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.2.0/xdos-v0.2.0.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.2.0>)

```
Size:   21,293,056 bytes
SHA256: 2fb6d66471f74511d2e38c40899f8cf1cedecd0b28ccbb5ab116fc6b9b327133
```

Built from tag `v0.2.0` (`fd8d8e3`) on `main`.

### Problem in v0.1.0 that v0.2.0 fixed

- **v0.1.0 was unbootable in VirtualBox** and had no visible bootloader
  branding/logo/desktop. Its Multiboot2 header requested a 0x0 framebuffer
  (GRUB default mode vs. the kernel's 1280x800 32 bpp assumption); there
  was no GRUB theme, no splash, and no desktop/apps. v0.2.0 asked for
  1024x768 with depth 0, added 16/24/32 bpp direct-RGB support, a themed
  GRUB menu, boot splash, desktop compositor, window manager, nine
  apps/games, shell/VFS seeds, arrow keys and mouse support.
- Included: Terminal, Files, Notepad, Calculator, About Xdos, Snake, Pong,
  Tic-Tac-Toe (minimax CPU), and 2048; shell commands `help`, `apps`,
  `games`, `run <name>`, `ls`, `cat`, `echo`, `clear`, `sysinfo`, `uname`,
  `whoami`, `uptime`, `ticks`, `mem`, `logo`, `version`; ramfs seeded with
  `readme.txt`, `motd.txt`, `notes.txt`; VGA text-mode shell fallback.

### Problem in v0.2.0 fixed by v0.2.1

- Per-pixel circle tests and full-rectangle shadows made redraws heavy
  under TCG, and version/branding strings still said 0.2.0.

### Verification (v0.2.0)

- QEMU BIOS: 1024x768x24 (plus earlier 800x600x24 and 1024x768x32 checks);
  GRUB theme menu, splash, desktop, start menu, all 9 apps/games, window
  drag/minimize/restore/close, taskbar focus, terminal commands and ticking
  clock verified.
- QEMU UEFI (q35 + OVMF): GOP 1024x768x24; theme menu, splash and desktop
  rendered; boot log clean.
- VirtualBox: not available in the test environment; not run directly.


## v0.1.0 - FAILED (unbootable in VirtualBox)

**Status: FAILED - DO NOT USE. Superseded by v0.3.2.**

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

Use [v0.3.2](#v032---memory-preemption-and-pe-loader-patch-current-release) instead.
