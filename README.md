Xdos
====

Xdos is an independent, from-scratch x86_64 operating system written in
`no_std` Rust, with hand-written GAS assembly for boot, syscall and
context-switch paths. It is a layered stack: **Xdos** (`kernel/`) is the
only kernel - memory, interrupts, preemptive scheduling, drivers, VFS,
PE32+ `.exe` support, native syscall ABI and ring-3 supervision, with no
GUI, apps, shell or console mirror in the kernel; **Zeybros** (`zeybros/`)
is the OS and userland layer on top, and **Zeybros Desktop 0.1.0** is its
ring-3 compositor, window manager, Terminal, apps and games. GRUB loads
the kernel as a Multiboot2 image; the boot stub enters 64-bit long mode
and hands control to Rust, which owns everything from there. It has zero
crates.io dependencies and no external bootloader crate.

Xdos is developed as a real operating system, not a hobby kernel or toy
demo. Every release is versioned and built into a bootable ISO from a
tagged commit, release builds are verified under QEMU BIOS and QEMU UEFI
firmware (VirtualBox was also verified in earlier releases), and every
change is documented with explicit problem/fix notes and a SHA-256
checksum. The remaining limits listed below are tracked engineering work,
not design goals.

Release **0.6.0** is the current release. It moves the desktop out of the
kernel into ring 3: `kernel/src/gui/`, `apps/`, `cmd/`, `shell.rs`,
`console.rs` and the GUI font code are deleted, the `compat` and `minimal`
profiles are gone, and `kernel_main` spawns just two initrd programs,
`/bin/zeybros-smoke` (pid 2) and `/bin/zeybros-desktop` (pid 3). The new
`zeybros` crates supply the ring-3 runtime, graphics toolkit, command
interpreter, nine apps/games and the Zeybros Desktop compositor. The
native ABI gains `SYS_CLOCK`, open flags, file writes, `SYS_STAT`,
`SYS_READDIR`, `SYS_MKDIR`, `SYS_UNLINK`, `SYS_RMDIR`, `SYS_RENAME` and
`SYS_SLEEP`; key releases reach ring 3; Win32 console I/O follows the
process handle table so ring-3 parents can run PE32+ `.exe` children with
captured stdout/stderr; and the build embeds the real git commit count and
short hash (`build 108 (aef5a4c)`), shown at boot, in the Terminal and in
About. The ring-3 self-test (`zeybros-smoke`) grew from 103 to **207
checks**. Carried forward: 50 `KERNEL32.DLL` imports, the sparse
relocatable PE32+ loader, the 64 GiB direct map and frame allocator,
preemptible ring-3 processes with FPU state and fault isolation,
hierarchical in-memory VFS with RTC timestamps, `hello.exe`, and the
eleven regression fixtures behind the dev-only `test-fixtures` feature.

![Zeybros Desktop](assets/screenshots/desktop.png)

More screenshots: [GRUB boot menu](assets/screenshots/grub-menu.png),
[start menu](assets/screenshots/start-menu.png),
[Files, Terminal and About windows](assets/screenshots/apps.png),
[About Zeybros](assets/screenshots/about.png),
[Terminal running `hello.exe`](assets/screenshots/terminal.png),
[Tic-Tac-Toe](assets/screenshots/tictactoe.png),
[2048](assets/screenshots/games-2048.png),
[UEFI desktop](assets/screenshots/uefi-desktop.png).


Repository layout
-----------------

The repository is a Cargo workspace that separates the kernel from the
userland layer:

| Path | Contents |
|---|---|
| `kernel/` | **Xdos kernel** - the only kernel in the tree (`xdos` package 0.6.0); no GUI, apps, shell or console code |
| `kernel/boot/` | Multiboot2 entry, long-mode start, context switch, syscall and usermode entry assembly, linker script |
| `zeybros/` | **Zeybros** - the OS/userland layer built on Xdos (see [`zeybros/README.md`](zeybros/README.md)) |
| `zeybros/abi/` | `zeybros-abi` 0.1.0: syscall numbers, error codes and `#[repr(C)]` ABI types shared by kernel and userland |
| `zeybros/runtime/` | `zeybros-runtime` 0.1.0: `entry!` startup, typed syscall wrappers, heap, filesystem/time/display/input helpers, build stamp and channel-backed child processes |
| `zeybros/gfx/` | `zeybros-gfx` 0.1.0: `Surface`, clipped `Canvas`, shapes and the 8x16 CP437 bitmap font |
| `zeybros/shell/` | `zeybros-shell` 0.1.0: ring-3 `Session` command interpreter |
| `zeybros/apps/` | `zeybros-apps` 0.1.0: Terminal, Files, Notepad, Calculator, About, Snake, Pong, Tic-Tac-Toe, 2048 |
| `zeybros/desktop/` | `zeybros-desktop` 0.1.0: Zeybros Desktop compositor and window manager |
| `zeybros/smoke/` | `zeybros-smoke`: `no_std` ring-3 ELF self-test (207 checks) packed into the boot initrd |
| `distro/` | GRUB config (`grub.cfg`) and theme (`theme/`) packed into the ISO |
| `assets/` | bitmap font, demo `.exe` and fixtures, screenshots |
| `tools/` | GRUB theme generator, demo/fixture `.exe` builders, `make-initrd.py` initrd packer |
| `Documentation/` | admin guide, architecture and process documents |

`zeybros-abi` is the only userland crate the kernel links against:
`kernel/src/syscall.rs` re-exports its numbers and uses its shared types.
`zeybros-smoke` and `zeybros-desktop` are separate ring-3 ELFs loaded from
the initrd as `/bin/zeybros-smoke` and `/bin/zeybros-desktop`; they are
spawned as ordinary ring-3 processes at boot and never linked into `xdos`.
`zeybros-runtime`, `zeybros-gfx`, `zeybros-shell` and `zeybros-apps` are
linked only into the ring-3 binaries.


Zeybros kernel ABI in 0.6.0
---------------------------

