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


Boot flow
---------

1. GRUB2 loads the themed menu from `grub.cfg` and `boot/grub/theme/`
   (1024x768 styled background, framed menu, countdown bar, Graphical
   Desktop / Reboot / Shut Down entries, current menu label *Xdos OS 0.4.0 -
   Graphical Desktop*). The menu times out after 5 seconds.
2. GRUB loads `/boot/xdos.bin` as a Multiboot2 image. The kernel header asks
   for a 1024x768 framebuffer with no fixed colour depth; GRUB selects the
   nearest supported mode (24 or 32 bpp on typical BIOS VBE and UEFI GOP
   firmware, 16 bpp also supported by the kernel).
3. `boot/boot.S` verifies Multiboot2/CPUID/long-mode support (reporting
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

The build assembles `boot/*.S`, compiles the Rust static library with
`cargo -Zjson-target-spec build --release`, links the Multiboot2 ELF with
`boot/linker.ld`, and builds `build/xdos.iso` with `grub-mkrescue`. The ISO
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
    [ ok ] frame allocator: 261628 KiB usable, 4028 KiB in use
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
reported at `0x80000000` with the GOP pitch (255,756 KiB usable, 4,032 KiB
in use at boot), and the same desktop starts. Under VirtualBox (1024 MB
RAM, 42 MB VRAM) the allocator reports 1,048,124 KiB usable / 4,028 KiB in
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
Cargo feature `test-fixtures`, which embeds `reloc.exe`, `bigbss.exe`,
`memapi.exe`, `crash.exe` and `spin.exe` from `tools/make-test-exes.py`
into ramfs for the QEMU regression matrix. The release ISO embeds only
`hello.exe` (verified: none of the fixture names appear in the release
kernel).

It uses the `nightly-x86_64-pc-windows-gnu` host toolchain, Zig's bundled
Clang (`pip install ziglang`) for `boot/*.S`, `rust-lld` for linking, and an
Alpine WSL distro with `grub`, `grub-bios`, `xorriso`, `mtools` and
`qemu-system-x86_64` for the ISO and boot test. The script copies
`boot/grub/theme/` into the ISO alongside `grub.cfg`. `hello.exe` is
embedded in the kernel binary, so the Windows build path needs no extra
staging for it. See `Documentation/process/changes.md` for the full setup.


Booting a prebuilt ISO
----------------------

Download the latest ISO from the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

The current release is **v0.4.0** (`xdos-v0.4.0.iso`, 31,522,816 bytes,
SHA-256 `24babb96b6d0951301ef986b5e5abeae73358325409f26d28530854467c7998e`).
It is the Terminal, cmd.exe shell and in-memory filesystem release on top
of v0.3.2: Windows-style dark Terminal with scrollback/selection/paste,
history/Tab/wheel/resize and async jobs; cmd parser, pipelines/chains/
redirection, wildcards, env/cwd/errorlevel, `set`/`set /a`/`set /p`,
built-ins and batch language; hierarchical VFS v2 with attributes, RTC
timestamps and Files/Notepad upgrades; draggable/maximizable windows and
IntelliMouse wheel; 0.4.0 branding/screenshots. Release **v0.3.2** was the
previous feature release (64 GiB memory, preemption, fault isolation,
sparse/relocatable PE loader, 8 imports, heap/`VirtualAlloc`, VirtualBox
and COM1 boot diagnostics); **v0.3.1** was the positioning/branding patch;
**v0.3.0** added the first PE32+ `.exe` loader, Win64 thunks, demo
`hello.exe`, shell `run <file.exe>` and ring-3/scheduler/syscall fixes;
**v0.2.1** was the previous fixed patch (faster circle/shadow rendering);
**v0.2.0** was the first fixed release; **v0.1.0** is marked FAILED
(unbootable in VirtualBox) and should not be used.

Boot in QEMU (BIOS/VBE):

    qemu-system-x86_64 -cdrom xdos-v0.4.0.iso -m 256M

Add `-serial stdio` to mirror COM1 output to your terminal, or use `-m 2G`
to test the allocator with 2 GiB of RAM.

Boot in QEMU with UEFI (OVMF) using q35 and pflash firmware:

    cp /usr/share/qemu/edk2-i386-vars.fd ovmf-vars.fd
    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.4.0.iso -net none

Boot in VirtualBox (BIOS): use a fresh 64-bit VM (`Other_64`) with PAE and
long mode enabled, 1024 MB RAM, 42 MB VRAM, VBoxVGA graphics, the default
PS/2 mouse, and `xdos-v0.4.0.iso` attached as an optical drive. This
configuration was verified with VirtualBox 7.2.14 r174565. If the VM shows
a black screen, route COM1 to a file and check for `XDOS-BOOT-ERROR: code 2`
(long mode disabled in the VM); virtual hardware acceleration is not
required. Example commands:

    VBoxManage createvm --name xdos --ostype Other_64 --register
    VBoxManage modifyvm xdos --memory 1024 --vram 42 --graphicscontroller vboxvga \
        --x86-pae=on --x86-long-mode=on --boot1 dvd --boot2 none
    VBoxManage storagectl xdos --name IDE --add ide
    VBoxManage storageattach xdos --storagectl IDE --port 1 --device 0 \
        --type dvddrive --medium xdos-v0.4.0.iso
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
- **Terminal**: opens with `Xdos [Version 0.4.0]` and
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
  running on Xdos!`) and returns to the prompt with `errorlevel` 0. Ctrl+C
  cancels a running `.exe` with exit code 130. `run missing.exe` reports an
  error. Images with an unusable preferred base are relocated to
  `0x140000000` when they carry base relocations. Supported
  `KERNEL32.DLL` imports are `GetStdHandle`, `WriteFile`, `ExitProcess`,
  `GetProcessHeap`, `HeapAlloc`, `HeapFree`, `VirtualAlloc` and
  `VirtualFree`; real Windows apps such as Chrome or VS Code are not
  supported - use the Files app for file management. A `.exe` that faults is
  terminated with exit code 139 while the desktop and shell keep running.
  See [`architecture.md`](architecture.md) for the loader and user-mode
  design and limits.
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

Verified for **v0.4.0** with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`:

- The kernel library builds warning-free, links with `boot/linker.ld`, and
  produces a bootable 31,522,816-byte ISO with `grub-mkrescue` (release
  build without `-TestFixtures`). The release kernel contains no fixture
  names (checked in `build/xdos.bin`; only `hello.exe` is present).
- **QEMU BIOS (i440FX + VGA VBE), 256M**: theme menu with 0.4.0
  label/tagline/background at 1024x768; kernel boots with `framebuffer
  1024x768 @ 0xfd000000 pitch 3072 bpp 24`, `frame allocator: 261628 KiB
  usable, 4028 KiB in use`, `kernel heap: 2048 KiB mapped`, `VFS (ramfs)
  mounted (7 files, 12/25/2026)` and `PS/2 mouse enabled (polled,
  IntelliMouse wheel: yes)`. Desktop (0.4.0 watermark), start menu (0.4.0
  header), Terminal (`Xdos [Version 0.4.0]`, `ver`, `dir /b`, `tree`,
  `hello.exe`), Files/Notepad/Calculator stack, About (Version 0.4.0,
  6168 KiB in use / 261628 KiB usable, 2048 KiB kernel heap),
  Tic-Tac-Toe and 2048 were captured as screenshots; serial log has
  self-test pass, scheduler ticks and no fault/panic.
- **QEMU BIOS, 2G**: allocator reports `2096636 KiB usable, 4028 KiB in
  use`; kernel heap 2048 KiB, VFS 7 files, mouse wheel yes, framebuffer
  1024x768 @ 0xfd000000 24 bpp, desktop compositor, self-test pass and
  scheduler ticks; clean serial log.
- **QEMU UEFI (q35 + OVMF), 256M**: GOP framebuffer `1024x768 @ 0x80000000
  pitch 3072 bpp 24`, allocator `255756 KiB usable, 4032 KiB in use`, 5 PCI
  devices, mouse wheel yes; desktop 0.4.0 captured (`uefi-desktop.png`).
  Terminal `hello.exe` printed the hello line and COM1 logged `Hello from a
  PE32+ Windows executable running on Xdos!` and `[xdos] user process
  exited with code 0`; clean serial log.
- **VirtualBox 7.2.14 r174565, BIOS, 1024 MB RAM / 42 MB VRAM**: VBoxVGA
  framebuffer `1024x768 @ 0xe0000000 pitch 4096 bpp 32`, allocator
  `1048124 KiB usable, 4028 KiB in use`, kernel heap 2048 KiB, 7 PCI
  devices, mouse wheel yes; the 0.4.0 desktop was verified with a
  VirtualBox screenshot at 1024x768, and the serial log shows the self-test,
  scheduler handoff and ticking counter tasks with no fault or panic.
  Interactive Terminal runs were not driven inside VirtualBox.
- **Fixture build (QEMU BIOS 256M, `-TestFixtures`, dev iteration)**:
  `reloc.exe` (relocated, `reloc-ok: base relocations applied`),
  `bigbss.exe` (72 MiB sparse image, `bss-ok`), `memapi.exe` (`heap-ok`,
  `heap2ok`, `valloc!`, `commit!`), `crash.exe` (fault log, exit 139,
  desktop/shell continue) and `spin.exe` (`spin-start`/`spin-done`, exit 0,
  UI responsive) verified; `hello.exe` output streams live with exit 0 and
  repeated runs keep `mem` in use stable. Shell tests on that build verified
  `set /a` compound assignments, `%*`/`%~` modifiers, `if`/`else`/`/i`,
  `setlocal`/`endlocal`, `call :sub` + `exit /b` return and errorlevel,
  `cmd /c`, wildcards, `if errorlevel`, `set /p`, `pause`, `title`, `color`,
  `prompt`, history recall, wheel scroll, `start notepad`, `systeminfo`,
  `tasklist`, `date`/`time`/`vol` and file built-ins. Escapes/redirections
  (`^|`, quotes, `&&`/`||`, `2>`, `2>&1`) were verified in the same
  iteration.
- The v0.3.0 `scheduler::start` interrupt-masking handoff fix remains in
  place; v0.4.0 BIOS 256M, BIOS 2G, UEFI and VirtualBox boots all reached
  the scheduler cleanly.

The **v0.4.0** release ISO checksum matches the published GitHub asset
digest recorded in [`RELEASE.md`](../../RELEASE.md), which also has the
full v0.4.0 problem/fix list and verification matrix. The **v0.3.2** ISO
was the previous feature release (memory, preemption and PE loader patch);
the **v0.3.1** ISO was the positioning/branding patch; the **v0.3.0** ISO
added the first PE32+ `.exe` loader and ring-3 fixes; the **v0.2.1** ISO was
the earlier fixed patch; the **v0.2.0** ISO was the first fixed release;
the **v0.1.0** ISO is marked failed (unbootable in VirtualBox, no visible
boot branding or desktop). Checksums and failure notes for all releases
are kept in `RELEASE.md`.
