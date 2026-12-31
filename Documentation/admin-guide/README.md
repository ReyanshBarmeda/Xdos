Xdos: getting started
=====================

Xdos is an independent, from-scratch x86_64 operating system, developed as
a layered stack: **Xdos** is the kernel (ring 0) and **Zeybros** is the OS
and userland layer on top. Hand-written assembly takes the CPU from the
32-bit protected mode a Multiboot2 loader hands it, through page table
setup, into 64-bit long mode, then calls into a `no_std` Rust kernel that
owns everything from there.

Xdos is developed as a real operating system, not a hobby or toy project:
releases are versioned, built from tagged commits, tested under BIOS and
UEFI firmware, and documented with checksums and problem/fix notes.

No `bootloader` crate, no `bootimage`, and zero crates.io dependencies: the
spinlock, VGA driver, serial driver, IDT, GDT, PIC, PIT, keyboard, mouse,
frame allocator, 64 GiB direct map, page mapper, heap, VFS, channels,
display/input subsystems, a PE32+ `.exe` loader, a ring-3 user mode, the
temporary in-kernel desktop, shell engine, GUI toolkit and applications are
all here in readable form. GRUB does the Multiboot2 loading (kernel plus
the `XINITRD1` initrd module) and draws a branded Xdos boot menu; the
assembly and linker script do the rest.

On boot the kernel runs a self-test (breakpoint exception, heap
alloc/free/realloc, page translation, timer tick check), prints the PCI
device list, brings up the framebuffer, display backbuffer and GUI, shows a
short graphical boot splash, mounts the initrd, spawns `/bin/zeybros-smoke`
as pid 2 (a ring-3 ABI self-test of 103 checks), then spawns tasks (a
desktop compositor or a text-mode shell fallback, plus two counter tasks)
and starts the preemptive scheduler. With a usable linear framebuffer the
desktop appears: wallpaper, desktop icons, top panel with Start button and
taskbar, start menu, windows, nine apps/games, and a Windows-style dark
**Terminal** with a cmd.exe-style shell that can manage the in-memory
filesystem and load/run PE32+ console executables such as the bundled
`hello.exe`. User tasks own per-task kernel stacks, are preempted by the
timer, and faults in ring 3 terminate only the faulting process. The
in-kernel desktop is temporary and will move to ring 3 as Zeybros Desktop
in the next release; the `minimal` kernel profile already compiles it out
entirely.


Repository layout
-----------------

The repository is a Cargo workspace (`.cargo/config.toml` selects the
`x86_64-xdos` target and `build-std`) with a strict kernel/userland split:

- `kernel/` - the Xdos kernel package (`xdos`): `kernel/boot/*.S`, the
  linker script, `kernel/x86_64-xdos.json` and `kernel/src/`. Cargo
  features `compat` (default; temporary in-kernel desktop) and `minimal`
  (kernel + ABI + initrd self-test only) select the build profile.
- `zeybros/` - Zeybros, the OS/userland layer built on Xdos:
  `zeybros/abi/` (`zeybros-abi`: canonical syscall numbers, errno values
  and `#[repr(C)]` ABI types) and `zeybros/smoke/` (`zeybros-smoke`: the
  `no_std` ring-3 ELF self-test packed into the boot initrd). Runtime,
  desktop shell and apps move here in later milestones; today
  `kernel/src/gui/`, `kernel/src/apps/` and `kernel/src/cmd/` still
  implement the temporary in-kernel desktop in the `compat` profile.
- `distro/` - `grub.cfg` and the generated GRUB theme (`distro/theme/`),
  staged into the ISO under `/boot/grub/`.
- `assets/`, `tools/`, `Documentation/` - font, test executables and
  screenshots; generators for the GRUB theme, `.exe` fixtures and the
  `XINITRD1` initrd (`tools/make-initrd.py`); docs.

