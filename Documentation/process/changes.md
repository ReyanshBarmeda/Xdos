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
  assembles `boot/*.S` with `as --64` and links with `ld -n -z noexecstack`.
- **GRUB and xorriso** for the bootable ISO: `grub-mkrescue` plus BIOS and
  UEFI GRUB modules, `xorriso` and `mtools`
  (`apt install grub-pc-bin grub-efi-amd64-bin xorriso mtools`). The GRUB
  theme uses the `unicode.pf2` font that `grub-mkrescue` ships in its
  El Torito image.
- **QEMU** system emulator for x86_64 (`qemu-system-x86`). For UEFI tests
  install OVMF (`ovmf` on Debian/Ubuntu); the firmware files used here are
  `/usr/share/qemu/edk2-x86_64-code.fd` and
  `/usr/share/qemu/edk2-i386-vars.fd`.
- **Python 3** is optional. The GRUB theme generator
  (`python3 tools/gen-grub-theme.py`) and the demo PE builder
  (`python3 tools/make-demo-exe.py`) use only the standard library
  (`zlib`, `struct`) to write PNGs and the PE32+ file, so Pillow, MinGW and
  other compilers are not required. Generated assets are committed
  (`boot/grub/theme/` and `assets/exe/hello.exe`), so a normal kernel build
  does not need Python.

Build dependencies for the graphical desktop are the same as for the
kernel: no extra crates, fonts packages or image libraries are used. The
embedded 8x16 CP437 font (`assets/vga8x16.bin`) is compiled into the kernel
for the boot console, splash, desktop text and games; the theme generator
also reads it to draw the GRUB logo and labels.


Rust target specification
-------------------------

Xdos uses a custom target JSON at `x86_64-xdos.json` instead of the
`x86_64-unknown-none` built-in target. Current nightlies require
`-Zjson-target-spec` when building with a JSON target spec, and the spec has
been updated to the current schema:

- integer target widths (`"target-pointer-width": 64`,
  `"target-c-int-width": 32`)
- `"rustc-abi": "softfloat"`
- updated `data-layout`
- `alloc` included in `build-std` alongside `core` and `compiler_builtins`

The Makefile and `build-windows.ps1` both pass `-Zjson-target-spec`.


Windows requirements
--------------------

The stock Windows machine has no MSYS/MinGW or Visual Studio toolchain, so
`build-windows.ps1` assembles and links the ELF with tools that run natively,
then delegates ISO creation and QEMU to WSL:

- **rustup** with the `nightly-x86_64-pc-windows-gnu` toolchain, plus
  `rust-src` and `llvm-tools`. The GNU-hosted toolchain links host build
  scripts itself, so no MSVC `link.exe` is needed.
- **Zig** (`pip install ziglang`) - its bundled Clang assembles `boot/*.S`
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
- **Python 3** (optional) on either Windows or WSL for regenerating the
  GRUB theme or rebuilding `assets/exe/hello.exe`. `build-windows.ps1` does
  not invoke it; it copies the existing `boot/grub/theme/` directory into
  the ISO staging tree and embeds `hello.exe` into the kernel through
  `include_bytes!` in `src/vfs/ramfs.rs`.


GRUB theme assets and ISO contents
----------------------------------

The bootloader menu theme lives in `boot/grub/theme/`:

- `background.png` - 1024x768 24-bit PNG with dark blue gradient, Xdos logo
  and wordmark, and footer text.
- `menu_*.png`, `select_*.png`, `terminal_box_*.png` - RGBA 9-slice pixmaps
  for the menu rows, highlighted selection and GRUB terminal box.
- `theme.txt` - GRUB theme layout (title hidden, boot menu at 22%/39%,
  56% width, countdown progress bar, hint label).

Regenerate them at any time with:

    python3 tools/gen-grub-theme.py

The generator also draws the version tagline into `background.png`, so run
it after bumping the version (0.3.1 is the current version). Both `Makefile`
(`make iso`) and `build-windows.ps1 iso` copy `grub.cfg` and
`boot/grub/theme/` into the ISO tree under `/boot/grub/`. The GRUB
configuration sets `gfxmode=1024x768x32,1024x768x24,800x600x32,800x600x24,auto`
and loads `unicode.pf2` for the theme font.

The demo PE32+ executable is built separately with:

    python3 tools/make-demo-exe.py     # writes assets/exe/hello.exe (2,560 bytes)

`hello.exe` is checked into git and embedded into the kernel by
`src/vfs/ramfs.rs`, so the ISO staging tree needs no extra files. The PE
builder needs no Windows toolchain: it writes the DOS/PE32+ headers,
sections, import table and a small hand-assembled x86_64 `.text` stub
directly. The demo imports `GetStdHandle`, `WriteFile` and `ExitProcess`
from `KERNEL32.DLL`, is linked at the default x64 image base
`0x140000000`, and prints a greeting through the Xdos Win64 thunk page.

