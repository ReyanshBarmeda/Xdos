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

Release **0.3.2** is the current release. It is a memory, preemption and PE
loader patch on top of 0.3.1: it adds a 64 GiB higher-half direct map and
64 GiB frame allocator, per-task kernel stacks, preemptible ring-3 user
tasks, ring-3 CPU fault isolation, address-space teardown, a sparse and
relocatable PE32+ loader with 8 `KERNEL32.DLL` imports and heap /
`VirtualAlloc` APIs, COM1 boot diagnostics, and verified VirtualBox
support. It keeps everything from 0.3.1/0.3.0, including the branded GRUB2
boot menu, boot splash, desktop, apps and games, and the demo `hello.exe`.

![Xdos desktop](assets/screenshots/desktop.png)

More screenshots: [GRUB boot menu](assets/screenshots/grub-menu.png),
[start menu](assets/screenshots/start-menu.png),
[apps and games](assets/screenshots/apps.png),
[About Xdos](assets/screenshots/about.png),
[Terminal running `hello.exe`](assets/screenshots/terminal.png),
[Tic-Tac-Toe](assets/screenshots/tictactoe.png),
[2048](assets/screenshots/games-2048.png),
[UEFI desktop](assets/screenshots/uefi-desktop.png).


Running `.exe` files in 0.3.2
----------------------------

Xdos 0.3.2 can load and run small-to-medium freestanding **PE32+ (x86_64
Windows console)** executables from ramfs, including images that need
sparse layout or base relocations. In the desktop Terminal:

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

**What the loader supports:**

- PE32+/AMD64 console (CUI) images with `SizeOfImage` up to 1 GiB, up to
  96 sections and at most 128 MiB of mapped bytes. Mapping is sparse:
  headers and section spans are backed, gaps between sections are never
  mapped, and `.bss`/zero-fill tails are eagerly zero-mapped. Non-executable
  pages get NX.
- Base relocations `ABS`, `HIGH`, `LOW`, `HIGHLOW` and `DIR64` (up to
  1,000,000 fixups). The loader uses the preferred image base when it is a
  page-aligned user address (>= 4 GiB) whose image fits and does not collide
  with the stack, API thunk page or process heap; otherwise it relocates to
  `0x140000000`. The shell reports `, relocated from 0x... (N fixups)`.
- `KERNEL32.DLL` imports by name only (no ordinals): `GetStdHandle`,
  `WriteFile`, `ExitProcess`, `GetProcessHeap`, `HeapAlloc`, `HeapFree`,
  `VirtualAlloc` and `VirtualFree`. A user thunk page at `0x70000000` turns
  those Win64 calls into Xdos syscalls `0x100`-`0x107`.
- `HeapAlloc`/`HeapFree` over a 768 MiB per-process heap arena at
  `0x90000000`-`0xC0000000` (lazy page mapping, `HEAP_ZERO_MEMORY`,
  first-fit reuse with coalescing free blocks), and `VirtualAlloc`/
  `VirtualFree` with reserve/commit/decommit/release, `PAGE_*` protections,
  a 1 GiB reserve and 128 MiB commit limit per call, and NULL-base search
  starting at `0x200000000000`. Explicit `VirtualAlloc` ranges may not
  overlap existing mappings, reservations or the process heap.
- A 1 MiB user stack at `0x7FF00000`-`0x80000000`, per-process private page
  tables, timer-preemptible ring-3 execution with per-task kernel stacks,
  and ring-3 fault isolation: a faulting `.exe` is terminated with exit code
  139 while the kernel, desktop and other apps keep running.

See `Documentation/admin-guide/architecture.md` for the loader and user-mode
details.

**What does NOT run:** This is not Wine and not a Win32/NT compatibility
layer. **Chrome, VS Code, CS 1.6 and other real Windows applications do not
run** - they need a full DLL loader, TLS/SEH/threads, thousands of Win32/NT
APIs, a GUI toolkit, networking, sound, persistent storage and far more
subsystems than Xdos has today. For basic file management, use the built-in
**Files** app (it lists and previews ramfs files, including `hello.exe`).
There is no disk/USB driver yet, so arbitrary `.exe` files can only be
supplied through ramfs/initrd integration.

To test other `.exe` files, they must be placed in ramfs (currently the
kernel embeds them via `include_bytes!` or you add a file to
`src/vfs/ramfs.rs`); the shell reports missing files, unsupported DLLs,
imports, subsystems, machine types, bad relocations and malformed headers in
the Terminal.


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
- **v0.3.1 still had a 1 GiB physical-memory ceiling, non-preemptive user
  tasks, a shared privilege stack and kernel-fatal ring-3 faults.** The
  frame allocator stopped at 1 GiB and the framebuffer was mapped into the
  low user half; the timer skipped `TaskKind::User`, so a busy `.exe` could
  not be preempted; all tasks shared one 16 KiB TSS RSP0 stack; `#DE`, `#UD`,
  `#GP`, `#PF` and `#DF` from ring 3 panicked the whole kernel; address
  spaces, kernel stacks and process boxes leaked; `write_cr3` had `nomem`
  so the compiler could reorder memory operations across CR3 switches; the
  PE loader had no relocations, a 32 MiB image / 64 KiB stack limit and only
  3 imports; boot errors went only to invisible VGA text memory; and
  VirtualBox had not been verified. All of these are fixed in v0.3.2. See
  the problem/fix list in [`RELEASE.md`](RELEASE.md).
