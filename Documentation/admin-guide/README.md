Xdos: getting started
=====================

Xdos is an independent, from-scratch x86_64 operating system. Hand-written
assembly takes the CPU from the 32-bit protected mode a Multiboot2 loader
hands it, through page table setup, into 64-bit long mode, then calls into
a `no_std` Rust kernel that owns everything from there.

Xdos is developed as a real operating system, not a hobby or toy project:
releases are versioned, built from tagged commits, tested under BIOS and
UEFI firmware as well as VirtualBox, and documented with checksums and
problem/fix notes.

No `bootloader` crate, no `bootimage`, and zero crates.io dependencies: the
spinlock, VGA driver, serial driver, IDT, GDT, PIC, PIT, keyboard, mouse,
frame allocator, 64 GiB direct map, page mapper, heap, VFS, shell engine,
GUI toolkit, applications, a PE32+ `.exe` loader and a ring-3 user mode are
all here in readable form. GRUB does the Multiboot2 loading and draws a
branded Xdos boot menu; the assembly and linker script do the rest.

On boot the kernel runs a self-test (breakpoint exception, heap
alloc/free/realloc, page translation, timer tick check), prints the PCI
device list, brings up the framebuffer and GUI, shows a short graphical boot
splash, spawns tasks (a desktop compositor or a text-mode shell fallback,
plus two counter tasks), and starts the preemptive scheduler. With a usable
linear framebuffer the desktop appears: wallpaper, desktop icons, top panel
with Start button and taskbar, start menu, windows, nine apps/games, and a
Windows-style dark **Terminal** with a cmd.exe-style shell that can manage
the in-memory filesystem and load/run PE32+ console executables such as the
bundled `hello.exe`. User tasks own per-task kernel stacks, are preempted
by the timer, and faults in ring 3 terminate only the faulting process.


Repository layout
-----------------

The repository is a Cargo workspace (`.cargo/config.toml` selects the
`x86_64-xdos` target and `build-std`) with a strict kernel/userland split:

- `kernel/` - the Xdos kernel package (`xdos`): `kernel/boot/*.S`, the
  linker script, `kernel/x86_64-xdos.json` and `kernel/src/`.
- `zeybros/` - Zeybros, the userland OS built on Xdos. Currently only
  `zeybros/abi/` (`zeybros-abi`) exists: the syscall numbers and shared
  error codes, re-exported by `kernel/src/syscall.rs`. Runtime, desktop
  shell and apps move here in later milestones; today `kernel/src/gui/`,
  `kernel/src/apps/` and `kernel/src/cmd/` still implement the in-kernel
  desktop.
- `distro/` - `grub.cfg` and the generated GRUB theme (`distro/theme/`),
  staged into the ISO under `/boot/grub/`.
- `assets/`, `tools/`, `Documentation/` - font, test executables and
  screenshots; generators for the GRUB theme and `.exe` fixtures; docs.

Root `Cargo.toml` defines the workspace and both build profiles; member
manifests live in `kernel/Cargo.toml` and `zeybros/abi/Cargo.toml`.


Boot flow
---------

1. GRUB2 loads the themed menu from `distro/grub.cfg` and `distro/theme/`
   (1024x768 styled background, framed menu, countdown bar, Graphical
   Desktop / Reboot / Shut Down entries, current menu label *Xdos OS 0.4.1 -
   Graphical Desktop*). The menu times out after 5 seconds.
2. GRUB loads `/boot/xdos.bin` as a Multiboot2 image. The kernel header asks
   for a 1024x768 framebuffer with no fixed colour depth; GRUB selects the
   nearest supported mode (24 or 32 bpp on typical BIOS VBE and UEFI GOP
   firmware, 16 bpp also supported by the kernel).
3. `kernel/boot/boot.S` verifies Multiboot2/CPUID/long-mode support (reporting
   `XDOS-BOOT-ERROR: code ...` on COM1 if a prerequisite is missing),
   identity-maps the first 1 GiB, builds a 64 GiB higher-half direct map of
   physical memory at `0xFFFF_8000_0000_0000`, enables PAE + long mode +
   paging, and jumps to 64-bit code. The kernel initialises GDT/TSS, IDT,
   PIC, PIT, memory, heap, VFS, IPC, drivers, mouse, RTC, framebuffer, GUI
   subsystem and networking stub.
