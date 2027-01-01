Toolchain and environment changes
=================================

This file documents the requirements for building and running Xdos, and the
toolchain adjustments needed by current Rust nightlies. It plays the same
role as `Documentation/process/changes.rst` in the Linux kernel.


Linux requirements
------------------

- **Rust nightly** with the `rust-src` component (for `-Z build-std`):

      rustup toolchain install nightly
      rustup component add rust-src --toolchain nightly

  Verified with `rustc 1.102.0-nightly (09a4ad6b6 2026-12-16)`.
  `rust-toolchain.toml` pins the nightly channel and requests `rust-src`.
- **GNU assembler and linker** from binutils (`as`, `ld`). The Makefile
  assembles `kernel/boot/*.S` with `as --64` and links with `ld -n -z noexecstack`.
- **GRUB and xorriso** for the bootable ISO: `grub-mkrescue` plus BIOS and
  UEFI GRUB modules, `xorriso` and `mtools`
  (`apt install grub-pc-bin grub-efi-amd64-bin xorriso mtools`). The GRUB
  theme uses the `unicode.pf2` font that `grub-mkrescue` ships in its
  El Torito image.
- **QEMU** system emulator for x86_64 (`qemu-system-x86`). For UEFI tests
  install OVMF (`ovmf` on Debian/Ubuntu); the firmware files used here are
  `/usr/share/qemu/edk2-x86_64-code.fd` and
  `/usr/share/qemu/edk2-i386-vars.fd`.
- **Python 3** is required for the build now: `tools/make-initrd.py` packs
  the `zeybros-smoke` and `zeybros-desktop` ELFs into
  `build/zeybros.initrd` (both `Makefile` and `build-windows.ps1` invoke
  it). It uses only the standard library. The optional asset generators
  work the same way: the GRUB theme generator
  (`python3 tools/gen-grub-theme.py`), the demo PE builder
  (`python3 tools/make-demo-exe.py`) and the regression fixture builder
  (`python3 tools/make-test-exes.py`) use only the standard library
  (`zlib`, `struct`) to write PNGs and PE32+ files, so Pillow, MinGW and
  other compilers are not required. Generated assets are committed
  (`distro/theme/`, `assets/exe/hello.exe` and the eleven fixture
  executables), and only the theme needs regenerating when the version
  changes. The fixtures are embedded into ramfs only when the
  `test-fixtures` Cargo feature is enabled (`build-windows.ps1
  -TestFixtures`), never in release ISOs.

Building Zeybros Desktop (the ring-3 compositor and apps) needs no extra
dependencies beyond the kernel toolchain: no crates, font packages or image
libraries are used. The embedded 8x16 CP437 font (`assets/vga8x16.bin`) is
compiled into `zeybros-gfx` for desktop text and games, and the theme
generator also reads it to draw the GRUB logo and labels.


Rust target specification
-------------------------

Xdos uses a custom target JSON at `kernel/x86_64-xdos.json` instead of the
`x86_64-unknown-none` built-in target. Current nightlies require
`-Zjson-target-spec` when building with a JSON target spec, and the spec has
been updated to the current schema:

- integer target widths (`"target-pointer-width": 64`,
  `"target-c-int-width": 32`)
- `"rustc-abi": "softfloat"`
- updated `data-layout`
- `alloc` included in `build-std` alongside `core` and `compiler_builtins`

The Makefile and `build-windows.ps1` both pass `-Zjson-target-spec`.


Workspace layout (Xdos kernel + Zeybros userland)
-------------------------------------------------

The repository root is a Cargo workspace with eight members:

- `kernel/` - package `xdos` version 0.6.0:
  `kernel/Cargo.toml`, `kernel/src/`, `kernel/boot/` (assembly and
  `linker.ld`), and the target spec `kernel/x86_64-xdos.json`. It has one
  Cargo feature, `test-fixtures` (dev-only fixture `.exe` embedding); there
  is no in-kernel GUI, app, shell or console module.