Root `Cargo.toml` defines the workspace and both build profiles; member
manifests live in `kernel/Cargo.toml`, `zeybros/abi/Cargo.toml` and
`zeybros/smoke/Cargo.toml`.


Boot flow
---------

1. GRUB2 loads the themed menu from `distro/grub.cfg` and `distro/theme/`
   (1024x768 styled background, framed menu, countdown bar, Graphical
   Desktop / Reboot / Shut Down entries, current menu label *Xdos OS 0.5.0 -
   Graphical Desktop*). The menu times out after 5 seconds.
2. GRUB loads `/boot/xdos.bin` as a Multiboot2 image and
   `/boot/zeybros.initrd` as `module2`. The kernel header asks
   for a 1024x768 framebuffer with no fixed colour depth; GRUB selects the
   nearest supported mode (24 or 32 bpp on typical BIOS VBE and UEFI GOP
   firmware, 16 bpp also supported by the kernel).
3. `kernel/boot/boot.S` verifies Multiboot2/CPUID/long-mode support (reporting
   `XDOS-BOOT-ERROR: code ...` on COM1 if a prerequisite is missing),
   identity-maps the first 1 GiB, builds a 64 GiB higher-half direct map of
   physical memory at `0xFFFF_8000_0000_0000`, enables PAE + long mode +
   paging, and jumps to 64-bit code. The kernel snapshots its root L4,
   initialises GDT/TSS, IDT, PIC, PIT, memory (reserving initrd modules),
   heap, VFS + initrd, IPC, drivers, mouse, RTC, framebuffer, display
   backbuffer, input queue, GUI subsystem and networking stub.
4. After interrupts are enabled and the self-test passes, the kernel draws
   the graphical boot splash, spawns `/bin/zeybros-smoke` as pid 2 when the
   initrd mounted it, then (in the `compat` profile) spawns the desktop task
   and hands off to the preemptive scheduler. If no drawable linear
   framebuffer is usable, it spawns the text-mode shell task instead. Every
   task gets its own 16 KiB kernel stack, FPU state is saved/restored across
   switches, and ring-3 tasks are scheduled round-robin with kernel tasks
   plus block/wake on child exit, channel I/O and input events. In the
   `minimal` profile only the ring-3 self-test task is spawned.


Prerequisites
-------------

Linux is the easiest environment to build and run Xdos on:

- Rust nightly with `rust-src` (needed for `-Z build-std`):

      rustup toolchain install nightly
      rustup component add rust-src --toolchain nightly

  The included `rust-toolchain.toml` selects nightly automatically.
- GNU binutils (`as`, `ld`) - standard on Linux.
- `grub-mkrescue` plus BIOS/UEFI GRUB modules and `xorriso`/`mtools`:
  `apt install grub-pc-bin grub-efi-amd64-bin xorriso mtools`
- QEMU - `apt install qemu-system-x86` (and `ovmf` for UEFI testing)
- Python 3 is optional: it regenerates the GRUB theme assets with
  `python tools/gen-grub-theme.py`, rebuilds the demo PE executable with
  `python tools/make-demo-exe.py`, builds the development regression
  fixtures with `python tools/make-test-exes.py`, and packs the initrd
  with `python tools/make-initrd.py`. The generated PNGs, `theme.txt` and
  `assets/exe/*.exe` are checked into the repository; the test fixtures are
  compiled into ramfs only when the `test-fixtures` Cargo feature is enabled
  (`build-windows.ps1 -TestFixtures`), never in release ISOs.

On Windows, see the "Windows build" section below.


Build and run on Linux
----------------------

::

    make              # build the kernel and ISO
    make run          # QEMU window + serial in your terminal
    make run-serial   # serial only, no window - good over SSH
    make debug        # QEMU waits for gdb on :1234
    make clean

