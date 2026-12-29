Xdos
====

Xdos is an independent, from-scratch x86_64 operating system written in
`no_std` Rust, with hand-written GAS assembly for boot, syscall and
context-switch paths. GRUB loads it as a Multiboot2 image; the boot stub
enters 64-bit long mode and hands control to Rust, which owns everything
from there: memory management, interrupts, preemptive scheduling, drivers,
a linear-framebuffer console, a graphical desktop, ring-3 user mode with
fault isolation, and a PE32+ `.exe` loader. It has zero crates.io
dependencies and no external bootloader crate.

Xdos is developed as a real operating system, not a hobby kernel or toy
demo. Every release is versioned and built into a bootable ISO from a
tagged commit, release builds are verified under QEMU BIOS, QEMU UEFI and
VirtualBox firmware, and every change is documented with explicit
problem/fix notes and a SHA-256 checksum. The remaining limits listed below
are tracked engineering work, not design goals.

Release **0.4.1** is the current release. It gives PE32+ `.exe` programs real
Win32 console and file APIs: stdin/stdout/console modes and text attributes,
command line, environment variables, current directory and module path,
`CreateFileA/W`/`ReadFile`/`WriteFile`/`SetFilePointer`/`GetFileSize`/
`CloseHandle`, `GetFileAttributesA`/`DeleteFileA`/`CreateDirectoryA`,
`FindFirstFileA`/`FindNextFileA`/`FindClose`, `GetLastError`/`SetLastError`
and tick/QPC/`Sleep`/wall-clock APIs - 50 `KERNEL32.DLL` imports in total.
`.exe` files are launched with arguments and live blocking Terminal stdin.
It carries everything from 0.4.0 and 0.3.2, including the Windows 10/11 dark
`cmd.exe`-style Terminal and shell, hierarchical in-memory VFS with RTC,
draggable/maximizable windows, IntelliMouse wheel, the 64 GiB direct map and
frame allocator, preemptible ring-3 tasks with per-task kernel stacks, fault
isolation, the sparse/relocatable PE32+ loader with heap/`VirtualAlloc`,
COM1 boot diagnostics, and the demo `hello.exe`.

![Xdos desktop](assets/screenshots/desktop.png)

More screenshots: [GRUB boot menu](assets/screenshots/grub-menu.png),
[start menu](assets/screenshots/start-menu.png),
[apps and games](assets/screenshots/apps.png),
[About Xdos](assets/screenshots/about.png),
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
| `kernel/` | **Xdos kernel** - the only kernel in the tree (`xdos` package) |
| `kernel/boot/` | Multiboot2 entry, long-mode start, context switch, syscall and usermode entry assembly, linker script |
| `kernel/src/` | kernel sources, plus the GUI, apps and shell while the desktop is still linked in-kernel |
| `zeybros/` | **Zeybros** - the userland OS built on Xdos |
| `zeybros/abi/` | `zeybros-abi`: syscall numbers and shared ABI types used by both sides |
| `distro/` | GRUB config (`grub.cfg`) and theme (`theme/`) packed into the ISO |
| `assets/` | bitmap font, demo `.exe` and fixtures, screenshots |
| `tools/` | GRUB theme generator, demo and fixture `.exe` builders |
| `Documentation/` | admin guide, architecture and process documents |

`zeybros/abi` is the first Zeybros crate; `kernel/src/syscall.rs` re-exports
its syscall numbers. Runtime, desktop shell and apps move into `zeybros/`
in later milestones.


Running `.exe` files in 0.4.1
----------------------------

Xdos 0.4.1 can load and run small-to-medium freestanding **PE32+ (x86_64
Windows console)** executables from ramfs, including images that need
sparse layout or base relocations and programs that use the Win32 console
and file APIs listed below. In the desktop Terminal:

```
Xdos [Version 0.4.1]
(c) Xdos Project. All rights reserved.

Type help for a list of commands, apps or games to list programs.

admin@xdos:~$ hello.exe
Hello from a PE32+ Windows executable running on Xdos!
admin@xdos:~$ echo err=%errorlevel%
err=0
```

