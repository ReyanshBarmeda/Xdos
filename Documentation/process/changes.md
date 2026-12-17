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
- **GRUB and xorriso** for the bootable ISO: `grub-mkrescue` plus
  `grub-pc-bin`/`grub-efi-amd64-bin` and `xorriso`
  (`apt install grub-pc-bin grub-efi-amd64-bin xorriso`).
- **QEMU** system emulator for x86_64 (`qemu-system-x86`).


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

  Import a minirootfs if needed:

      wsl --import alpine C:\wsl\alpine alpine-minirootfs.tar.gz --version 1

  Then run the script with `-WslDistro alpine` (the default).


Tool-specific notes
-------------------

- `boot/boot.S` uses GAS-prefixed far jump syntax (`ljmpl *%eax`) so the same
  source assembles with GNU as and Clang.
- The Multiboot2 header tags are aligned to 8 bytes (`.balign 8`), which GRUB
  requires to accept the framebuffer tag.
- `println!` output is mirrored to COM1 so headless runs (`make run-serial`,
  `build-windows.ps1 run`) capture the same lines shown on the framebuffer
  console.
- Building on Windows writes artifacts under `build\` and `target\`; both are
  ignored by git.


Problems after upgrading
------------------------

- **New nightly rejects the JSON target spec** - make sure every cargo
  invocation passes `-Zjson-target-spec`, and keep `x86_64-xdos.json` on the
  current schema (`rustc-abi`, `is-like-os`, integer widths).
- **Linking fails with missing `memcpy`/`memset`** - ensure `build-std`
  includes `compiler_builtins`, `core` and `alloc` (see
  `.cargo/config.toml`).
- **GRUB refuses the kernel or ignores the framebuffer tag** - check that
  the Multiboot2 header remains 8-byte aligned.
- **`build-windows.ps1` assembly errors** - verify Zig is on PATH via the
  `ziglang` pip package or pass `-Zig <path>`.