- **v0.3.0 still called itself a hobby kernel.** The About window said
  "A hobby OS built from scratch...", ramfs `/readme.txt` called Xdos a
  "small x86_64 hobby operating system", `architecture.md` called a
  soundness shortcut the "usual hobby-kernel shortcut", and the GitHub
  repository description and topics used "hobby kernel"/"hobby-os".
  Fixed in v0.3.1: all of those were rewritten, and the 0.3.1 version
  strings, GRUB theme, About window, ramfs text, docs and screenshots were
  refreshed.


Release status
--------------

- **v0.3.2 (current)** - memory, preemption and PE loader patch: 64 GiB
  higher-half direct map and 64 GiB frame allocator; per-task kernel stacks
  and preemptible ring-3 tasks; ring-3 fault isolation (exit code 139);
  address-space/process/kernel-stack teardown with no frame leak; `write_cr3`
  ordering fix; sparse PE mapping up to 1 GiB image / 128 MiB mapped, base
  relocations, relocation to `0x140000000`, 1 MiB user stack, 8 `KERNEL32`
  imports, a 768 MiB process heap and `VirtualAlloc`/`VirtualFree`; COM1
  `XDOS-BOOT-ERROR` diagnostics; VirtualBox verified; feature-gated
  regression fixtures. Download `xdos-v0.3.2.iso` from the
  [v0.3.2 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.2).
- **v0.3.1 (previous feature release)** - positioning and branding patch:
  removed all hobby-kernel/hobby-OS framing from the About window, ramfs
  `readme.txt`/`motd.txt`, documentation and GitHub repository metadata;
  refreshed 0.3.1 version strings, regenerated GRUB theme and updated
  screenshots. Carries every v0.3.0 feature (PE32+ `.exe` loader, Win64
  API thunk page and console syscalls `GetStdHandle`/`WriteFile`/
  `ExitProcess`, demo `hello.exe`, shell `run <file.exe>`, ring-3/scheduler/
  syscall fixes). Superseded by v0.3.2; see the
  [v0.3.1 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.1).
- **v0.3.0 (previous feature release)** - PE32+ `.exe` loader, Win64 API
  thunks, demo `hello.exe`, shell `run <file.exe>`, ring-3/syscall/scheduler
  fixes, 0.3.0 branding. Superseded by v0.3.2; see the
  [v0.3.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.3.0).
- **v0.2.1 (previous fixed patch)** - span-based circle rendering and
  visible-strip-only window/menu shadows; 0.2.1 branding. Superseded by
  v0.3.2; see the
  [v0.2.1 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.2.1).
- **v0.2.0 (previous fixed release)** - introduced the GRUB theme, boot
  splash, graphical desktop, apps and games, 16/24/32 bpp framebuffer
  support for BIOS VBE and UEFI GOP, and improved input. Superseded by
  v0.3.2; see the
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


What is in 0.3.2
----------------

- **64 GiB direct map and frame allocator** - `boot/boot.S` builds a
  higher-half physical map at `0xFFFF_8000_0000_0000` with 2 MiB
  non-executable huge pages; page tables, frames and the framebuffer are
  accessed through it (`memory::phys_to_virt`), the bitmap allocator covers
  up to 64 GiB and the low 1 GiB supervisor identity map is kept for boot
  only. QEMU `-m 2G` reports 2,096,636 KiB usable.
- **Per-task kernel stacks and preemptible user mode** - every task owns a
  16 KiB kernel stack (plus guard page) used for TSS RSP0 and syscall
  entry; the scheduler updates `kernel_stack_top` and CR3 on every switch,
  and ring-3 tasks take part in the 100 Hz round-robin preemption.
- **Ring-3 fault isolation** - `#DE`, `#UD`, `#GP`, `#PF` and `#DF` from
  user mode terminate only the faulting process (exit code 139, COM1 fault
  line with PID, task name and RIP); the shell and desktop continue.
- **Address-space teardown** - `AddressSpace` owns and frees its L4,
  private L3, intermediate tables and user data frames; exited tasks are
  queued and reaped after switching away from their CR3 and kernel stack.
  Repeated runs keep `mem` in-use constant.
