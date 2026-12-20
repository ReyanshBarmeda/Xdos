//! Per-process page tables (CR3). Clones the active kernel map and
//! tracks every frame the address space owns so that exiting or
//! faulting user processes can be torn down without leaking frames.

use crate::cpu::{flush_tlb, write_cr3};
use crate::memory::{
    self, active_level4_table, allocate_zeroed_frame, MapError, PageTable, ADDR_MASK, PAGE_HUGE,
    PAGE_NO_EXECUTE, PAGE_PRESENT, PAGE_USER, PAGE_WRITABLE,
};
use alloc::vec::Vec;

/// User stack top: 2 GiB. Deliberately above the kernel's 1 GiB
/// identity-mapped window, which is covered by supervisor-only 2 MiB
/// huge pages that the 4 KiB mapper cannot subdivide. The stack occupies
/// `[USER_STACK_TOP - USER_STACK_SIZE, USER_STACK_TOP)`.
pub const USER_STACK_TOP: u64 = 0x0000_0000_8000_0000;
pub const USER_STACK_SIZE: u64 = 1024 * 1024;

pub struct AddressSpace {
    l4_phys: u64,
    /// Every frame owned by this address space: its L4 table, the private
    /// low L3 copy, intermediate page tables allocated for user mappings,
    /// and the user data frames themselves. Kernel page-table frames
    /// reached through shared entries are deliberately not listed.
    owned_frames: Vec<u64>,
}

impl AddressSpace {
    /// New top-level table sharing existing lower-level tables with the
    /// kernel, except for the low 512 GiB entry: that L3 is copied so a
    /// process's user mappings (stack, PE image, API stubs) stay private
    /// instead of mutating the kernel's shared page tables.
    pub fn new() -> Result<Self, MapError> {
        let l4 = allocate_zeroed_frame().ok_or(MapError::OutOfFrames)?;
        let mut aspace = AddressSpace {
            l4_phys: l4,
            owned_frames: Vec::new(),
        };
        aspace.owned_frames.push(l4);

        unsafe {
            let active = active_level4_table();
            let new_l4 = PageTable::from_phys(l4);
            new_l4.entries.copy_from_slice(&active.entries);

            let low = active.entries[0];
            // The kernel always identity-maps its low 1 GiB; refuse to
            // build a process address space if that invariant is broken
            // instead of silently leaving a shared/huge low entry.
            if low & PAGE_PRESENT == 0 || low & PAGE_HUGE != 0 {
                return Err(MapError::KernelReserved);
            }
            let src_l3 = PageTable::from_phys(low & ADDR_MASK);
            let l3 = allocate_zeroed_frame().ok_or(MapError::OutOfFrames)?;
            // From here on an error drops `aspace`, freeing both the
            // L4 above and this L3 frame if it was allocated.
            aspace.owned_frames.push(l3);
            let dst_l3 = PageTable::from_phys(l3);
            // Keep only the kernel's low 1 GiB identity-map entry.
            // Every other entry in the low 512 GiB is left empty so
            // this process allocates private lower-level tables and
            // can never subdivide a shared kernel mapping.
            dst_l3.entries[0] = src_l3.entries[0];
            // The L4 pointer itself must allow user access; the
            // copied L3[0] identity-map entry stays supervisor-only.
            new_l4.entries[0] = l3 | PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER;
        }
        Ok(aspace)
    }

    pub fn cr3(&self) -> u64 {
        self.l4_phys
    }

    pub fn activate(&self) {
        unsafe {
            write_cr3(self.l4_phys);
        }
    }

    /// Allocate a zeroed user page and map it at `virt`. The frame is
    /// recorded so it is returned to the frame allocator on drop.
    pub fn alloc_user_page(&mut self, virt: u64, executable: bool) -> Result<(), MapError> {
        self.alloc_user_page_with_perms(virt, true, executable)
    }

