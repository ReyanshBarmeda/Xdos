# Xdos release history

| Release | Date | Status | ISO | SHA-256 |
|---|---|---|---|---|
| **v0.3.1** | 2026-12-19 | **Current release** | `xdos-v0.3.1.iso` (21,716,992 bytes) | `6729fc03dae0b3d3528c0b67c99a2d00ade291cf924ba2118d44df14265965f1` |
| v0.3.0 | 2026-12-19 | Previous feature release (superseded by v0.3.1) | `xdos-v0.3.0.iso` (21,716,992 bytes) | `587180d2c0a6dff6a9db5a8ae962236e3d3347b7bc3da18e539de21973279629` |
| v0.2.1 | 2026-12-19 | Previous fixed patch (superseded by v0.3.1) | `xdos-v0.2.1.iso` (21,284,864 bytes) | `6a3505c6b8628a42f3e3a50e30707fc932e508630551c9b28fbb6c09897dec5a` |
| v0.2.0 | 2026-12-19 | Previous fixed release (superseded by v0.3.1) | `xdos-v0.2.0.iso` (21,293,056 bytes) | `2fb6d66471f74511d2e38c40899f8cf1cedecd0b28ccbb5ab116fc6b9b327133` |
| v0.1.0 | 2026-12-17 | **FAILED - unbootable in VirtualBox, do not use** | `xdos-v0.1.0.iso` (12,068,864 bytes) | `a618a9815d2ca9426e744fecae23b729bc3e33e53baec81dbbc5153243e4492d` |

GitHub releases: <https://github.com/ReyanshBarmeda/Xdos/releases>

Release rule: after every patch, cut a new release with its own version,
release notes, ISO checksum, and explicit problem/fix description.


## v0.3.1 - Positioning and Branding Patch (current release)

**Status:** current release. Positioning and branding patch on top of
v0.3.0; supersedes v0.3.0, v0.2.1, v0.2.0 and the failed v0.1.0. Xdos is
an independent x86_64 operating system project, not a hobby kernel.

**Download:** [xdos-v0.3.1.iso](https://github.com/ReyanshBarmeda/Xdos/releases/download/v0.3.1/xdos-v0.3.1.iso)
(release page: <https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.1>)

```
Size:   21,716,992 bytes
SHA256: 6729fc03dae0b3d3528c0b67c99a2d00ade291cf924ba2118d44df14265965f1
```

Built from tag `v0.3.1` on `main` with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`.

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


## v0.3.0 - PE32+ `.exe` Support (previous feature release, superseded by v0.3.1)

**Status:** previous feature release, superseded by v0.3.1. Kept for
history; v0.3.1 contains everything here plus the removal of all
"hobby kernel"/"hobby OS" framing and refreshed 0.3.1 branding.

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


## v0.2.1 - Rendering Performance Patch (superseded by v0.3.1)

**Status:** previous fixed patch release, superseded by v0.3.1. Kept for
history; v0.3.0 added PE `.exe` support and v0.3.1 adds the independent-OS
positioning and 0.3.1 branding.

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


## v0.2.0 - Graphical Desktop (superseded by v0.3.1)

**Status:** previous fixed release, superseded by v0.3.1. Kept for history.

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

**Status: FAILED - DO NOT USE. Superseded by v0.3.1.**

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

Use [v0.3.1](#v031---positioning-and-branding-patch-current-release) instead.