- **PE32+ `.exe` loader** - sparse mapping up to 1 GiB `SizeOfImage`
  (128 MiB mapped-byte cap, 96 sections), eager zero-filled `.bss`, NX on
  non-executable pages, base relocations (ABS/HIGH/LOW/HIGHLOW/DIR64, up to
  1,000,000 fixups), relocation to `0x140000000` when the preferred base is
  unusable, and a 1 MiB user stack at `0x7FF00000`-`0x80000000`.
- **Win32 memory and console APIs** - 8 `KERNEL32.DLL` functions imported
  by name: `GetStdHandle`, `WriteFile`, `ExitProcess`, `GetProcessHeap`,
  `HeapAlloc`, `HeapFree`, `VirtualAlloc`, `VirtualFree` (syscalls
  `0x100`-`0x107`); 768 MiB process heap with coalescing free list and
  `VirtualAlloc` reserve/commit/decommit/release.
- **Boot diagnostics** - `boot/boot.S` prints `XDOS-BOOT-ERROR: code ...`
  descriptions on COM1 when long-mode prerequisites fail, including the
  VirtualBox PAE/long-mode hint.
- **VirtualBox verified** - booted the release ISO to the 0.3.2 desktop in
  VirtualBox 7.2.14 (BIOS, 1024x768x32, VBoxVGA, 512 MB RAM) with a clean
  serial log.
- **Regression fixtures, feature-gated** - `tools/make-test-exes.py` builds
  `reloc.exe`, `bigbss.exe`, `memapi.exe`, `crash.exe` and `spin.exe`; they
  are embedded only by `build-windows.ps1 -TestFixtures` / Cargo feature
  `test-fixtures`, never in release ISOs.
- **Branded GRUB2 boot menu** - generated theme with dark blue/cyan Xdos
  logo, framed menu, countdown progress bar, and *Xdos OS 0.3.2 -
  Graphical Desktop* / *Reboot* / *Shut Down* entries, for BIOS/VBE and
  UEFI/GOP GRUB.
- **Graphical boot splash and desktop compositor** - dark logo splash with
  progress bar; wallpaper with logo watermark, desktop icons, top panel
  with Start button, taskbar buttons and uptime clock, start menu,
  draggable/minimizable/closable/focusable windows, software mouse cursor,
  span-based circles and visible-strip-only shadows.
- **Applications and games** - Terminal (shared shell), Files (browse and
  preview ramfs; shows `hello.exe`), Notepad (edit/save `notes.txt`),
  Calculator, About Xdos, Snake, Pong, Tic-Tac-Toe (minimax CPU) and 2048.
- **Display support** - 16/24/32 bpp direct-RGB framebuffers with fast
  paths, 1024x768 preferred framebuffer request (colour depth left to the
  firmware), and a VGA text-mode shell fallback if no usable framebuffer is
  present.
- **Shell and VFS** - shared `help`, `apps`, `games`, `run <name>`,
  `run <file.exe>`, `ls`, `cat`, `echo`, `clear`, `sysinfo`, `uname`,
  `whoami`, `uptime`, `ticks`, `mem`, `logo`, and `version` commands;
  ramfs seeded with `readme.txt`, `motd.txt`, `notes.txt` and
  `hello.exe`.
- **Carries 0.3.1/0.3.0** - independent-OS positioning and 0.3.2 branding,
  private per-process page tables, correct SYSRET/STAR layout and syscall
  register marshalling, TSS privilege stacks, scheduler CR3 restore, the
  scheduler handoff race fix, and page-table-based user buffer validation.


Building and running
--------------------

In order to build Xdos and its bootable ISO, use `make` on Linux, or
`.\build-windows.ps1 all` on Windows. To build only the ISO on Linux then
boot it in QEMU right away:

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

    qemu-system-x86_64 -cdrom xdos-v0.3.2.iso -m 256M

For a larger-memory run (`mem` reports about 2 GiB usable):

    qemu-system-x86_64 -cdrom xdos-v0.3.2.iso -m 2G

For UEFI testing, attach OVMF pflash images to a q35 machine:

    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.3.2.iso -net none

VirtualBox can boot the same ISO. Use a 64-bit VM with PAE and long mode
enabled, 512 MB RAM, 16 MB VRAM, VBoxVGA graphics and the default PS/2
mouse; attach the ISO as an optical drive and optionally send COM1 to a
file. This configuration was verified with VirtualBox 7.2.14 (see
[`RELEASE.md`](RELEASE.md) for the exact commands). `XDOS-BOOT-ERROR: code 2`
on COM1 means long mode is disabled in the VM.

Optional asset regeneration (Python 3 standard library only; generated
files are committed):

    python3 tools/gen-grub-theme.py     # GRUB theme + 0.3.2 background
    python3 tools/make-demo-exe.py      # assets/exe/hello.exe
    python3 tools/make-test-exes.py     # dev fixtures: reloc/bigbss/memapi/crash/spin .exe

Prebuilt bootable ISOs are published on the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

Please read the `Documentation/process/changes.md` file, as it contains the
requirements for building and running Xdos, and information about the
problems which may result from toolchain differences.