Native syscalls return a non-negative result or `-errno`; Win64 thunk
syscalls (`0x100`-`0x131`) keep their Win32 conventions. Each process owns
a handle table (handles 0/1/2 default to keyboard stdin, COM1 serial and
the VGA console unless `SYS_SPAWN` binds them to channels or files).

| Area | Calls |
|---|---|
| Process | `write`(1), `read`(2), `yield`(3), `open`(5), `close`(6), `getpid`(39), `spawn`(56), `exit`(60), `wait`(61), `kill`(62) |
| Memory | `mmap`(9), `mprotect`(10), `munmap`(11) - anonymous mappings, `PROT_*`, `MAP_SHARED`/`MAP_PRIVATE`/`MAP_FIXED`/`MAP_ANONYMOUS`, 128 MiB per call |
| IPC | `ipc_send`(24), `ipc_recv`(25), `channel_create`(64), `channel_send`(65), `channel_recv`(66) - 64 KiB per direction, `CALL_NONBLOCK`, EOF/`-EPIPE` semantics |
| Display and input | `display_info`(0x200), `display_map`(0x201), `display_present`(0x202), `input_read`(0x203) - shared XRGB8888 backbuffer at `0x0000_4000_0000_0000`, up to 256 clipped damage rects, key/pointer events with press and release |
| Clock, files and sleep | `clock`(0x204), `open_flags`(0x205), `stat`(0x206), `readdir`(0x207), `mkdir`(0x208), `unlink`(0x209), `rmdir`(0x20A), `rename`(0x20B), `sleep`(0x20C) |
| Win32 thunks | `0x100`-`0x131` (50 `KERNEL32.DLL` APIs) |

- **Clock and sleep:** `clock` returns a `ClockInfo` with monotonic PIT
  uptime and the RTC wall clock; `sleep` blocks on `WaitReason::Timer` and
  is woken by the 100 Hz timer tick until the deadline passes.
- **Open flags and file handles:** `open_flags(path, flags)` accepts
  `O_RDONLY`/`O_WRONLY`/`O_RDWR` plus `O_CREAT`, `O_TRUNC`, `O_APPEND`;
  `read`/`write` operate on file handles from their current offset.
- **Metadata and directories:** `stat` returns a `StatInfo` (file kind,
  size, attributes, RTC modification time); `readdir` iterates directory
  entries by index (`-ERANGE` on a short buffer); `mkdir`, `unlink`,
  `rmdir` and `rename` manage the in-memory ramfs.
- **Processes and handles:** `spawn(path, argv, envp, stdio, flags)` loads
  both ELF64 and PE32+ images and can redirect handles 0/1/2 (for example
  to channel endpoints). Channels are full-duplex byte streams; when every
  handle on one side closes, the peer can drain queued bytes and then reads
  EOF while sends fail with `-EPIPE`. `wait` blocks on `WaitReason::Child`
  until a child exits; killed children report `128 + signal` (137 for
  `SIGKILL`) and ring-3 faults report 139.
- **Display and input:** `display_map` maps the shared XRGB8888 backbuffer
  read/write at `0x0000_4000_0000_0000` (idempotent); `display_present`
  clips up to 256 damage rectangles, converts to the framebuffer format and
  blits (an empty list presents the whole screen). `input_read` returns key
  events (with modifiers and a release flag), pointer moves, buttons and
  wheel events, blocking on `WaitReason::Input` or returning `-EAGAIN` with
  `CALL_NONBLOCK`; the timer wakes input waiters so the polled mouse is
  sampled.

The boot initrd is a Multiboot2 `module2` payload (`build/zeybros.initrd`)
built by `tools/make-initrd.py` and mounted into ramfs after validation
(magic `XINITRD1`, canonical absolute paths, bounds and duplicates checked
before any file is written). The v0.6.0 release initrd is 228,118 bytes
with two files, `/bin/zeybros-smoke` and `/bin/zeybros-desktop`. At boot
the kernel logs `initrd: 2 files (222 KiB) mounted`, spawns
`/bin/zeybros-smoke` as pid 2 and `/bin/zeybros-desktop` as pid 3, then
logs `2 tasks spawned, handing off to scheduler` and never returns to
kernel code. The self-test covers handles, files, memory protection,
open flags, file writes, `stat`, `readdir`, directory management, display,
input, channels, process creation, kill, `clock`/`sleep`, exit statuses and
spawning `hello.exe` as a PE32+ child, then prints
`[zeybros-smoke] PASS checks=207 passed=207 failed=0`.

The `xdos` package has one Cargo feature, `test-fixtures`, which embeds the
eleven regression `.exe`s for development images and is never enabled in
release ISOs. There are no `compat`/`minimal` profiles and no `-Minimal`
switch: there is no in-kernel desktop, app, shell or console code left to
compile out.


Running `.exe` files in 0.6.0
----------------------------

Xdos 0.6.0 can load and run small-to-medium freestanding **PE32+ (x86_64
Windows console)** executables from ramfs, including images that need
sparse layout or base relocations and programs that use the Win32 console
and file APIs listed below. In the ring-3 Terminal:

```
Zeybros Terminal 0.1.0 (build 108 (aef5a4c))
Type `help` for commands; run .exe programs like `hello.exe`.

~> ver
Zeybros 0.1.0 - build 108 (aef5a4c)
Xdos kernel, x86_64, ring-3 userland
~> hello.exe
Hello from a PE32+ Windows executable running on Xdos!
~> ls
Documents
hello.exe
notes.txt
readme.txt
1 dir(s), 3 file(s)
```

`hello.exe` is committed at `assets/exe/hello.exe` (2,560 bytes), built by
`python tools/make-demo-exe.py`, embedded in ramfs at
`/home/admin/hello.exe`, and visible in the Files app. It uses the normal
Windows x64 image base `0x140000000`, imports only `GetStdHandle`,
`WriteFile` and `ExitProcess` from `KERNEL32.DLL`, prints its message, and
exits with code 0.

