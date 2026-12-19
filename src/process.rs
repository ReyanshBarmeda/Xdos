//! Processes — address space + user/kernel mode metadata.

use crate::address_space::AddressSpace;
use crate::elf::{load, ElfError};
use crate::gdt::USER_DATA_SELECTOR;
use crate::pe::{self, PeError};
use crate::scheduler;
use core::sync::atomic::{AtomicU64, Ordering};

static NEXT_PID: AtomicU64 = AtomicU64::new(2);

extern "C" {
    fn enter_user_mode(entry: u64, stack: u64) -> !;
}

pub struct Process {
    pub pid: u64,
    pub name: &'static str,
    pub kind: crate::task::TaskKind,
    pub address_space: AddressSpace,
    pub user_entry: u64,
    pub user_stack: u64,
}

impl Process {
    pub fn spawn_kernel_thread(
        name: &'static str,
        entry: extern "C" fn(u64) -> !,
        arg: u64,
    ) -> Result<u64, crate::memory::MapError> {
        let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
        scheduler::spawn_with_pid(pid, name, entry, arg, crate::task::TaskKind::KernelThread, 0)?;
        Ok(pid)
    }

    pub fn spawn_elf(name: &'static str, image: &'static [u8]) -> Result<u64, ElfError> {
        let aspace = AddressSpace::new().map_err(ElfError::Map)?;
        let loaded = load(&aspace, image)?;
        let stack = aspace.map_user_stack().map_err(ElfError::Map)?;
        let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);

        let proc = Process {
            pid,
            name,
            kind: crate::task::TaskKind::User,
            address_space: aspace,
            user_entry: loaded.entry,
            user_stack: stack,
        };

        scheduler::spawn_user_process(proc)?;
        Ok(pid)
    }

    /// Load a PE32+ `.exe` into a fresh address space and schedule it as
    /// a ring-3 user process. Returns the metadata the shell reports.
    pub fn spawn_pe(name: &'static str, image: &[u8]) -> Result<PeProcess, PeError> {
        let aspace = AddressSpace::new().map_err(PeError::Map)?;
        let loaded = pe::load(&aspace, image)?;
        let stack_top = aspace.map_user_stack().map_err(PeError::Map)?;

        // Windows x64 functions expect RSP % 16 == 8 on entry, as if a
        // CALL had just pushed a return address. Seed that slot with 0.
        let entry_rsp = stack_top - 8;
        aspace.write_bytes(entry_rsp, &[0u8; 8]);

        let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
        let proc = Process {
            pid,
            name,
            kind: crate::task::TaskKind::User,
            address_space: aspace,
            user_entry: loaded.entry,
            user_stack: entry_rsp,
        };

        scheduler::spawn_user_process(proc).map_err(PeError::Map)?;
        Ok(PeProcess {
            pid,
            entry: loaded.entry,
            image_base: loaded.image_base,
            size_of_image: loaded.size_of_image,
            imports: loaded.imports,
        })
    }
}

/// Summary of a loaded PE32+ process.
pub struct PeProcess {
    pub pid: u64,
    pub entry: u64,
    pub image_base: u64,
    pub size_of_image: u64,
    pub imports: usize,
}

pub extern "C" fn user_process_wrapper(proc_ptr: u64) -> ! {
    user_launch_trampoline(proc_ptr as *const Process);
}

/// Trampoline task: activate process CR3 and iretq into user code.
pub(crate) fn user_launch_trampoline(proc: *const Process) -> ! {
    let proc = unsafe { &*proc };
    proc.address_space.activate();
    unsafe {
        // Load user data segments before iretq (ignored in 64-bit user except SS).
        core::arch::asm!(
            "mov ds, {ds:x}",
            "mov es, {ds:x}",
            ds = in(reg) USER_DATA_SELECTOR,
            options(nostack, preserves_flags),
        );
        enter_user_mode(proc.user_entry, proc.user_stack);
    }
}

/// Stored on the heap for the lifetime of the user task.
pub fn leak_process_box(p: Process) -> *const Process {
    let b = alloc::boxed::Box::new(p);
    alloc::boxed::Box::into_raw(b)
}