`hello.exe` is committed at `assets/exe/hello.exe` (2,560 bytes), built by
`python tools/make-demo-exe.py`, embedded in ramfs at `/home/admin/hello.exe`
(and `/hello.exe` for legacy paths), and visible in the Files app. It uses
the normal Windows x64 image base `0x140000000`, imports only
`GetStdHandle`, `WriteFile` and `ExitProcess` from `KERNEL32.DLL`, prints its
message, and exits with code 0. Both `hello.exe` and `run hello.exe` stream
the program's output live while the desktop stays responsive; Ctrl+C cancels
a running program with exit code 130.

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
- **Command line and process state:** `run_pe` builds
  `"<absolute module path>" <args...>` into a per-process command-line page
  at `0x70001000`, and seeds a per-process Win32 state block from the shell
  (cwd, environment snapshot, text attribute, last error, console modes,
  file handles and find handles). `GetCommandLineA/W`, `GetStartupInfoA/W`,
  `GetCurrentProcessId`, `GetCurrentThreadId`, `GetModuleFileNameA`,
  `Get/SetEnvironmentVariableA/W`, `Get/SetCurrentDirectoryA/W` read or
  update that state.
- **Console I/O:** `WriteConsoleA/W` (UTF-16 decoded for `W`), `ReadConsoleA`
  and `ReadFile` on stdin (live Terminal stdin blocks line-by-line with
  interrupts enabled; redirected/pipe stdin returns buffered bytes then EOF),
  `GetConsoleMode`/`SetConsoleMode` (mode values stored per process),
  `GetConsoleScreenBufferInfo` (80x25 window, attribute) and
  `SetConsoleTextAttribute` (ANSI SGR colors on a live Terminal; raw bytes
  when captured).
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
  `GetTickCount64`, `QueryPerformanceCounter` (RDTSC), `Sleep`
  (interruptible halt loop) and `GetSystemTime`/`GetLocalTime` (16-byte
  `SYSTEMTIME` from the CMOS RTC).
- **Heap and virtual memory (from 0.3.2):** `GetProcessHeap`, `HeapAlloc`,
  `HeapFree` over a 768 MiB per-process heap arena at
  `0x90000000`-`0xC0000000` (lazy page mapping, `HEAP_ZERO_MEMORY`, first-fit
  reuse with coalescing free blocks), and `VirtualAlloc`/`VirtualFree` with
  reserve/commit/decommit/release, `PAGE_*` protections, a 1 GiB reserve and
  128 MiB commit limit per call, and NULL-base search starting at
  `0x200000000000`. Explicit `VirtualAlloc` ranges may not overlap existing
  mappings, reservations or the process heap.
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
`kernel/src/vfs/ramfs.rs`); the shell reports missing files, unsupported DLLs,
imports, subsystems, machine types, bad relocations and malformed headers in
the Terminal.


Win32 API compatibility in 0.4.1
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
  PE stay inside that process and do not change the shell's cwd or env.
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
- Live stdin reads return one line per `ReadFile`/`ReadConsoleA` call after
  Enter; Ctrl+C cancels the PE with exit code 130. Console mode flags are
  stored per process but input remains line-buffered; output modes do not
  change the byte stream. `SetConsoleTextAttribute` only emits SGR on a live
  Terminal (reset on exit) and `GetConsoleScreenBufferInfo` is a static
  80x25 view (cursor 0,0).
- `GetCommandLineA`/`W` (at `0x70001000`/`0x70001800`, 2 KiB each),
  `GetModuleFileNameA` (ignores `hModule`, full ramfs path),
  `GetStartupInfoA/W` (zeroed 104-byte struct with `cb = 104`) and the
  environment/cwd getters follow the Win32 buffer/truncation conventions
  implemented in `kernel/src/syscall.rs`. The `A` variants carry UTF-8 bytes here;
  `W` variants carry UTF-16.
- `GetSystemTime` and `GetLocalTime` both return the CMOS RTC wall clock (no
  timezone/DST); `QueryPerformanceCounter` is the raw TSC;
  `GetTickCount*` comes from PIT uptime; `Sleep` waits in `hlt` and is
  interruptible by Ctrl+C.
