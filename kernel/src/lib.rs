#![no_std]
#![feature(abi_x86_interrupt)]

//! # Xdos
//!
//! A 64-bit x86 kernel. boot.S takes the CPU from the 32-bit protected
//! mode GRUB hands us into long mode, then calls `kernel_main` here.

extern crate alloc;

#[cfg(all(feature = "compat", feature = "minimal"))]
compile_error!("features `compat` and `minimal` are mutually exclusive");
#[cfg(not(any(feature = "compat", feature = "minimal")))]
compile_error!("enable exactly one profile feature: `compat` (default) or `minimal`");

pub mod address_space;
pub mod allocator;
#[cfg(feature = "compat")]
pub mod apps;
pub mod boot_info;
pub mod build;
pub mod channel;
#[cfg(feature = "compat")]
pub mod cmd;
#[cfg(feature = "compat")]
pub mod console;
pub mod cpu;
pub mod display;
pub mod driver;
pub mod elf;
pub mod font;
pub mod framebuffer;
pub mod gdt;
#[cfg(feature = "compat")]
pub mod gui;
pub mod handle;
pub mod input;
pub mod interrupts;
pub mod ipc;
pub mod keyboard;
pub mod memory;
pub mod mouse;
pub mod net;
pub mod pci;
pub mod pe;
pub mod pic;
pub mod pit;
pub mod process;
pub mod rtc;
pub mod scheduler;
pub mod security;
pub mod serial;
#[cfg(feature = "compat")]
pub mod shell;
pub mod sync;
pub mod syscall;
pub mod task;
pub mod userland;
pub mod vga_buffer;
pub mod vfs;
pub mod win32;

use alloc::vec::Vec;
use core::panic::PanicInfo;
use vga_buffer::Color;

