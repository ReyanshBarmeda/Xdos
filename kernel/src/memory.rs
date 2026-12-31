//! Physical and virtual memory management.
//!
//! # Physical memory and the higher-half direct map
//!
//! `boot.S` builds two mappings before entering long mode:
//!
//! * a 1 GiB low identity map (supervisor-only 2 MiB pages) so the
//!   kernel image at 1 MiB keeps working and early boot code can touch
//!   low memory; and
//! * a 64 GiB direct map of physical memory at `PHYS_MAP_BASE`
//!   (`0xFFFF_8000_0000_0000`), also with 2 MiB pages.
//!
//! Page-table frames and user frames are dereferenced through the direct
//! map (`phys_to_virt`), not through their physical addresses. That is
//! what lets the frame allocator manage memory beyond 1 GiB without
//! colliding with user virtual addresses: the low half stays free for
//! processes and the normal Windows x64 image base (`0x1_4000_0000`) is
//! not covered by a supervisor huge page.

use crate::cpu::{flush_tlb, read_cr3};
use crate::sync::Mutex;
use alloc::collections::BTreeMap;
use core::sync::atomic::{AtomicU64, Ordering};

pub const PAGE_SIZE: u64 = 4096;

/// Base of the higher-half direct map of physical memory.
pub const PHYS_MAP_BASE: u64 = 0xFFFF_8000_0000_0000;

/// Upper bound on physical memory we manage, set by the direct map built
/// in `boot.S` (64 GiB of 2 MiB pages).
pub const MAX_PHYS_ADDR: u64 = 64 * 1024 * 1024 * 1024; // 64 GiB
const MAX_FRAMES: usize = (MAX_PHYS_ADDR / PAGE_SIZE) as usize; // 16,777,216
const BITMAP_WORDS: usize = MAX_FRAMES / 64; // 262,144 u64s = 2 MiB

/// Convert a physical address inside the direct-mapped window to the
/// kernel virtual address that aliases it.
#[inline]
pub fn phys_to_virt(phys: u64) -> u64 {
    PHYS_MAP_BASE + phys
}

// Page table entry flags.
pub const PAGE_PRESENT: u64 = 1 << 0;
pub const PAGE_WRITABLE: u64 = 1 << 1;
pub const PAGE_USER: u64 = 1 << 2;
pub const PAGE_HUGE: u64 = 1 << 7;
pub const PAGE_NO_EXECUTE: u64 = 1 << 63;

pub(crate) const ADDR_MASK: u64 = 0x000F_FFFF_FFFF_F000;

extern "C" {
    static __kernel_start: u8;
    static __kernel_end: u8;
}

// ---------------------------------------------------------------------
// Multiboot2 memory map
// ---------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub struct MemoryRegion {
    pub start: u64,
    pub length: u64,
    pub usable: bool,
}

/// Walk the Multiboot2 tag list looking for the memory-map tag (type 6)
/// and call `f` for each region it describes.
///
/// # Safety
/// `info_addr` must be the pointer GRUB handed us in ebx.
unsafe fn for_each_memory_region<F: FnMut(MemoryRegion)>(info_addr: u64, mut f: F) {
    if info_addr == 0 {
        return;
    }

    let total_size = *(info_addr as *const u32) as u64;
    // Tags start after the 8-byte header (total_size + reserved).
    let mut tag_addr = info_addr + 8;
    let end = info_addr + total_size;

    while tag_addr < end {
        let tag_type = *(tag_addr as *const u32);
        let tag_size = *((tag_addr + 4) as *const u32) as u64;

        // Type 0 with size 8 terminates the list.
        if tag_type == 0 {
            break;
        }

        if tag_type == 6 {
            // mmap tag: type, size, entry_size, entry_version, entries...
            let entry_size = *((tag_addr + 8) as *const u32) as u64;
            let mut entry = tag_addr + 16;
            while entry + entry_size <= tag_addr + tag_size {
                let base = *(entry as *const u64);
                let length = *((entry + 8) as *const u64);
                let kind = *((entry + 16) as *const u32);

                f(MemoryRegion {
                    start: base,
                    length,
                    // Type 1 is conventional available RAM. Everything
                    // else (reserved, ACPI, NVS, bad) stays untouched.
                    usable: kind == 1,
                });

                entry += entry_size;
            }
        }

        // Tags are padded to an 8-byte boundary.
        tag_addr += (tag_size + 7) & !7;
    }
}