4. After interrupts are enabled and the self-test passes, the kernel draws
   the graphical boot splash, then spawns the desktop task and hands off to
   the preemptive scheduler. If no drawable linear framebuffer is usable,
   it spawns the text-mode shell task instead. Every task gets its own
   16 KiB kernel stack, and ring-3 tasks are scheduled round-robin with
   kernel tasks.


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
  `python tools/make-demo-exe.py`, and builds the development regression
  fixtures with `python tools/make-test-exes.py`. The generated PNGs,
  `theme.txt` and `assets/exe/*.exe` are checked into the repository; the
  test fixtures are compiled into ramfs only when the `test-fixtures` Cargo
  feature is enabled (`build-windows.ps1 -TestFixtures`), never in release
  ISOs.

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
`cargo -Zjson-target-spec build --release -p xdos`, links the Multiboot2 ELF with
`kernel/boot/linker.ld`, and builds `build/xdos.iso` with `grub-mkrescue`. The ISO
tree contains `/boot/xdos.bin`, `/boot/grub/grub.cfg` and the copied
`/boot/grub/theme/` assets; `grub-mkrescue` supplies its own GRUB core and
`unicode.pf2` font. The demo `hello.exe` is embedded into the kernel (ramfs)
via `include_bytes!`, so it needs no separate staging step.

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
    [ ok ] VFS (ramfs) mounted (7 files, 12/25/2026)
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
    [ ok ] GUI compositor: desktop, windows, 9 apps/games
    [ ok ] net layer stub (no NIC bound)
    [ ok ] interrupts enabled
    EXCEPTION: BREAKPOINT at 0x...
    [ ok ] self-test passed
    [ ok ] timer ticking (5 ticks in ~50 ms)
    [ ok ] 3 tasks spawned, handing off to scheduler
    [task A] tick 0
    [task B] tick 0
    [task A] tick 1
    [task B] tick 1
    ...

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

    .\build-windows.ps1 all                 # assemble + cargo build + link + ISO + headless QEMU boot
    .\build-windows.ps1 build               # kernel ELF only (build\xdos.bin)
    .\build-windows.ps1 iso                 # kernel ELF + bootable ISO (build\xdos.iso)
    .\build-windows.ps1 iso -TestFixtures   # DEV ONLY: ISO that also embeds the regression .exe fixtures
    .\build-windows.ps1 run                 # boot existing ISO and print serial log tail
    .\build-windows.ps1 clean               # remove build\ and target\

Release ISOs are built **without** `-TestFixtures`. The switch enables
Cargo feature `test-fixtures`, which embeds eleven regression fixtures
from `tools/make-test-exes.py` into ramfs: `reloc.exe`, `bigbss.exe`,
`memapi.exe`, `crash.exe`, `spin.exe`, `console.exe`, `stdin.exe`,
`envcwd.exe`, `fileapi.exe`, `find.exe` and `clock.exe`. The release ISO
embeds only `hello.exe` (verified: none of the fixture names appear in the
release kernel).

It uses the `nightly-x86_64-pc-windows-gnu` host toolchain, Zig's bundled
Clang (`pip install ziglang`) for `kernel/boot/*.S`, `rust-lld` for linking, and an
Alpine WSL distro with `grub`, `grub-bios`, `xorriso`, `mtools` and
`qemu-system-x86_64` for the ISO and boot test. The script copies
`distro/theme/` into the ISO alongside `distro/grub.cfg`. `hello.exe` is
embedded in the kernel binary, so the Windows build path needs no extra
staging for it. See `Documentation/process/changes.md` for the full setup.


Booting a prebuilt ISO
----------------------

Download the latest ISO from the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

The current release is **v0.4.1** (`xdos-v0.4.1.iso`, 33,751,040 bytes,
SHA-256 `840fe80400785226405626ac080b51bb10d34295f8b0c56920fc239b3ae6c236`).
It adds real Win32 console and file APIs for PE32+ programs: 50
`KERNEL32.DLL` imports (console I/O, modes and text attributes, command
line, environment, current directory, module path, `CreateFileA/W`/
`ReadFile`/`WriteFile`/`SetFilePointer`/`GetFileSize`/`CloseHandle`,
file attributes/delete/mkdir, `FindFirstFileA`/`FindNextFileA`/`FindClose`,
last error, ticks, QPC, `Sleep`, system/local time), per-process Win32
state, command-line arguments, live blocking Terminal stdin and six-argument
Win64 call thunks. It carries all of v0.4.0 (Windows-style dark Terminal
with scrollback/selection/paste, history/Tab/wheel/resize and async jobs;
cmd.exe-style shell with pipelines/chains/redirection, wildcards, env/cwd/
errorlevel, `set`/`set /a`/`set /p`, built-ins and batch language;
hierarchical VFS v2 with attributes, RTC timestamps and Files/Notepad
upgrades; draggable/maximizable windows and IntelliMouse wheel) and the
older releases' features; 0.4.1 branding/screenshots. See
[`../../RELEASE.md`](../../RELEASE.md) for the full API table, problem/fix
notes and verification matrix.