- **Not implemented:** DLL loading; any DLL other than `KERNEL32.DLL`;
  ordinal imports; `MoveFile*`, `CopyFile*`, `RemoveDirectory*`,
  `GetFullPathName*`, `GetTempPath*`, `Get/SetFileTime`,
  `GetFileInformationByHandle`, `FlushFileBuffers`, `SetEndOfFile`,
  `GetFileType`, `DeleteFileW`/`GetFileAttributesW`/`FindFirstFileW`/
  `FindNextFileW`/`CreateDirectoryW`, `ReadConsoleW`,
  `ReadConsoleInput*`, `GetEnvironmentStrings*`, `ExpandEnvironmentStrings*`,
  `CreateProcess*`, threads, synchronization, TLS, SEH, the registry,
  `user32`/GUI, networking/Winsock and CRT (`ucrtbase`/MSVCRT) imports.


The 0.4.1 Terminal and shell
----------------------------

Open **Terminal** from the desktop icon, the Xdos start menu or the taskbar.
It looks and behaves like a modern Windows `cmd.exe` console: black/near-black
background, light CP437 text, block cursor, scrollback, mouse selection and
copy/paste, window title, and a Linux/macOS-style home-relative prompt
(`admin@xdos:~$ `, `admin@xdos:~/Documents$ `).

- **Editing and navigation** - line editor with Home/End/Delete/Insert,
  Ctrl+A/E/K/U/W, Up/Down history, Tab completion for built-ins, apps,
  folders and `PATH` executables, Shift+Insert and Ctrl+V paste, mouse drag
  selection, wheel and PageUp/PageDown scrolling, scrollbar dragging and
  window resizing.
- **Asynchronous jobs** - every submitted command runs on a kernel worker
  task, so the desktop and Terminal keep painting while a command or `.exe`
  runs. Output streams live (512 KiB cap), Ctrl+C cancels with exit code
  130, and `exit` closes the Terminal window.
- **Shell language** - quotes, `^` escapes, `%VAR%` expansion (dynamic `CD`,
  `DATE`, `TIME`, `RANDOM`, `ERRORLEVEL`, `PROMPT`), `|`, `&`, `&&`, `||`,
  `>`, `>>`, `<`, `2>`, `2>>`, `2>&1`, wildcards, case-insensitive command
  lookup in built-ins -> cwd -> `PATH` -> `.exe`/`.bat`/`.cmd`.
- **Built-ins and aliases** - `help`, `cls`, `ver`, `echo`, `cd`, `dir`,
  `type`, `copy`, `move`, `ren`, `del`, `mkdir`, `rmdir`, `attrib`, `tree`,
  `find`, `sort`, `more`, `where`, `title`, `color`, `prompt`, `pause`,
  `exit`, `start`, `date`, `time`, `vol`, `whoami`, `hostname`,
  `systeminfo`, `tasklist`, `cmd`, `set`, `set /a` (with compound
  assignments), `set /p`, plus Xdos commands/aliases `ls`, `cat`, `run`,
  `apps`, `games`, `mem`, `sysinfo`, `uname`, `uptime`, `ticks`, `logo`
  and bare app names.
- **Batch files** - `@echo off`, `%0`-`%9`, `%*`, `%~f/d/p/n/x`
  modifiers, `if [not] exist|defined|errorlevel|a==b` with `/i` and
  `else (...)`, basic `for` and `for /d` / `for /f`, `goto :label`,
  `call :label` and `call file.bat`, `shift`, `setlocal`/`endlocal`,
  `pause`, `exit /b` and `%ERRORLEVEL%`.
- **Filesystem** - in-memory hierarchical ramfs seeded with `/home/admin`
  (`Documents/welcome.txt`, `readme.txt`, `notes.txt`, `hello.exe`),
  `/etc/motd`, `/tmp`, `/bin`, and legacy `/readme.txt`/`/motd.txt`.
  Windows-style case-insensitive paths, attributes (`R`/`H`/`S`/`A`),
  creation/modification times from the CMOS RTC, 16 MiB volume statistics
  and label `XDOS` (serial `5844-4F53`). It resets on reboot; persistent
  storage is future work.


Problems in older releases
--------------------------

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
  are fixed in v0.4.0. See the problem/fix list in [`RELEASE.md`](RELEASE.md).
