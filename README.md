Xdos
====

Xdos is an independent, from-scratch x86_64 operating system written in
`no_std` Rust, with hand-written GAS assembly for boot, syscall and
context-switch paths. GRUB loads it as a Multiboot2 image; the boot stub
enters 64-bit long mode and hands control to Rust, which owns everything
from there: memory management, interrupts, preemptive scheduling, drivers,
a linear-framebuffer console, a graphical desktop, ring-3 user mode, and a
PE32+ `.exe` loader. It has zero crates.io dependencies and no external
bootloader crate.

Xdos is developed as a real operating system, not a hobby kernel or toy
demo. Every release is versioned and built into a bootable ISO from a
tagged commit, release builds are verified under QEMU BIOS and UEFI
firmware, and every change is documented with explicit problem/fix notes
and a SHA-256 checksum. The remaining limits listed below are tracked
engineering work, not design goals.

Release **0.3.1** is the current release. It is a positioning and branding
patch on top of 0.3.0: Xdos is no longer described as a hobby OS or hobby
kernel anywhere in the product, documentation, or project metadata. It
keeps the branded GRUB2 boot menu, boot splash, desktop, apps and games,
the minimal **PE32+ `.exe` loader** with shell `run <file.exe>` support,
and the demo `hello.exe`.

![Xdos desktop](assets/screenshots/desktop.png)

More screenshots: [GRUB boot menu](assets/screenshots/grub-menu.png),
[start menu](assets/screenshots/start-menu.png),
[apps and games](assets/screenshots/apps.png),
[About Xdos](assets/screenshots/about.png),
[Terminal running `hello.exe`](assets/screenshots/terminal.png),
[Tic-Tac-Toe](assets/screenshots/tictactoe.png),
[2048](assets/screenshots/games-2048.png),
[UEFI desktop](assets/screenshots/uefi-desktop.png).


Running `.exe` files in 0.3.1
----------------------------

Xdos 0.3.1 can load and run small freestanding **PE32+ (x86_64 Windows
console)** executables from ramfs. In the desktop Terminal:

```
xdos> run hello.exe
PE32+ hello.exe: image 0x140000000 (16 KiB), entry 0x140001000, 3 import(s), pid 2
process exited with code 0
--- program output ---
Hello from a PE32+ Windows executable running on Xdos!
```

`hello.exe` is committed at `assets/exe/hello.exe` (2,560 bytes), built by
`python tools/make-demo-exe.py`, embedded in ramfs at `/hello.exe`, and
visible in the Files app. It uses the normal Windows x64 image base
`0x140000000`, imports only `GetStdHandle`, `WriteFile` and `ExitProcess`
from `KERNEL32.DLL`, prints its message, and exits with code 0.

**What the loader supports:** PE32+/AMD64 console images up to 32 MiB,
linked at their preferred image base at or above 4 GiB (no base relocations
are applied), importing only `KERNEL32.DLL` functions `GetStdHandle`,
`WriteFile` and `ExitProcess` by name (no ordinals). A user thunk page at
`0x70000000` turns those Win64 calls into Xdos syscalls, and the process
runs in ring 3 on its own page tables with a 64 KiB stack below 2 GiB.
See `Documentation/admin-guide/architecture.md` for the loader and
user-mode details.

**What does NOT run:** This is not Wine and not a Win32/NT compatibility
layer. **Chrome, VS Code, CS 1.6 and other real Windows applications do not
run** - they need a full DLL loader, thousands of Win32/NT APIs, threading,
virtual memory management, a GUI toolkit, networking, sound, persistent
storage and more RAM than Xdos's 1 GiB ceiling. For basic file management,
use the built-in **Files** app (it lists and previews ramfs files,
including `hello.exe`). There is no disk/USB driver yet, so arbitrary
`.exe` files can only be supplied through ramfs/initrd integration.

To test other `.exe` files, they must be placed in ramfs (currently the
kernel embeds them via `include_bytes!` or you add a file to
`src/vfs/ramfs.rs`); the shell reports missing files, unsupported DLLs,
imports, subsystems, machine types and malformed headers in the Terminal.


Problems in older releases
---------------------------

- **v0.1.0 was FAILED: unbootable in VirtualBox.** It also had no visible
  bootloader branding, logo, or desktop. Its Multiboot2 header requested a
  0x0 framebuffer, so GRUB picked a firmware-default mode while the kernel
  assumed a 1280x800 32 bpp surface; the only graphics were a title bar,
  framebuffer console and cursor. **Do not use v0.1.0.**