// ---------------------------------------------------------------------
// Physical frame allocator
// ---------------------------------------------------------------------

/// A bitmap allocator: one bit per 4 KiB frame, 1 = used.
///
/// A bitmap (rather than a bump pointer) means `free` actually works,
/// which the heap allocator below depends on.
pub struct FrameAllocator {
    bitmap: [u64; BITMAP_WORDS],
    total_frames: usize,
    used_frames: usize,
    /// Where to resume scanning, so repeated allocations don't rescan
    /// the whole bitmap from zero every time.
    next_hint: usize,
}

impl FrameAllocator {
    pub const fn new() -> Self {
        // Zero-initialised so the 2 MiB bitmap lives in .bss instead of
        // bloating the kernel image. `reset` fills it with "used" during
        // memory::init before anything is allocated.
        FrameAllocator {
            bitmap: [0; BITMAP_WORDS],
            total_frames: 0,
            used_frames: MAX_FRAMES,
            next_hint: 0,
        }
    }

    /// Failing closed: mark every frame used before freeing the ranges
    /// the firmware says are actually available.
    fn reset(&mut self) {
        for word in self.bitmap.iter_mut() {
            *word = u64::MAX;
        }
        self.total_frames = 0;
        self.used_frames = MAX_FRAMES;
        self.next_hint = 0;
    }

    #[inline]
    fn set_used(&mut self, frame: usize) {
        if frame >= MAX_FRAMES {
            return;
        }
        let (word, bit) = (frame / 64, frame % 64);
        if self.bitmap[word] & (1 << bit) == 0 {
            self.bitmap[word] |= 1 << bit;
            self.used_frames += 1;
        }
    }

    #[inline]
    fn set_free(&mut self, frame: usize) -> bool {
        if frame >= MAX_FRAMES {
            return false;
        }
        let (word, bit) = (frame / 64, frame % 64);
        if self.bitmap[word] & (1 << bit) != 0 {
            self.bitmap[word] &= !(1 << bit);
            self.used_frames -= 1;
            return true;
        }
        false
    }

    #[inline]
    fn is_used(&self, frame: usize) -> bool {
        if frame >= MAX_FRAMES {
            return true;
        }
        self.bitmap[frame / 64] & (1 << (frame % 64)) != 0
    }

    fn mark_range_used(&mut self, start: u64, end: u64) {
        let first = (start / PAGE_SIZE) as usize;
        // Round the end up so a partially covered frame is still
        // reserved rather than half handed out.
        let last = ((end + PAGE_SIZE - 1) / PAGE_SIZE) as usize;
        for frame in first..last.min(MAX_FRAMES) {
            self.set_used(frame);
        }
    }

    fn mark_range_free(&mut self, start: u64, end: u64) {
        // Round the start up and the end down: only fully contained
        // frames are safe to hand out.
        let first = ((start + PAGE_SIZE - 1) / PAGE_SIZE) as usize;
        let last = (end / PAGE_SIZE) as usize;
        for frame in first..last.min(MAX_FRAMES) {
            if self.set_free(frame) {
                self.total_frames += 1;
            }
        }
    }

    /// Allocate one frame, returning its physical address.
    pub fn allocate(&mut self) -> Option<u64> {
        for frame in self.next_hint..MAX_FRAMES {
            if !self.is_used(frame) {
                self.set_used(frame);
                self.next_hint = frame + 1;
                return Some(frame as u64 * PAGE_SIZE);
            }
        }
        // Wrap around and retry from the beginning before giving up.
        for frame in 0..self.next_hint.min(MAX_FRAMES) {
            if !self.is_used(frame) {
                self.set_used(frame);
                self.next_hint = frame + 1;
                return Some(frame as u64 * PAGE_SIZE);
            }
        }
        None
    }

