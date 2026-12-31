//! A task: its own stack, saved stack pointer, and bookkeeping.
//!
use crate::memory::{self, MapError, PAGE_NO_EXECUTE, PAGE_PRESENT, PAGE_WRITABLE};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    KernelThread,
    User,
}
use core::sync::atomic::{AtomicU64, Ordering};

/// 16 KiB per task. Small enough that several tasks don't dent the
/// 1 MiB heap, large enough for ordinary recursion and formatting.
pub const STACK_SIZE: u64 = 16 * 1024;

/// Virtual region task stacks are carved out of — clear of both the
/// boot identity map (below 1 GiB) and the kernel heap (0x4444_...).
pub const TASK_STACK_REGION_BASE: u64 = 0x_5555_5555_0000;

static NEXT_TASK_ID: AtomicU64 = AtomicU64::new(1);

pub fn next_id() -> u64 {
    NEXT_TASK_ID.fetch_add(1, Ordering::Relaxed)
}
static NEXT_STACK_SLOT: AtomicU64 = AtomicU64::new(0);

extern "C" {
    fn context_switch(current_rsp_slot: *mut u64, next_rsp: u64);
    fn task_trampoline();
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskState {
    Ready,
    Running,
    /// Waiting inside a syscall (`wait`, channel I/O, display input). The
    /// task sits in the scheduler's blocked list until a waker moves it
    /// back to the ready queue.
    Blocked,
}

/// Why a task is blocked. Wakers can target one kind (the timer wakes
/// `Input` waiters so they can poll the mouse) or every kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitReason {
    /// Waiting for a child process to exit (`SYS_WAIT`).
    Child,
    /// Waiting for channel data, buffer space or EOF.
    Channel,
    /// Waiting for keyboard/mouse events.
    Input,
    /// Waiting for a sleep deadline (`SYS_SLEEP`).
    Timer,
}

/// An x87+SSE save area in the layout used by `FXSAVE64`/`FXRSTOR64`.
/// Every task owns one so preemption preserves floating point and SIMD
/// register state across context switches.
#[repr(C, align(16))]
pub struct FpuState {
    data: [u8; 512],
}

impl FpuState {
    /// Power-on style state: x87 control word `0x037F` (all exceptions
    /// masked, 64-bit precision), MXCSR `0x1F80` (all SSE exceptions
    /// masked, round to nearest).
    pub fn new() -> Self {
        let mut data = [0u8; 512];
        data[0] = 0x7F;
        data[1] = 0x03;
        data[24] = 0x80;
        data[25] = 0x1F;
        FpuState { data }
    }

    /// Save the live FPU/SIMD state into this task's save area.
    ///
    /// # Safety
    /// Must run on the CPU that currently owns the live FPU state, with
    /// interrupts disabled (the scheduler calls it immediately before a
    /// context switch).
    pub unsafe fn save(&mut self) {
        crate::cpu::fxsave(self.data.as_mut_ptr());
    }

    /// Load this task's FPU/SIMD state onto the CPU.
    ///
    /// # Safety
    /// Must run with interrupts disabled immediately before switching to
    /// the task that owns this state.
    pub unsafe fn restore(&self) {
        crate::cpu::fxrstor(self.data.as_ptr());
    }
}

pub struct Task {
    pub id: u64,
    pub pid: u64,
    pub name: &'static str,
    pub state: TaskState,
    pub kind: TaskKind,
    /// CR3 for user processes; 0 keeps the kernel root table.
    pub cr3: u64,
    /// Top of this task's kernel stack. For a user task this is the
    /// stack the CPU switches to on every ring-3 -> ring-0 entry
    /// (TSS.RSP0) and the stack the syscall entry stub switches to.
    pub kernel_stack_top: u64,
    /// Heap-owned `Process` for a user task (null for kernel threads);
    /// freed by the scheduler when the task exits.
    pub process: *mut crate::process::Process,
    /// x87/SSE state, swapped on every context switch.
    pub fpu: FpuState,
    /// Set while the task is in the scheduler's blocked list.
    pub blocked_on: Option<WaitReason>,
    rsp: u64,
}

// Only the scheduler accesses a Task, under its spinlock on a single
// CPU; the raw Process pointer is owned by exactly one task.
unsafe impl Send for Task {}