The build assembles `kernel/boot/*.S`, compiles the Rust static library with
`cargo -Zjson-target-spec build --release -p xdos` (default `compat`
profile), links the Multiboot2 ELF with `kernel/boot/linker.ld`, builds the
ring-3 `zeybros-smoke` ELF and packs it into `build/zeybros.initrd` with
`tools/make-initrd.py`, then builds `build/xdos.iso` with `grub-mkrescue`.
The ISO tree contains `/boot/xdos.bin`, `/boot/zeybros.initrd`,
`/boot/grub/grub.cfg` and the copied `/boot/grub/theme/` assets;
`grub-mkrescue` supplies its own GRUB core and `unicode.pf2` font. The demo
`hello.exe` is embedded into the kernel (ramfs) via `include_bytes!`, so it
needs no separate staging step. For the kernel-only `minimal` profile
install `zeybros.initrd` alongside the kernel built with
`cargo -Zjson-target-spec build --release -p xdos --no-default-features
--features xdos/minimal` (the Windows script exposes this as `-Minimal`).

Expected serial output (QEMU BIOS, 1024x768x24 VBE)::

                       ##   ##  ######    #####    ######
                        ## ##   ##   ##  ##   ##  ##
                         ###    ##   ##  ##   ##  #####
                         ###    ##   ##  ##   ##       ##
                        ## ##   ##   ##  ##   ##  ##   ##
                       ##   ##  ######    #####    #####

    [xdos] serial up, entering init
    [ ok ] GDT + TSS loaded (incl. ring-3 segments)
    [ ok ] IDT loaded
    [ ok ] PIC remapped, PIT at 100 Hz
    [ ok ] frame allocator: 261628 KiB usable, 4152 KiB in use
    [ ok ] kernel heap: 2048 KiB mapped
    [ ok ] syscalls enabled (amd64 syscall/sysret)
    [ ok ] VFS (ramfs) mounted (7 files, 12/31/2026)
    [ ok ] initrd: 1 files (23 KiB) mounted
    [ ok ] IPC queue (32 slots)
    [ ok ] driver framework ready
    [ ok ] PCI: 6 device(s)
           00:00.0 8086:1237 class 06/00
           00:01.0 8086:7000 class 06/01
           00:01.1 8086:7010 class 01/01
           00:01.3 8086:7113 class 06/80
           00:02.0 1234:1111 class 03/00
           00:03.0 8086:100e class 02/00
    [ ok ] PS/2 mouse enabled (polled, IntelliMouse wheel: yes)
    [ ok ] framebuffer 1024x768 @ 0xfd000000 pitch 3072 bpp 24
    [ ok ] display backbuffer 1024x768 XRGB8888 (3072 KiB, 768 frames)
    [ ok ] GUI compositor: desktop, windows, 9 apps/games
    [ ok ] net layer stub (no NIC bound)
    [ ok ] interrupts enabled
    EXCEPTION: BREAKPOINT at 0x...
    [ ok ] self-test passed
    [ ok ] timer ticking (5 ticks in ~50 ms)
    [ ok ] zeybros-smoke spawned as pid 2
    [ ok ] 4 tasks spawned, handing off to scheduler
    [task A] tick 0
    [task B] tick 0
    [task A] tick 1
    [task B] tick 1
    ...
    [zeybros-smoke] start
    ...
    [zeybros-smoke] PASS checks=103 passed=103 failed=0
    [xdos] user process exited with code 0

The smoke suite's deliberately faulting `--fault` child also logs
`[xdos] user process fault (pid 7, ...): page fault at 0x10 ...`; the
suite keeps running. In the `minimal` profile the log instead has
`minimal profile: no in-kernel desktop, apps or shell` and
`1 tasks spawned`.

The same early boot log is mirrored into the framebuffer console until the
boot splash disables the mirror, then the desktop takes over. `println!`
writes to both the console and COM1; `serial_println!` writes to COM1 only.
Under UEFI/OVMF the PCI list differs (5 devices on q35), the framebuffer is
reported at `0x80000000` with the GOP pitch (255,756 KiB usable, 4,156 KiB
in use at boot), and the same desktop starts. Under VirtualBox (1024 MB
RAM, 42 MB VRAM) the allocator reports 1,048,124 KiB usable / 4,152 KiB in
use and the VBoxVGA framebuffer is `1024x768 @ 0xe0000000 pitch 4096 bpp
32`. Framebuffer physical addresses above 1 GiB are reached through the
64 GiB direct map, not through low mappings.