/// Entry point, called from boot/long_mode_start.S.
///
/// `multiboot_info_addr` is the pointer GRUB left in ebx, forwarded
/// through the boot stub.
#[no_mangle]
pub extern "C" fn kernel_main(multiboot_info_addr: u64) -> ! {
    serial::init();

    {
        let mut writer = vga_buffer::WRITER.lock();
        writer.clear_screen();
        writer.set_color(Color::LightCyan, Color::Black);
    }

    // Boot banner in solid CP437 block glyphs (0xDB). Written as raw
    // bytes rather than through println!, because the formatting path
    // folds non-ASCII down to a placeholder glyph.
    //
    // Stored one row per entry rather than as a single literal with
    // backslash-newline continuations: those eat the following line's
    // leading whitespace, which would strip the centring padding.
    const BANNER: [&[u8]; 6] = [
        b"                       \xDB\xDB   \xDB\xDB  \xDB\xDB\xDB\xDB\xDB\xDB    \xDB\xDB\xDB\xDB\xDB    \xDB\xDB\xDB\xDB\xDB\xDB",
        b"                        \xDB\xDB \xDB\xDB   \xDB\xDB   \xDB\xDB  \xDB\xDB   \xDB\xDB  \xDB\xDB",
        b"                         \xDB\xDB\xDB    \xDB\xDB   \xDB\xDB  \xDB\xDB   \xDB\xDB   \xDB\xDB\xDB\xDB\xDB",
        b"                         \xDB\xDB\xDB    \xDB\xDB   \xDB\xDB  \xDB\xDB   \xDB\xDB       \xDB\xDB",
        b"                        \xDB\xDB \xDB\xDB   \xDB\xDB   \xDB\xDB  \xDB\xDB   \xDB\xDB  \xDB\xDB   \xDB\xDB",
        b"                       \xDB\xDB   \xDB\xDB  \xDB\xDB\xDB\xDB\xDB\xDB    \xDB\xDB\xDB\xDB\xDB    \xDB\xDB\xDB\xDB\xDB",
    ];

    cpu::without_interrupts(|| {
        let mut writer = vga_buffer::WRITER.lock();
        writer.write_byte(b'\n');
        for row in BANNER {
            writer.write_bytes(row);
            writer.write_byte(b'\n');
        }
        writer.set_color(Color::LightGray, Color::Black);
        writer.write_byte(b'\n');
    });

    serial_println!(concat!(
        "\n",
        "                       ##   ##  ######    #####    ######\n",
        "                        ## ##   ##   ##  ##   ##  ##     \n",
        "                         ###    ##   ##  ##   ##   ##### \n",
        "                         ###    ##   ##  ##   ##       ##\n",
        "                        ## ##   ##   ##  ##   ##  ##   ##\n",
        "                       ##   ##  ######    #####    ##### \n",
    ));
    serial_println!("[xdos] serial up, entering init");
    serial_println!("[xdos] Xdos {} - {}", build::VERSION, build::stamp());

    cpu::init_boot();

    unsafe {
        boot_info::init(multiboot_info_addr);
    }

    // Order matters here.
    //
    // The GDT comes first because the IDT's gate descriptors reference
    // the kernel code selector it installs, and the double-fault gate
    // references the TSS's IST stack.
    gdt::init();
    println!("[ ok ] GDT + TSS loaded (incl. ring-3 segments)");

    // Then the IDT, so that any fault from this point on is reported
    // rather than silently triple-faulting.
    interrupts::init_idt();
    println!("[ ok ] IDT loaded");

    // Remap the PIC before enabling interrupts, or IRQ0 would arrive on
    // vector 8 and be mistaken for a double fault.
    pic::init();
    pit::init();
    println!("[ ok ] PIC remapped, PIT at {} Hz", pit::TICK_HZ);

    // Physical memory must be up before the heap, which needs frames.
    unsafe { memory::init(multiboot_info_addr) };
    // Create the shared kernel L3 slot for task kernel stacks before any
    // process address space exists, so every process shares it and stacks
    // allocated later (for ring-3 spawns) are mapped on every CR3.
    if let Err(e) = memory::ensure_kernel_l4_entry(task::TASK_STACK_REGION_BASE) {
        panic!("task stack region setup failed: {:?}", e);
    }
    let (used, total) = memory::stats();
    println!(
        "[ ok ] frame allocator: {} KiB usable, {} KiB in use",
        total * 4,
        used * 4
    );

    match allocator::init() {
        Ok(()) => println!("[ ok ] kernel heap: {} KiB mapped", allocator::HEAP_SIZE / 1024),
        Err(e) => panic!("heap initialization failed: {:?}", e),
    }

    syscall::init();
    vfs::init();
    vfs::initrd::mount_boot_modules();
    ipc::init();
    driver::init_framework();
    let pci_devices = pci::init();
    driver::init_all(&pci_devices);
    mouse::init();
    framebuffer::init_from_boot();
    display::init();
    if let Some(info) = display::info() {
        // Start the pointer at the middle of the screen instead of the
        // top-left corner.
        mouse::set_position((info.width / 2) as i32, (info.height / 2) as i32);
    }
    #[cfg(feature = "compat")]
    gui::init();
    net::init();

    // Interrupts stay masked until every handler is in place.
    cpu::enable_interrupts();
    println!("[ ok ] interrupts enabled");

    self_test();

    // Everything from here on runs as scheduled tasks, not as
    // kernel_main's own code — scheduler::start() never returns to this
    // stack. The counter tasks exist only to make multitasking visible:
    // their interleaved serial output is the proof the scheduler is
    // actually switching between them, not just running one to
    // completion.
    spawn_zeybros_smoke();
    spawn_zeybros_desktop();

    // `compat` (default) keeps the temporary in-kernel text-mode fallback
    // and demo counter tasks while the ring-3 desktop takes over graphics.
    #[cfg(feature = "compat")]
    {
        if !has_zeybros_desktop() && !framebuffer::usable() {
            scheduler::spawn("shell", shell_task, 0).expect("failed to spawn shell task");
        }
        scheduler::spawn("counter-A", counter_task, b'A' as u64)
            .expect("failed to spawn counter-A");
        scheduler::spawn("counter-B", counter_task, b'B' as u64)
            .expect("failed to spawn counter-B");
    }
    #[cfg(feature = "minimal")]
    println!("[ ok ] minimal profile: no in-kernel desktop, apps or shell");

    println!(
        "[ ok ] {} tasks spawned, handing off to scheduler",
        scheduler::task_count()
    );

    unsafe { scheduler::start() }
}

/// Spawn the ring-3 Zeybros ABI self-test when the boot initrd provides
/// `/bin/zeybros-smoke`. It runs as an ordinary user process (pid
/// allocated by the process table) and exits when finished.
fn spawn_zeybros_smoke() {
    spawn_initrd_program("zeybros-smoke", "/bin/zeybros-smoke");
}

/// Spawn an ELF program from the boot initrd as an ordinary ring-3 process.
fn spawn_initrd_program(name: &'static str, path: &str) -> bool {
    let Some(image) = vfs::read_file(path) else {
        return false;
    };
    let argv = [alloc::string::String::from(path)];
    match crate::process::Process::spawn_native(name, &image, &argv, &[], 0, None) {
        Ok(pid) => {
            println!("[ ok ] {} spawned as pid {}", name, pid);
            true
        }
        Err(e) => {
            println!("[warn] {} spawn failed: {}", name, e);
            false
        }
    }
}

fn has_zeybros_desktop() -> bool {
    vfs::stat("/bin/zeybros-desktop").is_some()
}