- `zeybros/abi/` - package `zeybros-abi`, the `no_std` crate owning the
  syscall numbers, errno values, flags and `#[repr(C)]` ABI types
  (`DisplayInfo`, `DamageRect`, `InputEvent`, `ChannelPair`,
  `StdioHandles`, `ClockInfo`, `StatInfo`). `kernel/src/syscall.rs`
  re-exports it instead of defining its own constants; it is the only
  userland crate linked into `xdos`.
- `zeybros/runtime/` - package `zeybros-runtime`: `entry!` start glue,
  typed syscall wrappers, heap allocator, filesystem/path helpers, time and
  build-identity helpers, display mapping/presentation helpers, input
  decoding and `Command`/`Child`/`Output` for channel-backed child
  processes.
- `zeybros/gfx/` - package `zeybros-gfx`: `Surface`, clipped `Canvas`,
  filled and rounded rectangles, outlines, lines, circles and the 8x16
  CP437 bitmap font.
- `zeybros/shell/` - package `zeybros-shell`: the ring-3 `Session` command
  interpreter (built-ins plus spawning programs as ring-3 children).
- `zeybros/apps/` - package `zeybros-apps`: Terminal, Files, Notepad,
  Calculator, About, Snake, Pong, Tic-Tac-Toe and 2048.
- `zeybros/desktop/` - package `zeybros-desktop`: Zeybros Desktop 0.1.0,
  the ring-3 compositor and window manager (own `linker.ld`).
- `zeybros/smoke/` - package `zeybros-smoke`, the `no_std` ring-3 ELF
  self-test (custom `linker.ld` at `0x40000000`, 207 checks).

`zeybros-smoke` and `zeybros-desktop` are built with
`cargo rustc ... -C link-arg=-Tzeybros/<crate>/linker.ld`, copied to
`build/zeybros-smoke` and `build/zeybros-desktop`, and packed into
`build/zeybros.initrd` as `/bin/zeybros-smoke` and `/bin/zeybros-desktop`
by `tools/make-initrd.py`.

Root `Cargo.toml` holds the workspace members and build profiles,
`.cargo/config.toml` selects `kernel/x86_64-xdos.json` and `build-std`,
and `rust-toolchain.toml` stays at the root. The GRUB config and theme
live in `distro/`; both build entry points stage them into `/boot/grub/`
inside the ISO and copy `build/zeybros.initrd` to `/boot/zeybros.initrd`
(loaded by GRUB as `module2`). Kernel sources are built from the workspace
root so the relative `include_bytes!` paths reach `assets/` at the root.
Only `kernel/src` and `zeybros-abi` are linked into the kernel image: the
build passes `-p xdos`, and the Zeybros binaries are built as separate
ring-3 programs and never linked into `xdos`. The stale root `build.ps1`
(which referenced a removed `userland/host/Xdos.Host` project) was deleted.


Windows requirements
--------------------

The stock Windows machine has no MSYS/MinGW or Visual Studio toolchain, so
`build-windows.ps1` assembles and links the ELF with tools that run natively,
then delegates ISO creation and QEMU to WSL:

- **rustup** with the `nightly-x86_64-pc-windows-gnu` toolchain, plus
  `rust-src` and `llvm-tools`. The GNU-hosted toolchain links host build
  scripts itself, so no MSVC `link.exe` is needed.
- **Zig** (`pip install ziglang`) - its bundled Clang assembles `kernel/boot/*.S`
  for `x86_64-freestanding-none`. `boot.S` is written to assemble under both
  GNU as and Clang's integrated assembler.
- **rust-lld** (ships inside the Rust toolchain at
  `lib/rustlib/x86_64-pc-windows-gnu/bin/rust-lld.exe`) links the Multiboot2
  ELF in GNU flavor.