- **v0.2.0 fixed the boot/desktop problems but still had slow redraws under
  emulation.** Circle drawing tested every pixel in a bounding square and
  window shadows painted the whole window-sized rectangle before the opaque
  frame covered almost all of it. The version strings and theme still said
  0.2.0. Fixed in v0.2.1.
- **v0.2.1 had no `.exe` support and its ring-3 path was not viable.** No
  PE loader or Win64 API bridge existed; address spaces shared the low L3
  and lacked `PAGE_USER` on key entries; the user stack overlapped the
  1 GiB supervisor huge-page identity map; TSS RSP0 was zero; the
  GDT/SYSRET selectors and `syscall_entry.S` marshalling were wrong;
  `sys_exit` halted the kernel; and the scheduler could not retire a user
  task or restore the kernel CR3. Testing also exposed a boot handoff race
  in `scheduler::start`. All of these are fixed in v0.3.0. See the
  problem/fix list in [`RELEASE.md`](RELEASE.md).
- **v0.3.0 still called itself a hobby kernel.** The About window said
  "A hobby OS built from scratch...", ramfs `/readme.txt` called Xdos a
  "small x86_64 hobby operating system", `architecture.md` called a
  soundness shortcut the "usual hobby-kernel shortcut", and the GitHub
  repository description and topics used "hobby kernel"/"hobby-os".
  Fixed in v0.3.1: all of those were rewritten, and the project metadata,
  version strings, GRUB theme, About window, ramfs text, docs and
  screenshots were refreshed for 0.3.1.


Release status
--------------

- **v0.3.1 (current)** - positioning and branding patch: removed all
  hobby-kernel/hobby-OS framing from the About window, ramfs `readme.txt`/
  `motd.txt`, documentation and GitHub repository metadata; refreshed
  0.3.1 version strings, regenerated GRUB theme and updated screenshots.
  Carries every v0.3.0 feature (PE32+ `.exe` loader, Win64 API thunk page
  and console syscalls `GetStdHandle`/`WriteFile`/`ExitProcess`, demo
  `hello.exe`, shell `run <file.exe>`, ring-3/scheduler/syscall fixes).
  Download `xdos-v0.3.1.iso` from the
  [v0.3.1 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.1).
- **v0.3.0 (previous feature release)** - PE32+ `.exe` loader, Win64 API
  thunks, demo `hello.exe`, shell `run <file.exe>`, ring-3/syscall/scheduler
  fixes, 0.3.0 branding. Superseded by v0.3.1; see the
  [v0.3.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.0).
- **v0.2.1 (previous fixed patch)** - span-based circle rendering and
  visible-strip-only window/menu shadows; 0.2.1 branding. Superseded by
  v0.3.1; see the
  [v0.2.1 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.2.1).
- **v0.2.0 (previous fixed release)** - introduced the GRUB theme, boot
  splash, graphical desktop, apps and games, 16/24/32 bpp framebuffer
  support for BIOS VBE and UEFI GOP, and improved input. Superseded by
  v0.3.1; see the
  [v0.2.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.2.0).
- **v0.1.0 (FAILED - unbootable in VirtualBox)** - superseded and marked as
  failed; see the
  [v0.1.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.1.0)
  and [`RELEASE.md`](RELEASE.md) for the full history, checksums and
  verification matrix.

There are several guides for kernel developers and users in the
Documentation/ directory:

* [`Documentation/admin-guide/README.md`](Documentation/admin-guide/README.md)
  - overview, building, booting and verification
* [`Documentation/admin-guide/architecture.md`](Documentation/admin-guide/architecture.md)
  - boot sequence, subsystems, rendering, PE loader, memory layout and
    known limitations
* [`Documentation/process/changes.md`](Documentation/process/changes.md)
  - toolchain and environment requirements
* [`RELEASE.md`](RELEASE.md) - release history, ISO checksums and test matrix

Please read `Documentation/admin-guide/README.md` first.


What is in 0.3.1
----------------

- **Independent-OS positioning** - About Xdos now reads "An independent
  x86_64 operating system with zero crates.io dependencies.", ramfs
  `/readme.txt` introduces Xdos as "an independent x86_64 operating system
  written from scratch in Rust (no_std)", and no product, documentation or
  repository text calls Xdos a hobby kernel/OS.