- **v0.4.0 PE programs could only write to stdout, allocate memory and
  exit.** They could not read stdin, use console modes/attributes, inspect
  their command line/environment/cwd/module path, or use Win32 file,
  directory, wildcard-search, last-error or time APIs; PE launches passed no
  arguments and an empty stdin buffer. Fixed in v0.4.1 with 50
  `KERNEL32.DLL` imports, per-process Win32 state, live blocking Terminal
  stdin and six new fixtures. See [`RELEASE.md`](RELEASE.md).


Release status
--------------

- **v0.4.1 (current)** - Win32 console and file APIs for PE32+ programs:
  `WriteConsoleA/W`, `ReadConsoleA`, stdin `ReadFile`, console modes and
  text attributes with ANSI color on the live Terminal; command line
  (`GetCommandLineA/W`), startup info, process/thread IDs, environment and
  cwd; `CreateFileA/W`, `ReadFile`/`WriteFile`, `SetFilePointer`,
  `GetFileSize`, `CloseHandle`, `GetFileAttributesA`, `DeleteFileA`,
  `CreateDirectoryA`; `FindFirstFileA`/`FindNextFileA`/`FindClose`; last
  error, tick counts, QPC, `Sleep`, system/local time; 50 `KERNEL32.DLL`
  imports with six-argument thunks, PE arguments and live blocking stdin;
  0.4.1 branding/screenshots. Download `xdos-v0.4.1.iso` from the
  [v0.4.1 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.4.1).
- **v0.4.0 (previous feature release)** - Terminal, `cmd.exe` shell and
  in-memory filesystem release: Windows-style dark Terminal with
  scrollback/selection/paste, history/Tab/wheel/resize and async jobs; cmd
  parser, pipelines/chains/redirection, wildcards, env/cwd/errorlevel,
  `set`/`set /a`/`set /p`, built-ins and batch language; hierarchical VFS v2
  with attributes, RTC timestamps and Files/Notepad upgrades;
  draggable/maximizable windows and IntelliMouse wheel. Superseded by
  v0.4.1; see the
  [v0.4.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.4.0).
- **v0.3.2 (previous feature release)** - memory, preemption and PE loader
  patch: 64 GiB direct map/allocator, per-task kernel stacks, preemptible
  ring-3 tasks, fault isolation, address-space teardown, sparse relocatable
  PE32+ loader with 8 `KERNEL32.DLL` imports, heap/`VirtualAlloc`, COM1 boot
  diagnostics and VirtualBox verification. Superseded by v0.4.1; see the
  [v0.3.2 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.2).
- **v0.3.1 (previous feature release)** - positioning and branding patch:
  removed hobby-kernel/hobby-OS framing, refreshed 0.3.1 version strings,
  theme and docs; carried v0.3.0's PE32+ loader, Win64 thunks, `hello.exe`
  and ring-3/scheduler/syscall fixes. Superseded by v0.4.1.
- **v0.3.0 (previous feature release)** - initial PE32+ `.exe` loader,
  Win64 API thunks, demo `hello.exe`, shell `run <file.exe>`, ring-3/
  syscall/scheduler fixes and 0.3.0 branding. Superseded by v0.4.1.
- **v0.2.1 (previous fixed patch)** - span-based circle rendering and
  visible-strip-only window/menu shadows; 0.2.1 branding. Superseded by
  v0.4.1.
- **v0.2.0 (previous fixed release)** - GRUB theme, boot splash, graphical
  desktop, apps and games, 16/24/32 bpp framebuffer support for BIOS VBE
  and UEFI GOP, improved input. Superseded by v0.4.1.
- **v0.1.0 (FAILED - unbootable in VirtualBox)** - superseded and marked as
  failed; see the
  [v0.1.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.1.0)
  and [`RELEASE.md`](RELEASE.md) for full history, checksums and matrices.

There are several guides for kernel developers and users in the
Documentation/ directory:

* [`Documentation/admin-guide/README.md`](Documentation/admin-guide/README.md)
  - overview, building, booting and verification
* [`Documentation/admin-guide/architecture.md`](Documentation/admin-guide/architecture.md)
  - boot sequence, subsystems, rendering, Terminal/shell/VFS, PE loader,
    memory layout and known limitations
