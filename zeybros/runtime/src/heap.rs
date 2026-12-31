//! Heap allocator for ring-3 Zeybros processes.
//!
//! The heap is one anonymous mapping requested on first use and managed
//! as a sorted, coalescing free list. Every block starts with a 16-byte
//! header; the 8 bytes before the returned pointer store the distance
//! back to the block header so aligned allocations are reversible.

use core::alloc::{GlobalAlloc, Layout};
use core::cell::UnsafeCell;
use core::ptr::{self, null_mut};
use core::sync::atomic::{AtomicUsize, Ordering};
use zeybros_abi::syscall::{PROT_READ, PROT_WRITE};

/// Fallback heap sizes, tried in order on first allocation.
const HEAP_SIZES: [usize; 3] = [16 * 1024 * 1024, 4 * 1024 * 1024, 1024 * 1024];
const HEADER_SIZE: usize = 16;
const MIN_ALIGN: usize = 8;
const MIN_SPLIT: usize = 32;

#[repr(C)]
struct Header {
    total: usize,
    next: *mut Header,
}

pub struct Heap {
    base: AtomicUsize,
    free: UnsafeCell<*mut Header>,
}

// Userland processes are single-threaded; the atomics only guard against
// re-entrant initialization.
unsafe impl Sync for Heap {}

impl Heap {
    pub const fn new() -> Heap {
        Heap {
            base: AtomicUsize::new(0),
            free: UnsafeCell::new(null_mut()),
        }
    }

    unsafe fn ensure_mapped(&self) -> bool {
        if self.base.load(Ordering::Acquire) != 0 {
            return true;
        }
        for &size in HEAP_SIZES.iter() {
            if let Ok(addr) = crate::sys::mmap_anon(size as u64, PROT_READ | PROT_WRITE) {
                let h = addr as usize as *mut Header;
                (*h) = Header {
                    total: size,
                    next: null_mut(),
                };
                *self.free.get() = h;
                self.base.store(addr as usize, Ordering::Release);
                return true;
            }
        }
        false
    }
}

#[inline]
fn align_up(value: usize, align: usize) -> usize {
    let mask = align - 1;
    match value.checked_add(mask) {
        Some(v) => v & !mask,
        None => value,
    }
}

unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if !self.ensure_mapped() {
            return null_mut();
        }
        let align = layout.align().max(MIN_ALIGN);
        if !align.is_power_of_two() {
            return null_mut();
        }
        let size = layout.size().max(1);

        let mut prev: *mut Header = null_mut();
        let mut cur = *self.free.get();
        while !cur.is_null() {
            let h = cur as usize;
            // Header (16 bytes) + offset word (8 bytes) before the data.
            let data_start = align_up(match h.checked_add(HEADER_SIZE + 8) {
                Some(v) => v,
                None => return null_mut(),
            }, align);
            let offset = data_start - h;
            if let Some(need) = offset
                .checked_add(size)
                .map(|n| align_up(n, 16))
            {
                let total = (*cur).total;
                if total >= need {
                    let next = (*cur).next;
                    let remainder = total - need;
                    if remainder >= MIN_SPLIT {
                        (*cur).total = need;
                        let rem = (h + need) as *mut Header;
                        (*rem) = Header {
                            total: remainder,
                            next,
                        };
                        if prev.is_null() {
                            *self.free.get() = rem;
                        } else {
                            (*prev).next = rem;
                        }
                    } else {
                        if prev.is_null() {
                            *self.free.get() = next;
                        } else {
                            (*prev).next = next;
                        }
                    }
                    let data = data_start as *mut u8;
                    *(data.sub(8) as *mut usize) = offset;
                    return data;
                }
            }
            prev = cur;
            cur = (*cur).next;
        }
        null_mut()
    }

    unsafe fn dealloc(&self, ptr: *mut u8, _layout: Layout) {
        if ptr.is_null() {
            return;
        }
        let offset = *(ptr.sub(8) as *const usize);
        let h = ptr.sub(offset) as *mut Header;
        let total = (*h).total;

        // Insert into the address-sorted free list.
        let mut prev: *mut Header = null_mut();
        let mut cur = *self.free.get();
        while !cur.is_null() && (cur as usize) < (h as usize) {
            prev = cur;
            cur = (*cur).next;
        }
        (*h).next = cur;
        if prev.is_null() {
            *self.free.get() = h;
        } else {
            (*prev).next = h;
        }

        // Merge with the following block when adjacent.
        if !cur.is_null() && h as usize + total == cur as usize {
            (*h).total = total + (*cur).total;
            (*h).next = (*cur).next;
        }
        // Merge with the preceding block when adjacent.
        if !prev.is_null() && prev as usize + (*prev).total == h as usize {
            (*prev).total += (*h).total;
            (*prev).next = (*h).next;
        }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let new_layout = Layout::from_size_align_unchecked(new_size, layout.align());
        let new_ptr = self.alloc(new_layout);
        if !new_ptr.is_null() {
            let copy = layout.size().min(new_size);
            ptr::copy_nonoverlapping(ptr, new_ptr, copy);
            self.dealloc(ptr, layout);
        }
        new_ptr
    }
}

#[global_allocator]
static HEAP: Heap = Heap::new();
