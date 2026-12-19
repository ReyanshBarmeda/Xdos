Xdos kernel: getting started
============================

Xdos is a from-scratch x86_64 kernel. Hand-written assembly takes the CPU
from the 32-bit protected mode a Multiboot2 loader hands you, through page
table setup, into 64-bit long mode, then calls into a `no_std` Rust kernel
that owns everything from there.

No `bootloader` crate, no `bootimage`, and zero crates.io dependencies: the
spinlock, VGA driver, serial driver, IDT, GDT, PIC, PIT, keyboard, mouse,
frame allocator, page mapper, heap, VFS, shell, GUI toolkit, applications,
a minimal PE32+ `.exe` loader and a tiny ring-3 user mode are all here in
readable form. GRUB does the Multiboot2 loading and draws a branded Xdos
boot menu; the assembly and linker script do the rest.

On boot the kernel runs a self-test (breakpoint exception, heap
alloc/free/realloc, page translation, timer tick check), prints the PCI
device list, brings up the framebuffer and GUI, shows a short graphical boot
splash, spawns tasks (a desktop compositor or a text-mode shell fallback,
plus two counter tasks), and starts the preemptive scheduler. With a usable
linear framebuffer the desktop appears: wallpaper, desktop icons, top panel
with Start button and taskbar, start menu, windows, nine apps/games, and a
Terminal that can load and run small PE32+ console executables such as the
bundled `hello.exe`.


Boot flow
---------

1. GRUB2 loads the themed menu from `grub.cfg` and `boot/grub/theme/`
   (1024x768 styled background, framed menu, countdown bar, Graphical
   Desktop / Reboot / Shut Down entries, current menu label *Xdos OS 0.3.0 -
   Graphical Desktop*). The menu times out after 5 seconds.
2. GRUB loads `/boot/xdos.bin` as a Multiboot2 image. The kernel header asks
   for a 1024x768 framebuffer with no fixed colour depth; GRUB selects the
   nearest supported mode (24 or 32 bpp on typical BIOS VBE and UEFI GOP
   firmware, 16 bpp also supported by the kernel).
3. `boot/boot.S` verifies Multiboot2/CPUID/long-mode support, identity-maps
   the first 1 GiB, enables PAE + long mode + paging, and jumps to 64-bit
   code. The kernel initialises GDT/TSS, IDT, PIC, PIT, memory, heap, VFS,
   IPC, drivers, mouse, framebuffer, GUI subsystem and networking stub.
4. After interrupts are enabled and the self-test passes, the kernel draws
   the graphical boot splash, then spawns the desktop task and hands off to
   the preemptive scheduler. If no drawable linear framebuffer is usable,
   it spawns the text-mode shell task instead.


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
  `python tools/gen-grub-theme.py`, and rebuilds the demo PE executable
  with `python tools/make-demo-exe.py`. The generated PNGs, `theme.txt`
  and `assets/exe/hello.exe` are checked into the repository.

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
    [ ok ] frame allocator: 261628 KiB usable, 1272 KiB in use
    [ ok ] kernel heap: 1024 KiB mapped
    [ ok ] syscalls enabled (amd64 syscall/sysret)
    [ ok ] VFS (ramfs) mounted
    [ ok ] IPC queue (32 slots)
    [ ok ] driver framework ready
    [ ok ] PCI: 6 device(s)
           00:00.0 8086:1237 class 06/00
           00:01.0 8086:7000 class 06/01
           00:01.1 8086:7010 class 01/01
           00:01.3 8086:7113 class 06/80
           00:02.0 1234:1111 class 03/00
           00:03.0 8086:100e class 02/00
    [ ok ] PS/2 mouse enabled (polled)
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
reported at `0x80000000` with the GOP pitch, and the same desktop starts.

When `run hello.exe` (or `run missing.exe`) is executed in the Terminal,
additional COM1 lines appear for a successful run:

    Hello from a PE32+ Windows executable running on Xdos!
    [xdos] user process exited with code 0

The PE metadata and captured program output are shown in the Terminal
window, not on COM1; `serial_println!` logs the exit.


Windows build
-------------

A standalone Windows build script is included:

::

    .\build-windows.ps1 all      # assemble + cargo build + link + ISO + headless QEMU boot
    .\build-windows.ps1 build    # kernel ELF only (build\xdos.bin)
    .\build-windows.ps1 iso      # kernel ELF + bootable ISO (build\xdos.iso)
    .\build-windows.ps1 run      # boot existing ISO and print serial log tail
    .\build-windows.ps1 clean    # remove build\ and target\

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

The current release is **v0.3.0** (`xdos-v0.3.0.iso`), a feature release on
top of v0.2.1 that adds the PE32+ `.exe` loader, Win64 API thunks, demo
`hello.exe`, shell `run <file.exe>`, and the required ring-3 / scheduler /
syscall fixes. Release **v0.2.1** was the previous fixed patch (faster
circle/shadow rendering); **v0.2.0** was the first fixed release; **v0.1.0**
is marked FAILED (unbootable in VirtualBox) and should not be used.