impl Task {
    /// Create a new task that will begin by calling `entry(arg)`.
    /// `entry` must never return — there is nothing to return to.
    pub fn new(
        name: &'static str,
        entry: extern "C" fn(u64) -> !,
        arg: u64,
    ) -> Result<Task, MapError> {
        let id = NEXT_TASK_ID.fetch_add(1, Ordering::Relaxed);
        Self::new_extended(
            id,
            id,
            name,
            entry,
            arg,
            TaskKind::KernelThread,
            0,
            core::ptr::null_mut(),
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_extended(
        id: u64,
        pid: u64,
        name: &'static str,
        entry: extern "C" fn(u64) -> !,
        arg: u64,
        kind: TaskKind,
        cr3: u64,
        process: *mut crate::process::Process,
    ) -> Result<Task, MapError> {
        let stack_base = allocate_task_stack()?;
        let kernel_stack_top = stack_base + STACK_SIZE;
        let rsp = unsafe { init_stack(kernel_stack_top, entry, arg) };

        Ok(Task {
            id,
            pid,
            name,
            state: TaskState::Ready,
            kind,
            cr3,
            kernel_stack_top,
            process,
            fpu: FpuState::new(),
            blocked_on: None,
            rsp,
        })
    }

    /// Pointer to this task's saved-rsp slot, for `context::switch`.
    pub fn rsp_slot(&mut self) -> *mut u64 {
        &mut self.rsp as *mut u64
    }

    pub fn saved_rsp(&self) -> u64 {
        self.rsp
    }
}

/// Switch from the task whose saved stack pointer lives at
/// `current_rsp_slot` onto the task whose saved stack pointer is
/// `next_rsp`.
///
/// # Safety
/// - `current_rsp_slot` must point at the live saved-rsp slot of the
///   task actually running right now.
/// - `next_rsp` must be a value previously produced by this module's
///   stack setup, or saved by a prior call to this function — never a
///   stack currently in use by another task.
pub unsafe fn switch(current_rsp_slot: *mut u64, next_rsp: u64) {
    context_switch(current_rsp_slot, next_rsp);
}

/// Build the initial stack contents for a task that has never run, so
/// the first switch into it lands in `task_trampoline` with `entry`
/// and `arg` ready in the registers it expects them in.
///
/// # Safety
/// `stack_top` must be the top (highest address) of a stack allocation
/// with room for at least 7 machine words below it, 16-byte aligned.
unsafe fn init_stack(stack_top: u64, entry: extern "C" fn(u64) -> !, arg: u64) -> u64 {
    // context_switch's pop sequence reads, in order: r15, r14, r13,
    // r12, rbp, rbx, then `ret` reads one more word as the return
    // address. So in memory, from the lowest address (where rsp will
    // point) to the highest:
    //   [+0]  r15   [+8]  r14   [+16] r13   [+24] r12
    //   [+32] rbp   [+40] rbx   [+48] return address
    // task_trampoline expects the entry fn in r12 and its argument in
    // r13, so those two slots carry them; everything else is unused
    // before a task's first run and is zeroed.
    let mut sp = stack_top as *mut u64;

    sp = sp.offset(-1);
    *sp = task_trampoline as *const () as u64; // return address, popped by `ret`

    sp = sp.offset(-1);
    *sp = 0; // rbx

    sp = sp.offset(-1);
    *sp = 0; // rbp

    sp = sp.offset(-1);
    *sp = entry as u64; // r12 -- task_trampoline calls this

    sp = sp.offset(-1);
    *sp = arg; // r13 -- task_trampoline passes this as the first arg

    sp = sp.offset(-1);
    *sp = 0; // r14

    sp = sp.offset(-1);
    *sp = 0; // r15

    sp as u64
}

/// Map a fresh `STACK_SIZE` region for a new task's stack and return
/// its base (lowest) address.
///
/// Each task gets its own private virtual region, never reused, with
/// one unmapped guard page after it: a stack overflow page-faults
/// instead of silently corrupting whatever memory came next.
fn allocate_task_stack() -> Result<u64, MapError> {
    let slot = NEXT_STACK_SLOT.fetch_add(1, Ordering::Relaxed);
    let stack_base = TASK_STACK_REGION_BASE + slot * (STACK_SIZE + memory::PAGE_SIZE);

    let page_count = STACK_SIZE / memory::PAGE_SIZE;
    let mut mapped = 0u64;
    for i in 0..page_count {
        let virt = stack_base + i * memory::PAGE_SIZE;
        let frame = match memory::FRAME_ALLOCATOR.lock().allocate() {
            Some(frame) => frame,
            None => {
                rollback_stack(stack_base, mapped);
                return Err(MapError::OutOfFrames);
            }
        };
        if let Err(e) = memory::map_page(
            virt,
            frame,
            PAGE_PRESENT | PAGE_WRITABLE | PAGE_NO_EXECUTE,
        ) {
            // The frame was never installed in a PTE, so return it by hand.
            memory::FRAME_ALLOCATOR.lock().free(frame);
            rollback_stack(stack_base, mapped);
            return Err(e);
        }
        mapped += 1;
    }
    // The page at stack_base + STACK_SIZE is deliberately left unmapped
    // as a guard page; the next task's stack starts one page beyond it.

    Ok(stack_base)
}

fn rollback_stack(stack_base: u64, mapped_pages: u64) {
    for i in 0..mapped_pages {
        let virt = stack_base + i * memory::PAGE_SIZE;
        let _ = memory::unmap_page(virt);
    }
}

/// Return a dead task's kernel stack frames to the frame allocator.
/// Must only be called after the task has been switched off its stack.
pub fn release_kernel_stack(stack_base: u64) {
    if stack_base == 0 {
        return;
    }
    let pages = STACK_SIZE / memory::PAGE_SIZE;
    for i in 0..pages {
        let virt = stack_base + i * memory::PAGE_SIZE;
        let _ = memory::unmap_page(virt);
    }
}