Programs are launched as separate ring-3 children through
`zeybros-runtime`'s `Command`: the Terminal resolves the name in its cwd
or `/bin` (appending `.exe` when there is no extension), creates three
channels for stdin/stdout/stderr, passes one endpoint of each to the child
through `SYS_SPAWN`, waits for exit while draining the output pipes, and
prints the captured stdout/stderr followed by `[exit N]` when the status
is non-zero. Output is captured and shown after the child exits, not
streamed live; child stdin is closed, so interactive stdin-consuming
`.exe` programs cannot be driven from the Terminal yet, and there is no
Ctrl+C cancellation of a running child. A ring-3 `kill` (for example
`SYS_KILL` with `SIGTERM`) still retires a child with status `128 + sig`.
If a ring-3 process faults, the parent sees status 139, the kernel logs
the fault on COM1, and the desktop keeps running.

**What the loader supports:**

- PE32+/AMD64 console (CUI) images with `SizeOfImage` up to 1 GiB, up to
  96 sections and at most 128 MiB of mapped bytes. Mapping is sparse:
  headers and section spans are backed, gaps between sections are never
  mapped, and `.bss`/zero-fill tails are eagerly zero-mapped. Non-executable
  pages get NX.
- Base relocations `ABS`, `HIGH`, `LOW`, `HIGHLOW` and `DIR64` (up to
  1,000,000 fixups). The loader uses the preferred image base when it is a
  page-aligned user address (>= 4 GiB) whose image fits and does not collide
  with the stack, API thunk/command-line pages or process heap; otherwise it
  relocates to `0x140000000`.
- **50 `KERNEL32.DLL` imports by name only** (no ordinals), mapped through a
  user thunk page at `0x70000000` (`STUB_STRIDE = 48`; up to six arguments
  marshalled, including 5th/6th stack arguments) to Xdos syscalls
  `0x100`-`0x131`. Up to 64 import descriptors and 256 imports per DLL.
- **Command line and process state:** `SYS_SPAWN` writes
  `"<absolute module path>" <args...>` into a per-process command-line page
  at `0x70001000` and creates a per-process Win32 state block (cwd `/`,
  environment from `envp`, text attribute, last error, console modes, file
  handles and find handles). `GetCommandLineA/W`, `GetStartupInfoA/W`,
  `GetCurrentProcessId`, `GetCurrentThreadId`, `GetModuleFileNameA`,
  `Get/SetEnvironmentVariableA/W`, `Get/SetCurrentDirectoryA/W` read or
  update that state; changes stay inside the process.
- **Console I/O follows the handle table:** handles 0/1/2 installed by
  `SYS_SPAWN` can be channels, files, serial or VGA endpoints.
  `WriteConsoleA/W` (UTF-16 decoded for `W`) and `WriteFile` to stdout/stderr
  send console bytes to the bound handle (channel sends return
  `ERROR_BROKEN_PIPE` when the parent has closed its end); `ReadFile(stdin)`
  and `ReadConsoleA` receive from a bound channel or file, with the default
  console binding falling back to the serial/VGA path and the keyboard
  queue. `GetConsoleMode`/`SetConsoleMode` store mode values per process,
  `GetConsoleScreenBufferInfo` reports an 80x25 window and the current
  attribute, and `SetConsoleTextAttribute` stores the per-process
  attribute (raw bytes are passed through; no SGR escape stream is
  generated).
- **Win32 file APIs over ramfs:** `CreateFileA/W` (`GENERIC_READ`/
  `GENERIC_WRITE`, `CREATE_NEW`/`CREATE_ALWAYS`/`OPEN_EXISTING`/
  `OPEN_ALWAYS`/`TRUNCATE_EXISTING`), `ReadFile`, `WriteFile`,
  `SetFilePointer` (32-bit signed or 64-bit low/high offsets,
  begin/current/end), `GetFileSize`, `CloseHandle`, `GetFileAttributesA`,
  `DeleteFileA`, `CreateDirectoryA`, and `FindFirstFileA`/`FindNextFileA`/
  `FindClose` with 320-byte `WIN32_FIND_DATAA` results (attributes, RTC
  FILETIMEs, 64-bit size, name). Handles are per-process; file data is
  persisted in ramfs only (lost on reboot).
- **Errors and clock:** `GetLastError`/`SetLastError`, `GetTickCount`/
  `GetTickCount64`, `QueryPerformanceCounter` (RDTSC), `Sleep` (halt loop
  until PIT uptime advances) and `GetSystemTime`/`GetLocalTime` (16-byte
  `SYSTEMTIME` from the CMOS RTC).
- **Heap and virtual memory:** `GetProcessHeap`, `HeapAlloc`, `HeapFree`
  over a 768 MiB per-process heap arena at `0x90000000`-`0xC0000000` (lazy
  page mapping, `HEAP_ZERO_MEMORY`, first-fit reuse with coalescing free
  blocks), and `VirtualAlloc`/`VirtualFree` with reserve/commit/decommit/
  release, `PAGE_*` protections, a 1 GiB reserve and 128 MiB commit limit
  per call, and NULL-base search starting at `0x200000000000`. Explicit
  `VirtualAlloc` ranges may not overlap existing mappings, reservations or
  the process heap.
- A 1 MiB user stack at `0x7FF00000`-`0x80000000`, per-process private page
  tables, timer-preemptible ring-3 execution with per-task kernel stacks,
  and ring-3 fault isolation: a faulting `.exe` is terminated with exit code
  139 while the kernel, desktop and other apps keep running.

See `Documentation/admin-guide/architecture.md` for the loader and user-mode
details.

**What does NOT run:** This is not Wine and not a Win32/NT compatibility
layer. **Chrome, VS Code, CS 1.6 and other real Windows applications do not
run** - they need a full DLL loader, TLS/SEH/threads, thousands of Win32/NT
APIs, a UI toolkit, networking, sound, persistent storage and far more
subsystems than Xdos has today. For basic file management, use the built-in
**Files** app (it lists folders and previews ramfs files, including
`hello.exe`). There is no disk/USB driver yet, so arbitrary `.exe` files can
only be supplied through ramfs/initrd integration.