When `hello.exe` or `run hello.exe` is executed in the Terminal, its output
streams live into the Terminal window and COM1 logs the program's bytes
followed by:

    [xdos] user process exited with code 0

If a ring-3 process faults, COM1 instead gets a line such as:

    [xdos] user process fault (pid 3, task 'pe-exe'): page fault at 0x0 (protection violation, write) at rip 0x140001002

and the Terminal reports exit code 139; the kernel and desktop keep
running. `serial_println!` logs the exit and fault lines; the shell prompts
on COM1 are not printed (the prompt lives in the Terminal window).


Windows build
-------------

A standalone Windows build script is included:

::

    .\build-windows.ps1 all                 # assemble + cargo build + link + initrd + ISO + headless QEMU boot
    .\build-windows.ps1 build               # kernel ELF only (build\xdos.bin)
    .\build-windows.ps1 iso                 # kernel ELF + ring-3 initrd + bootable ISO (build\xdos.iso)
    .\build-windows.ps1 iso -Minimal        # kernel-only profile: no in-kernel desktop, apps or shell
    .\build-windows.ps1 iso -TestFixtures   # DEV ONLY: ISO that also embeds the regression .exe fixtures
    .\build-windows.ps1 run                 # boot existing ISO and print serial log tail
    .\build-windows.ps1 clean               # remove build\ and target\

Release ISOs are built **without** `-TestFixtures` and **without**
`-Minimal`. `-TestFixtures` enables the Cargo feature `test-fixtures`, which
embeds eleven regression fixtures from `tools/make-test-exes.py` into ramfs:
`reloc.exe`, `bigbss.exe`, `memapi.exe`, `crash.exe`, `spin.exe`,
`console.exe`, `stdin.exe`, `envcwd.exe`, `fileapi.exe`, `find.exe` and
`clock.exe`. The release ISO embeds only `hello.exe` (verified: none of the
fixture names appear in the release kernel). `-Minimal` selects
`--no-default-features --features xdos/minimal`; the release ISO keeps the
default `compat` profile.

It uses the `nightly-x86_64-pc-windows-gnu` host toolchain, Zig's bundled
Clang (`pip install ziglang`) for `kernel/boot/*.S`, `rust-lld` for linking, and an
Alpine WSL distro with `grub`, `grub-bios`, `xorriso`, `mtools` and
`qemu-system-x86_64` for the ISO and boot test. The script also builds
`zeybros-smoke`, packs `build/zeybros.initrd` with `tools/make-initrd.py`
and copies it into the ISO as `/boot/zeybros.initrd`. The script copies
`distro/theme/` into the ISO alongside `distro/grub.cfg`. `hello.exe` is
embedded in the kernel binary, so the Windows build path needs no extra
staging for it. See `Documentation/process/changes.md` for the full setup.


Booting a prebuilt ISO
----------------------

Download the latest ISO from the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

