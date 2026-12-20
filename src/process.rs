//! Processes — address space + user/kernel mode metadata.

use crate::address_space::AddressSpace;
use crate::elf::{load, ElfError};
use crate::gdt::USER_DATA_SELECTOR;
use crate::memory::{MapError, PAGE_SIZE};
use crate::pe::{self, PeError};
use crate::scheduler;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

static NEXT_PID: AtomicU64 = AtomicU64::new(2);

extern "C" {
    fn enter_user_mode(entry: u64, stack: u64) -> !;
}

/// Opaque `HANDLE` returned by `GetProcessHeap` and accepted by the
/// heap API thunks.
pub const WIN32_PROCESS_HEAP: u64 = 1;

const USER_HEAP_BASE: u64 = 0x0000_0000_9000_0000;
const USER_HEAP_LIMIT: u64 = 0x0000_0000_C000_0000;
const VIRTUAL_VA_MIN: u64 = 0x0000_0001_0000_0000;
const VIRTUAL_VA_LIMIT: u64 = 0x0000_8000_0000_0000;
const VIRTUAL_SEARCH_BASE: u64 = 0x0000_2000_0000_0000;
const MAX_COMMIT_SIZE: u64 = 128 * 1024 * 1024;
const MAX_RESERVE_SIZE: u64 = 1024 * 1024 * 1024;

const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const MEM_DECOMMIT: u32 = 0x4000;
const MEM_RELEASE: u32 = 0x8000;

const HEAP_ZERO_MEMORY: u32 = 0x0000_0008;

pub struct Process {
    pub pid: u64,
    pub name: &'static str,
    pub kind: crate::task::TaskKind,
    pub address_space: AddressSpace,
    pub user_entry: u64,
    pub user_stack: u64,
    // --- Minimal Win32 user-memory state ---
    /// Reserved `VirtualAlloc` ranges as `(base, end)` (page aligned).
    reservations: Vec<(u64, u64)>,
    /// Next candidate base for `VirtualAlloc(NULL, ...)`.
    valloc_next: u64,
    /// Bump frontier of the process heap arena.
    heap_next: u64,
    /// Free heap blocks as `(address, size)`, kept sorted/coalesced.
    heap_free: Vec<(u64, u64)>,
    /// Live heap blocks keyed by returned address -> aligned size.
    heap_live: BTreeMap<u64, u64>,
}

impl Process {
    pub fn spawn_kernel_thread(
        name: &'static str,
        entry: extern "C" fn(u64) -> !,
        arg: u64,
    ) -> Result<u64, crate::memory::MapError> {
        let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
        scheduler::spawn_with_pid(
            pid,
            name,
            entry,
            arg,
            crate::task::TaskKind::KernelThread,
            0,
            core::ptr::null_mut(),
        )?;
        Ok(pid)
    }

    pub fn spawn_elf(name: &'static str, image: &'static [u8]) -> Result<u64, ElfError> {
        scheduler::reap_pending();
        let mut aspace = AddressSpace::new().map_err(ElfError::Map)?;
        let loaded = load(&mut aspace, image)?;
        let stack = aspace.map_user_stack().map_err(ElfError::Map)?;
        let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);

        let proc = Process::new_user(
            pid,
            name,
            aspace,
            loaded.entry,
            stack,
        );