    /// Return a frame to the pool.
    pub fn free(&mut self, phys_addr: u64) {
        let frame = (phys_addr / PAGE_SIZE) as usize;
        self.set_free(frame);
        if frame < self.next_hint {
            self.next_hint = frame;
        }
    }

    pub fn used_frames(&self) -> usize {
        // `used_frames` also counts frames that were never marked free
        // (reserved regions and memory above the installed RAM), so
        // subtract those to report only frames actually occupied inside
        // the usable pool.
        let unavailable = MAX_FRAMES.saturating_sub(self.total_frames);
        self.used_frames.saturating_sub(unavailable)
    }

    pub fn total_frames(&self) -> usize {
        self.total_frames
    }
}

pub static FRAME_ALLOCATOR: Mutex<FrameAllocator> = Mutex::new(FrameAllocator::new());

/// Allocate a frame and zero it. Page tables must start zeroed, or the
/// CPU will follow garbage entries.
pub(crate) fn allocate_zeroed_frame() -> Option<u64> {
    let frame = FRAME_ALLOCATOR.lock().allocate()?;
    unsafe {
        core::ptr::write_bytes(phys_to_virt(frame) as *mut u8, 0, PAGE_SIZE as usize);
    }
    Some(frame)
}

/// Allocate a zeroed 4 KiB frame for a kernel object outside any address
/// space (the display backbuffer uses this). The caller owns the frame
/// and must eventually return it to `FRAME_ALLOCATOR` or hand it to the
/// share table.
pub fn allocate_frame() -> Option<u64> {
    allocate_zeroed_frame()
}

/// Reference counts for frames mapped into more than one place: the
/// display backbuffer shared into processes and `MAP_SHARED` anonymous
/// pages. Frames that are not in this table are private to exactly one
/// address space (`AddressSpace::owned_frames`).
///
/// A frame enters the table with `share_frame` once per live owner: the
/// kernel backbuffer holds one reference of its own, and every mapped
/// process holds one. `release_frame` drops a reference and returns the
/// frame to the allocator when the count reaches zero.
struct SharedFrames {
    refs: BTreeMap<u64, u32>,
}

static SHARED_FRAMES: Mutex<SharedFrames> = Mutex::new(SharedFrames {
    refs: BTreeMap::new(),
});

/// Add one reference to the shared-frame table for `phys`.
pub fn share_frame(phys: u64) {
    let phys = phys & ADDR_MASK;
    let mut shared = SHARED_FRAMES.lock();
    *shared.refs.entry(phys).or_insert(0) += 1;
}

/// Drop one reference to `phys`. When the last reference goes away the
/// frame is returned to the frame allocator. Frames that were never
/// shared (not in the table) are ignored so a private frame can never be
/// double-freed through this path.
pub fn release_frame(phys: u64) {
    let phys = phys & ADDR_MASK;
    let mut shared = SHARED_FRAMES.lock();
    let Some(count) = shared.refs.get_mut(&phys) else {
        return;
    };
    if *count > 1 {
        *count -= 1;
        return;
    }
    shared.refs.remove(&phys);
    drop(shared);
    FRAME_ALLOCATOR.lock().free(phys);
}

// ---------------------------------------------------------------------
// Page tables
// ---------------------------------------------------------------------

#[repr(C, align(4096))]
pub struct PageTable {
    pub entries: [u64; 512],
}

impl PageTable {
    /// # Safety
    /// `phys` must be the physical address of a page-table frame that is
    /// mapped in the direct-map window (all RAM up to MAX_PHYS_ADDR is).
    pub(crate) unsafe fn from_phys<'a>(phys: u64) -> &'a mut PageTable {
        &mut *(phys_to_virt(phys) as *mut PageTable)
    }
}