The current release is **v0.5.0** (`xdos-v0.5.0.iso`, 35,434,496 bytes,
SHA-256 `543fa9c1694228e5857b94bb560de4ccc682d663ae9f3622dfe25df5cc384dca`).
It finishes the kernel foundation for the Zeybros layer: workspace split
into `kernel/` (Xdos) and `zeybros/` (`zeybros-abi` + ring-3
`zeybros-smoke`), per-process handle tables, native `spawn`/`wait`/`kill`
for ELF64 and PE32+, 64 KiB full-duplex byte channels, `mmap`/`mprotect`/
`munmap`, a shared XRGB8888 display backbuffer with clipped damage
presentation, a keyboard/mouse input event queue, an `XINITRD1` boot initrd
loaded as Multiboot2 `module2`, a 103-check ring-3 ABI self-test that runs
at boot, the kernel-root L4 snapshot fix for ring-3 spawn double faults,
FPU context switching, and `compat` (default) vs `minimal` (no in-kernel
desktop/apps/shell) kernel profiles. It carries all of v0.4.1: 50
`KERNEL32.DLL` imports (console I/O, modes and text attributes, command
line, environment, current directory, module path, `CreateFileA/W`/
`ReadFile`/`WriteFile`/`SetFilePointer`/`GetFileSize`/`CloseHandle`,
file attributes/delete/mkdir, `FindFirstFileA`/`FindNextFileA`/`FindClose`,
last error, ticks, QPC, `Sleep`, system/local time), per-process Win32
state, command-line arguments, live blocking Terminal stdin and six-argument
Win64 call thunks, plus v0.4.0's Terminal, shell, hierarchical VFS and
desktop. See [`../../RELEASE.md`](../../RELEASE.md) for the full ABI table,
problem/fix notes and verification matrix.

Release **v0.4.1** was the Win32 console and file APIs release; **v0.4.0**
was the Terminal, cmd.exe shell and in-memory filesystem release; **v0.3.2**
was the 64 GiB memory, preemption and PE loader release (fault isolation,
sparse/relocatable loader, 8 imports, heap/`VirtualAlloc`, VirtualBox and
COM1 boot diagnostics); **v0.3.1** was the positioning/branding patch;
**v0.3.0** added the first PE32+ `.exe` loader, Win64 thunks, demo
`hello.exe`, shell `run <file.exe>` and ring-3/scheduler/syscall fixes;
**v0.2.1** was the previous fixed patch (faster circle/shadow rendering);
**v0.2.0** was the first fixed release; **v0.1.0** is marked FAILED
(unbootable in VirtualBox) and should not be used.

Boot in QEMU (BIOS/VBE):

    qemu-system-x86_64 -cdrom xdos-v0.5.0.iso -m 256M

Add `-serial stdio` to mirror COM1 output to your terminal, or use `-m 2G`
to test the allocator with 2 GiB of RAM.

Boot in QEMU with UEFI (OVMF) using q35 and pflash firmware:

    cp /usr/share/qemu/edk2-i386-vars.fd ovmf-vars.fd
    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.5.0.iso -net none

Boot in VirtualBox (BIOS): use a fresh 64-bit VM (`Other_64`) with PAE and
long mode enabled, 1024 MB RAM, 42 MB VRAM, VBoxVGA graphics, the default
PS/2 mouse, and `xdos-v0.5.0.iso` attached as an optical drive. This
configuration was verified with VirtualBox 7.2.14 r174565 for v0.4.1 but
was not re-run for v0.5.0. If the VM shows a black screen, route COM1 to a
file and check for `XDOS-BOOT-ERROR: code 2` (long mode disabled in the
VM); virtual hardware acceleration is not required. Example commands:

    VBoxManage createvm --name xdos --ostype Other_64 --register
    VBoxManage modifyvm xdos --memory 1024 --vram 42 --graphicscontroller vboxvga \
        --x86-pae=on --x86-long-mode=on --boot1 dvd --boot2 none
    VBoxManage storagectl xdos --name IDE --add ide
    VBoxManage storageattach xdos --storagectl IDE --port 1 --device 0 \
        --type dvddrive --medium xdos-v0.5.0.iso
    VBoxManage modifyvm xdos --uart1 0x3F8 4 --uartmode1 file /tmp/xdos-serial.log
    VBoxManage startvm xdos --type headless


Using the desktop
-----------------

- **Start menu**: click the Xdos button at the top-left, then click an app
  or game (hover highlights a row).