        scheduler::spawn_user_process(proc)?;
        Ok(pid)
    }

    /// Load a PE32+ `.exe` into a fresh address space and schedule it as
    /// a ring-3 user process. Returns the metadata the shell reports.
    pub fn spawn_pe(name: &'static str, image: &[u8]) -> Result<PeProcess, PeError> {
        scheduler::reap_pending();
        let mut aspace = AddressSpace::new().map_err(PeError::Map)?;
        let loaded = pe::load(&mut aspace, image)?;
        let stack_top = aspace.map_user_stack().map_err(PeError::Map)?;

        // Windows x64 functions expect RSP % 16 == 8 on entry, as if a
        // CALL had just pushed a return address. Seed that slot with 0.
        let entry_rsp = stack_top - 8;
        aspace.write_bytes(entry_rsp, &[0u8; 8]);

        let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
        let proc = Process::new_user(
            pid,
            name,
            aspace,
            loaded.entry,
            entry_rsp,
        );

        scheduler::spawn_user_process(proc).map_err(PeError::Map)?;
        Ok(PeProcess {
            pid,
            entry: loaded.entry,
            image_base: loaded.image_base,
            preferred_base: loaded.preferred_base,
            relocations: loaded.relocations,
            size_of_image: loaded.size_of_image,
            imports: loaded.imports,
        })
    }

    fn new_user(
        pid: u64,
        name: &'static str,
        address_space: AddressSpace,
        user_entry: u64,
        user_stack: u64,
    ) -> Self {
        Process {
            pid,
            name,
            kind: crate::task::TaskKind::User,
            address_space,
            user_entry,
            user_stack,
            reservations: Vec::new(),
            valloc_next: VIRTUAL_SEARCH_BASE,
            heap_next: USER_HEAP_BASE,
            heap_free: Vec::new(),
            heap_live: BTreeMap::new(),
        }
    }

    // -----------------------------------------------------------------
    // Minimal Win32 memory APIs (VirtualAlloc/VirtualFree, Heap*)
    // -----------------------------------------------------------------

    /// `VirtualAlloc(lpAddress, dwSize, flAllocationType, flProtect)`.
    /// Returns the base address or 0 on failure.
    pub fn win32_virtual_alloc(
        &mut self,
        address: u64,
        size: u64,
        alloc_type: u32,
        protect: u32,
    ) -> u64 {
        if size == 0 {
            return 0;
        }
        let aligned = match round_up_page(size) {
            Some(v) => v,
            None => return 0,
        };
        let want_reserve = alloc_type & MEM_RESERVE != 0;
        let want_commit = alloc_type & MEM_COMMIT != 0;
        if !want_reserve && !want_commit {
            return 0;
        }
        if alloc_type & !(MEM_RESERVE | MEM_COMMIT | 0x0020_0000) != 0 {
            // Accept only reserve/commit (MEM_WRITE_WATCH is ignored).
            return 0;
        }
        if want_reserve && aligned > MAX_RESERVE_SIZE {
            return 0;
        }
        if want_commit && aligned > MAX_COMMIT_SIZE {
            return 0;
        }
        let perms = if want_commit {
            match protection_perms(protect) {
                Some(p) => Some(p),
                None => return 0,
            }
        } else {
            None
        };

        if address == 0 {
            // A NULL base requires a fresh reservation.
            if !want_reserve {
                return 0;
            }
            let base = match self.find_free_virtual_range(aligned) {
                Some(v) => v,
                None => return 0,
            };
            self.reservations.push((base, base + aligned));
            if want_commit {
                let (w, x) = perms.unwrap();
                if self.map_virtual_pages(base, aligned, w, x).is_err() {
                    self.reservations.pop();
                    return 0;
                }
            }
            return base;
        }

        if address < VIRTUAL_VA_MIN
            || address & (PAGE_SIZE - 1) != 0
            || address > VIRTUAL_VA_LIMIT
        {
            return 0;
        }
        let end = match address.checked_add(aligned) {
            Some(e) if e <= VIRTUAL_VA_LIMIT => e,
            _ => return 0,
        };

        match (want_reserve, want_commit) {
            (true, _) => {
                // Reserving a fresh explicit range.
                if !self.range_is_free(address, end) {
                    return 0;
                }
                self.reservations.push((address, end));
                if want_commit {
                    let (w, x) = perms.unwrap();
                    if self.map_virtual_pages(address, aligned, w, x).is_err() {
                        self.reservations.pop();
                        return 0;
                    }
                }
                address
            }
            (false, true) => {
                // Committing pages inside an existing reservation.
                if self.reservation_containing(address, end).is_none() {
                    return 0;
                }
                let (w, x) = perms.unwrap();
                if self.map_virtual_pages(address, aligned, w, x).is_err() {
                    return 0;
                }
                address
            }
            _ => 0,
        }
    }

    /// `VirtualFree(lpAddress, dwSize, dwFreeType)` -> BOOL.
    pub fn win32_virtual_free(&mut self, address: u64, size: u64, free_type: u32) -> bool {
        match free_type {
            MEM_DECOMMIT => {
                if address < VIRTUAL_VA_MIN
                    || address & (PAGE_SIZE - 1) != 0
                    || size == 0
                {
                    return false;
                }
                let aligned = match round_up_page(size) {
                    Some(v) => v,
                    None => return false,
                };
                let end = match address.checked_add(aligned) {
                    Some(e) if e <= VIRTUAL_VA_LIMIT => e,
                    _ => return false,
                };
                if self.reservation_containing(address, end).is_none() {
                    return false;
                }
                self.address_space.free_user_range(address, aligned);
                true
            }
            MEM_RELEASE => {
                if size != 0 {
                    return false;
                }
                let Some(index) = self
                    .reservations
                    .iter()
                    .position(|&(base, _)| base == address)
                else {
                    return false;
                };
                let (base, end) = self.reservations.remove(index);
                self.address_space.free_user_range(base, end - base);
                true
            }
            _ => false,
        }
    }

    /// `GetProcessHeap()`.
    pub fn win32_get_process_heap(&self) -> u64 {
        WIN32_PROCESS_HEAP
    }

    /// `HeapAlloc(hHeap, dwFlags, dwBytes)` -> pointer or 0.
    pub fn win32_heap_alloc(&mut self, flags: u32, bytes: u64) -> u64 {
        if flags & !HEAP_ZERO_MEMORY != 0 {
            return 0;
        }
        let requested = bytes.max(1);
        let need = match requested.checked_add(15) {
            Some(v) => v & !15,
            None => return 0,
        };
        if need == 0 {
            return 0;
        }

        // First-fit reuse of a freed block, otherwise grow at the frontier.
        let mut reused = None;
        for (i, &(_, size)) in self.heap_free.iter().enumerate() {
            if size >= need {
                reused = Some(i);
                break;
            }
        }
        let (addr, from_free) = if let Some(i) = reused {
            let (addr, size) = self.heap_free.remove(i);
            if size > need {
                self.heap_free.push((addr + need, size - need));
                self.heap_free.sort_unstable_by_key(|b| b.0);
            }
            (addr, true)
        } else {
            let addr = self.heap_next;
            let end = match addr.checked_add(need) {
                Some(e) if e <= USER_HEAP_LIMIT => e,
                _ => return 0,
            };
            self.heap_next = end;
            (addr, false)
        };

        let page_start = addr & !(PAGE_SIZE - 1);
        let page_end = match (addr + need).checked_add(PAGE_SIZE - 1) {
            Some(v) => v & !(PAGE_SIZE - 1),
            None => {
                if from_free {
                    self.release_heap_block(addr, need);
                }
                return 0;
            }
        };
        let mut newly_mapped: Vec<u64> = Vec::new();
        let mut page = page_start;
        while page < page_end {
            match self.address_space.ensure_user_page(page, true, false) {
                Ok(true) => newly_mapped.push(page),
                Ok(false) => {}
                Err(_) => {
                    for p in newly_mapped {
                        self.address_space.free_user_page(p);
                    }
                    if from_free {
                        self.release_heap_block(addr, need);
                    } else {
                        self.heap_next = addr;
                    }
                    return 0;
                }
            }
            page += PAGE_SIZE;
        }

        if flags & HEAP_ZERO_MEMORY != 0 {
            self.address_space.zero_bytes(addr, need as usize);
        }
        self.heap_live.insert(addr, need);
        addr
    }

    /// `HeapFree(hHeap, dwFlags, lpMem)` -> BOOL.
    pub fn win32_heap_free(&mut self, ptr: u64) -> bool {
        if ptr == 0 {
            return true;
        }
        let Some(size) = self.heap_live.remove(&ptr) else {
            return false;
        };
        self.release_heap_block(ptr, size);
        true
    }

    fn release_heap_block(&mut self, addr: u64, size: u64) {
        self.heap_free.push((addr, size));
        self.heap_free.sort_unstable_by_key(|b| b.0);
        let mut merged: Vec<(u64, u64)> = Vec::with_capacity(self.heap_free.len());
        for (a, s) in self.heap_free.drain(..) {
            if let Some(last) = merged.last_mut() {
                if last.0.checked_add(last.1) == Some(a) {
                    last.1 = last.1.saturating_add(s);
                    continue;
                }
            }
            merged.push((a, s));
        }
        self.heap_free = merged;
    }

    fn reservation_containing(&self, start: u64, end: u64) -> Option<usize> {
        self.reservations
            .iter()
            .position(|&(base, r_end)| base <= start && end <= r_end)
    }

    fn range_is_free(&self, start: u64, end: u64) -> bool {
        // The process heap is a private bump arena, not a reservation, so
        // an explicit VirtualAlloc range must never be allowed to overlap
        // it: the heap would otherwise hand out addresses inside pages
        // that VirtualAlloc already mapped.
        if start < USER_HEAP_LIMIT && USER_HEAP_BASE < end {
            return false;
        }
        if self
            .reservations
            .iter()
            .any(|&(base, r_end)| start < r_end && base < end)
        {
            return false;
        }
        !self.address_space.any_page_mapped_in(start, end)
    }

    fn find_free_virtual_range(&mut self, size: u64) -> Option<u64> {
        let mut candidate = self.valloc_next.max(VIRTUAL_SEARCH_BASE);
        candidate = (candidate + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        loop {
            let end = candidate.checked_add(size)?;
            if end > VIRTUAL_VA_LIMIT {
                return None;
            }
            if let Some(&(base, r_end)) = self
                .reservations
                .iter()
                .find(|&&(base, r_end)| candidate < r_end && base < end)
            {
                candidate = (r_end + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
                let _ = base;
                continue;
            }
            // Walk the candidate range looking for an existing user page
            // (image, stack, explicit VirtualAlloc, etc.).
            let mut collision = None;
            let mut page = candidate;
            while page < end {
                if self.address_space.is_user_page_mapped(page) {
                    collision = Some(page);
                    break;
                }
                page += PAGE_SIZE;
            }
            if let Some(page) = collision {
                candidate = (page + 0x20_0000) & !(0x20_0000 - 1);
                continue;
            }
            self.valloc_next = end;
            return Some(candidate);
        }
    }

    fn map_virtual_pages(
        &mut self,
        base: u64,
        size: u64,
        writable: bool,
        executable: bool,
    ) -> Result<(), MapError> {
        let mut newly_mapped: Vec<u64> = Vec::new();
        let mut page = base;
        let end = base + size;
        while page < end {
            match self
                .address_space
                .ensure_user_page(page, writable, executable)
            {
                Ok(true) => newly_mapped.push(page),
                Ok(false) => {}
                Err(e) => {
                    for p in newly_mapped {
                        self.address_space.free_user_page(p);
                    }
                    return Err(e);
                }
            }
            page += PAGE_SIZE;
        }
        Ok(())
    }
}

fn round_up_page(size: u64) -> Option<u64> {
    size.checked_add(PAGE_SIZE - 1)
        .map(|v| v & !(PAGE_SIZE - 1))
}

/// Translate a Win32 `PAGE_*` protection constant into `(writable, executable)`.
fn protection_perms(protect: u32) -> Option<(bool, bool)> {
    match protect & 0xFF {
        0x02 => Some((false, false)),             // PAGE_READONLY
        0x04 | 0x08 => Some((true, false)),      // PAGE_READWRITE / WRITECOPY
        0x10 | 0x20 => Some((false, true)),      // PAGE_EXECUTE / EXECUTE_READ
        0x40 | 0x80 => Some((true, true)),       // PAGE_EXECUTE_READWRITE / WRITECOPY
        _ => None,
    }
}

/// Summary of a loaded PE32+ process.
pub struct PeProcess {
    pub pid: u64,
    pub entry: u64,
    pub image_base: u64,
    pub preferred_base: u64,
    pub relocations: usize,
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

/// Hand the process to the scheduler on the heap. The task records this
/// pointer and the scheduler frees the box (dropping the address space
/// and returning every user frame) when the task exits or faults.
pub fn leak_process_box(p: Process) -> *const Process {
    let b = alloc::boxed::Box::new(p);
    alloc::boxed::Box::into_raw(b)
}