- **WSL distro** (tested with Alpine 3.25.1) containing:

      apk add grub grub-bios xorriso mtools qemu-system-x86_64

  Add `grub-efi qemu-edk2-i386-vars` if you want to test the UEFI path:
  `grub-efi` supplies the `x86_64-efi` GRUB modules, `qemu-system-x86_64`
  supplies `/usr/share/qemu/edk2-x86_64-code.fd`, and `qemu-edk2-i386-vars`
  supplies `/usr/share/qemu/edk2-i386-vars.fd`. Import a minirootfs if
  needed:

      wsl --import alpine C:\wsl\alpine alpine-minirootfs.tar.gz --version 1

  Then run the script with `-WslDistro alpine` (the default). On other
  distributions the OVMF firmware files come from an `ovmf`/`edk2-ovmf`
  package and may live in `/usr/share/OVMF/` or `/usr/share/edk2/` instead
  of `/usr/share/qemu/`; adjust the pflash paths accordingly.
- **Python 3** on either Windows or WSL (needed by `build-windows.ps1` to
  run `tools/make-initrd.py`; also used optionally for regenerating the
  GRUB theme, rebuilding `assets/exe/hello.exe` or rebuilding the
  development fixtures with `tools/make-test-exes.py`). The script builds
  `zeybros-smoke` and `zeybros-desktop`, packs both into the initrd, copies
  the existing `distro/theme/` directory into the ISO staging tree, embeds
  `hello.exe` into the kernel through `include_bytes!` in
  `kernel/src/vfs/ramfs.rs`, and embeds the fixtures too only when
  `-TestFixtures` is passed.


GRUB theme assets and ISO contents
----------------------------------

The bootloader menu theme lives in `distro/theme/`:

- `background.png` - 1024x768 24-bit PNG with dark blue gradient, Xdos logo
  and wordmark, and footer text (currently 0.6.0).
- `menu_*.png`, `select_*.png`, `terminal_box_*.png` - RGBA 9-slice pixmaps
  for the menu rows, highlighted selection and GRUB terminal box.
- `theme.txt` - GRUB theme layout (title hidden, boot menu at 22%/39%,
  56% width, countdown progress bar, hint label).

Regenerate them at any time with:

    python3 tools/gen-grub-theme.py

The generator also draws the version tagline into `background.png`, so run
it after bumping the version (0.6.0 is the current version). Both `Makefile`
(`make iso`) and `build-windows.ps1 iso` copy `distro/grub.cfg` and
`distro/theme/` into the ISO tree under `/boot/grub/`, and copy the initrd
to `/boot/zeybros.initrd`. The GRUB configuration sets
`gfxmode=1024x768x32,1024x768x24,800x600x32,800x600x24,auto`, loads
`unicode.pf2` for the theme font, and boots with:

    multiboot2 /boot/xdos.bin
    module2 /boot/zeybros.initrd zeybros.initrd

The initrd builder is:

    python3 tools/make-initrd.py build/zeybros.initrd \
        /bin/zeybros-smoke=build/zeybros-smoke \
        /bin/zeybros-desktop=build/zeybros-desktop

It writes the `XINITRD1` format (16-byte header, 12-byte entry headers plus
path, u32 `data_offset`, `data_size`, little-endian) in a single pass with
bounds checks; `kernel/src/vfs/initrd.rs` validates the whole archive before
mounting any file. The v0.6.0 release initrd is 228,118 bytes with two
files: `/bin/zeybros-smoke` and `/bin/zeybros-desktop`.

The demo PE32+ executable is built separately with:

    python3 tools/make-demo-exe.py     # writes assets/exe/hello.exe (2,560 bytes)

`hello.exe` is checked into git and embedded into the kernel by
`kernel/src/vfs/ramfs.rs`, so the ISO staging tree needs no extra files. The PE
builder needs no Windows toolchain: it writes the DOS/PE32+ headers,
sections, import table and a small hand-assembled x86_64 `.text` stub
directly. The demo imports `GetStdHandle`, `WriteFile` and `ExitProcess`
from `KERNEL32.DLL`, is linked at the default x64 image base
`0x140000000`, and prints a greeting through the Xdos Win64 thunk page.