* [`Documentation/process/changes.md`](Documentation/process/changes.md)
  - toolchain and environment requirements
* [`RELEASE.md`](RELEASE.md) - release history, ISO checksums and test matrix

Please read `Documentation/admin-guide/README.md` first.


What is in 0.4.1
----------------

- **Win32 console APIs** - `WriteConsoleA/W` (UTF-16 decoded for `W`),
  `ReadConsoleA`, stdin `ReadFile`, `GetConsoleMode`/`SetConsoleMode`,
  `GetConsoleScreenBufferInfo` and `SetConsoleTextAttribute` (ANSI SGR
  colors on a live Terminal, reset on exit, raw bytes when captured).
- **PE startup, environment and paths** - arguments passed to `.exe` files,
  `GetCommandLineA/W` at `0x70001000`/`0x70001800`, `GetStartupInfoA/W`,
  `GetCurrentProcessId`/`GetCurrentThreadId`, `GetModuleFileNameA`,
  `Get/SetEnvironmentVariableA/W`, `Get/SetCurrentDirectoryA/W`.
- **Win32 file APIs over ramfs** - `CreateFileA/W` (five dispositions,
  read/write access), `ReadFile`/`WriteFile` on file handles,
  `SetFilePointer`, `GetFileSize`, `CloseHandle`, `GetFileAttributesA`,
  `DeleteFileA`, `CreateDirectoryA`, and
  `FindFirstFileA`/`FindNextFileA`/`FindClose` with `WIN32_FIND_DATAA`
  (reads/writes persist in ramfs until reboot).
- **Errors and clock** - `GetLastError`/`SetLastError`,
  `GetTickCount`/`GetTickCount64`, `QueryPerformanceCounter`, `Sleep`,
  `GetSystemTime`/`GetLocalTime`.
- **Live Terminal stdin** - blocking, line-buffered input for PE programs
  with Ctrl+C cancellation (exit code 130); redirected/pipe stdin and
  captured output continue to work.
- **50 `KERNEL32.DLL` imports** - syscalls `0x100`-`0x131`, up-to-six-argument
  Win64 thunks (`STUB_STRIDE = 48`); release kernels embed only `hello.exe`.
- **Carries v0.4.0** - Terminal (Windows 10/11 dark style, CP437 grid,
  1000-line scrollback, selection/clipboard, history, Tab completion, wheel,
  async jobs), cmd.exe-style shell (`kernel/src/cmd/`: quoting, escapes, `%VAR%`,
  pipelines/chains/redirection, wildcards, env/cwd/errorlevel, `set`/`set
  /a`/`set /p`, batch language, built-ins/aliases), hierarchical VFS v2 with
  attributes, RTC timestamps and Files/Notepad upgrades, draggable/
  maximizable windows, IntelliMouse wheel. `ver` reports
  `Xdos [Version 0.4.1]`.
- **Carries v0.3.2** - 64 GiB direct map and frame allocator, per-task
  kernel stacks and preemptible ring-3 tasks, ring-3 fault isolation (exit
  code 139), address-space/process/kernel-stack teardown with no frame
  leak, sparse PE32+ loader up to 1 GiB image / 128 MiB mapped and base
  relocations, 1 MiB user stack, 768 MiB process heap and
  `VirtualAlloc`/`VirtualFree`, COM1 `XDOS-BOOT-ERROR` diagnostics, branded
  GRUB2 theme (now 0.4.1), graphical boot splash, desktop compositor, apps
  and games, 16/24/32 bpp framebuffer support and text-mode fallback.
- **Feature-gated regression fixtures** - `tools/make-test-exes.py` builds
  `reloc.exe`, `bigbss.exe`, `memapi.exe`, `crash.exe`, `spin.exe`,
  `console.exe`, `stdin.exe`, `envcwd.exe`, `fileapi.exe`, `find.exe` and
  `clock.exe`; embedded only with `build-windows.ps1 -TestFixtures` / Cargo
  feature `test-fixtures`, never in release ISOs.


Building and running
--------------------