/// The level-4 table currently loaded in CR3.
///
/// # Safety
/// Caller must not create aliasing mutable references to it.
pub unsafe fn active_level4_table() -> &'static mut PageTable {
    PageTable::from_phys(read_cr3() & ADDR_MASK)
}

/// Physical address of the kernel's root L4 table, captured at the start
/// of `memory::init` while the boot page tables are still active. New
/// process address spaces clone their kernel entries from this table
/// rather than from whatever CR3 happens to be loaded (which, during a
/// `SYS_SPAWN` from ring 3, is the parent process's private table).
static KERNEL_ROOT_L4: AtomicU64 = AtomicU64::new(0);

pub fn kernel_root_l4() -> u64 {
    let saved = KERNEL_ROOT_L4.load(Ordering::Relaxed);
    if saved != 0 {
        saved
    } else {
        read_cr3() & ADDR_MASK
    }
}

/// Ensure the kernel root L4 has a (shared) L3 table for `virt`'s 512 GiB
/// slot. Called at boot for the task-stack region so stacks mapped later
/// (including ones allocated while a user process's CR3 is active) live
/// in the shared kernel table every address space points at.
pub fn ensure_kernel_l4_entry(virt: u64) -> Result<(), MapError> {
    let l4_index = ((virt >> 39) & 0x1FF) as usize;
    unsafe {
        let l4 = active_level4_table();
        if l4.entries[l4_index] & PAGE_PRESENT == 0 {
            let frame = allocate_zeroed_frame().ok_or(MapError::OutOfFrames)?;
            // Intermediate entries carry U/S so leaf mappings under them
            // can be user-accessible when the leaf PTE says so; the leaf
            // entries for kernel stacks stay supervisor-only.
            l4.entries[l4_index] = frame | PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER;
        }
    }
    Ok(())
}

#[derive(Debug)]
pub enum MapError {
    OutOfFrames,
    /// The virtual address falls inside a 2 MiB huge page, which this
    /// simple mapper will not split.
    ParentIsHugePage,
    AlreadyMapped,
    /// The page is not currently mapped in the target address space.
    NotMapped,
    /// The address is invalid for a user mapping (misaligned, out of the
    /// user half, or reserved).
    InvalidAddress,
    /// The address falls in a range backed by a shared kernel page table
    /// (or the non-canonical/high half), so a user mapper must not alter it.
    KernelReserved,
}

/// Map one 4 KiB virtual page to one 4 KiB physical frame.
pub fn map_page(virt: u64, phys: u64, flags: u64) -> Result<(), MapError> {
    let l4_index = ((virt >> 39) & 0x1FF) as usize;
    let l3_index = ((virt >> 30) & 0x1FF) as usize;
    let l2_index = ((virt >> 21) & 0x1FF) as usize;
    let l1_index = ((virt >> 12) & 0x1FF) as usize;

    unsafe {
        let l4 = active_level4_table();
        let l3 = next_table(l4, l4_index)?;
        let l2 = next_table(l3, l3_index)?;
        let l1 = next_table(l2, l2_index)?;

        if l1.entries[l1_index] & PAGE_PRESENT != 0 {
            return Err(MapError::AlreadyMapped);
        }

        l1.entries[l1_index] = (phys & ADDR_MASK) | flags | PAGE_PRESENT;
    }

    flush_tlb(virt);
    Ok(())
}