    /// Allocate a zeroed user page with explicit write/execute permission.
    pub fn alloc_user_page_with_perms(
        &mut self,
        virt: u64,
        writable: bool,
        executable: bool,
    ) -> Result<(), MapError> {
        let mut flags = PAGE_PRESENT | PAGE_USER;
        if writable {
            flags |= PAGE_WRITABLE;
        }
        if !executable {
            flags |= PAGE_NO_EXECUTE;
        }
        let frame = allocate_zeroed_frame().ok_or(MapError::OutOfFrames)?;
        self.owned_frames.push(frame);
        if let Err(e) = self.map_owned(virt, frame, flags) {
            // `map_owned` only installs the leaf PTE on success, so the
            // fresh data frame is unreferenced here and can go back
            // immediately. Intermediate tables it allocated stay owned
            // by this address space and are reused by later mappings.
            if let Some(pos) = self.owned_frames.iter().rposition(|&f| f == frame) {
                self.owned_frames.swap_remove(pos);
            }
            memory::FRAME_ALLOCATOR.lock().free(frame);
            return Err(e);
        }
        Ok(())
    }

    /// Map a page only if `virt` is not already present. Returns `true`
    /// when a new frame was mapped. Used by the Win32 heap so adjacent
    /// small allocations can share a 4 KiB page.
    pub fn ensure_user_page(
        &mut self,
        virt: u64,
        writable: bool,
        executable: bool,
    ) -> Result<bool, MapError> {
        if let Some(entry) = self.leaf_entry(virt) {
            if entry & PAGE_PRESENT != 0 {
                if entry & PAGE_USER == 0 {
                    return Err(MapError::KernelReserved);
                }
                return Ok(false);
            }
        }
        self.alloc_user_page_with_perms(virt, writable, executable)?;
        Ok(true)
    }

    /// True when any user page in `[start, end)` is mapped by this
    /// address space. Used to find free virtual ranges for VirtualAlloc.
    pub fn any_page_mapped_in(&self, start: u64, end: u64) -> bool {
        let mut page = start & !(memory::PAGE_SIZE - 1);
        while page < end {
            if self.is_user_page_mapped(page) {
                return true;
            }
            match page.checked_add(memory::PAGE_SIZE) {
                Some(next) => page = next,
                None => break,
            }
        }
        false
    }

    /// True when `virt` is mapped by one of this address space's own
    /// user pages (shared kernel mappings and huge pages return false).
    pub fn is_user_page_mapped(&self, virt: u64) -> bool {
        self.leaf_entry(virt)
            .map(|e| e & PAGE_PRESENT != 0 && e & PAGE_USER != 0)
            .unwrap_or(false)
    }

    /// Return the present leaf PTE for `virt` only if every table on
    /// the walk is owned by this address space.
    fn leaf_entry(&self, virt: u64) -> Option<u64> {
        if virt >= 0x0000_8000_0000_0000 {
            return None;
        }
        let l4_index = ((virt >> 39) & 0x1FF) as usize;
        let l3_index = ((virt >> 30) & 0x1FF) as usize;
        let l2_index = ((virt >> 21) & 0x1FF) as usize;
        let l1_index = ((virt >> 12) & 0x1FF) as usize;
        unsafe {
            let l4 = PageTable::from_phys(self.l4_phys);
            let e4 = l4.entries[l4_index];
            if e4 & PAGE_PRESENT == 0 || e4 & PAGE_HUGE != 0 {
                return None;
            }
            let l3_phys = e4 & ADDR_MASK;
            if !self.owned_frames.contains(&l3_phys) {
                return None;
            }
            let l3 = PageTable::from_phys(l3_phys);
            let e3 = l3.entries[l3_index];
            if e3 & PAGE_PRESENT == 0 || e3 & PAGE_HUGE != 0 {
                return None;
            }
            let l2_phys = e3 & ADDR_MASK;
            if !self.owned_frames.contains(&l2_phys) {
                return None;
            }
            let l2 = PageTable::from_phys(l2_phys);
            let e2 = l2.entries[l2_index];
            if e2 & PAGE_PRESENT == 0 || e2 & PAGE_HUGE != 0 {
                return None;
            }
            let l1_phys = e2 & ADDR_MASK;
            if !self.owned_frames.contains(&l1_phys) {
                return None;
            }
            let l1 = PageTable::from_phys(l1_phys);
            let e1 = l1.entries[l1_index];
            if e1 & PAGE_PRESENT == 0 {
                None
            } else {
                Some(e1)
            }
        }
    }

