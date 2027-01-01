# Zeybros

Zeybros is the operating system / userland layer that runs on the **Xdos**
kernel. Xdos stays the only kernel in this repository; Zeybros owns
everything that runs in ring 3.

| Layer | Where | Status |
|---|---|---|
| Kernel | `kernel/` | Xdos 0.6.0: memory, interrupts, scheduler, drivers, VFS, PE32+ loader, Win32 thunks, native ABI and ring-3 supervision; no in-kernel GUI, apps, shell or console |
| ABI | `zeybros/abi/` | `zeybros-abi` 0.1.0: syscall numbers, error codes and `#[repr(C)]` ABI types shared by kernel and userland |
| Smoke test | `zeybros/smoke/` | `zeybros-smoke`: ring-3 ELF packed into the boot initrd; 207-check ABI self-test (pid 2) |
| Runtime | `zeybros/runtime/` | `zeybros-runtime` 0.1.0: `entry!` startup, syscall wrappers, heap, filesystem and time helpers, display and input helpers, build stamp, `Command`/`Child`/`Output` over channel-backed stdio |
| Graphics | `zeybros/gfx/` | `zeybros-gfx` 0.1.0: `Surface`, clipped `Canvas`, shapes and the 8x16 CP437 bitmap font |
| Shell | `zeybros/shell/` | `zeybros-shell` 0.1.0: ring-3 `Session` command interpreter with built-ins and child-process launching |
| Apps | `zeybros/apps/` | `zeybros-apps` 0.1.0: Terminal, Files, Notepad, Calculator, About, Snake, Pong, Tic-Tac-Toe and 2048 |
| Desktop | `zeybros/desktop/` | `zeybros-desktop` 0.1.0: Zeybros Desktop ring-3 compositor and window manager (pid 3) |

No crates.io dependencies; every crate here is `no_std` and builds from
this workspace. `build/zeybros.initrd` packs `/bin/zeybros-smoke` and
`/bin/zeybros-desktop` (228,118 bytes in v0.6.0).