The kernel Multiboot2 header (`boot/boot.S`) requests a 1024x768 linear
framebuffer with depth 0 (no colour-depth preference). GRUB therefore
picks the best mode the firmware offers; in QEMU this yields
1024x768x24 on both BIOS/VBE (`0xfd000000`, pitch 3072) and UEFI/GOP
(`0x80000000`, pitch 3072), and a 32 bpp mode is used when the firmware
prefers one. The kernel also accepts 16 bpp direct-RGB modes.


Tool-specific notes
-------------------

- `boot/boot.S` uses GAS-prefixed far jump syntax (`ljmpl *%eax`) so the same
  source assembles with GNU as and Clang.
- The Multiboot2 header tags are aligned to 8 bytes (`.balign 8`), which GRUB
  requires to accept the framebuffer tag. The framebuffer tag's width and
  height fields (previously both 0) are now 1024 and 768.
- `println!` output is mirrored to COM1 until the boot splash starts, so
  headless runs (`make run-serial`, `build-windows.ps1 run`) capture the
  boot lines; after hand-off the serial output continues with scheduler
  ticks from the counter tasks.
- `grub.cfg` embeds a `multiboot2 /boot/xdos.bin` command, while GRUB
  automatically bundles its own core image, fonts and modules via
  `grub-mkrescue`.
- UEFI test invocation used during 0.2.x/0.3.x development (run from the
  repo root, reusing an imported Alpine WSL distro):

      cp /usr/share/qemu/edk2-i386-vars.fd build/ovmf-vars.fd
      qemu-system-x86_64 -machine q35 -m 256M -display none \
          -drive if=pflash,format=raw,readonly=on,file=/usr/share/qemu/edk2-x86_64-code.fd \
          -drive if=pflash,format=raw,file=build/ovmf-vars.fd \
          -cdrom build/xdos.iso -net none \
          -serial file:build/serial-uefi.log -monitor stdio -no-reboot

  Use fresh variable-store copies for repeatable UEFI boots. BIOS testing
  uses the simpler `qemu-system-x86_64 -cdrom build/xdos.iso -m 256M
  -serial file:build/serial.log -monitor stdio -no-reboot`.
- `run hello.exe` from the desktop Terminal prints the PE metadata, exit
  code and captured output in the Terminal window; on COM1 the program's
  bytes appear followed by `[xdos] user process exited with code 0`.
- Building on Windows writes artifacts under `build\` and `target\`; both are
  ignored by git. Release screenshots live under `assets/screenshots/` and
  are tracked.


Problems after upgrading
------------------------

- **New nightly rejects the JSON target spec** - make sure every cargo
  invocation passes `-Zjson-target-spec`, and keep `x86_64-xdos.json` on the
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
  `boot/grub/theme/` was copied to `/boot/grub/theme/` in the ISO staging
  directory and `grub.cfg` sets `theme=/boot/grub/theme/theme.txt`; run
  `python3 tools/gen-grub-theme.py` if the PNGs are missing.
- **No desktop appears** - check the serial log for the
  `[ ok ] framebuffer WxH @ ADDR pitch P bpp B` line. If the mode is not
  16/24/32 bpp direct RGB, the kernel falls back to the text-mode shell;
  adjust `gfxmode` in `grub.cfg` or the VM's video settings.
- **VirtualBox** - VirtualBox was not available in the 0.2.x build
  environment. The fixes target its standard BIOS/VBE graphics path
  (1024x768 24/32 bpp, explicit framebuffer channel layout, PS/2 input);
  report the VirtualBox version, VM settings and serial log if a problem
  remains. Do not use the v0.1.0 ISO, which was reported unbootable there.
- **Slow redraws under emulation** - 0.2.1 changed `circle_fill` /
  `circle_outline` to row spans and window/menu shadows to visible strips
  only. If you change those primitives, keep clipping and the `fill_row`
  bounds checks intact; the wallpaper rings and start-menu shadow depend on
  them.
- **`.exe` files fail to load or trap** - the loader accepts only PE32+
  (AMD64) console images linked at a page-aligned preferred image base of
  at least 4 GiB, with no relocations and only `GetStdHandle`, `WriteFile`
  and `ExitProcess` imported by name from `KERNEL32.DLL`. Errors are
  reported in the Terminal for missing files, bad DOS/PE headers, wrong
  machine/subsystem/alignment, unsupported DLL/import/ordinal and images
  over 32 MiB. Real Windows applications (Chrome, VS Code, etc.) are not
  supported; use the built-in Files app for file management.
- **Boot stalls at "3 tasks spawned"** - this was a handoff race in
  `scheduler::start` (timer interrupts were enabled while publishing the
  first task). 0.3.0 masks interrupts before that section and keeps them
  masked through the first switch; make sure the build includes the
  `scheduler.rs` change and the `sti` in `task_trampoline`.
- **`syscall` or ring-3 interrupts misbehave** - the GDT user order
  (`USER_DATA_SELECTOR` `0x2B` at index 5, `USER_CODE_SELECTOR` `0x33` at
  index 6), `STAR` setup in `src/cpu.rs`, the TSS RSP0 privilege stack in
  `src/gdt.rs`, and `boot/syscall_entry.S` argument restore must be kept
  consistent. A wrong order yields a general-protection or page fault on
  the first `SYSRET` or timer tick from user mode.