    /// Unmap and free one owned user page. Page-table frames stay
    /// allocated so adjacent pages can keep sharing them; they are
    /// released with the whole address space.
    pub fn free_user_page(&mut self, virt: u64) -> bool {
        if virt >= 0x0000_8000_0000_0000 {
            return false;
        }
        let l4_index = ((virt >> 39) & 0x1FF) as usize;
        let l3_index = ((virt >> 30) & 0x1FF) as usize;
        let l2_index = ((virt >> 21) & 0x1FF) as usize;
        let l1_index = ((virt >> 12) & 0x1FF) as usize;
        let phys = unsafe {
            let l4 = PageTable::from_phys(self.l4_phys);
            let e4 = l4.entries[l4_index];
            if e4 & PAGE_PRESENT == 0 || e4 & PAGE_HUGE != 0 {
                return false;
            }
            let l3_phys = e4 & ADDR_MASK;
            if !self.owned_frames.contains(&l3_phys) {
                return false;
            }
            let l3 = PageTable::from_phys(l3_phys);
            let e3 = l3.entries[l3_index];
            if e3 & PAGE_PRESENT == 0 || e3 & PAGE_HUGE != 0 {
                return false;
            }
            let l2_phys = e3 & ADDR_MASK;
            if !self.owned_frames.contains(&l2_phys) {
                return false;
            }
            let l2 = PageTable::from_phys(l2_phys);
            let e2 = l2.entries[l2_index];
            if e2 & PAGE_PRESENT == 0 || e2 & PAGE_HUGE != 0 {
                return false;
            }
            let l1_phys = e2 & ADDR_MASK;
            if !self.owned_frames.contains(&l1_phys) {
                return false;
            }
            let l1 = PageTable::from_phys(l1_phys);
            let e1 = l1.entries[l1_index];
            if e1 & PAGE_PRESENT == 0 {
                return false;
            }
            l1.entries[l1_index] = 0;
            e1 & ADDR_MASK
        };
        flush_tlb(virt);
        if let Some(pos) = self.owned_frames.iter().position(|&f| f == phys) {
            self.owned_frames.remove(pos);
            memory::FRAME_ALLOCATOR.lock().free(phys);
            true
        } else {
            false
        }
    }

    /// Free every mapped user page in `[start, start + size)`.
    pub fn free_user_range(&mut self, start: u64, size: u64) -> usize {
        let aligned_start = start & !(memory::PAGE_SIZE - 1);
        let aligned_end = match start.checked_add(size) {
            Some(end) => (end + memory::PAGE_SIZE - 1) & !(memory::PAGE_SIZE - 1),
            None => return 0,
        };
        let mut freed = 0usize;
        let mut page = aligned_start;
        while page < aligned_end {
            if self.free_user_page(page) {
                freed += 1;
            }
            match page.checked_add(memory::PAGE_SIZE) {
                Some(next) => page = next,
                None => break,
            }
        }
        freed
    }