Boot in QEMU (BIOS/VBE)::

    qemu-system-x86_64 -cdrom xdos-v0.3.0.iso -m 256M

Add `-serial stdio` to mirror COM1 output to your terminal.

Boot in QEMU with UEFI (OVMF) using q35 and pflash firmware::

    cp /usr/share/qemu/edk2-i386-vars.fd ovmf-vars.fd
    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.3.0.iso -net none

Boot in VirtualBox (BIOS): create a 64-bit VM, attach `xdos-v0.3.0.iso` to
the optical drive, and start it. The image asks for a standard VBE/GOP mode
and handles 16, 24 and 32 bpp direct-RGB framebuffers, including the 24 bpp
modes VirtualBox exposes. Enable the VM's PS/2 mouse (the default) for
pointer input.


Using the desktop
-----------------

- **Start menu**: click the Xdos button at the top-left, then click an app
  or game (hover highlights a row).
- **Desktop icons**: single click launches the app.
- **Windows**: drag the title bar to move; `-` minimizes to the taskbar;
  `x` closes; clicking a window or taskbar button focuses/restores it.
- **Start menu apps**: Terminal runs the shell; Files browses the ramfs and
  previews files (including `hello.exe`, 2,560 bytes); Notepad edits and
  saves `/notes.txt`; Calculator supports mouse and keyboard input; About
  shows version, display and system info.
- **Games**: Snake (arrows/WASD), Pong (mouse moves paddle; click or keys
  serve), Tic-Tac-Toe (click a cell or press 1-9; `R` restarts; minimax
  CPU), 2048 (arrows/WASD to slide; `R` / New Game button restarts).
- **Windows `.exe` demo**: open Terminal, type `run hello.exe` (or just
  `hello.exe`). Xdos maps the PE32+ image at `0x140000000`, prints its
  metadata and PID, runs `hello.exe` in ring 3 until it calls `ExitProcess`,
  then shows exit code 0 and the captured output. `run missing.exe` reports
  `no such file`. Supported imports are `GetStdHandle`, `WriteFile` and
  `ExitProcess` from `KERNEL32.DLL` only; real Windows apps such as Chrome
  or VS Code are not supported - use the Files app for file management.
  See [`architecture.md`](architecture.md) for the loader and user-mode
  design and limits.

The desktop is a full-screen software compositor; there is no hardware
acceleration, so redraws are slower under pure emulation (TCG) than under
KVM or on real hardware.


Verification status
-------------------

Verified for **v0.3.0** in QEMU with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`:

- The kernel library builds warning-free (`cargo -Zjson-target-spec build
  --release`), links with `boot/linker.ld`, and produces a bootable ISO with
  `grub-mkrescue`.
- **QEMU BIOS (i440FX + VGA VBE)**: GRUB theme menu renders at 1024x768
  with the 0.3.0 label; kernel boots with `framebuffer 1024x768 @
  0xfd000000 pitch 3072 bpp 24`. Boot splash, desktop (0.3.0 watermark),
  start menu, Terminal, Files, Notepad, Calculator, 2048, Tic-Tac-Toe,
  window manager, taskbar focus and clock were checked with QEMU
  screenshots. `run hello.exe` shows the PE metadata
  (`0x140000000`, 16 KiB, entry `0x140001000`, 3 imports, pid 2), exit code
  0 and the `Hello from a PE32+ Windows executable running on Xdos!`
  output. `run missing.exe` reports `no such file`; a second `run hello.exe`
  succeeds as pid 3; the desktop and apps remain usable after the user task
  exits. The serial log contains the hello output,
  `[xdos] user process exited with code 0`, continued counter ticks and no
  panic.
- **QEMU UEFI (q35 + OVMF)**: GRUB theme menu (0.3.0); kernel boots via
  GOP with `framebuffer 1024x768 @ 0x80000000 pitch 3072 bpp 24`; desktop
  renders and `run hello.exe` in Terminal produces the same output and exit
  code 0 with a clean serial log.
- Boot log reaches the scheduler after `scheduler::start` now masks
  interrupts across the handoff; repeated BIOS and UEFI boots were clean.
  The two counter tasks interleave on serial; the self-test passes
  (breakpoint exception, heap alloc/free/realloc, page translation, PIT
  timer ticking).
- **VirtualBox**: not available in the build/test environment, so VirtualBox
  was not executed directly. The v0.1.0 failure is addressed by using a
  standard GRUB2 setup, leaving colour depth to the firmware, and adding
  16/24/32 bpp support. Report any remaining VirtualBox issue with your VM
  settings and serial log (`-serial file:serial.log` equivalent/com1 log).
- The v0.3.0 release ISO passes the same boot test and its SHA-256 matches
  the GitHub asset digest recorded in `RELEASE.md`.

The **v0.2.1** ISO was the previous fixed patch (faster circle/shadow
rendering, 0.2.1 branding). The **v0.2.0** ISO was the first fixed release
(same desktop and apps, slower redraws under emulation, older 0.2.0
labels). The previous **v0.1.0** ISO is marked as failed: it was unbootable
in VirtualBox and lacked visible boot branding and a desktop. Checksums
and failure notes are kept in `RELEASE.md` for reference.