Release **v0.4.0** was the Terminal, cmd.exe shell and in-memory filesystem
release; **v0.3.2** was the 64 GiB memory, preemption and PE loader release
(fault isolation, sparse/relocatable loader, 8 imports, heap/`VirtualAlloc`,
VirtualBox and COM1 boot diagnostics); **v0.3.1** was the positioning/
branding patch; **v0.3.0** added the first PE32+ `.exe` loader, Win64 thunks,
demo `hello.exe`, shell `run <file.exe>` and ring-3/scheduler/syscall fixes;
**v0.2.1** was the previous fixed patch (faster circle/shadow rendering);
**v0.2.0** was the first fixed release; **v0.1.0** is marked FAILED
(unbootable in VirtualBox) and should not be used.

Boot in QEMU (BIOS/VBE):

    qemu-system-x86_64 -cdrom xdos-v0.4.1.iso -m 256M

Add `-serial stdio` to mirror COM1 output to your terminal, or use `-m 2G`
to test the allocator with 2 GiB of RAM.

Boot in QEMU with UEFI (OVMF) using q35 and pflash firmware:

    cp /usr/share/qemu/edk2-i386-vars.fd ovmf-vars.fd
    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.4.1.iso -net none

Boot in VirtualBox (BIOS): use a fresh 64-bit VM (`Other_64`) with PAE and
long mode enabled, 1024 MB RAM, 42 MB VRAM, VBoxVGA graphics, the default
PS/2 mouse, and `xdos-v0.4.1.iso` attached as an optical drive. This
configuration was verified with VirtualBox 7.2.14 r174565. If the VM shows
a black screen, route COM1 to a file and check for `XDOS-BOOT-ERROR: code 2`
(long mode disabled in the VM); virtual hardware acceleration is not
required. Example commands:

    VBoxManage createvm --name xdos --ostype Other_64 --register
    VBoxManage modifyvm xdos --memory 1024 --vram 42 --graphicscontroller vboxvga \
        --x86-pae=on --x86-long-mode=on --boot1 dvd --boot2 none
    VBoxManage storagectl xdos --name IDE --add ide
    VBoxManage storageattach xdos --storagectl IDE --port 1 --device 0 \
        --type dvddrive --medium xdos-v0.4.1.iso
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
- **Terminal**: opens with `Xdos [Version 0.4.1]` and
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