- **Desktop icons**: single click launches the app (or focuses it if open).
- **Windows**: drag the title bar to move; `-` minimizes to the taskbar;
  the square maximizes/restores; `x` closes; clicking a window or taskbar
  button focuses/restores it. The panel clock shows RTC time, and the
  active window title tracks the shell `title` command.
- **Start menu apps**: **Terminal** runs the cmd.exe-style shell; **Files**
  browses folders and previews/creates files (including `hello.exe`,
  2,560 bytes); **Notepad** edits and saves `/home/admin/notes.txt` (and
  creates new files); **Calculator** supports mouse and keyboard input;
  **About Xdos** shows version, display, memory and system information along
  with "An independent x86_64 operating system with zero crates.io
  dependencies."
- **Games**: Snake (arrows/WASD), Pong (mouse moves paddle; click or keys
  serve), Tic-Tac-Toe (click a cell or press 1-9; `R` restarts; minimax
  CPU), 2048 (arrows/WASD to slide; `R` / New Game button restarts).
- **Terminal**: opens with `Xdos [Version 0.5.0]` and
  `admin@xdos:~$ `. Type `help` for the command list. Try `ver`, `dir`,
  `cd Documents`, `tree`, `type readme.txt`, `echo hello > out.txt`,
  `set /a x=41` then `set /a x+=1`, `systeminfo`, `tasklist`, `date`,
  `time`, `vol`, `whoami`, `hostname`; batch files work (`t.bat` with
  `@echo off`, `if`, `for`, `goto :label`, `call :sub`, `shift`,
  `setlocal`/`endlocal`, `pause`, `exit /b`, `%1`-`%9`, `%*`, `%~`
  modifiers, `%ERRORLEVEL%`). Remember to escape `%` as `%%` when writing
  batch files from the interactive shell (`echo echo back=%%errorlevel%%>> t.bat`),
  and `^|`/`^^` rules follow cmd.exe.
- **Windows `.exe` demos**: in Terminal, type `hello.exe` or
  `run hello.exe`. Xdos maps the PE32+ image at `0x140000000`, runs it in
  ring 3, streams its output live (`Hello from a PE32+ Windows executable
  running on Xdos!`) and returns to the prompt with `errorlevel` 0. Bare
  names and `run`/`start`/`call` forward arguments on the command line
  (`GetCommandLineA/W`); programs that read stdin from a live Terminal block
  line-by-line, and Ctrl+C cancels a running `.exe` (or live stdin wait) with
  exit code 130. `run missing.exe` reports an error. Images with an unusable
  preferred base are relocated to `0x140000000` when they carry base
  relocations. Xdos implements 50 `KERNEL32.DLL` imports: console output and
  input (`WriteConsoleA/W`, `ReadConsoleA`, stdin `ReadFile`, console modes,
  `GetConsoleScreenBufferInfo`, `SetConsoleTextAttribute`), process startup
  (`GetCommandLineA/W`, `GetStartupInfoA/W`, process/thread IDs,
  `GetModuleFileNameA`), environment and cwd (`Get/SetEnvironmentVariableA/W`,
  `Get/SetCurrentDirectoryA/W`), files (`CreateFileA/W`, `ReadFile`,
  `WriteFile`, `SetFilePointer`, `GetFileSize`, `CloseHandle`,
  `GetFileAttributesA`, `DeleteFileA`, `CreateDirectoryA`), wildcard search
  (`FindFirstFileA`/`FindNextFileA`/`FindClose`), last error, tick counts,
  QPC, `Sleep`, `GetSystemTime`/`GetLocalTime`, and heap/`VirtualAlloc`.
  Real Windows apps such as Chrome or VS Code are still not supported (no
  DLL loader, threads, SEH or GUI/user32 APIs) - use the Files app or the
  Terminal for file management; PE file changes land in the in-memory ramfs.
  A `.exe` that faults is terminated with exit code 139 while the desktop
  and shell keep running. See [`../../RELEASE.md`](../../RELEASE.md) for the
  exact API table/limits and [`architecture.md`](architecture.md) for the
  loader and user-mode design.
