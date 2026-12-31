# Zeybros

Zeybros is the operating system / userland layer that runs on the **Xdos**
kernel. Xdos stays the only kernel in this repository; Zeybros owns
everything that runs in ring 3.

| Layer | Where | Status |
|---|---|---|
| Kernel | `kernel/` | Xdos 0.5.0 (GUI and apps still linked in-kernel during the transition) |
| ABI | `zeybros/abi/` | Syscall numbers, error codes and ABI types shared by kernel and userland |
| Smoke test | `zeybros/smoke/` | Ring-3 ELF packed into the boot initrd; 103-check ABI self-test |
| Runtime | `zeybros/runtime/` (planned) | Ring-3 startup, syscall wrappers, allocator |
| Desktop shell | `zeybros/desktop/` (planned) | Compositor, window manager, dock, launcher |
| Apps | `zeybros/apps/` (planned) | Terminal, Files, Notepad, Calculator, About, games |

No crates.io dependencies; every crate here is `no_std` + `alloc` and
builds from this workspace.
