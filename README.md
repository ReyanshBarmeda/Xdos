Xdos kernel
===========

Xdos is a from-scratch x86_64 operating system kernel written in `no_std`
Rust, with hand-written GAS assembly for boot and context switching. GRUB
loads it as a Multiboot2 image; the boot stub enters 64-bit long mode and
hands control to Rust, which owns everything from there: memory management,
interrupts, preemptive scheduling, drivers, a linear-framebuffer console,
and a small graphical desktop. It has zero crates.io dependencies and no
external bootloader crate.

Release **0.2.0** is the current fixed release. It boots through a branded
GRUB2 boot menu, shows a graphical boot splash, and starts a full-screen
software-composited desktop with a taskbar, start menu, draggable windows,
and nine built-in applications and games.

![Xdos 0.2.0 desktop](assets/screenshots/desktop.png)

More screenshots: [GRUB boot menu](assets/screenshots/grub-menu.png),
[start menu](assets/screenshots/start-menu.png),
[apps and games](assets/screenshots/apps.png),
[Tic-Tac-Toe](assets/screenshots/tictactoe.png),
[2048](assets/screenshots/games-2048.png).


Release status
--------------

- **v0.2.0 (current, fixed)** - adds the GRUB theme, boot splash, graphical
  desktop, apps and games, 16/24/32 bpp framebuffer support for BIOS VBE and
  UEFI GOP, and improved input. Download
  `xdos-v0.2.0.iso` from the
  [v0.2.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.2.0).
- **v0.1.0 (FAILED - unbootable in VirtualBox)** - superseded. The v0.1.0
  image did not boot in VirtualBox and had no visible bootloader branding,
  logo, or desktop. Do not use it. See the
  [v0.1.0 release](https://github.com/ReyanshBarmeda/Xdos/releases/tag/v0.1.0)
  for the failure notice and
  [`RELEASE.md`](RELEASE.md) for the full release history, checksums and
  verification matrix.

There are several guides for kernel developers and users in the
Documentation/ directory:

* [`Documentation/admin-guide/README.md`](Documentation/admin-guide/README.md)
  - overview, building, booting and verification
* [`Documentation/admin-guide/architecture.md`](Documentation/admin-guide/architecture.md)
  - boot sequence, subsystems, rendering, memory layout and known limitations
* [`Documentation/process/changes.md`](Documentation/process/changes.md)
  - toolchain and environment requirements
* [`RELEASE.md`](RELEASE.md) - release history, ISO checksums and test matrix

Please read `Documentation/admin-guide/README.md` first.


What is in 0.2.0
----------------

- **Branded GRUB2 boot menu** - generated theme with a dark blue/cyan Xdos
  logo, framed menu, countdown progress bar, and Graphical Desktop / Reboot /
  Shut Down entries. Works with both BIOS/VBE and UEFI/GOP GRUB.
- **Graphical boot splash** - dark logo screen with a progress bar drawn by
  the kernel before the desktop starts.
- **Desktop compositor** - wallpaper with logo watermark, desktop icons,
  top panel with Start button, taskbar buttons and uptime clock, start menu,
  draggable/minimizable/closable/focusable windows, software mouse cursor,
  keyboard and mouse routing. Clock ticks repaint only the panel and game
  updates are throttled to about 30 Hz.
- **Applications** - Terminal (the Xdos shell), Files (browse and preview the
  ramfs), Notepad (edit/save `notes.txt`), Calculator, and About Xdos.
- **Games** - Snake (arrows/WASD), Pong (mouse/keyboard), Tic-Tac-Toe
  (mouse or keys 1-9, minimax CPU), and 2048 (arrows/WASD or on-screen
  button).
- **Display support** - 16/24/32 bpp direct-RGB framebuffers with optimised
  fast paths, 1024x768 preferred framebuffer request (colour depth left to
  the firmware), and a VGA text-mode shell fallback if no usable
  framebuffer is present.
- **Shell and VFS** - shared `help`, `apps`, `games`, `run <name>`, `ls`,
  `cat`, `echo`, `clear`, `sysinfo`, `uname`, `whoami`, `uptime`, `ticks`,
  `mem`, `logo`, and `version` commands; ramfs seeded with files for the
  Files and Notepad apps.
- **Input and hardware** - extended PS/2 scancodes (arrow keys, held-key
  tracking), polled PS/2 mouse, PCI device enumeration, timer, ramfs, IPC,
  syscall entry, and the original preemptive scheduler and boot self-test.


Building and running
--------------------

In order to build the kernel and bootable ISO, use `make` on Linux, or
`.\build-windows.ps1 all` on Windows. To build only the ISO on Linux then
boot it in QEMU right away:

    make            # build the kernel and bootable ISO
    make run        # QEMU window + serial in your terminal

On Windows:

    .\build-windows.ps1 all      # build + ISO + headless QEMU boot
    .\build-windows.ps1 iso      # build build\xdos.iso
    .\build-windows.ps1 run      # boot the existing ISO and show serial log

To boot a downloaded release ISO:

    qemu-system-x86_64 -cdrom xdos-v0.2.0.iso -m 256M

For UEFI testing, attach OVMF pflash images to a q35 machine:

    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.2.0.iso -net none

VirtualBox can boot the same ISO (attach it as an optical drive and start
the VM); the image avoids assumptions about a specific VBE layout and
handles 16, 24 and 32 bpp modes.

Prebuilt bootable ISOs are published on the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

Please read the `Documentation/process/changes.md` file, as it contains the
requirements for building and running the kernel, and information about the
problems which may result from toolchain differences.