To test other `.exe` files, they must be placed in ramfs (currently the
kernel embeds them via `include_bytes!` or you add a file to
`kernel/src/vfs/ramfs.rs`); the Terminal prints the launch error and any
captured stderr, and loader rejections surface as a non-zero exit with the
corresponding errno name (missing files, unsupported DLLs, imports,
subsystems, machine types, bad relocations and malformed headers are all
rejected by `kernel/src/pe.rs`/`process.rs`).


Win32 API compatibility in 0.6.0
--------------------------------

Only `KERNEL32.DLL` imports are accepted, by name. The 50 implemented
functions are:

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

(`ReadFile` and `WriteFile` apply to both console and file handles.)

**Semantics and limits:**

- Paths resolve against the process's own cwd through VFS v2
  (case-insensitive, `/` separators). Cwd and environment changes made by a
  PE stay inside that process; the parent's cwd and environment are
  unaffected.
- `CreateFileA/W` supports read/write access and the five dispositions;
  share mode, security, flags and template parameters are ignored. Opening a
  directory as a file fails with `ERROR_ACCESS_DENIED` (no directory
  handles). `CreateDirectoryA` creates one level; existing gives
  `ERROR_ALREADY_EXISTS`. `DeleteFileA` deletes files only.
- `SetFilePointer` uses a signed 32-bit distance when `lpDistanceToMoveHigh`
  is NULL and a 64-bit low/high value otherwise; negative results fail with
  `ERROR_NEGATIVE_SEEK`. `ReadFile` returns 0 bytes at EOF; `WriteFile` past
  EOF zero-fills the gap and fails with `ERROR_DISK_FULL` beyond the 16 MiB
  ramfs volume.
- For Terminal-launched children, stdin is a channel whose parent end is
  closed immediately, so reads return 0 (EOF); stdout/stderr are channels
  drained by the parent until the child exits. On the default console
  binding, `ReadFile(stdin)`/`ReadConsoleA` wait for a character from the
  kernel keyboard queue. Console mode flags are stored per process but
  input remains line-oriented on the default console; output modes do not
  change the byte stream. `SetConsoleTextAttribute` only updates the
  per-process attribute (no SGR encoding), and
  `GetConsoleScreenBufferInfo` is a static 80x25 view (cursor 0,0).
- `GetCommandLineA`/`W` (at `0x70001000`/`0x70001800`, 2 KiB each),
  `GetModuleFileNameA` (ignores `hModule`, full ramfs path),
  `GetStartupInfoA/W` (zeroed 104-byte struct with `cb = 104`) and the
  environment/cwd getters follow the Win32 buffer/truncation conventions
  implemented in `kernel/src/syscall.rs`. The `A` variants carry UTF-8 bytes here;
  `W` variants carry UTF-16.
- `GetSystemTime` and `GetLocalTime` both return the CMOS RTC wall clock (no
  timezone/DST); `QueryPerformanceCounter` is the raw TSC;
  `GetTickCount*` comes from PIT uptime; `Sleep` halts until PIT uptime
  advances and can be terminated by a parent's `SYS_KILL`.
- **Not implemented:** DLL loading; any DLL other than `KERNEL32.DLL`;
  ordinal imports; `MoveFile*`, `CopyFile*`, `RemoveDirectory*`,
  `GetFullPathName*`, `GetTempPath*`, `Get/SetFileTime`,
  `GetFileInformationByHandle`, `FlushFileBuffers`, `SetEndOfFile`,
  `GetFileType`, `DeleteFileW`/`GetFileAttributesW`/`FindFirstFileW`/
  `FindNextFileW`/`CreateDirectoryW`, `ReadConsoleW`,
  `ReadConsoleInput*`, `GetEnvironmentStrings*`, `ExpandEnvironmentStrings*`,
  `CreateProcess*`, threads, synchronization, TLS, SEH, the registry,
  `user32`/GUI, networking/Winsock and CRT (`ucrtbase`/MSVCRT) imports.


Zeybros Desktop, Terminal and shell in 0.6.0
--------------------------------------------

**Zeybros Desktop 0.1.0** is a ring-3 process (`/bin/zeybros-desktop`, pid
3). It maps the shared XRGB8888 backbuffer with `display_map`, draws
through `zeybros-gfx`'s `Surface`/`Canvas`, presents damaged rectangles
with `display_present`, polls `input_read` non-blocking and sleeps about
8 ms with `SYS_SLEEP` when idle. It shows a wallpaper with the
"Zeybros 0.1.0 / Xdos kernel | ring 3" watermark, a 4-column desktop icon
grid, a 32-pixel panel with the "Zeybros" start button, taskbar buttons
and an RTC wall clock, a 9-item start menu (Terminal, Files, Notepad,
Calculator, About, then a GAMES header with Snake, Pong, Tic-Tac-Toe and
2048), draggable windows with minimize/maximize/restore/close buttons
(double-clicking a title bar toggles maximize), and a software cursor. One
window per app is kept; launching an open app restores and focuses it.

- **Terminal:** the window is backed by `zeybros-shell::Session`. It opens
  with `Zeybros Terminal 0.1.0 (build 108 (aef5a4c))` and the `~> ` prompt,
  supports line editing (arrows, Home/End/Delete), history (Up/Down),
  Ctrl+L/C/U, `exit` to close the window, and PageUp/PageDown or mouse-wheel
  scrollback. Commands run synchronously: the Terminal waits for a child
  program to exit and prints its captured output.
- **Built-in commands:** `help`, `ver`/`version`/`about`, `echo`, `pwd`,
  `cd`, `ls`/`dir`, `cat`/`type`, `mkdir`/`md`, `rmdir`/`rd`,
  `rm`/`del`/`erase`, `touch`, `mv`/`move`/`rename`/`ren`, `write FILE
  TEXT...`, `date`, `time`, `uptime`, `sleep MS`, `clear`/`cls` and
  `exit`/`quit`. `ver` prints `Zeybros 0.1.0 - build 108 (aef5a4c)` and
  `Xdos kernel, x86_64, ring-3 userland`.
