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

No `bootloader` crate, no `bootimage`, and zero crates.io dependencies. The
kernel owns the spinlock, VGA and serial drivers, IDT, GDT, PIC, PIT,
keyboard, mouse, RTC, frame allocator, 64 GiB direct map, page mapper,
heap, VFS, boot initrd, IPC channels, shared display backbuffer, input
event queue, a PE32+ `.exe` loader, ring-3 user mode and the native syscall
ABI. The Zeybros crates in `zeybros/` supply the ring-3 side: the ABI
crate, runtime, graphics toolkit, command interpreter, apps and the Zeybros
Desktop compositor. There is no desktop, app, shell, console mirror or GUI
toolkit in the kernel. GRUB does the Multiboot2 loading (kernel plus the
`XINITRD1` initrd module) and draws a branded Xdos boot menu; the assembly
and linker script do the rest.

On boot the kernel runs a self-test (breakpoint exception, heap
alloc/free/splice, page translation, timer tick check), prints the PCI
device list, initializes the framebuffer, the shared display backbuffer and
the input queue, mounts the initrd, logs the version banner and spawns two
ring-3 programs: `/bin/zeybros-smoke` as pid 2 (a 207-check ABI self-test)
and `/bin/zeybros-desktop` as pid 3. It then hands off to the preemptive
scheduler and never returns to kernel code. `zeybros-desktop` maps the
shared XRGB8888 backbuffer, draws the Zeybros Desktop 0.1.0 (wallpaper,
icon grid, panel with start button, taskbar and clock, start menu, windows,
software cursor) and hosts the nine ring-3 apps and games: Terminal, Files,
Notepad, Calculator, About, Snake, Pong, Tic-Tac-Toe and 2048. The Terminal
is backed by `zeybros-shell` and can manage the in-memory filesystem and
run ELF and PE32+ programs such as the bundled `hello.exe`. User tasks own
per-task kernel stacks, are preempted by the timer, and faults in ring 3
terminate only the faulting process.


Repository layout
-----------------

The repository is a Cargo workspace (`.cargo/config.toml` selects the
`x86_64-xdos` target and `build-std`) with a strict kernel/userland split:

- `kernel/` - the Xdos kernel package (`xdos` 0.6.0): `kernel/boot/*.S`,
  the linker script, `kernel/x86_64-xdos.json` and `kernel/src/`. Its only
  Cargo feature is `test-fixtures` (dev-only fixture `.exe` embedding).
- `zeybros/` - Zeybros, the OS/userland layer built on Xdos:
  `zeybros/abi/` (`zeybros-abi`: canonical syscall numbers, errno values
  and `#[repr(C)]` ABI types), `zeybros/runtime/` (`zeybros-runtime`),
  `zeybros/gfx/` (`zeybros-gfx`), `zeybros/shell/` (`zeybros-shell`),
  `zeybros/apps/` (`zeybros-apps`), `zeybros/desktop/` (`zeybros-desktop`)
  and `zeybros/smoke/` (`zeybros-smoke`, the `no_std` ring-3 ELF self-test
  packed into the boot initrd).
- `distro/` - `grub.cfg` and the generated GRUB theme (`distro/theme/`),
  staged into the ISO under `/boot/grub/`.
- `assets/`, `tools/`, `Documentation/` - font, test executables and
  screenshots; generators for the GRUB theme, `.exe` fixtures and the
  `XINITRD1` initrd (`tools/make-initrd.py`); docs.

Root `Cargo.toml` defines the workspace; member manifests live in
`kernel/Cargo.toml` and `zeybros/*/Cargo.toml`. `zeybros-smoke` and
`zeybros-desktop` link at `0x40000000` with their own linker scripts.
`tools/make-initrd.py` packs both into `build/zeybros.initrd` as
`/bin/zeybros-smoke` and `/bin/zeybros-desktop`.


Boot flow
---------