Development regression fixtures are built separately with:

    python3 tools/make-test-exes.py

It writes eleven fixtures: `reloc.exe` (3,072 bytes), `bigbss.exe` (2,560
bytes), `memapi.exe` (3,072 bytes), `crash.exe` (2,048 bytes), `spin.exe`
(2,560 bytes), `console.exe` (5,120 bytes), `stdin.exe` (3,584 bytes),
`envcwd.exe` (8,192 bytes), `fileapi.exe` (7,680 bytes), `find.exe` (5,632
bytes) and `clock.exe` (4,096 bytes). They are committed as sources for
repeatable testing, but `kernel/src/vfs/ramfs.rs` includes them only behind
`#[cfg(feature = "test-fixtures")]`. Release builds (`make iso`,
`build-windows.ps1 iso` or `cargo build` without `--features
test-fixtures`) embed only `hello.exe`; `build-windows.ps1 iso
-TestFixtures` builds a dev ISO with the fixtures for the relocation,
`.bss`, heap/`VirtualAlloc`, fault-isolation, preemption, Win32 console,
stdin, environment/cwd, file/directory, find and clock/error checks. Always
rebuild a clean release ISO without the flag after testing.

The kernel Multiboot2 header (`kernel/boot/boot.S`) requests a 1024x768 linear
framebuffer with depth 0 (no colour-depth preference). GRUB therefore
picks the best mode the firmware offers; in QEMU this yields
1024x768x24 on both BIOS/VBE (`0xfd000000`, pitch 3072) and UEFI/GOP
(`0x80000000`, pitch 3072), VirtualBox VBoxVGA gives 1024x768x32 at
`0xe0000000` with pitch 4096, and 16 bpp direct-RGB modes are also
accepted. `kernel/boot/boot.S` builds a 64 GiB higher-half direct map at
`0xFFFF_8000_0000_0000`; all page-table, frame and framebuffer accesses use
that alias through `memory::phys_to_virt`, so the framebuffer address does
not have to fit the low 1 GiB identity map.


Tool-specific notes
-------------------

- `kernel/boot/boot.S` uses GAS-prefixed far jump syntax (`ljmpl *%eax`) so the same
  source assembles with GNU as and Clang. The 64 GiB direct map's page
  tables are built with paired 32-bit writes before long mode, because the
  assembler runs in 32-bit protected mode at that point.
- The Multiboot2 header tags are aligned to 8 bytes (`.balign 8`), which GRUB
  requires to accept the framebuffer tag. The framebuffer tag's width and
  height fields (previously both 0) are now 1024 and 768.
- Boot failures before the kernel starts are reported on COM1 as
  `XDOS-BOOT-ERROR: code <c> - <description>` (code 0 missing Multiboot2
  magic, 1 no CPUID, 2 long mode unavailable), in addition to the legacy
  VGA text write. Code 2 is usually a VM configuration problem: use a
  64-bit VM type and enable PAE, long mode and at least 256 MB RAM.
- `println!` output is written to the VGA text buffer and mirrored to COM1,
  so headless runs (`make run-serial`, `build-windows.ps1 run`) capture the
  boot lines. After hand-off, COM1 carries the kernel's process exit/fault
  lines plus the serial output of ring-3 programs; the desktop draws only
  into the shared backbuffer and has no serial console.
- `distro/grub.cfg` embeds a `multiboot2 /boot/xdos.bin` command, while GRUB
  automatically bundles its own core image, fonts and modules via
  `grub-mkrescue`.