/// Unmap one 4 KiB page and return its frame to the allocator.
pub fn unmap_page(virt: u64) -> Result<(), MapError> {
    let l4_index = ((virt >> 39) & 0x1FF) as usize;
    let l3_index = ((virt >> 30) & 0x1FF) as usize;
    let l2_index = ((virt >> 21) & 0x1FF) as usize;
    let l1_index = ((virt >> 12) & 0x1FF) as usize;

    unsafe {
        let l4 = active_level4_table();
        let e4 = l4.entries[l4_index];
        if e4 & PAGE_PRESENT == 0 {
            return Err(MapError::AlreadyMapped);
        }
        let l3 = PageTable::from_phys(e4 & ADDR_MASK);
        let e3 = l3.entries[l3_index];
        if e3 & PAGE_PRESENT == 0 || e3 & PAGE_HUGE != 0 {
            return Err(MapError::ParentIsHugePage);
        }
        let l2 = PageTable::from_phys(e3 & ADDR_MASK);
        let e2 = l2.entries[l2_index];
        if e2 & PAGE_PRESENT == 0 || e2 & PAGE_HUGE != 0 {
            return Err(MapError::ParentIsHugePage);
        }
        let l1 = PageTable::from_phys(e2 & ADDR_MASK);
        let e1 = l1.entries[l1_index];
        if e1 & PAGE_PRESENT == 0 {
            return Err(MapError::AlreadyMapped);
        }
        let phys = e1 & ADDR_MASK;
        l1.entries[l1_index] = 0;
        FRAME_ALLOCATOR.lock().free(phys);
    }
    flush_tlb(virt);
    Ok(())
}

/// Follow an entry to the next level, allocating the table if needed.
unsafe fn next_table(
    table: &mut PageTable,
    index: usize,
) -> Result<&'static mut PageTable, MapError> {
    let entry = table.entries[index];

    if entry & PAGE_PRESENT != 0 {
        // A huge page here means there is no next level to walk into.
        if entry & PAGE_HUGE != 0 {
            return Err(MapError::ParentIsHugePage);
        }
        return Ok(PageTable::from_phys(entry & ADDR_MASK));
    }

    let frame = allocate_zeroed_frame().ok_or(MapError::OutOfFrames)?;
    // Intermediate entries carry U/S too, otherwise ring-3 accesses
    // would fault even when the leaf PTE has PAGE_USER. Kernel mappings
    // stay supervisor-only because their leaf entries omit PAGE_USER.
    table.entries[index] = frame | PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER;
    Ok(PageTable::from_phys(frame))
}

/// Check that every byte in `[ptr, ptr + len)` is mapped in the current
/// address space with user-mode permission at every page-table level.
/// Used by syscall buffer validation instead of hard-coded address ranges.
pub fn user_range_ok(ptr: u64, len: u64) -> bool {
    if len == 0 {
        return true;
    }
    if ptr == 0 {
        return false;
    }
    let end = match ptr.checked_add(len - 1) {
        Some(end) => end,
        None => return false,
    };
    if end < ptr || end >= 0x0000_8000_0000_0000 {
        return false;
    }

    let mut page = ptr & !(PAGE_SIZE - 1);
    let last = end & !(PAGE_SIZE - 1);
    loop {
        if !user_page_ok(page) {
            return false;
        }
        if page >= last {
            return true;
        }
        page = match page.checked_add(PAGE_SIZE) {
            Some(next) => next,
            None => return false,
        };
    }
}

fn user_page_ok(virt: u64) -> bool {
    let l4_index = ((virt >> 39) & 0x1FF) as usize;
    let l3_index = ((virt >> 30) & 0x1FF) as usize;
    let l2_index = ((virt >> 21) & 0x1FF) as usize;
    let l1_index = ((virt >> 12) & 0x1FF) as usize;
    const REQUIRED: u64 = PAGE_PRESENT | PAGE_USER;

    unsafe {
        let l4 = active_level4_table();
        let e4 = l4.entries[l4_index];
        if e4 & REQUIRED != REQUIRED {
            return false;
        }
        let l3 = PageTable::from_phys(e4 & ADDR_MASK);
        let e3 = l3.entries[l3_index];
        if e3 & REQUIRED != REQUIRED {
            return false;
        }
        if e3 & PAGE_HUGE != 0 {
            return true; // 1 GiB user page
        }
        let l2 = PageTable::from_phys(e3 & ADDR_MASK);
        let e2 = l2.entries[l2_index];
        if e2 & REQUIRED != REQUIRED {
            return false;
        }
        if e2 & PAGE_HUGE != 0 {
            return true; // 2 MiB user page
        }
        let l1 = PageTable::from_phys(e2 & ADDR_MASK);
        let e1 = l1.entries[l1_index];
        e1 & REQUIRED == REQUIRED
    }
}