/// Launch the ring-3 Zeybros Desktop when the boot initrd provides it.
/// The desktop owns the screen from here on, so the kernel stops mirroring
/// its text console into the framebuffer before the scheduler starts.
fn spawn_zeybros_desktop() {
    if !has_zeybros_desktop() {
        return;
    }
    if framebuffer::usable() {
        framebuffer::set_console_mirror(false);
    }
    spawn_initrd_program("zeybros-desktop", "/bin/zeybros-desktop");
}

/// Fallback text-mode shell, used when no usable linear framebuffer was
/// provided by the bootloader. The graphical desktop normally takes over
/// the screen instead of this task.
#[cfg(feature = "compat")]
extern "C" fn shell_task(_arg: u64) -> ! {
    println!();
    println!(
        "Xdos {} text console (no drawable linear framebuffer)",
        shell::VERSION
    );
    println!("Type `help` for commands.");
    println!();

    let mut line = alloc::string::String::new();
    print!("xdos> ");
    loop {
        mouse::poll();
        while let Some(key) = keyboard::pop_key() {
            match key {
                keyboard::Key::Char(ch) if (0x20..=0x7e).contains(&ch) => {
                    line.push(ch as char);
                    print!("{}", ch as char);
                }
                keyboard::Key::Char(b'\n') | keyboard::Key::Enter => {
                    println!();
                    let out = shell::execute(&line);
                    line.clear();
                    if out.clear {
                        cpu::without_interrupts(|| {
                            let mut writer = vga_buffer::WRITER.lock();
                            writer.clear_screen();
                        });
                    }
                    if let Some(id) = out.launch {
                        println!(
                            "[gui] {} needs the graphical desktop (framebuffer not available)",
                            id.title()
                        );
                    }
                    if !out.text.is_empty() {
                        print!("{}", out.text);
                        if !out.text.ends_with('\n') {
                            println!();
                        }
                    }
                    print!("xdos> ");
                }
                keyboard::Key::Backspace => {
                    if line.pop().is_some() {
                        print!("\x08");
                    }
                }
                _ => {}
            }
        }
        cpu::hlt();
    }
}

/// A demo task proving the scheduler actually interleaves execution.
/// `arg` is an ASCII byte identifying which instance this is, so two
/// copies of the same function print distinguishably.
#[cfg(feature = "compat")]
extern "C" fn counter_task(arg: u64) -> ! {
    let label = arg as u8 as char;
    let mut count: u64 = 0;
    loop {
        serial_println!("[task {}] tick {}", label, count);
        count += 1;
        pit::sleep_ms(1000);
    }
}

/// Exercise each subsystem once so a broken one shows up at boot rather
/// than at some random later moment.
fn self_test() {
    // The IDT: a breakpoint should be caught and returned from.
    interrupts::trigger_breakpoint();

    // The heap: allocation, growth, and drop.
    let mut v: Vec<u64> = Vec::new();
    for i in 0..256 {
        v.push(i * i);
    }
    assert_eq!(v.len(), 256);
    assert_eq!(v[255], 255 * 255);
    drop(v);

    // Reallocating after the drop proves memory was actually reclaimed
    // rather than leaked.
    let v2: Vec<u8> = alloc::vec![0xAB; 4096];
    assert_eq!(v2.len(), 4096);
    drop(v2);

    // Paging: the heap's virtual address must translate to a real frame.
    let translated = memory::translate(allocator::HEAP_START);
    assert!(translated.is_some(), "heap page is not mapped");

    println!("[ ok ] self-test passed");

    // The timer: wait for ticks to confirm IRQ0 is actually firing.
    let before = pit::ticks();
    pit::sleep_ms(50);
    let after = pit::ticks();
    if after > before {
        println!("[ ok ] timer ticking ({} ticks in ~50 ms)", after - before);
    } else {
        println!("[warn] timer is not ticking - check PIC/PIT wiring");
    }
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    // A fault can happen while this very task already holds the VGA or
    // serial lock (e.g. a page fault triggered by code inside println!
    // itself). Without this, that would deadlock the panic handler
    // against itself, forever, with no other task able to release the
    // lock and no output ever printed. Forcibly freeing both locks
    // right before use is a deliberate trade: the data behind them
    // might be left mid-update, but the alternative is silence.
    unsafe {
        vga_buffer::WRITER.force_unlock();
        serial::SERIAL1.force_unlock();
        framebuffer::force_unlock();
    }

    // Print to both sinks: serial survives a scrolled-off screen, and
    // VGA is visible without a serial console attached.
    serial_println!("[xdos] KERNEL PANIC: {}", info);

    cpu::without_interrupts(|| {
        use core::fmt::Write;
        let mut writer = vga_buffer::WRITER.lock();
        writer.set_color(Color::White, Color::Red);
        let _ = write!(writer, "\nKERNEL PANIC: {}\n", info);
    });

    cpu::halt_loop();
}