- UEFI test invocation used during 0.2.x-0.6.x development (run from
  the repo root, reusing an imported Alpine WSL distro):

      cp /usr/share/qemu/edk2-i386-vars.fd build/ovmf-vars.fd
      qemu-system-x86_64 -machine q35 -m 256M -display none \
          -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
          -drive if=pflash,format=raw,file=build/ovmf-vars.fd \
          -cdrom build/xdos.iso -net none \
          -serial file:build/serial-uefi.log -monitor stdio -no-reboot

  Use fresh variable-store copies for repeatable UEFI boots. BIOS testing
  uses the simpler `qemu-system-x86_64 -cdrom build/xdos.iso -m 256M
  -serial file:build/serial.log -monitor stdio -no-reboot`. Add `-m 2G` to
  verify the 64 GiB frame allocator with more than 1 GiB of RAM; the
  release v0.6.0 build reported 2,096,636 KiB usable under `-m 2G` (and
  261,628 KiB at 256M, 255,756 KiB at 256M under UEFI; VirtualBox 1024 MB
  reported 1,048,124 KiB usable for v0.4.1, not re-run for v0.6.0). The
  `build/` directory also holds the ad-hoc boot helpers used during
  development: `run-qemu-boot.sh` (headless BIOS boot to `build/serial.log`),
  `run-qemu-uefi.sh` (q35 + OVMF boot) and interaction scripts such as
  `ring3-final.sh` that drive the QEMU monitor with `mouse_move`,
  `mouse_button`, `sendkey` and `screendump`. They are development helpers
  under the ignored `build/` tree, not part of the release tooling.
- **Zeybros Terminal** - the Terminal window is backed by
  `zeybros-shell::Session`; it prints `Zeybros Terminal 0.1.0 (build N
  (hash))` and supports line editing (arrows, Home/End/Delete), history
  (Up/Down), Ctrl+L/C/U, PageUp/PageDown and mouse-wheel scrollback. Typing
  `hello.exe` (or any other program) resolves it in the session cwd or
  `/bin` (appending `.exe` when it has no extension) and runs it through
  `zeybros_runtime::process::Command`: the child gets channel-backed
  stdin/stdout/stderr, is waited for with non-blocking output drains, and
  its captured stdout/stderr is printed after exit, followed by `[exit N]`
  when the status is non-zero. On COM1 the PE bytes appear followed by
  `[xdos] user process exited with code 0`. Child stdin is closed, so
  interactive stdin-consuming `.exe`s cannot be driven from the Terminal
  yet, and there is no Ctrl+C cancellation of a running child.
- **Interactive shell limits** - the built-ins are `help`, `ver`/`version`/
  `about`, `echo`, `pwd`, `cd`, `ls`/`dir`, `cat`/`type`, `mkdir`/`md`,
  `rmdir`/`rd`, `rm`/`del`/`erase`, `touch`, `mv`/`move`/`rename`/`ren`,
  `write FILE TEXT...`, `date`, `time`, `uptime`, `sleep MS`, `clear`/`cls`
  and `exit`/`quit`. There are no pipes, redirections, quotes, wildcards,
  environment variables, batch files, `set`, command chaining or Tab
  completion, and `write` replaces the file with a single line.
- **RAMFS resets on reboot** - the filesystem is hierarchical but still
  in-memory (seeded `/home/admin` with `Documents/welcome.txt`,
  `readme.txt`, `notes.txt`, `hello.exe`; `/etc/motd`, `/tmp`, `/bin`, plus
  the legacy root `/readme.txt` and `/motd.txt`), plus the files mounted
  from the boot initrd (`/bin/zeybros-smoke`, `/bin/zeybros-desktop`).
  Shell edits, created folders/files, Notepad saves and files written by
  PE programs through the Win32 file APIs are lost on reset (the volume is
  16 MiB). The desktop panel clock, `date`, `time` and file timestamps come
  from the polled CMOS RTC (`kernel/src/rtc.rs`); there is no timezone or NTP, so
  `GetSystemTime`/`GetLocalTime` return the same RTC reading.
