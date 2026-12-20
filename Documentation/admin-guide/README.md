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
frame allocator, 64 GiB direct map, page mapper, heap, VFS, shell, GUI
toolkit, applications, a PE32+ `.exe` loader and a ring-3 user mode are all
here in readable form. GRUB does the Multiboot2 loading and draws a branded
Xdos boot menu; the assembly and linker script do the rest.

On boot the kernel runs a self-test (breakpoint exception, heap
alloc/free/realloc, page translation, timer tick check), prints the PCI
device list, brings up the framebuffer and GUI, shows a short graphical boot
splash, spawns tasks (a desktop compositor or a text-mode shell fallback,
plus two counter tasks), and starts the preemptive scheduler. With a usable
linear framebuffer the desktop appears: wallpaper, desktop icons, top panel
with Start button and taskbar, start menu, windows, nine apps/games, and a
Terminal that can load and run PE32+ console executables such as the
bundled `hello.exe`. User tasks own per-task kernel stacks, are preempted by
the timer, and faults in ring 3 terminate only the faulting process.


Boot flow
---------

1. GRUB2 loads the themed menu from `grub.cfg` and `boot/grub/theme/`
   (1024x768 styled background, framed menu, countdown bar, Graphical
   Desktop / Reboot / Shut Down entries, current menu label *Xdos OS 0.3.2 -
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
   PIC, PIT, memory, heap, VFS, IPC, drivers, mouse, framebuffer, GUI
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
    [ ok ] frame allocator: 261628 KiB usable, 3648 KiB in use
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
reported at `0x80000000` with the GOP pitch (255,756 KiB usable, 3,660 KiB
in use at boot), and the same desktop starts. Under VirtualBox (512 MB RAM)
the allocator reports 523,836 KiB usable / 3,648 KiB in use and the VBoxVGA
framebuffer is `1024x768 @ 0xe0000000 pitch 4096 bpp 32`. Framebuffer
physical addresses above 1 GiB are reached through the 64 GiB direct map,
not through low mappings.

When `run hello.exe` (or `run missing.exe`) is executed in the Terminal,
additional COM1 lines appear for a successful run:

    Hello from a PE32+ Windows executable running on Xdos!
    [xdos] user process exited with code 0

If a ring-3 process faults, COM1 instead gets a line such as:

    [xdos] user process fault (pid 3, task 'pe-exe'): page fault at 0x0 (protection violation, write) at rip 0x140001002

and the Terminal reports exit code 139; the kernel and desktop keep
running. The PE metadata and captured program output are shown in the
Terminal window, not on COM1; `serial_println!` logs the exit.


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

The current release is **v0.3.2** (`xdos-v0.3.2.iso`, 24,745,984 bytes,
SHA-256 `52df53adf0c1c8d7806bd698da456d969e37d2c2dea32aa3494b327e8836ba49`).
It is a memory, preemption and PE loader patch on top of v0.3.1: 64 GiB
direct map and frame allocator, per-task kernel stacks, preemptible ring-3
tasks, ring-3 fault isolation, address-space teardown, a sparse and
relocatable PE32+ loader with 8 `KERNEL32.DLL` imports, heap and
`VirtualAlloc` APIs, COM1 boot diagnostics, verified VirtualBox support and
0.3.2 branding/screenshots. Release **v0.3.1** was the previous feature
release (independent-OS positioning and branding); **v0.3.0** added the
initial PE32+ `.exe` loader, Win64 thunks, demo `hello.exe`, shell
`run <file.exe>` and the first ring-3/scheduler/syscall fixes; **v0.2.1**
was the previous fixed patch (faster circle/shadow rendering); **v0.2.0**
was the first fixed release; **v0.1.0** is marked FAILED (unbootable in
VirtualBox) and should not be used.

Boot in QEMU (BIOS/VBE):

    qemu-system-x86_64 -cdrom xdos-v0.3.2.iso -m 256M

Add `-serial stdio` to mirror COM1 output to your terminal, or use `-m 2G`
to test the allocator with 2 GiB of RAM.

Boot in QEMU with UEFI (OVMF) using q35 and pflash firmware:

    cp /usr/share/qemu/edk2-i386-vars.fd ovmf-vars.fd
    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.3.2.iso -net none

Boot in VirtualBox (BIOS): use a fresh 64-bit VM (`Other_64`) with PAE and
long mode enabled, 512 MB RAM, 16 MB VRAM, VBoxVGA graphics, the default
PS/2 mouse, and `xdos-v0.3.2.iso` attached as an optical drive. This
configuration was verified with VirtualBox 7.2.14 r174565. If the VM shows
a black screen, route COM1 to a file and check for `XDOS-BOOT-ERROR: code 2`
(long mode disabled in the VM); virtual hardware acceleration is not
required. Example commands:

    VBoxManage createvm --name xdos --ostype Other_64 --register
    VBoxManage modifyvm xdos --memory 512 --vram 16 --graphicscontroller vboxvga \
        --x86-pae=on --x86-long-mode=on --boot1 dvd --boot2 none
    VBoxManage storagectl xdos --name IDE --add ide
    VBoxManage storageattach xdos --storagectl IDE --port 1 --device 0 \
        --type dvddrive --medium xdos-v0.3.2.iso
    VBoxManage modifyvm xdos --uart1 0x3F8 4 --uartmode1 file /tmp/xdos-serial.log
    VBoxManage startvm xdos --type headless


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
  shows version, display and system info along with the statement "An
  independent x86_64 operating system with zero crates.io dependencies."
- **Games**: Snake (arrows/WASD), Pong (mouse moves paddle; click or keys
  serve), Tic-Tac-Toe (click a cell or press 1-9; `R` restarts; minimax
  CPU), 2048 (arrows/WASD to slide; `R` / New Game button restarts).
- **Windows `.exe` demo**: open Terminal, type `run hello.exe` (or just
  `hello.exe`). Xdos maps the PE32+ image at `0x140000000`, prints its
  metadata and PID, runs `hello.exe` in ring 3 until it calls `ExitProcess`,
  then shows exit code 0 and the captured output. `run missing.exe` reports
  `run: /missing.exe: no such file (try 'ls')`. Images with an unusable
  preferred base are relocated to `0x140000000` when they carry base
  relocations, and the Terminal line notes `, relocated from 0x... (N
  fixups)`. Supported `KERNEL32.DLL` imports are `GetStdHandle`, `WriteFile`,
  `ExitProcess`, `GetProcessHeap`, `HeapAlloc`, `HeapFree`, `VirtualAlloc`
  and `VirtualFree`; real Windows apps such as Chrome or VS Code are not
  supported - use the Files app for file management. A `.exe` that faults
  is terminated with exit code 139 while the desktop and shell keep
  running. See [`architecture.md`](architecture.md) for the loader and
  user-mode design and limits.

The desktop is a full-screen software compositor; there is no hardware
acceleration, so redraws are slower under pure emulation (TCG) than under
KVM or on real hardware.


Verification status
-------------------

Verified for **v0.3.2** with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`:

- The kernel library builds warning-free, links with `boot/linker.ld`, and
  produces a bootable 24,745,984-byte ISO with `grub-mkrescue` (release
  build without `-TestFixtures`). The release kernel contains no fixture
  names (checked with `strings build/xdos.bin`).
- **QEMU BIOS (i440FX + VGA VBE), 256M**: theme menu with 0.3.2
  label/tagline/background at 1024x768; kernel boots with `framebuffer
  1024x768 @ 0xfd000000 pitch 3072 bpp 24` and `frame allocator: 261628
  KiB usable, 3648 KiB in use`. Desktop (0.3.2 watermark), start menu
  (0.3.2 header), Terminal (`Xdos Terminal 0.3.2`, `version` -> `Xdos
  0.3.2`, `cat motd.txt` -> `Xdos 0.3.2`), Files, Notepad, Calculator,
  About (Version 0.3.2, independent-OS line fully visible), 2048 and
  Tic-Tac-Toe were checked with screenshots. In Terminal, `mem` reports
  261628 KiB usable / 4744 KiB in use; `run missing.exe` reports
  `run: /missing.exe: no such file (try 'ls')`; `run hello.exe` reports
  `PE32+ hello.exe: image 0x140000000 (16 KiB), entry 0x140001000, 3
  import(s), pid 2`, exits 0 and prints the hello line; repeated runs
  succeed as pid 3 and pid 4; `mem` afterwards is still 4744 KiB in use.
  The serial log shows every hello output, `[xdos] user process exited
  with code 0`, continued ticks and no panic.
- **QEMU BIOS, 2G**: allocator reports `2096636 KiB usable, 3648 KiB in
  use`; desktop 0.3.2; `mem` reports 2096636 KiB usable / 4744 KiB in use
  before and after `run hello.exe` (exit code 0); clean serial log.
- **QEMU UEFI (q35 + OVMF), 256M**: GOP framebuffer `1024x768 @ 0x80000000
  pitch 3072 bpp 24`, allocator `255756 KiB usable, 3660 KiB in use`;
  desktop 0.3.2 (screenshot); `mem` reports 255756 KiB usable / 4756 KiB
  in use before and after `run hello.exe` (exit code 0); clean serial log.
- **VirtualBox 7.2.14 r174565, BIOS, 512 MB RAM / 16 MB VRAM**: VBoxVGA
  framebuffer `1024x768 @ 0xe0000000 pitch 4096 bpp 32`, allocator
  `523836 KiB usable, 3648 KiB in use`; the 0.3.2 desktop (icons, panel,
  clock, watermark, cursor) was verified with a VirtualBox screenshot at
  1024x768, and the serial log shows the self-test, scheduler handoff and
  ticking counter tasks with no fault or panic. Interactive Terminal runs
  were not driven inside VirtualBox.
- **Fixture build (QEMU BIOS 256M, `-TestFixtures`)**: `reloc.exe` (linked
  at `0x400000`) ran relocated and printed `reloc-ok: base relocations
  applied`; `bigbss.exe` (72 MiB sparse image, 40 MiB `.bss`) printed
  `bss-ok`; `memapi.exe` printed `heap-ok`, `heap2ok`, `valloc!`,
  `commit!`; all exited 0. `crash.exe` triggered
  `[xdos] user process fault (pid 3, task 'pe-exe'): page fault at 0x0
  (protection violation, write) at rip 0x140001002`, exited 139, and a
  following `hello.exe` ran as pid 4 with exit code 0. `spin.exe` printed
  `spin-start`/`spin-done` while being preempted and exited 0 with the UI
  responsive. Repeated `hello.exe` runs kept `mem` in use constant at 4756
  KiB on the fixture build (4744 KiB on the release ISO), and
  `bigbss`/`reloc`/`memapi` runs showed the same baseline.
- The v0.3.0 `scheduler::start` interrupt-masking handoff fix remains in
  place; the v0.3.2 BIOS, 2G, UEFI and VirtualBox boots all reached the
  scheduler cleanly.

The **v0.3.2** release ISO checksum matches the published GitHub asset
digest recorded in [`RELEASE.md`](../../RELEASE.md), which also has the
full v0.3.2 problem/fix list and verification matrix. The **v0.3.1** ISO
was the previous feature release (positioning/branding patch, rebuilt
asset); the **v0.3.0** ISO added the first PE32+ `.exe` loader and ring-3
fixes; the **v0.2.1** ISO was the earlier fixed patch (faster
circle/shadow rendering); the **v0.2.0** ISO was the first fixed release;
the **v0.1.0** ISO is marked failed (unbootable in VirtualBox, no visible
boot branding or desktop). Checksums and failure notes for all releases
are kept in `RELEASE.md`.
