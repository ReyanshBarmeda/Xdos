Xdos kernel architecture
========================

This guide describes how Xdos boots, which subsystems exist, and where the
current limits are.


Boot sequence
-------------

1. **`boot/boot.S`** - GRUB loads this at 1 MiB in 32-bit protected mode. It
   stashes the Multiboot2 info pointer from `ebx` (CPUID clobbers `ebx`, so
   this happens first), verifies Multiboot2/CPUID/long-mode support,
   identity-maps the first 1 GiB with 2 MiB pages, enables PAE + long mode +
   paging, and far-jumps to 64-bit code.
2. **`boot/long_mode_start.S`** - reloads segment registers, puts the
   Multiboot2 pointer in `rdi`, calls `kernel_main`.
3. **`src/lib.rs`** - brings up subsystems in dependency order: GDT (the IDT
   references its selectors) -> IDT (so faults are reportable) -> PIC
   (remap before enabling interrupts) -> frame allocator -> heap -> `sti`.


What works
----------

| Subsystem | File | Notes |
|---|---|---|
| Boot to long mode | `boot/boot.S` | Multiboot2, CPUID checks, 1 GiB identity map, PAE + long mode |
| GDT + TSS | `src/gdt.rs` | Includes an IST stack so stack overflow panics instead of rebooting |
| Interrupts (IDT) | `src/interrupts.rs` | Divide-by-zero, breakpoint, invalid opcode, GPF, page fault, double fault |
| PIC remapping | `src/pic.rs` | Moves IRQs off the exception vectors to 0x20-0x2F |
| Timer | `src/pit.rs` | PIT at 100 Hz; uptime counter and `sleep_ms` |
| Keyboard | `src/keyboard.rs` | PS/2 scancode set 1, shift + caps lock, 128-byte ring buffer |
| Mouse | `src/mouse.rs` | Polled PS/2 aux-port packets, bounds-clamped position |
| Physical memory | `src/memory.rs` | Multiboot2 memory map parsing, bitmap frame allocator (alloc **and** free) |
| Virtual memory | `src/memory.rs` | 4 KiB page mapper, table walking, address translation |
| Kernel heap | `src/allocator.rs` | Linked-list allocator with coalescing; `Box`, `Vec`, `String` all work |
| Output | `src/vga_buffer.rs`, `src/serial.rs`, `src/framebuffer.rs` | `println!` to VGA text + framebuffer console + COM1; `serial_println!` to COM1 only |
| Framebuffer console | `src/framebuffer.rs`, `src/font.rs` | 80x25 text console rendered with an embedded 8x16 CP437 font below the GUI title bar |
| GUI | `src/gui/mod.rs` | Title bar and 12x19 arrow pointer on the linear framebuffer; restores console cells under the pointer |
| Scheduler | `src/scheduler.rs`, `src/task.rs` | Round-robin preemptive tasks with context switch |
| PCI | `src/pci.rs` | 32-bit config-space scan and device list |
| Filesystem | `src/vfs/` | In-memory ramfs mounted at `/` |
| IPC | `src/ipc.rs` | 32-slot message queue |
| Syscalls | `src/syscall.rs`, `boot/syscall_entry.S` | `syscall`/`sysret` entry; ring-3 GDT segments ready |
| ELF / processes | `src/elf.rs`, `src/process.rs`, `src/address_space.rs` | ELF loader and per-process page-table scaffolding |


Rendering and output
--------------------

In graphics mode GRUB hands over a 1280x800, 32 bpp linear framebuffer at
`0xfd000000` with a 5120-byte pitch. The legacy VGA text aperture at
`0xb8000` cannot be read back in this mode (it returns `0xff`), so the console
writer keeps a 4000-byte RAM shadow of the 80x25 text grid. Every printed
cell is drawn into the framebuffer with the embedded 8x16 VGA font, scaled
to 16x31 pixels below the 24-pixel title bar. Scrolling lifts the rendered
console by one cell row in a single overlapping copy and repaints only the
new bottom row.

`println!` writes to the screen and COM1; the serial log carries the same
boot lines that appear on the console. The scheduler counter tasks and the
panic serial line use `serial_println!` so the screen stays readable.


Memory layout
-------------

- The boot stub identity-maps the first 1 GiB using 2 MiB huge pages, so
  physical addresses equal virtual addresses inside that window and page-table
  frames can be dereferenced directly.
- The frame allocator is a bitmap covering up to 1 GiB (262144 frames, 32 KiB
  of bitmap).
- The kernel heap is a fixed 1 MiB window mapped at boot.


Known limitations
-----------------

- **1 GiB memory ceiling.** The frame allocator only manages memory inside the
  boot identity map, because page tables are dereferenced directly at their
  physical addresses. Going beyond this means extending the boot mapping or
  moving to a higher-half kernel with a physical-memory offset mapping.
- **`active_level4_table()` hands out `&'static mut` repeatedly**, which is
  technically aliasing UB. It is the usual hobby-kernel shortcut and works in
  practice, but it is not sound.
- **No APIC, no SMP.** The PIC and PIT are single-core legacy hardware.
  Multiprocessing needs the APIC and IO-APIC.
- **Keyboard is US layout, no extended (0xE0) scancodes** - so no arrow keys
  yet.
- **Mouse is polled, not interrupt-driven**, and uses raw PS/2 counts without
  acceleration or scaling.
- **The heap is fixed at 1 MiB** and cannot grow.
- **The framebuffer console is tuned for 1280x800.** Other modes work, but
  the 80x25 grid scales to whatever resolution GRUB provides.


Next steps
----------

The natural order from here:

1. **Ring-3 entry** - `iretq` into mapped flat binaries at `0x0040_0000`
   (`src/userland.rs`).
2. **True processes** - separate page tables per user task; `getpid` already
   stubbed.
3. **A real filesystem** - block driver on top of the ramfs VFS layer.
4. **Drivers** - bind the e1000 NIC found by PCI, PS/2 mouse interrupts,
   and a simple shell user program.

Adding C modules is also straightforward whenever you want them: a `build.rs`
using the `cc` crate compiles `csrc/*.c` freestanding, and Rust calls in
through `extern "C"`.
