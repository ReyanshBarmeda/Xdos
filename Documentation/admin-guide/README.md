Xdos kernel: getting started
============================

Xdos is a from-scratch x86_64 kernel. Hand-written assembly takes the CPU
from the 32-bit protected mode a Multiboot2 loader hands you, through page
table setup, into 64-bit long mode, then calls into a `no_std` Rust kernel
that owns everything from there.

No `bootloader` crate, no `bootimage`, and zero crates.io dependencies: the
spinlock, VGA driver, serial driver, IDT, GDT, PIC, PIT, keyboard, frame
allocator, page mapper and heap are all here in readable form. GRUB does the
Multiboot2 loading; the assembly and linker script do the rest.

On boot it runs a self-test (breakpoint exception, heap alloc/free/realloc,
page translation, timer tick check), prints the PCI device list, brings up
the framebuffer console and GUI cursor, spawns a few tasks, and echoes your
keystrokes.


Prerequisites
-------------

Linux is the easiest environment to build and run Xdos on:

- Rust nightly with `rust-src` (needed for `-Z build-std`):

      rustup toolchain install nightly
      rustup component add rust-src --toolchain nightly

  The included `rust-toolchain.toml` selects nightly automatically.
- GNU binutils (`as`, `ld`) - standard on Linux.
- `grub-mkrescue` and `xorriso` - `apt install grub-pc-bin xorriso`
- QEMU - `apt install qemu-system-x86`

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
`boot/linker.ld`, and builds `build/xdos.iso` with `grub-mkrescue`.

Expected serial output::

    [xdos] serial up, entering init
    [ ok ] GDT + TSS loaded (incl. ring-3 segments)
    [ ok ] IDT loaded
    [ ok ] PIC remapped, PIT at 100 Hz
    [ ok ] frame allocator: 261628 KiB usable, 1184 KiB in use
    [ ok ] kernel heap: 1024 KiB mapped
    [ ok ] syscalls enabled (amd64 syscall/sysret)
    [ ok ] VFS (ramfs) mounted
    [ ok ] IPC queue (32 slots)
    [ ok ] driver framework ready
    [ ok ] PCI: 6 device(s)
    [ ok ] PS/2 mouse enabled (polled)
    [ ok ] framebuffer 1280x800 @ 0xfd000000 pitch 5120 bpp 32
    [ ok ] GUI compositor (framebuffer + cursor)
    [ ok ] net layer stub (no NIC bound)
    [ ok ] interrupts enabled
    EXCEPTION: BREAKPOINT at 0x...
    [ ok ] self-test passed
    [ ok ] timer ticking (5 ticks in ~50 ms)
    [ ok ] 3 tasks spawned, handing off to scheduler
    Xdos ready. Type something:

The same lines are rendered in the graphical framebuffer console, below the
blue title bar. `println!` writes to both the console and COM1;
`serial_println!` writes to COM1 only.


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
`qemu-system-x86_64` for the ISO and boot test. See
`Documentation/process/changes.md` for the full setup.


Booting a prebuilt ISO
----------------------

Download the latest ISO from the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

Then boot it in QEMU::

    qemu-system-x86_64 -cdrom xdos-v0.1.0.iso -m 256M

Add `-serial stdio` to mirror COM1 output to your terminal.


Verification status
-------------------

Built and booted in QEMU (BIOS, GRUB2, 1280x800 framebuffer, 256 MiB RAM):

- The kernel library builds warning-free with `rustc 1.102.0-nightly`
  (`cargo -Zjson-target-spec build --release`), links against the Multiboot2
  linker script, and builds a bootable ISO with `grub-mkrescue`.
- Boot log reaches the scheduler; the two counter tasks interleave on serial.
- Self-test passes: breakpoint exception, heap alloc/free/realloc, page
  translation, PIT timer ticking.
- PCI scan finds the six QEMU devices (host bridge, ISA bridge, IDE, ACPI,
  VGA, e1000) via 32-bit config-space I/O.
- The framebuffer console shows the full boot log and echoes typed input;
  scrolling and the mouse pointer were checked with QEMU screenshots.
- The v0.1.0 release ISO passed the same boot test and its SHA-256 matches
  the GitHub asset digest.