- Ring-3 faults log `[xdos] user process fault (pid N, task 'name'):
  <reason> at rip 0x...` on COM1 and return exit code 139 to the parent;
  the kernel and desktop keep running. Kernel-mode faults remain panics.
  The 0.6.0 boot initrd has no text-mode fallback: if `zeybros-desktop`
  finds no usable display it prints `zeybros-desktop: no usable display` on
  COM1 and exits.
- `write_cr3` in `kernel/src/cpu.rs` must not be marked `options(nomem)`: the
  compiler must treat a CR3 switch as a memory barrier. `read_cr3` keeps
  `nomem`.
- Building on Windows writes artifacts under `build\` and `target\`; both are
  ignored by git. Release screenshots live under `assets/screenshots/` and
  are tracked.


Problems after upgrading
------------------------

- **New nightly rejects the JSON target spec** - make sure every cargo
  invocation passes `-Zjson-target-spec`, and keep `kernel/x86_64-xdos.json` on the
  current schema (`rustc-abi`, `is-like-os`, integer widths).
- **Linking fails with missing `memcpy`/`memset`** - ensure `build-std`
  includes `compiler_builtins`, `core` and `alloc` (see
  `.cargo/config.toml`).
- **GRUB refuses the kernel or ignores the framebuffer tag** - check that
  the Multiboot2 header remains 8-byte aligned, and remember that setting
  width/height in the header affects the mode GRUB picks.
- **`build-windows.ps1` assembly errors** - verify Zig is on PATH via the
  `ziglang` pip package or pass `-Zig <path>`.
- **Menu looks unstyled or missing theme assets** - confirm
  `distro/theme/` was copied to `/boot/grub/theme/` in the ISO staging
  directory and `distro/grub.cfg` sets `theme=/boot/grub/theme/theme.txt`; run
  `python3 tools/gen-grub-theme.py` if the PNGs are missing.
- **No desktop appears** - check the serial log for the
  `[ ok ] framebuffer WxH @ ADDR pitch P bpp B` line, the
  `[ ok ] display backbuffer ...` line and
  `[ ok ] zeybros-desktop spawned as pid 3`. `zeybros-desktop` needs a
  usable 16/24/32 bpp direct-RGB framebuffer; without one it logs
  `zeybros-desktop: no usable display` and exits (there is no in-kernel
  fallback shell in 0.6.0). Adjust `gfxmode` in `distro/grub.cfg` or the
  VM's video settings.
- **VirtualBox** - verified with VirtualBox 7.2.14 r174565 on the v0.4.1
  ISO but not re-run for v0.5.0 or v0.6.0. Create a fresh 64-bit VM (`--ostype Other_64`) with
  `--x86-pae=on --x86-long-mode=on`, 1024 MB RAM, 42 MB VRAM, VBoxVGA
  graphics and the default PS/2 mouse, attach the ISO as an optical drive,
  and optionally route COM1 to a file. An old DOS-type VM (32 MB RAM, PAE
  and long mode disabled) or a stale saved state will show a black screen;
  run `VBoxManage discardstate <vm>` and check COM1 for
  `XDOS-BOOT-ERROR: code 2`. Do not use the v0.1.0 ISO, which was
  unbootable in VirtualBox.
- **Slow redraws under emulation** - `zeybros-gfx` draws row-span circles
  and the desktop presents only damaged rectangles through
  `SYS_DISPLAY_PRESENT` (full-screen `present_all` only when needed), then
  idles with `SYS_SLEEP`. Keep clipping intact in `Canvas`; the desktop
  still runs a software compositor with no vsync, so full-screen redraws
  stay expensive under pure TCG emulation.
- **`.exe` files fail to load or trap** - the loader accepts PE32+ (AMD64)
  console (CUI) images with `SizeOfImage` <= 1 GiB, <= 128 MiB of mapped
  bytes and <= 96 sections. Imports must be by name (no ordinals) from
  `KERNEL32.DLL` only, limited to the 50 functions listed in `WIN_APIS`
  (`kernel/src/pe.rs`) and in [`RELEASE.md`](../../RELEASE.md): console output/input
  (`WriteConsoleA/W`, `ReadConsoleA`, stdin `ReadFile`, console modes,
  `GetConsoleScreenBufferInfo`, `SetConsoleTextAttribute`), startup and
  process (`GetCommandLineA/W`, `GetStartupInfoA/W`,
  `GetCurrentProcessId`/`GetCurrentThreadId`, `GetModuleFileNameA`,
  `ExitProcess`), environment/cwd (`Get/SetEnvironmentVariableA/W`,
  `Get/SetCurrentDirectoryA/W`), memory (`GetProcessHeap`, `HeapAlloc`,
  `HeapFree`, `VirtualAlloc`, `VirtualFree`), files/directories
  (`CreateFileA/W`, `ReadFile`, `WriteFile`, `SetFilePointer`,
  `GetFileSize`, `CloseHandle`, `GetFileAttributesA`, `DeleteFileA`,
  `CreateDirectoryA`), search (`FindFirstFileA`/`FindNextFileA`/
  `FindClose`) and errors/clock (`GetLastError`/`SetLastError`,
  `GetTickCount`/`GetTickCount64`, `QueryPerformanceCounter`, `Sleep`,
  `GetSystemTime`/`GetLocalTime`). The preferred base is kept when it is
  page-aligned, >= 4 GiB, and does not collide with the stack, API thunk/
  command-line pages or process heap; otherwise the image is relocated to
  `0x140000000` using base relocations
  `ABS`/`HIGH`/`LOW`/`HIGHLOW`/`DIR64` (up to 1,000,000 fixups), and
  relocation-stripped images fail with `RelocationRequired`. Non-console
  subsystems, other DLLs/imports, ordinals, malformed headers, oversized
  images and bad relocations are reported in the Terminal. File APIs work
  over the in-memory ramfs only (16 MiB, lost on reboot); there are no
  wide delete/attributes/find/mkdir variants, move/copy, directory handles,
  file times or locking. Real Windows applications (Chrome, VS Code, etc.)
  need threads/TLS/SEH, a DLL loader, far more Win32/NT APIs, networking
  and a GUI toolkit, and are not supported; use the built-in Files app or
  the Terminal/PE file APIs for file management. Also remember there is no
  disk driver, so extra `.exe` files must be embedded in ramfs (the eleven
  regression fixtures are built only into `-TestFixtures` dev ISOs).
- **Boot stalls at "2 tasks spawned"** (or "4 tasks spawned" on 0.5.x
  images) - this was a handoff race in `scheduler::start` (timer interrupts
  were enabled while publishing the first task). 0.3.0 masks interrupts
  before that section and keeps them masked through the first switch; make
  sure the build includes the `scheduler.rs` change and the `sti` in
  `task_trampoline`. In 0.6.0 `kernel_main` spawns exactly two ring-3
  tasks, `/bin/zeybros-smoke` (pid 2) and `/bin/zeybros-desktop` (pid 3),
  and logs `2 tasks spawned, handing off to scheduler`; there are no
  in-kernel counter tasks or fallback shells.
- **`zeybros-smoke` does not run or the initrd line is missing** - GRUB
  must load `/boot/zeybros.initrd` as `module2` (see `distro/grub.cfg`) and
  the ISO must contain it (both `Makefile` and `build-windows.ps1` copy
  `build/zeybros.initrd`). A malformed archive is rejected whole by
  `kernel/src/vfs/initrd.rs`; check for an `initrd:` error line on COM1.
  `build/zeybros.initrd` must contain `/bin/zeybros-smoke` and
  `/bin/zeybros-desktop` (canonical absolute paths); the v0.6.0 release
  archive is 228,118 bytes and logs `initrd: 2 files (222 KiB) mounted`.
- **A ring-3 process that calls `spawn` double-faults or faults on
  `RSP = 0x5555_5555_...`** - `AddressSpace::new` must copy kernel entries
  from the root L4 captured in `memory::init` (`KERNEL_ROOT_L4`), not from
  the currently active CR3, and `memory::init` must pre-create the shared
  L3 slot for the task-stack region (`ensure_kernel_l4_entry` at
  `TASK_STACK_REGION_BASE`). See `kernel/src/memory.rs` and
  `kernel/src/address_space.rs`.
- **A channel send hangs or reads never return EOF** - closing every handle
  on one endpoint must unref the endpoint and wake waiters
  (`channel::endpoint_unref` -> `wake_waiters`); blocked syscalls wait on
  `WaitReason::Channel`. Non-blocking calls (`CALL_NONBLOCK` in flags)
  return `-EAGAIN` instead of blocking and sends to a closed peer return
  `-EPIPE`.
- **The `compat`/`minimal` profiles or `-Minimal` switch are missing** -
  they were removed in 0.6.0 along with the in-kernel desktop, apps, shell,
  console and GUI toolkit. The `xdos` package has no default features; the
  only feature is the dev-only `test-fixtures`.
- **PE output does not show up in another ring-3 process** - Win32 console
  I/O follows the process handle table. `SYS_SPAWN` with `StdioHandles`
  binds handles 0/1/2 to channel endpoints, files, serial or VGA, and
  `win_console_write` / `win_console_read` use the bound handle (channel
  sends return `ERROR_BROKEN_PIPE` on a closed peer). The Terminal's
  `Command::output()` captures stdout/stderr through channels and prints
  them after the child exits; only the default console binding writes to
  COM1/VGA. See `kernel/src/syscall.rs` and `zeybros/runtime/src/process.rs`.
- **A sleeping ring-3 task never wakes up** - `SYS_SLEEP` loops on
  `scheduler::block_current(WaitReason::Timer)` until PIT uptime reaches the
  deadline, so the timer interrupt must call `wake_blocked_on(WaitReason::Timer)`
  (next to `WaitReason::Input`) on every tick. If you change the timer IRQ
  or blocked-task lists, keep timer waiters woken at 100 Hz.
- **Native syscall numbers or struct layout disagree between kernel and
  ring-3 code** - `zeybros/abi` (`syscall.rs`, `types.rs`) is the single
  source of truth; `kernel/src/syscall.rs` re-exports the numbers and both
  sides share the `#[repr(C)]` structs. Bump the ABI in one place and
  rebuild `zeybros-smoke`.