- **Programs:** any other command is resolved in the session's cwd and
  `/bin` (with `.exe` appended when it has no extension) and launched as a
  ring-3 child with piped stdio; non-zero exit statuses are shown as
  `[exit N]`.
- **Other apps:** **Files** browses ramfs folders and previews/creates
  files (including `hello.exe`, 2,560 bytes; the folder hint reads
  `Folder - press Enter to open`); **Notepad** edits and saves
  `/home/admin/notes.txt` or new files; **Calculator** supports mouse and
  keyboard input; **About** shows Zeybros version, build number, RTC clock,
  display, input, boot and app/game information. **Snake**
  (arrows/WASD), **Pong** (mouse paddle; click or keys to serve),
  **Tic-Tac-Toe** (click a cell or press 1-9, `R` restarts, minimax CPU)
  and **2048** (arrows/WASD, `R` or New Game) are the four games.
- **Filesystem:** ramfs is hierarchical (case-insensitive paths, folders,
  attributes, RTC timestamps, 16 MiB volume stats, label `XDOS`), seeded
  with `/home/admin` (`Documents/welcome.txt`, `readme.txt`, `notes.txt`,
  `hello.exe`), `/etc/motd`, `/tmp`, `/bin`, legacy root
  `readme.txt`/`motd.txt`, and the two initrd programs in `/bin`. It resets
  on reboot.

**Limits of this shell and desktop:** the shell has no pipes,
redirections, wildcards, environment variables, batch scripts, command
chaining or Tab completion; `write FILE TEXT` replaces the file with one
line. The Terminal runs one program at a time, prints output only after
the child exits, closes child stdin and has no Ctrl+C cancellation. The
desktop has no window resizing beyond minimize/maximize/restore, no
clipboard or text selection, and no live redraw while a Terminal child is
running. The compositor is software-only with no hardware acceleration or
vsync. The desktop hosts one window per app.


Problems in older releases
--------------------------

- **v0.5.0 still linked the desktop, apps, shell and GUI toolkit into the
  kernel.** They lived in `kernel/src/{gui,apps,cmd,console.rs,shell.rs,font.rs}`
  behind the default `compat` profile; the only GUI-less boot was the
  `minimal` profile, and the desktop never drew through the shared
  backbuffer. Its Terminal was a cmd.exe-style in-kernel shell whose jobs
  ran on kernel worker tasks, and Win32 console output was routed through
  global kernel sinks rather than the process handle table. Fixed in
  v0.6.0: those kernel modules and both profiles are deleted, Zeybros
  Desktop and all apps run in ring 3, the ABI gained clock/file/sleep
  calls, key releases reach userland, and Win32 console I/O follows each
  process's handles. See the problem/fix list in [`RELEASE.md`](RELEASE.md).
- **v0.1.0 was FAILED: unbootable in VirtualBox.** It also had no visible
  bootloader branding, logo, or desktop. Its Multiboot2 header requested a
  0x0 framebuffer, so GRUB picked a firmware-default mode while the kernel
  assumed a 1280x800 32 bpp surface; the only graphics were a title bar,
  framebuffer console and cursor. **Do not use v0.1.0.**
- **v0.2.0 fixed the boot/desktop problems but was slow under emulation.**
  Circle drawing tested every pixel in a bounding square and window shadows
  painted the whole window-sized rectangle before the opaque frame covered
  almost all of it. The version strings and theme still said 0.2.0. Fixed
  in v0.2.1.
- **v0.2.1 had no `.exe` support and its ring-3 path was not viable.** No
  PE loader or Win64 API bridge existed; address spaces shared the low L3
  and lacked `PAGE_USER` on key entries; the user stack overlapped the
  1 GiB supervisor huge-page identity map; TSS RSP0 was zero; the
  GDT/SYSRET selectors and `syscall_entry.S` marshalling were wrong;
  `sys_exit` halted the kernel; the scheduler could not retire a user task
  or restore the kernel CR3. Testing also exposed a boot handoff race in
  `scheduler::start`. Fixed in v0.3.0.
- **v0.3.1 still had a 1 GiB physical-memory ceiling, non-preemptive user
  tasks, a shared privilege stack and kernel-fatal ring-3 faults.** Fixed
  in v0.3.2: 64 GiB direct map/frame allocator, per-task kernel stacks,
  preemptible user tasks, ring-3 fault isolation, address-space teardown,
  `write_cr3` ordering, sparse/relocatable PE loader, 8 imports, heap and
  `VirtualAlloc`, COM1 boot diagnostics and VirtualBox verification.
- **v0.3.2 had only a minimal line-oriented shell and flat ramfs.** The
  Terminal was a plain dark text panel with no scrollback, selection,
  clipboard, history, completion or wheel; each command blocked the Terminal
  until it finished; there was no env/cwd, quoting, pipeline, redirection,
  wildcard, batch language, external command resolution or interactive
  `.exe` streaming; the filesystem was a flat list without folders,
  attributes or timestamps; the mouse had no wheel and windows could not be
  dragged or maximized; and the panel clock was uptime-only. All of these
  were added in v0.4.0 and then replaced by the ring-3 Zeybros versions in
  v0.6.0. See the problem/fix list in [`RELEASE.md`](RELEASE.md).
- **v0.4.0 PE programs could only write to stdout, allocate memory and
  exit.** They could not read stdin, use console modes/attributes, inspect
  their command line/environment/cwd/module path, or use Win32 file,
  directory, wildcard-search, last-error or time APIs; PE launches passed no
  arguments and an empty stdin buffer. Fixed in v0.4.1 with 50
  `KERNEL32.DLL` imports, per-process Win32 state, live blocking Terminal
  stdin and six new fixtures. See [`RELEASE.md`](RELEASE.md).


Release status
--------------

