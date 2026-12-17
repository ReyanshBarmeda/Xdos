Xdos kernel
===========

Xdos is a from-scratch x86_64 operating system kernel written in `no_std`
Rust, with hand-written GAS assembly for boot and context switching. GRUB
loads it as a Multiboot2 image; the boot stub enters 64-bit long mode and
hands control to Rust, which owns everything from there: memory management,
interrupts, preemptive scheduling, drivers, and a linear-framebuffer text
console. It has zero crates.io dependencies and no external bootloader
crate.

There are several guides for kernel developers and users in the
Documentation/ directory:

* `Documentation/admin-guide/README.md` - overview, building, booting and
  verification
* `Documentation/admin-guide/architecture.md` - boot sequence, subsystems,
  memory layout and known limitations
* `Documentation/process/changes.md` - toolchain and environment requirements

Please read `Documentation/admin-guide/README.md` first.

In order to build the kernel and bootable ISO, use ``make`` on Linux, or
``.\build-windows.ps1 all`` on Windows. To boot it in QEMU right away::

    make run

Prebuilt bootable ISOs are published on the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

Please read the `Documentation/process/changes.md` file, as it contains the
requirements for building and running the kernel, and information about the
problems which may result from toolchain differences.