- **`syscall` or ring-3 interrupts misbehave** - check the GDT user order
  (`USER_DATA_SELECTOR` `0x2B` at index 5, `USER_CODE_SELECTOR` `0x33` at
  index 6), `STAR` setup in `kernel/src/cpu.rs`, the per-task TSS RSP0 /
  `SYSCALL_KERNEL_STACK_TOP` update in `activate_task()`, and
  `kernel/boot/syscall_entry.S` argument restore. A wrong order yields a
  general-protection or page fault on the first `SYSRET` or timer tick
  from user mode. If user tasks hang the desktop, verify timer ticks still
  switch `TaskKind::User` tasks and that `sys_yield` enables interrupts
  before `hlt`.
- **Freed memory leaks or a reboot/exiting process faults** - a task's
  kernel stack and address space must not be freed while that task still
  runs on its CR3 or stack. Keep the `REAP_QUEUE` / `reap_pending()`
  deferred teardown in `kernel/src/scheduler.rs` and
  `kernel/src/syscall.rs`, and keep `AddressSpace` frame ownership in
  `kernel/src/address_space.rs`. Adding a new kernel allocation path must record
  owned frames so `Drop` frees them.
- **A user `VirtualAlloc` covers the process heap or corrupts mappings** -
  `range_is_free` must reject overlap with existing mappings, reservations
  and the 768 MiB process heap (`0x90000000`-`0xC0000000`). The heap has no
  reservation entry, so it needs its own guard. Also keep NULL-base
  allocations starting at `0x200000000000` and explicit bases >= 4 GiB.