- **v0.6.0 (current)** - Zeybros Desktop in ring 3: the kernel's GUI, apps,
  cmd layer, shell, console mirror and GUI font are deleted along with the
  `compat`/`minimal` profiles; `kernel_main` spawns only
  `/bin/zeybros-smoke` and `/bin/zeybros-desktop`. New `zeybros-runtime`,
  `zeybros-gfx`, `zeybros-shell`, `zeybros-apps` and `zeybros-desktop`
  crates provide the ring-3 compositor (9 apps/games) and Terminal shell.
  Native ABI additions: `SYS_CLOCK`, `SYS_OPEN_FLAGS`, file writes,
  `SYS_STAT`, `SYS_READDIR`, `SYS_MKDIR`, `SYS_UNLINK`, `SYS_RMDIR`,
  `SYS_RENAME`, `SYS_SLEEP`; key releases; handle-table-based Win32
  console I/O; embedded git build number/hash; 207-check smoke self-test;
  228,118-byte initrd with two programs. Download `xdos-v0.6.0.iso` from
  the [v0.6.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.6.0).
- **v0.5.0 (superseded by v0.6.0)** - Zeybros ring-3 ABI and boot initrd
  release: workspace split (`kernel/` = Xdos, `zeybros/abi` =
  `zeybros-abi`, `zeybros/smoke` = ring-3 self-test), per-process handle
  tables, native `spawn`/`wait`/`kill` for ELF64 and PE32+, 64 KiB
  full-duplex channels, `mmap`/`mprotect`/`munmap`, shared XRGB8888 display
  backbuffer with clipped damage presentation, input event queue,
  `XINITRD1` initrd via Multiboot2 `module2`, 103-check `zeybros-smoke`,
  kernel-root L4 snapshot fix for ring-3 spawn double faults, FPU context
  switching, and `compat` (default) vs `minimal` kernel profiles. See the
  [v0.5.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.5.0).
- **v0.4.1 (superseded by v0.6.0)** - Win32 console and file APIs for
  PE32+ programs: 50 `KERNEL32.DLL` imports, per-process Win32 state, PE
  arguments, `CreateFileA/W`/`ReadFile`/`WriteFile`/`SetFilePointer`/
  `GetFileSize`/`CloseHandle`, attributes/delete/mkdir, wildcard search,
  last error, tick counts, QPC, `Sleep`, system/local time. See the
  [v0.4.1 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.4.1).
- **v0.4.0 (superseded by v0.6.0)** - Terminal, cmd.exe-style shell and
  in-memory filesystem release: dark Terminal with
  scrollback/selection/paste, history/Tab/wheel/resize and async jobs; cmd
  parser, pipelines/chains/redirection, wildcards, env/cwd/errorlevel,
  `set`/`set /a`/`set /p`, built-ins and batch language; hierarchical VFS
  v2 with attributes, RTC timestamps and Files/Notepad upgrades;
  draggable/maximizable windows and IntelliMouse wheel. See the
  [v0.4.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.4.0).
- **v0.3.2 (superseded by v0.6.0)** - memory, preemption and PE loader
  patch: 64 GiB direct map/allocator, per-task kernel stacks, preemptible
  ring-3 tasks, fault isolation, address-space teardown, sparse relocatable
  PE32+ loader with 8 `KERNEL32.DLL` imports, heap/`VirtualAlloc`, COM1 boot
  diagnostics and VirtualBox verification. See the
  [v0.3.2 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.2).
- **v0.3.1 (superseded by v0.6.0)** - positioning and branding patch:
  removed hobby-kernel/hobby-OS framing, refreshed 0.3.1 version strings,
  theme and docs; carried v0.3.0's PE32+ loader, Win64 thunks, `hello.exe`
  and ring-3/scheduler/syscall fixes.
- **v0.3.0 (superseded by v0.6.0)** - initial PE32+ `.exe` loader,
  Win64 API thunks, demo `hello.exe`, shell `run <file.exe>`, ring-3/
  syscall/scheduler fixes and 0.3.0 branding.
- **v0.2.1 (superseded by v0.6.0)** - span-based circle rendering and
  visible-strip-only window/menu shadows; 0.2.1 branding.
- **v0.2.0 (superseded by v0.6.0)** - GRUB theme, boot splash, graphical
  desktop, apps and games, 16/24/32 bpp framebuffer support for BIOS VBE
  and UEFI GOP, improved input.
- **v0.1.0 (FAILED - unbootable in VirtualBox)** - superseded and marked as
  failed; see the
  [v0.1.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.1.0)
  and [`RELEASE.md`](RELEASE.md) for full history, checksums and matrices.

There are several guides for kernel developers and users in the
Documentation/ directory:

* [`Documentation/admin-guide/README.md`](Documentation/admin-guide/README.md)
  - overview, building, booting and verification
* [`Documentation/admin-guide/architecture.md`](Documentation/admin-guide/architecture.md)
  - boot sequence, subsystems, Zeybros layer, rendering, Terminal/shell/VFS,
    PE loader, memory layout and known limitations
* [`Documentation/process/changes.md`](Documentation/process/changes.md)
  - toolchain and environment requirements
* [`RELEASE.md`](RELEASE.md) - release history, ISO checksums and test matrix

Please read `Documentation/admin-guide/README.md` first.


What is in 0.6.0
----------------

- **Layered stack:** Xdos 0.6.0 (`kernel/`) is the only kernel; Zeybros
  0.1.0 (`zeybros/`) is the OS/userland layer. `zeybros-abi` owns syscall
  numbers, errno values and `#[repr(C)]` types; `zeybros-smoke` is a
  207-check ring-3 self-test; `zeybros-runtime`, `zeybros-gfx`,
  `zeybros-shell` and `zeybros-apps` back the ring-3 desktop binary.
- **Lean kernel:** no in-kernel GUI toolkit, boot splash, compositor,
  apps, games, Terminal, shell, console mirror or GUI font; no counter
  tasks, no text-mode fallback shell. `kernel_main` spawns two initrd
  programs and hands off to the scheduler. The `compat`/`minimal` profiles
  and `-Minimal` switch are removed; `test-fixtures` is the only feature.
- **Native ABI:** per-process handles; `open`/`open_flags`/`read`/`write`/
  `close`, `stat`, `readdir`, `mkdir`, `unlink`, `rmdir`, `rename`;
  `spawn`/`wait`/`kill`/`exit`/`yield`/`getpid`; `clock`/`sleep`;
  `mmap`/`mprotect`/`munmap`; 64 KiB-per-direction channels;
  `display_info`/`display_map`/`display_present`; `input_read` with key
  release events.