In order to build Xdos and its bootable ISO, use `make` on Linux, or
`.\build-windows.ps1 all` on Windows. Both build the `xdos` package from
`kernel/` and stage `distro/grub.cfg` plus `distro/theme/` into the ISO. To
build only the ISO on Linux then boot it in QEMU right away:

    make            # build Xdos and the bootable ISO
    make run        # QEMU window + serial in your terminal

On Windows:

    .\build-windows.ps1 all      # build + ISO + headless QEMU boot
    .\build-windows.ps1 iso      # release build -> build\xdos.iso (no fixtures)
    .\build-windows.ps1 run      # boot the existing ISO and show serial log

Add `-TestFixtures` to `build-windows.ps1 iso` (or `--features test-fixtures`
to Cargo) only for a development ISO that embeds the regression `.exe`
fixtures. Release ISOs must be built **without** that switch.

To boot a downloaded release ISO:

    qemu-system-x86_64 -cdrom xdos-v0.4.1.iso -m 256M

For a larger-memory run (`mem` reports about 2 GiB usable):

    qemu-system-x86_64 -cdrom xdos-v0.4.1.iso -m 2G

For UEFI testing, attach OVMF pflash images to a q35 machine:

    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.4.1.iso -net none

VirtualBox can boot the same ISO. Use a fresh 64-bit VM (`Other_64`) with
PAE and long mode enabled, 1024 MB RAM, 42 MB VRAM, VBoxVGA graphics and
the default PS/2 mouse; attach the ISO as an optical drive and optionally
send COM1 to a file. This configuration was verified with VirtualBox 7.2.14
(see [`RELEASE.md`](RELEASE.md) for exact commands). `XDOS-BOOT-ERROR: code
2` on COM1 means long mode is disabled in the VM.

Optional asset regeneration (Python 3 standard library only; generated
files are committed):

    python3 tools/gen-grub-theme.py     # GRUB theme + 0.4.1 background
    python3 tools/make-demo-exe.py      # assets/exe/hello.exe
    python3 tools/make-test-exes.py     # dev fixtures: 11 .exe test programs

Prebuilt bootable ISOs are published on the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

Please read the `Documentation/process/changes.md` file, as it contains the
requirements for building and running Xdos, and information about the
problems which may result from toolchain differences.


Verification status
-------------------