- **In-memory filesystem**: ramfs is hierarchical (case-insensitive paths,
  folders, attributes, timestamps, 16 MiB volume stats, label `XDOS`),
  seeded with `/home/admin` (`Documents/welcome.txt`, `readme.txt`,
  `notes.txt`, `hello.exe`), `/etc/motd`, `/tmp`, `/bin` and legacy root
  `readme.txt`/`motd.txt`. It resets on reboot.

The desktop is a full-screen software compositor; there is no hardware
acceleration, so redraws are slower under pure emulation (TCG) than under
KVM or on real hardware. The Terminal runs commands on kernel worker tasks
so the desktop stays responsive during long commands and streaming PE
output.


Verification status
-------------------

Verified for **v0.5.0** with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`:

- The kernel library and `zeybros-smoke` build warning-free and produce a
  bootable 35,434,496-byte ISO with `grub-mkrescue` (release build without
  `-TestFixtures`, default `compat` profile). `build/zeybros.initrd` is
  24,182 bytes (1 file, `/bin/zeybros-smoke`). `build/xdos.bin` contains
  `Xdos [Version 0.5.0]`, `Xdos 0.5.0` and `Version 0.5.0`, no `0.4.1`
  string, no fixture `.exe` names, and `hello.exe`.
- **QEMU BIOS (i440FX + VGA VBE), 256M, release ISO**: VFS 7 files, initrd
  mounted, 1024x768 24 bpp framebuffer, display backbuffer 3072 KiB,
  desktop compositor boots, `zeybros-smoke` runs as pid 2 and prints
  `PASS checks=103 passed=103 failed=0`, the PE child prints the hello line
  and exits 0, and the deliberate `--fault` child is logged as a ring-3
  page fault while the suite continues. The screendump shows the 0.5.0
  desktop with the 0.5.0 watermark; no panic or double fault.
- **QEMU BIOS, 2G, release ISO**: `2096636 KiB usable`, VFS 7 files, initrd
  mounted, display backbuffer, desktop compositor, smoke
  `PASS checks=103 passed=103 failed=0`.
- **QEMU UEFI (q35 + OVMF), 256M, release ISO**: GOP framebuffer
  1024x768 @ 0x80000000, `255756 KiB usable`, 5 PCI devices, initrd
  mounted, smoke `PASS checks=103 passed=103 failed=0`.
- **Minimal profile (`iso -Minimal`, QEMU BIOS 256M)**: `minimal profile:
  no in-kernel desktop, apps or shell`, `1 tasks spawned`, initrd mounted,
  smoke `PASS checks=103 passed=103 failed=0`; no desktop.
- **Fixtures build (`iso -TestFixtures`, QEMU BIOS 256M)**: VFS 18 files,
  initrd mounted, compat desktop boots, smoke `PASS checks=103
  passed=103 failed=0`. The fixture executables were not re-driven
  interactively for this release.
- **Not tested for v0.5.0:** VirtualBox, interactive Terminal/GUI input
  automation, and the `Makefile` Linux build path (the Windows/WSL
  `build-windows.ps1` path and the final ISO were used).

The **v0.5.0** release ISO checksum matches the published GitHub asset
digest recorded in [`RELEASE.md`](../../RELEASE.md), which also has the
full v0.5.0 problem/fix list, native ABI table and verification matrix.
The **v0.4.1** ISO was the Win32 console/file APIs release, **v0.4.0** the
Terminal/shell/VFS release, **v0.3.2** the 64 GiB memory/preemption/PE
loader release, **v0.3.1** the positioning/branding patch, **v0.3.0** the
first PE32+ `.exe` loader, **v0.2.1** the earlier fixed patch, **v0.2.0**
the first fixed release; **v0.1.0** is marked failed (unbootable in
VirtualBox, no visible boot branding or desktop). Verification matrices
and failure notes for all releases are kept in `RELEASE.md`.