    /// Map a page into this address space, allocating this process's
    /// own intermediate page tables as needed and recording every frame
    /// allocated for them.
    fn map_owned(&mut self, virt: u64, frame: u64, flags: u64) -> Result<(), MapError> {
        // Only the low canonical half is available to user mappings.
        if virt >= 0x0000_8000_0000_0000 {
            return Err(MapError::KernelReserved);
        }
        let l4_index = ((virt >> 39) & 0x1FF) as usize;
        let l3_index = ((virt >> 30) & 0x1FF) as usize;
        let l2_index = ((virt >> 21) & 0x1FF) as usize;
        let l1_index = ((virt >> 12) & 0x1FF) as usize;

        // The kernel identity-maps the first 1 GiB with supervisor 2 MiB
        // pages and shares that L2 table with every process. Never try to
        // subdivide it for user mappings.
        if l4_index == 0 && l3_index == 0 {
            return Err(MapError::ParentIsHugePage);
        }

        unsafe {
            let l4 = PageTable::from_phys(self.l4_phys);
            let l3_phys = if l4_index == 0 {
                let entry = l4.entries[0];
                if entry & PAGE_PRESENT == 0 || entry & PAGE_HUGE != 0 {
                    return Err(MapError::ParentIsHugePage);
                }
                let phys = entry & ADDR_MASK;
                if !self.owned_frames.contains(&phys) {
                    return Err(MapError::KernelReserved);
                }
                phys
            } else {
                let entry = l4.entries[l4_index];
                if entry & PAGE_PRESENT != 0 {
                    let phys = entry & ADDR_MASK;
                    // L4 entries copied from the kernel root point at
                    // shared kernel tables (heap, task stacks, direct
                    // map). Only tables recorded in `owned_frames` are
                    // safe to descend into and modify.
                    if entry & PAGE_HUGE != 0 || !self.owned_frames.contains(&phys) {
                        return Err(MapError::KernelReserved);
                    }
                    phys
                } else {
                    let table = allocate_zeroed_frame().ok_or(MapError::OutOfFrames)?;
                    self.owned_frames.push(table);
                    l4.entries[l4_index] =
                        table | PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER;
                    table
                }
            };
            let l3 = PageTable::from_phys(l3_phys);
            let l2_phys = self.ensure_table(l3, l3_index)?;
            let l2 = PageTable::from_phys(l2_phys);
            let l1_phys = self.ensure_table(l2, l2_index)?;
            let l1 = PageTable::from_phys(l1_phys);

            if l1.entries[l1_index] & PAGE_PRESENT != 0 {
                return Err(MapError::AlreadyMapped);
            }
            l1.entries[l1_index] = (frame & ADDR_MASK) | flags | PAGE_PRESENT;
        }

        flush_tlb(virt);
        Ok(())
    }

    /// Follow `table[index]`, allocating a zeroed private table page if
    /// the entry is empty. Every table reached here is either the
    /// private low L3 copy (excluding its shared L3[0] identity entry,
    /// which `map_owned` rejects) or a private table allocated below it.
    unsafe fn ensure_table(
        &mut self,
        table: &mut PageTable,
        index: usize,
    ) -> Result<u64, MapError> {
        let entry = table.entries[index];
        if entry & PAGE_PRESENT != 0 {
            if entry & PAGE_HUGE != 0 {
                return Err(MapError::ParentIsHugePage);
            }
            return Ok(entry & ADDR_MASK);
        }
        let frame = allocate_zeroed_frame().ok_or(MapError::OutOfFrames)?;
        self.owned_frames.push(frame);
        table.entries[index] = frame | PAGE_PRESENT | PAGE_WRITABLE | PAGE_USER;
        Ok(frame)
    }

    pub fn map_user_stack(&mut self) -> Result<u64, MapError> {
        let base = USER_STACK_TOP - USER_STACK_SIZE;
        let pages = USER_STACK_SIZE / memory::PAGE_SIZE;
        for i in 0..pages {
            let virt = base + i * memory::PAGE_SIZE;
            self.alloc_user_page(virt, false)?;
        }
        Ok(USER_STACK_TOP)
    }

    pub fn write_bytes(&self, virt: u64, src: &[u8]) {
        self.with_active(|| unsafe {
            core::ptr::copy_nonoverlapping(src.as_ptr(), virt as *mut u8, src.len());
        });
    }

    pub fn read_bytes(&self, virt: u64, dst: &mut [u8]) {
        self.with_active(|| unsafe {
            core::ptr::copy_nonoverlapping(virt as *const u8, dst.as_mut_ptr(), dst.len());
        });
    }

    pub fn zero_bytes(&self, virt: u64, len: usize) {
        self.with_active(|| unsafe {
            core::ptr::write_bytes(virt as *mut u8, 0, len);
        });
    }

    fn with_active<R>(&self, f: impl FnOnce() -> R) -> R {
        // Temporarily loading another CR3 while a timer tick preempts us
        // would leave the scheduler restoring the interrupted task's CR3
        // underneath us. Keep the borrowed address space live for the
        // duration of the copy.
        crate::cpu::without_interrupts(|| {
            let prev = crate::cpu::read_cr3() & ADDR_MASK;
            unsafe {
                write_cr3(self.l4_phys);
            }
            let out = f();
            unsafe {
                write_cr3(prev);
            }
            out
        })
    }
}

impl Drop for AddressSpace {
    fn drop(&mut self) {
        let mut alloc = memory::FRAME_ALLOCATOR.lock();
        for &frame in &self.owned_frames {
            alloc.free(frame);
        }
        self.owned_frames.clear();
    }
}