Verified for **v0.4.1** with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`:

- The kernel library builds warning-free, links with `kernel/boot/linker.ld`, and
  produces a bootable 33,751,040-byte ISO with `grub-mkrescue` (release build
  without `-TestFixtures`). The release kernel contains no fixture names
  (`console.exe`, `stdin.exe`, `envcwd.exe`, `fileapi.exe`, `find.exe`,
  `clock.exe`, `reloc.exe`, `bigbss.exe`, `memapi.exe`, `crash.exe`,
  `spin.exe` all absent from `build/xdos.bin`; `hello.exe` present,
  `Xdos [Version 0.4.1]` present, `0.4.0` absent).
- **QEMU BIOS (i440FX + VGA VBE), 256M, release ISO**: theme menu with 0.4.1
  label/tagline/background at 1024x768; kernel boots with `framebuffer
  1024x768 @ 0xfd000000 pitch 3072 bpp 24`, `frame allocator: 261628 KiB
  usable, 4152 KiB in use`, `kernel heap: 2048 KiB mapped`, VFS 7 files and
  `PS/2 mouse enabled (polled, IntelliMouse wheel: yes)`. Desktop (0.4.1
  watermark), start menu (0.4.1 header), Terminal (`Xdos [Version 0.4.1]`,
  `ver` -> `Xdos [Version 0.4.1]`, `dir /b` -> Documents/hello.exe/
  notes.txt/readme.txt, `hello.exe` -> hello line and exit code 0, `mem` ->
  `261628 KiB usable, 6292 KiB in use (255336 KiB free)`, `heap: 2048 KiB
  mapped`), Files/Notepad/Calculator stack, About (Version 0.4.1, `x86_64 |
  Rust no_std`, `6292 KiB in use / 261628 KiB usable, 2048 KiB kernel
  heap`), Tic-Tac-Toe and 2048 captured as screenshots; clean serial log
  with scheduler ticks and no fault or panic.
- **QEMU BIOS, 2G, release ISO**: allocator reports `2096636 KiB usable,
  4152 KiB in use`; kernel heap 2048 KiB, VFS 7 files, framebuffer
  0xfd000000 24 bpp, desktop compositor, mouse wheel yes; `hello.exe` exits
  0 and Terminal `mem` reports `2090344 KiB free`; clean serial log.
- **QEMU UEFI (q35 + OVMF), 256M, release ISO**: GOP framebuffer
  `1024x768 @ 0x80000000 pitch 3072 bpp 24`, allocator `255756 KiB usable,
  4156 KiB in use`, 5 PCI devices, mouse wheel yes; desktop 0.4.1 and UEFI
  Terminal runs captured as screenshots (`uefi-desktop.png` is the refreshed
  UEFI desktop screenshot). Terminal `hello.exe` printed the hello line and COM1 logged `Hello from a
  PE32+ Windows executable running on Xdos!` and `[xdos] user process exited
  with code 0`; clean serial log.
- **VirtualBox 7.2.14 r174565, BIOS, 1024 MB RAM / 42 MB VRAM, VBoxVGA,
  release ISO**: framebuffer `1024x768 @ 0xe0000000 pitch 4096 bpp 32`,
  allocator `1048124 KiB usable, 4152 KiB in use`, kernel heap 2048 KiB,
  VFS 7 files (12/26/2026), 7 PCI devices, mouse wheel yes; desktop 0.4.1
  (screenshot verified) with clean self-test/scheduler ticks and no panic.
  Interactive Terminal runs were not driven inside VirtualBox.
- **Fixture build (QEMU BIOS 256M, `-TestFixtures`, dev ISO, 18 VFS files,
  4196 KiB in use)**: all six new fixtures passed and the five older
  fixtures were re-run. `console.exe` (`console-ok`, `w41-a`, `wide-ok`,
  `attr-green` in ANSI green, `console-ok`); `envcwd.exe` (`cmda`/`cmdw`,
  `envA:hello-env`, `envW:wide-env`, `cwdA:/home/admin`,
  `mod:/home/admin/envcwd.exe`, `envcwd-ok`); `fileapi.exe`
  (`file:hXllo-v041`, `fileapi-ok`; shell `type f41.txt` -> `hXllo-v041`,
  `type f41w.txt`, `type v41dir/inner.txt` -> `inner`); `find.exe`
  (`f41.txt`, `f41w.txt`, `notes.txt`, `readme.txt`, `readme.txt`,
  `welcome.txt`, `Documents`, `find-ok`); `clock.exe` (`clock-ok`);
  `stdin.exe < notes.txt` (`stdin-a:`/`stdin-b:` with redirected text, exit
  0); live Terminal `stdin.exe` with typed lines `alpha`/`beta` echoed and
  printed as `stdin-a:alpha`/`stdin-b:beta` (exit 0); another live run with
  `part` + Ctrl+C returned to the prompt and `echo %errorlevel%` printed
  `130`. Regressions: `hello.exe`, `reloc.exe`, `bigbss.exe`, `memapi.exe`
  exit 0; `crash.exe` logs the ring-3 fault and the shell continues;
  `spin.exe` prints `spin-start` ... `spin-done` and exits 0.
- The v0.3.0 `scheduler::start` interrupt-masking handoff fix remains in
  place; v0.4.1 BIOS 256M, BIOS 2G, UEFI and VirtualBox boots all reached
  the scheduler cleanly.

The **v0.4.1** release ISO checksum matches the published GitHub asset
digest recorded in [`RELEASE.md`](RELEASE.md), which also has the full
v0.4.1 problem/fix list, the 50-API compatibility table and the verification
matrix. The **v0.4.0** ISO was the Terminal/shell/VFS release; the
**v0.3.2** ISO was the 64 GiB memory/preemption/PE loader release; the
**v0.3.1** ISO was the positioning/branding patch; the **v0.3.0** ISO added
the first PE32+ `.exe` loader and ring-3 fixes; the **v0.2.1** ISO was the
earlier fixed patch; the **v0.2.0** ISO was the first fixed release; the
**v0.1.0** ISO is marked failed (unbootable in VirtualBox). Checksums and
failure notes for all releases are kept in `RELEASE.md`.