- **Boot initrd:** `build/zeybros.initrd` is 228,118 bytes with two files,
  `/bin/zeybros-smoke` and `/bin/zeybros-desktop`. Boot logs
  `initrd: 2 files (222 KiB) mounted`, the two spawn lines and
  `2 tasks spawned, handing off to scheduler`.
- **Zeybros Desktop 0.1.0:** ring-3 compositor with wallpaper, 4-column
  icon grid, Zeybros start menu (5 apps + GAMES with 4 games), taskbar
  buttons, RTC clock, draggable/minimizable/maximizable/closable windows,
  software cursor, and Terminal, Files, Notepad, Calculator, About, Snake,
  Pong, Tic-Tac-Toe and 2048.
- **Zeybros Terminal 0.1.0:** interactive ring-3 terminal backed by
  `zeybros-shell`, with line editing, history, Ctrl+L/C/U and scrollback;
  runs ELF and PE32+ programs as ring-3 children with channel-backed stdio.
- **Build identity:** kernel `build.rs` and `zeybros/runtime/src/build.rs`
  embed the real `git rev-list --count HEAD` and
  `git rev-parse --short=7 HEAD` (`ZEYBROS_BUILD_COUNT`/`ZEYBROS_BUILD_HASH`
  or `XDOS_*` override). The boot banner logs
  `[xdos] Xdos 0.6.0 - build 108 (aef5a4c)`, Terminal and `ver` show
  `build 108 (aef5a4c)`, and About shows the same build number and hash.
- **Carried forward:** 50 `KERNEL32.DLL` imports, the sparse relocatable
  PE32+ loader, 64 GiB direct map and frame allocator, preemptible ring-3
  processes with FPU state and fault isolation (exit code 139),
  per-process handle tables, 64 KiB channels, `mmap`/`mprotect`/`munmap`,
  hierarchical ramfs with RTC timestamps, 16/24/32 bpp framebuffer
  support on BIOS VBE and UEFI GOP, `hello.exe`, `-TestFixtures` dev
  fixture builds, and the GRUB theme regenerated for 0.6.0.
- **Limits:** `mmap` is anonymous-only (`MAP_SHARED` anonymous mappings
  use private backing); the kernel heap is fixed at 2 MiB; ramfs is
  in-memory only (16 MiB) and resets on reboot; child stdin is closed and
  there is no Ctrl+C cancellation; the shell lacks pipes, redirection,
  wildcards, environment variables, batch scripts and Tab completion; the
  desktop has one window per app, no resizing beyond minimize/maximize, no
  clipboard/text selection and no live redraw while a Terminal child runs;
  it is not Wine, so real Windows applications do not run.


What was in 0.5.0
-----------------

- **Kernel foundation for Zeybros:** workspace split into `kernel/` (Xdos),
  `zeybros/abi` (`zeybros-abi`) and `zeybros/smoke` (`zeybros-smoke`); the
  kernel gained `compat` (default) and `minimal` profiles, and linked only
  `zeybros-abi`.
- **Native ABI:** per-process handles, `spawn`/`wait`/`kill` for ELF64 and
  PE32+ images, 64 KiB full-duplex channels, `mmap`/`mprotect`/`munmap`,
  shared XRGB8888 backbuffer with clipped damage presentation, and a
  256-entry input event queue.
- **Boot initrd:** Multiboot2 `module2` loading of an `XINITRD1` archive
  mounted into ramfs before boot tasks; release initrd was 24,182 bytes
  with `/bin/zeybros-smoke` (103 checks).
- **Kernel fixes:** kernel-root L4 snapshot and shared task-stack L3 slot
  fixing ring-3 spawn double faults, FPU state save/restore across
  switches and blocking, blocked task states (`WaitReason::Child`/
  `Channel`/`Input`), shared-frame reference counting, bounds-checked
  two-pass W^X ELF loader and `PROT_NONE` support.
- **Still in-kernel:** the `compat` desktop, apps, games, Terminal,
  cmd.exe-style shell, framebuffer console mirror, boot splash and counter
  tasks, all removed in 0.6.0.


Building and running
--------------------

In order to build Xdos and its bootable ISO, use `make` on Linux, or
`.\build-windows.ps1 all` on Windows. Both build the `xdos` package from
`kernel/`, build `zeybros-smoke` and `zeybros-desktop` as ring-3 ELFs, pack
them into `build/zeybros.initrd`, and stage `distro/grub.cfg` plus
`distro/theme/` into the ISO. To build only the ISO on Linux then boot it
in QEMU right away:

    make            # build Xdos + Zeybros userland and the bootable ISO
    make run        # QEMU window + serial in your terminal

On Windows:

    .\build-windows.ps1 all      # build + ISO + headless QEMU boot
    .\build-windows.ps1 iso      # release build -> build\xdos.iso (no fixtures)
    .\build-windows.ps1 run      # boot the existing ISO and show serial log

Add `-TestFixtures` to `build-windows.ps1 iso` (or `--features
test-fixtures` to Cargo) only for a development ISO that embeds the
regression `.exe` fixtures. Release ISOs must be built **without** that
switch; there is no `-Minimal` switch or kernel profile switch any more.

To boot a downloaded release ISO:

    qemu-system-x86_64 -cdrom xdos-v0.6.0.iso -m 256M

For a larger-memory run (the frame allocator reports about 2 GiB usable):

    qemu-system-x86_64 -cdrom xdos-v0.6.0.iso -m 2G

For UEFI testing, attach OVMF pflash images to a q35 machine:

    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.6.0.iso -net none

VirtualBox can boot the same ISO. Use a fresh 64-bit VM (`Other_64`) with
PAE and long mode enabled, 1024 MB RAM, 42 MB VRAM, VBoxVGA graphics and
the default PS/2 mouse; attach the ISO as an optical drive and optionally
send COM1 to a file. This configuration was verified with VirtualBox 7.2.14
for v0.4.1 but was not re-run for v0.6.0 (see [`RELEASE.md`](RELEASE.md)
for exact commands). `XDOS-BOOT-ERROR: code 2` on COM1 means long mode is
disabled in the VM.