- **PE32+ `.exe` loader** - validates DOS/PE/PE32+ AMD64 console images,
  maps headers, sections and zero-filled pages at the preferred image base
  (>= 4 GiB), sets NX on non-executable pages, builds a 64 KiB user stack
  below 2 GiB, and patches the IAT through a user-mode API thunk page.
- **Win64 API shim** - `GetStdHandle`, `WriteFile` and `ExitProcess`
  thunks map Win64 argument registers to Xdos `syscall`s (`0x100`-`0x102`);
  console output is routed to COM1 and captured for the Terminal after the
  process exits.
- **Shell `run <file.exe>`** - loads a PE from ramfs, prints image base,
  size, entry, import count and PID, waits (desktop sleeps in `hlt` while
  the user task runs), then reports exit code and program output.
- **Ring-3 user mode foundation** - private per-process L3 page tables with
  `PAGE_USER` intermediate entries, TSS privilege stack (RSP0), correct
  SYSRET/STAR selector layout, fixed syscall register marshalling,
  scheduler CR3 restore, user task exit/switch trampoline and
  page-table-based user buffer validation.
- **Scheduler handoff race fix** - `scheduler::start` masks interrupts
  before publishing `current` until the first task switch; the first task's
  trampoline re-enables interrupts.
- **Branded GRUB2 boot menu** - generated theme with dark blue/cyan Xdos
  logo, framed menu, countdown progress bar, and *Xdos OS 0.3.1 -
  Graphical Desktop* / *Reboot* / *Shut Down* entries, for BIOS/VBE and
  UEFI/GOP GRUB.
- **Graphical boot splash and desktop compositor** - dark logo splash with
  progress bar; wallpaper with logo watermark, desktop icons, top panel
  with Start button, taskbar buttons and uptime clock, start menu,
  draggable/minimizable/closable/focusable windows, software mouse cursor,
  span-based circles and visible-strip-only shadows.
- **Applications** - Terminal (shared shell), Files (browse and preview
  ramfs; shows `hello.exe`), Notepad (edit/save `notes.txt`), Calculator,
  and About Xdos.
- **Games** - Snake (arrows/WASD), Pong (mouse/keyboard), Tic-Tac-Toe
  (mouse or keys 1-9, minimax CPU), and 2048 (arrows/WASD or on-screen
  button).
- **Display support** - 16/24/32 bpp direct-RGB framebuffers with fast
  paths, 1024x768 preferred framebuffer request (colour depth left to the
  firmware), and a VGA text-mode shell fallback if no usable framebuffer is
  present.
- **Shell and VFS** - shared `help`, `apps`, `games`, `run <name>`,
  `run <file.exe>`, `ls`, `cat`, `echo`, `clear`, `sysinfo`, `uname`,
  `whoami`, `uptime`, `ticks`, `mem`, `logo`, and `version` commands;
  ramfs seeded with `readme.txt`, `motd.txt`, `notes.txt` and
  `hello.exe`.
- **Input and hardware** - extended PS/2 scancodes (arrow keys, held-key
  tracking), polled PS/2 mouse, PCI device enumeration, timer, ramfs, IPC,
  syscall entry, and the original preemptive scheduler and boot self-test.


Building and running
--------------------

In order to build Xdos and its bootable ISO, use `make` on Linux, or
`.\build-windows.ps1 all` on Windows. To build only the ISO on Linux then
boot it in QEMU right away:

    make            # build Xdos and the bootable ISO
    make run        # QEMU window + serial in your terminal

On Windows:

    .\build-windows.ps1 all      # build + ISO + headless QEMU boot
    .\build-windows.ps1 iso      # build build\xdos.iso
    .\build-windows.ps1 run      # boot the existing ISO and show serial log

To boot a downloaded release ISO:

    qemu-system-x86_64 -cdrom xdos-v0.3.1.iso -m 256M

For UEFI testing, attach OVMF pflash images to a q35 machine:

    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.3.1.iso -net none

VirtualBox can boot the same ISO (attach it as an optical drive and start
the VM); the image avoids assumptions about a specific VBE layout and
handles 16, 24 and 32 bpp modes. It was not available in the release test
environment, so it is untested there.

Optional asset regeneration (Python 3 standard library only; generated
files are committed):

    python3 tools/gen-grub-theme.py     # GRUB theme + 0.3.1 background
    python3 tools/make-demo-exe.py      # assets/exe/hello.exe

Prebuilt bootable ISOs are published on the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

Please read the `Documentation/process/changes.md` file, as it contains the
requirements for building and running Xdos, and information about the
problems which may result from toolchain differences.