Verified for **v0.4.1** with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`:

- The kernel library builds warning-free, links with `kernel/boot/linker.ld`, and
  produces a bootable 33,751,040-byte ISO with `grub-mkrescue` (release
  build without `-TestFixtures`). The release kernel contains no fixture
  names (checked in `build/xdos.bin`; only `hello.exe` is present), contains
  `Xdos [Version 0.4.1]` and no `0.4.0` string.
- **QEMU BIOS (i440FX + VGA VBE), 256M, release ISO**: theme menu with 0.4.1
  label/tagline/background at 1024x768; kernel boots with `framebuffer
  1024x768 @ 0xfd000000 pitch 3072 bpp 24`, `frame allocator: 261628 KiB
  usable, 4152 KiB in use`, `kernel heap: 2048 KiB mapped`, `VFS (ramfs)
  mounted (7 files, 12/25/2026)` and `PS/2 mouse enabled (polled,
  IntelliMouse wheel: yes)`. Desktop (0.4.1 watermark), start menu (0.4.1
  header), Terminal (`Xdos [Version 0.4.1]`, `ver`, `dir /b`, `hello.exe`
  with exit 0, `mem` -> 261628 KiB usable / 6292 KiB in use / 255336 KiB
  free), Files/Notepad/Calculator stack, About (Version 0.4.1, 6292 KiB in
  use / 261628 KiB usable, 2048 KiB kernel heap), Tic-Tac-Toe and 2048 were
  captured as screenshots; serial log has self-test pass, scheduler ticks
  and no fault/panic.
- **QEMU BIOS, 2G, release ISO**: allocator reports `2096636 KiB usable,
  4152 KiB in use`; kernel heap 2048 KiB, VFS 7 files, mouse wheel yes,
  framebuffer 1024x768 @ 0xfd000000 24 bpp, desktop compositor; `mem`
  reports 2090344 KiB free and `hello.exe` exits 0; clean serial log.
- **QEMU UEFI (q35 + OVMF), 256M, release ISO**: GOP framebuffer `1024x768
  @ 0x80000000 pitch 3072 bpp 24`, allocator `255756 KiB usable, 4156 KiB in
  use`, 5 PCI devices, mouse wheel yes; desktop 0.4.1 and Terminal
  (`ver`, `hello.exe`, `mem`) captured as screenshots. Terminal `hello.exe`
  printed the hello line and COM1 logged `Hello from a PE32+ Windows
  executable running on Xdos!` and `[xdos] user process exited with code 0`;
  clean serial log.
- **VirtualBox 7.2.14 r174565, BIOS, 1024 MB RAM / 42 MB VRAM, release ISO**:
  VBoxVGA framebuffer `1024x768 @ 0xe0000000 pitch 4096 bpp 32`, allocator
  `1048124 KiB usable, 4152 KiB in use`, kernel heap 2048 KiB, 7 PCI
  devices, mouse wheel yes, VFS 7 files (12/26/2026); the 0.4.1 desktop was
  verified with a VirtualBox screenshot at 1024x768, and the serial log shows
  the self-test, scheduler handoff and ticking counter tasks with no fault or
  panic. Interactive Terminal runs were not driven inside VirtualBox.
- **Fixture build (QEMU BIOS 256M, `-TestFixtures`, dev ISO, 18 VFS files,
  4196 KiB in use)**: `console.exe` (`console-ok`, `w41-a`, `wide-ok`,
  green `attr-green`, `console-ok`), `envcwd.exe` (`cmda`/`cmdw`,
  `envA:hello-env`, `envW:wide-env`, `cwdA:/home/admin`,
  `mod:/home/admin/envcwd.exe`, `envcwd-ok`), `fileapi.exe`
  (`file:hXllo-v041`, `fileapi-ok`; shell `type f41.txt` -> `hXllo-v041`,
  `type f41w.txt`, `v41dir/inner.txt` -> `inner`), `find.exe` (`f41.txt`,
  `f41w.txt`, `notes.txt`, `readme.txt`, `readme.txt`, `welcome.txt`,
  `Documents`, `find-ok`), `clock.exe` (`clock-ok`), and `stdin.exe`
  (redirected via `< notes.txt`, plus live Terminal runs: `alpha`/`beta` ->
  `stdin-a:alpha`/`stdin-b:beta` exit 0; `part` + Ctrl+C -> errorlevel 130)
  all passed. Regressions `hello.exe`, `reloc.exe`, `bigbss.exe`,
  `memapi.exe` exited 0; `crash.exe` logged the ring-3 page fault and the
  shell continued; `spin.exe` printed `spin-start` ... `spin-done` and
  exited 0.
- The v0.3.0 `scheduler::start` interrupt-masking handoff fix remains in
  place; v0.4.1 BIOS 256M, BIOS 2G, UEFI and VirtualBox boots all reached
  the scheduler cleanly.

The **v0.4.1** release ISO checksum matches the published GitHub asset
digest recorded in [`RELEASE.md`](../../RELEASE.md), which also has the
full v0.4.1 problem/fix list, the 50-API compatibility table and the
verification matrix. The **v0.4.0** ISO was the Terminal/shell/VFS release;
the **v0.3.2** ISO was the 64 GiB memory/preemption/PE loader release;
the **v0.3.1** ISO was the positioning/branding patch; the **v0.3.0** ISO
added the first PE32+ `.exe` loader and ring-3 fixes; the **v0.2.1** ISO was
the earlier fixed patch; the **v0.2.0** ISO was the first fixed release;
the **v0.1.0** ISO is marked failed (unbootable in VirtualBox, no visible
boot branding or desktop). Checksums and failure notes for all releases
are kept in `RELEASE.md`.