The published release ISO embeds its build stamp, so the committed asset
was built from code commit `aef5a4c` (build 108); the `v0.6.0` tag adds
only release documentation and refreshed screenshots. Rebuilding from the
tag produces a different stamp (build 109 or later) and a different ISO
digest.

Asset regeneration and helper tools (Python 3 standard library only;
generated files are committed):

    python3 tools/gen-grub-theme.py     # GRUB theme + 0.6.0 background
    python3 tools/make-demo-exe.py      # assets/exe/hello.exe
    python3 tools/make-test-exes.py     # dev fixtures: 11 .exe test programs
    python3 tools/make-initrd.py        # build/zeybros.initrd (XINITRD1)

Prebuilt bootable ISOs are published on the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

Please read the `Documentation/process/changes.md` file, as it contains the
requirements for building and running Xdos, and information about the
problems which may result from toolchain differences.


Verification status
-------------------

Verified for **v0.6.0** with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`
from the release tree:

- **Release build (`build-windows.ps1 iso`, no `-TestFixtures`)** produces
  a 28,887,040-byte ISO with SHA-256
  `59328fefd321d60b0093c4f42e5210c0cdedc879753909856f8ac99c4c98fcab`;
  the build log reports `commit aef5a4c, count 108`, and the initrd is
  228,118 bytes (2 files, `/bin/zeybros-smoke` and
  `/bin/zeybros-desktop`). `build/xdos.bin` contains `Xdos 0.6.0`,
  `Welcome to Xdos 0.6.0`, `hello.exe`, `zeybros-smoke` and
  `zeybros-desktop`, and contains no `0.5.0` string and none of the eleven
  fixture `.exe` names. `distro/grub.cfg` says
  `Xdos OS 0.6.0  -  Graphical Desktop` and the GRUB theme background was
  regenerated with Version 0.6.0 (confirmed by a QEMU screendump).
- **QEMU BIOS (i440FX, VGA VBE), 256M, release ISO**: boots through GRUB to
  `[xdos] Xdos 0.6.0 - build 108 (aef5a4c)`, VFS 7 files, initrd 2 files
  (222 KiB), framebuffer 1024x768 @ 0xfd000000 pitch 3072 bpp 24, display
  backbuffer 3072 KiB, `zeybros-smoke spawned as pid 2`,
  `zeybros-desktop spawned as pid 3`, `2 tasks spawned, handing off to
  scheduler`, desktop reports display 1024x768 stride 1024 with the build
  stamp, the smoke PE child prints its hello line and exits 0, the
  deliberate `--fault` child is logged as a ring-3 page fault and the suite
  continues to `[zeybros-smoke] PASS checks=207 passed=207 failed=0`; no
  panic or double fault. Screendumps show the Zeybros 0.1.0 desktop.
- **QEMU BIOS, 2G, release ISO**: `frame allocator: 2096636 KiB usable,
  4016 KiB in use`, VFS 7 files, initrd 2 files (222 KiB), framebuffer
  1024x768 @ 0xfd000000, both processes spawned, smoke
  `PASS checks=207 passed=207 failed=0`.
- **QEMU UEFI (q35 + OVMF), 256M, release ISO**: GOP framebuffer
  1024x768 @ 0x80000000 pitch 3072 bpp 24, `frame allocator: 255756 KiB
  usable, 4020 KiB in use`, 5 PCI devices, initrd 2 files (222 KiB), both
  processes spawned, desktop renders (screendump confirms the Zeybros 0.1.0
  desktop) and smoke `PASS checks=207 passed=207 failed=0`.
- **Interactive QEMU BIOS run (release ISO, monitor-driven PS/2 mouse and
  keyboard):** clicking the Terminal icon opens the Terminal; `ver` prints
  `Zeybros 0.1.0 - build 108 (aef5a4c)` and
  `Xdos kernel, x86_64, ring-3 userland`; `hello.exe` prints
  `Hello from a PE32+ Windows executable running on Xdos!` inside the
  Terminal; `ls` lists `Documents`, `hello.exe`, `notes.txt` and
  `readme.txt` with `1 dir(s), 3 file(s)`. The start menu opens with the 5
  apps and GAMES section. About reports `Version 0.1.0` and build 108, the
  Files app previews `Documents` with the corrected hint, 2048 opens and
  responds to arrow keys without overlapping text, and Tic-Tac-Toe opens
  from its desktop icon in a separate run. Screenshots are in
  `assets/screenshots/`.
- **Development fixtures build (`iso -TestFixtures`)**: built and booted
  during the release cycle (initrd 2 files, smoke `PASS checks=207
  passed=207 failed=0`); the fixture `.exe` programs themselves were not
  re-driven interactively and this dev image is not the published asset.
- **Not tested for v0.6.0:** VirtualBox, the `Makefile` Linux build path,
  and interactive runs of Snake, Pong, Notepad or Calculator (their code
  builds and ships in the desktop, but only Tic-Tac-Toe, 2048, Files,
  About and Terminal were opened in QEMU).

The **v0.6.0** release ISO checksum matches the published GitHub asset
digest recorded in [`RELEASE.md`](RELEASE.md), which also has the full
v0.6.0 problem/fix list, native ABI table and verification matrix. The
**v0.5.0** ISO was the ring-3 ABI and initrd release, **v0.4.1** the Win32
console/file APIs release, **v0.4.0** the Terminal/shell/VFS release,
**v0.3.2** the 64 GiB memory/preemption/PE loader release, **v0.3.1** the
positioning/branding patch, **v0.3.0** the first PE32+ `.exe` loader,
**v0.2.1** the earlier fixed patch, **v0.2.0** the first fixed release;
**v0.1.0** is marked failed (unbootable in VirtualBox). Checksums and
verification matrices for all releases are kept in `RELEASE.md`.