1. GRUB2 loads the themed menu from `distro/grub.cfg` and `distro/theme/`
   (1024x768 styled background, framed menu, countdown bar, Graphical
   Desktop / Reboot / Shut Down entries, current menu label *Xdos OS 0.6.0 -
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
   heap, syscalls, VFS + initrd, IPC, drivers, PCI, mouse, framebuffer,
   display backbuffer, input queue and networking stub.
4. After interrupts are enabled and the self-test passes, the kernel spawns
   `/bin/zeybros-smoke` as pid 2 and `/bin/zeybros-desktop` as pid 3 when
   the initrd mounted them, logs `2 tasks spawned, handing off to
   scheduler`, and calls `scheduler::start()`. Every task gets its own
   16 KiB kernel stack and 16-byte-aligned FPU state (saved/restored with
   `FXSAVE64`/`FXRSTOR64`); ring-3 tasks are scheduled round-robin,
   preempted at 100 Hz and block/wake on child exit, channel I/O, input
   events and sleep deadlines. The kernel runs no desktop, shell,
   applications or counter tasks of its own.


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
- Python 3 is required for the build: `tools/make-initrd.py` packs the two
  ring-3 ELFs into `build/zeybros.initrd`. The optional asset generators
  regenerate the GRUB theme assets (`python tools/gen-grub-theme.py`),
  rebuild the demo PE executable (`python tools/make-demo-exe.py`) and
  build the development regression fixtures (`python tools/make-test-exes.py`).
  The generated PNGs, `theme.txt` and `assets/exe/*.exe` are checked into
  the repository; the test fixtures are compiled into ramfs only when the
  `test-fixtures` Cargo feature is enabled (`build-windows.ps1
  -TestFixtures`), never in release ISOs.

On Windows, see the "Windows build" section below.


Build and run on Linux
----------------------

::

    make              # build the kernel, Zeybros userland and ISO
    make run          # QEMU window + serial in your terminal
    make run-serial   # serial only, no window - good over SSH
    make debug        # QEMU waits for gdb on :1234
    make clean

The build assembles `kernel/boot/*.S`, compiles the Rust static library with
`cargo -Zjson-target-spec build --release -p xdos`, links the Multiboot2
ELF with `kernel/boot/linker.ld`, builds the ring-3 `zeybros-smoke` and
`zeybros-desktop` ELFs with their linker scripts, packs both into
`build/zeybros.initrd` with `tools/make-initrd.py`, then builds
`build/xdos.iso` with `grub-mkrescue`. The ISO tree contains
`/boot/xdos.bin`, `/boot/zeybros.initrd`, `/boot/grub/grub.cfg` and the
copied `/boot/grub/theme/` assets; `grub-mkrescue` supplies its own GRUB
core and `unicode.pf2` font. The demo `hello.exe` is embedded into the
kernel (ramfs) via `include_bytes!`, so it needs no separate staging step.

Expected serial output (QEMU BIOS, 1024x768x24 VBE, release ISO)::

                       ##   ##  ######    #####    ######
                        ## ##   ##   ##  ##   ##  ##
                         ###    ##   ##  ##   ##  #####
                         ###    ##   ##  ##   ##       ##
                        ## ##   ##   ##  ##   ##  ##   ##
                       ##   ##  ######    #####    #####

    [xdos] serial up, entering init
    [xdos] Xdos 0.6.0 - build 108 (aef5a4c)
    [ ok ] GDT + TSS loaded (incl. ring-3 segments)
    [ ok ] IDT loaded
    [ ok ] PIC remapped, PIT at 100 Hz
    [ ok ] frame allocator: 261628 KiB usable, 4016 KiB in use
    [ ok ] kernel heap: 2048 KiB mapped
    [ ok ] syscalls enabled (amd64 syscall/sysret)
    [ ok ] VFS (ramfs) mounted (7 files, 01/1/2027)
    [ ok ] initrd: 2 files (222 KiB) mounted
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
    [ ok ] net layer stub (no NIC bound)
    [ ok ] interrupts enabled
    EXCEPTION: BREAKPOINT at 0x150d1e
    [ ok ] self-test passed
    [ ok ] timer ticking (5 ticks in ~50 ms)
    [ ok ] zeybros-smoke spawned as pid 2
    [ ok ] zeybros-desktop spawned as pid 3
    [ ok ] 2 tasks spawned, handing off to scheduler
    [zeybros-smoke] start
    hellozeybros-desktop: display 1024x768 stride 1024 (build 108 (aef5a4c))
    [xdos] user process exited with code 0
    [xdos] user process exited with code 7
    Hello from a PE32+ Windows executable running on Xdos!
    [xdos] user process exited with code 0
    [xdos] user process fault (pid 8, task '/bin/zeybros-smoke'): page fault at 0x10 (protection violation, write) at rip 0x40003f32
    [zeybros-smoke] PASS checks=207 passed=207 failed=0
    [xdos] user process exited with code 0

(`hellozeybros-desktop:` on one line is just the smoke suite's raw `hello`
bytes racing with the desktop's own startup line on COM1; both processes
are running concurrently.) The smoke suite's deliberately faulting
`--fault` child logs the ring-3 page fault shown above and the suite keeps
running. The smoke child spawned by the suite prints the PE greeting and
exits 0; a `--echo` helper exits 7.

The same early boot log is written to the VGA text buffer and mirrored to
COM1; `println!` writes to both, `serial_println!` writes to COM1 only.
There is no graphical boot splash and no framebuffer text console mirror in
0.6.0; once `zeybros-desktop` starts it owns the shared backbuffer and
presents frames through `display_present`. Under UEFI/OVMF the PCI list
differs (5 devices on q35), the framebuffer is reported at `0x80000000`
with the GOP pitch (255,756 KiB usable, 4,020 KiB in use at boot), and the
same desktop starts. Under VirtualBox the framebuffer is VBoxVGA
`1024x768 @ 0xe0000000 pitch 4096 bpp 32`; VirtualBox was verified for
v0.4.1 and has not been re-run for v0.6.0. Framebuffer physical addresses
above 1 GiB are reached through the 64 GiB direct map, not through low
mappings.

When `hello.exe` is typed in the Terminal, the child's output is captured
over a channel and printed in the Terminal window after it exits; COM1
logs the program's bytes followed by:

    [xdos] user process exited with code 0

If a ring-3 process faults, COM1 instead gets a line such as:

    [xdos] user process fault (pid 3, task 'pe-exe'): page fault at 0x0 (protection violation, write) at rip 0x140001002

and the parent sees exit code 139; the kernel and desktop keep running.


Windows build
-------------

A standalone Windows build script is included:

::

    .\build-windows.ps1 all                 # assemble + cargo build + link + initrd + ISO + headless QEMU boot
    .\build-windows.ps1 build               # kernel ELF only (build\xdos.bin)
    .\build-windows.ps1 iso                 # kernel ELF + Zeybros userland + bootable ISO (build\xdos.iso)
    .\build-windows.ps1 iso -TestFixtures   # DEV ONLY: ISO that also embeds the regression .exe fixtures
    .\build-windows.ps1 run                 # boot existing ISO and print serial log tail
    .\build-windows.ps1 clean               # remove build\ and target\

Release ISOs are built **without** `-TestFixtures`. `-TestFixtures` enables
the Cargo feature `test-fixtures`, which embeds eleven regression fixtures
from `tools/make-test-exes.py` into ramfs: `reloc.exe`, `bigbss.exe`,
`memapi.exe`, `crash.exe`, `spin.exe`, `console.exe`, `stdin.exe`,
`envcwd.exe`, `fileapi.exe`, `find.exe`, `clock.exe`. The release ISO
embeds only `hello.exe` (verified: none of the fixture names appear in the
release kernel). There is no `-Minimal` switch or kernel profile selection.

It uses the `nightly-x86_64-pc-windows-gnu` host toolchain, Zig's bundled
Clang (`pip install ziglang`) for `kernel/boot/*.S`, `rust-lld` for linking, and an
Alpine WSL distro with `grub`, `grub-bios`, `xorriso`, `mtools` and
`qemu-system-x86_64` for the ISO and boot test. The script also builds
`zeybros-smoke` and `zeybros-desktop`, packs `build/zeybros.initrd` with
`tools/make-initrd.py` and copies it into the ISO as
`/boot/zeybros.initrd`. The script copies `distro/theme/` into the ISO
alongside `distro/grub.cfg`. `hello.exe` is embedded in the kernel binary,
so the Windows build path needs no extra staging for it. See
`Documentation/process/changes.md` for the full setup.


Booting a prebuilt ISO
----------------------

Download the latest ISO from the releases page:

    https://github.com/ReyanshBarmeda/Xdos/releases

The current release is **v0.6.0** (`xdos-v0.6.0.iso`, 28,887,040 bytes,
SHA-256 `59328fefd321d60b0093c4f42e5210c0cdedc879753909856f8ac99c4c98fcab`).
It moves the desktop out of the kernel into ring 3: the kernel's GUI, apps,
cmd layer, shell, console mirror and GUI font are deleted along with the
`compat`/`minimal` profiles, and `kernel_main` spawns only
`/bin/zeybros-smoke` and `/bin/zeybros-desktop`. New `zeybros-runtime`,
`zeybros-gfx`, `zeybros-shell`, `zeybros-apps` and `zeybros-desktop`
crates provide the ring-3 compositor (9 apps/games) and Terminal shell.
The native ABI adds `SYS_CLOCK`, `SYS_OPEN_FLAGS`, file writes, `SYS_STAT`,
`SYS_READDIR`, `SYS_MKDIR`, `SYS_UNLINK`, `SYS_RMDIR`, `SYS_RENAME` and
`SYS_SLEEP`; key releases reach ring 3; Win32 console I/O follows the
process handle table so Terminal-launched PE children get captured
stdout/stderr; the build embeds the real git commit count and short hash
(`build 108 (aef5a4c)`); and `zeybros-smoke` grew to 207 checks. The
release ISO was built from commit `aef5a4c` (build 108); the `v0.6.0` tag
adds only release documentation and refreshed screenshots. Carried
forward: 50 `KERNEL32.DLL` imports, the PE32+ loader, 64 GiB direct map
and frame allocator, preemptible ring-3 processes, channels, `mmap`, the
hierarchical ramfs and the eleven `-TestFixtures` regression `.exe`s (not
in release ISOs). See [`../../RELEASE.md`](../../RELEASE.md) for the full
ABI table, problem/fix notes and verification matrix.

Release **v0.5.0** was the Zeybros ring-3 ABI and boot initrd release
(workspace split, per-process handles, channels, display/input syscalls,
103-check smoke test, `compat`/`minimal` profiles); **v0.4.1** was the
Win32 console and file APIs release; **v0.4.0** was the Terminal, cmd.exe
shell and in-memory filesystem release; **v0.3.2** was the 64 GiB memory,
preemption and PE loader release (fault isolation, sparse/relocatable
loader, 8 imports, heap/`VirtualAlloc`, VirtualBox and COM1 boot
diagnostics); **v0.3.1** was the positioning/branding patch; **v0.3.0**
added the first PE32+ `.exe` loader, Win64 thunks, demo `hello.exe`, shell
`run <file.exe>` and ring-3/scheduler/syscall fixes; **v0.2.1** was the
previous fixed patch (faster circle/shadow rendering); **v0.2.0** was the
first fixed release; **v0.1.0** is marked FAILED (unbootable in VirtualBox)
and should not be used.

Boot in QEMU (BIOS/VBE):

    qemu-system-x86_64 -cdrom xdos-v0.6.0.iso -m 256M

Add `-serial stdio` to mirror COM1 output to your terminal, or use `-m 2G`
to test the allocator with 2 GiB of RAM.

Boot in QEMU with UEFI (OVMF) using q35 and pflash firmware:

    cp /usr/share/qemu/edk2-i386-vars.fd ovmf-vars.fd
    qemu-system-x86_64 -machine q35 -m 256M \
        -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
        -drive if=pflash,format=raw,file=ovmf-vars.fd \
        -cdrom xdos-v0.6.0.iso -net none

Boot in VirtualBox (BIOS): use a fresh 64-bit VM (`Other_64`) with PAE and
long mode enabled, 1024 MB RAM, 42 MB VRAM, VBoxVGA graphics, the default
PS/2 mouse, and `xdos-v0.6.0.iso` attached as an optical drive. This
configuration was verified with VirtualBox 7.2.14 r174565 for v0.4.1 but
was not re-run for v0.5.0 or v0.6.0. If the VM shows a black screen, route
COM1 to a file and check for `XDOS-BOOT-ERROR: code 2` (long mode disabled
in the VM); virtual hardware acceleration is not required. Example
commands:

    VBoxManage createvm --name xdos --ostype Other_64 --register
    VBoxManage modifyvm xdos --memory 1024 --vram 42 --graphicscontroller vboxvga \
        --x86-pae=on --x86-long-mode=on --boot1 dvd --boot2 none
    VBoxManage storagectl xdos --name IDE --add ide
    VBoxManage storageattach xdos --storagectl IDE --port 1 --device 0 \
        --type dvddrive --medium xdos-v0.6.0.iso
    VBoxManage modifyvm xdos --uart1 0x3F8 4 --uartmode1 file /tmp/xdos-serial.log
    VBoxManage startvm xdos --type headless


Using the desktop
-----------------

- **Zeybros Desktop 0.1.0** runs in ring 3 as `/bin/zeybros-desktop` (pid
  3). It draws into the shared XRGB8888 backbuffer and presents damaged
  rectangles through `SYS_DISPLAY_PRESENT`.
- **Start menu**: click the Zeybros button at the top-left, then click an
  app or game. The menu lists Terminal, Files, Notepad, Calculator and
  About, then a GAMES header with Snake, Pong, Tic-Tac-Toe and 2048.
- **Desktop icons**: single click launches the app (or focuses it if open).
  There are 9 icons in a 4-column grid.
- **Windows**: drag the title bar to move; `-` minimizes to the taskbar;
  the square maximizes/restores (double-clicking the title bar also toggles
  maximize); `x` closes; clicking a window or taskbar button focuses or
  restores it. The panel clock shows RTC wall-clock time from `SYS_CLOCK`.
  One window per app is kept; launching an open app restores and focuses
  it.
- **Terminal**: opens with `Zeybros Terminal 0.1.0 (build 108 (aef5a4c))`
  and the `~> ` prompt. Type `help` for the built-in list. Try `ver`, `ls`,
  `cd Documents`, `cat readme.txt`, `write out.txt hello`, `mkdir tmp2`,
  `date`, `time`, `uptime`, `echo hi`, `clear`, `exit`. The line editor
  supports arrows, Home/End/Delete, history (Up/Down), Ctrl+L/C/U,
  PageUp/PageDown and mouse-wheel scrollback. Programs run as ring-3
  children and their captured stdout/stderr is printed after exit, with
  `[exit N]` for non-zero statuses. Output is not streamed live while the
  child runs; stdin is closed for children and there is no Ctrl+C
  cancellation yet.
- **Terminal shell limits**: built-ins are `help`, `ver`/`version`/`about`,
  `echo`, `pwd`, `cd`, `ls`/`dir`, `cat`/`type`, `mkdir`/`md`, `rmdir`/`rd`,
  `rm`/`del`/`erase`, `touch`, `mv`/`move`/`rename`/`ren`, `write FILE
  TEXT...`, `date`, `time`, `uptime`, `sleep MS`, `clear`/`cls`,
  `exit`/`quit`. There are no pipes, redirections, wildcards, environment
  variables, batch scripts, command chaining or Tab completion.
- **Windows `.exe` demos**: in Terminal, type `hello.exe`. The shell
  resolves it in the cwd or `/bin`, spawns it as a ring-3 PE32+ process
  with channel-backed stdio, waits for it and prints
  `Hello from a PE32+ Windows executable running on Xdos!`. COM1 logs the
  program's bytes and `[xdos] user process exited with code 0`. Images
  with an unusable preferred base are relocated to `0x140000000` when they
  carry base relocations. Xdos implements 50 `KERNEL32.DLL` imports:
  console output and input (`WriteConsoleA/W`, `ReadConsoleA`, stdin
  `ReadFile`, console modes, `GetConsoleScreenBufferInfo`,
  `SetConsoleTextAttribute`), process startup (`GetCommandLineA/W`,
  `GetStartupInfoA/W`, process/thread IDs, `GetModuleFileNameA`),
  environment and cwd (`Get/SetEnvironmentVariableA/W`,
  `Get/SetCurrentDirectoryA/W`), files (`CreateFileA/W`, `ReadFile`,
  `WriteFile`, `SetFilePointer`, `GetFileSize`, `CloseHandle`,
  `GetFileAttributesA`, `DeleteFileA`, `CreateDirectoryA`), wildcard search
  (`FindFirstFileA`/`FindNextFileA`/`FindClose`), last error, tick counts,
  QPC, `Sleep`, `GetSystemTime`/`GetLocalTime`, and heap/`VirtualAlloc`.
  Real Windows apps such as Chrome or VS Code are still not supported (no
  DLL loader, threads, SEH or GUI/user32 APIs) - use the Files app or the
  Terminal for file management; PE file changes land in the in-memory ramfs.
  A `.exe` that faults is terminated with exit code 139 while the desktop
  and kernel keep running. See [`../../RELEASE.md`](../../RELEASE.md) for
  the exact API table/limits and [`architecture.md`](architecture.md) for
  the loader and user-mode design.
- **Other apps and games**: **Files** browses folders and previews/creates
  files (including `hello.exe`, 2,560 bytes; the folder hint reads `Folder -
  press Enter to open`); **Notepad** edits and saves
  `/home/admin/notes.txt` (and creates new files); **Calculator** supports
  mouse and keyboard input; **About** shows Zeybros version 0.1.0, build
  number and hash, RTC clock, display, input, boot and app/game information.
  **Snake** (arrows/WASD), **Pong** (mouse moves paddle; click or keys
  serve), **Tic-Tac-Toe** (click a cell or press 1-9; `R` restarts; minimax
  CPU) and **2048** (arrows/WASD to slide; `R` / New Game button restarts).
- **In-memory filesystem**: ramfs is hierarchical (case-insensitive paths,
  folders, attributes, timestamps, 16 MiB volume stats, label `XDOS`),
  seeded with `/home/admin` (`Documents/welcome.txt`, `readme.txt`,
  `notes.txt`, `hello.exe`), `/etc/motd`, `/tmp`, `/bin`, legacy root
  `readme.txt`/`motd.txt`, and the two initrd programs in `/bin`. It resets
  on reboot.

The desktop is a full-screen software compositor; there is no hardware
acceleration or vsync, so redraws are slower under pure emulation (TCG)
than under KVM or on real hardware. The desktop sleeps about 8 ms between
idle input polls and presents only damaged regions; the Terminal blocks
while a child program runs.


Verification status
-------------------

Verified for **v0.6.0** with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`:

- The kernel library, `zeybros-smoke` and `zeybros-desktop` build cleanly
  and produce a bootable 28,887,040-byte ISO with `grub-mkrescue` (release
  build without `-TestFixtures`). The build stamps
  `commit aef5a4c, count 108`; `build/zeybros.initrd` is 228,118 bytes
  (2 files, `/bin/zeybros-smoke` and `/bin/zeybros-desktop`).
  `build/xdos.bin` contains `Xdos 0.6.0`, `Welcome to Xdos 0.6.0`,
  `hello.exe`, `zeybros-smoke` and `zeybros-desktop`, no `0.5.0` string and
  no fixture `.exe` names. The ISO SHA-256 is
  `59328fefd321d60b0093c4f42e5210c0cdedc879753909856f8ac99c4c98fcab`.
- **QEMU BIOS (i440FX + VGA VBE), 256M, release ISO**: VFS 7 files, initrd 2
  files (222 KiB), 1024x768 24 bpp framebuffer, display backbuffer 3072 KiB,
  `zeybros-smoke` pid 2, `zeybros-desktop` pid 3, `2 tasks spawned`, desktop
  startup line with `build 108 (aef5a4c)`, smoke `PASS checks=207
  passed=207 failed=0`; no panic or double fault. Screendumps show the
  Zeybros 0.1.0 desktop.
- **QEMU BIOS, 2G, release ISO**: `2096636 KiB usable, 4016 KiB in use`,
  VFS 7 files, initrd 2 files (222 KiB), both processes spawned, smoke
  `PASS checks=207 passed=207 failed=0`.
- **QEMU UEFI (q35 + OVMF), 256M, release ISO**: GOP framebuffer 1024x768
  @ 0x80000000, `255756 KiB usable, 4020 KiB in use`, 5 PCI devices,
  initrd 2 files (222 KiB), desktop renders (screendump) and smoke
  `PASS checks=207 passed=207 failed=0`.
- **Interactive QEMU run (release ISO, monitor-driven mouse/keyboard)**:
  Terminal opens from its desktop icon; `ver` prints `Zeybros 0.1.0 - build
  108 (aef5a4c)` and `Xdos kernel, x86_64, ring-3 userland`; `hello.exe`
  prints `Hello from a PE32+ Windows executable running on Xdos!`; `ls`
  lists `Documents`, `hello.exe`, `notes.txt`, `readme.txt` with
  `1 dir(s), 3 file(s)`. The start menu shows all 9 items, About shows
  Version 0.1.0/build 108, Files previews `Documents` with the corrected
  folder hint, 2048 opens without overlapping header text and responds to
  arrow keys, and Tic-Tac-Toe opens from its desktop icon. Screenshots from
  these runs are in `assets/screenshots/`.
- **Fixtures build (`iso -TestFixtures`)**: built and booted during the
  release cycle (smoke `PASS checks=207 passed=207 failed=0`); the fixture
  executables were not re-driven interactively for this release, and the
  dev image is not the published asset.
- **Not tested for v0.6.0:** VirtualBox, the `Makefile` Linux build path,
  and interactive runs of Snake, Pong, Notepad or Calculator (they build
  and ship in the desktop, but only Tic-Tac-Toe, 2048, Files, About and
  Terminal were opened in QEMU).

The **v0.6.0** release ISO checksum matches the published GitHub asset
digest recorded in [`RELEASE.md`](../../RELEASE.md), which also has the
full v0.6.0 problem/fix list, native ABI table and verification matrix.
The **v0.5.0** ISO was the ring-3 ABI and initrd release, **v0.4.1** the
Win32 console/file APIs release, **v0.4.0** the Terminal/shell/VFS release,
**v0.3.2** the 64 GiB memory/preemption/PE loader release, **v0.3.1** the
positioning/branding patch, **v0.3.0** the first PE32+ `.exe` loader,
**v0.2.1** the earlier fixed patch, **v0.2.0** the first fixed release;
**v0.1.0** is marked failed (unbootable in VirtualBox, no visible boot
branding or desktop). Verification matrices and failure notes for all
releases are kept in `RELEASE.md`.