/// Translate a virtual address to a physical one by walking the tables.
pub fn translate(virt: u64) -> Option<u64> {
    let l4_index = ((virt >> 39) & 0x1FF) as usize;
    let l3_index = ((virt >> 30) & 0x1FF) as usize;
    let l2_index = ((virt >> 21) & 0x1FF) as usize;
    let l1_index = ((virt >> 12) & 0x1FF) as usize;

    unsafe {
        let l4 = active_level4_table();
        let e4 = l4.entries[l4_index];
        if e4 & PAGE_PRESENT == 0 {
            return None;
        }

        let l3 = PageTable::from_phys(e4 & ADDR_MASK);
        let e3 = l3.entries[l3_index];
        if e3 & PAGE_PRESENT == 0 {
            return None;
        }
        if e3 & PAGE_HUGE != 0 {
            // 1 GiB page
            return Some((e3 & ADDR_MASK) + (virt & 0x3FFF_FFFF));
        }

        let l2 = PageTable::from_phys(e3 & ADDR_MASK);
        let e2 = l2.entries[l2_index];
        if e2 & PAGE_PRESENT == 0 {
            return None;
        }
        if e2 & PAGE_HUGE != 0 {
            // 2 MiB page — this is what the boot identity map uses.
            return Some((e2 & ADDR_MASK) + (virt & 0x1F_FFFF));
        }

        let l1 = PageTable::from_phys(e2 & ADDR_MASK);
        let e1 = l1.entries[l1_index];
        if e1 & PAGE_PRESENT == 0 {
            return None;
        }
        Some((e1 & ADDR_MASK) + (virt & 0xFFF))
    }
}

// ---------------------------------------------------------------------
// Initialization
// ---------------------------------------------------------------------

/// Build the frame allocator from the firmware memory map.
///
/// # Safety
/// `multiboot_info_addr` must be the address GRUB passed in ebx.
pub unsafe fn init(multiboot_info_addr: u64) {
    let kernel_start = &__kernel_start as *const u8 as u64;
    let kernel_end = &__kernel_end as *const u8 as u64;

    // Remember the boot page tables before anything switches CR3; new
    // address spaces clone their kernel entries from this root.
    KERNEL_ROOT_L4.store(read_cr3() & ADDR_MASK, Ordering::Relaxed);

    let mut alloc = FRAME_ALLOCATOR.lock();
    alloc.reset();

    // Step 1: release every region the firmware reports as usable.
    for_each_memory_region(multiboot_info_addr, |region| {
        if region.usable {
            let start = region.start;
            let end = (region.start + region.length).min(MAX_PHYS_ADDR);
            if start < end {
                alloc.mark_range_free(start, end);
            }
        }
    });

    // Step 2: take back everything that must not be handed out.

    // The first 1 MiB holds the BIOS/IVT/EBDA and the VGA buffer.
    alloc.mark_range_used(0, 0x100_000);

    // The kernel image itself, including .bss (which holds this very
    // bitmap and the boot page tables).
    alloc.mark_range_used(kernel_start, kernel_end);

    // The Multiboot2 info structure — we may still want to read it.
    if multiboot_info_addr != 0 {
        let total_size = *(multiboot_info_addr as *const u32) as u64;
        alloc.mark_range_used(multiboot_info_addr, multiboot_info_addr + total_size);
    }

    // Boot modules (e.g. the Zeybros initrd loaded via `module2`). The
    // VFS mounts them after the heap is up, so their physical pages must
    // stay out of the frame allocator.
    let boot = crate::boot_info::get();
    for i in 0..boot.module_count {
        let m = boot.modules[i];
        if m.start < m.end {
            alloc.mark_range_used(m.start, m.end);
        }
    }
}

/// Human-readable summary, for the boot banner.
pub fn stats() -> (usize, usize) {
    let alloc = FRAME_ALLOCATOR.lock();
    (alloc.used_frames(), alloc.total_frames())
}
