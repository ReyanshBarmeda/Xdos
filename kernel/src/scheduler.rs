//! Round-robin preemptive scheduler.
//!
//! The ready queue is a `VecDeque<Box<Task>>`. Each timer tick, the
//! running task goes to the back and the task at the front runs next —
//! the simplest fair policy there is. No priorities or sleep queues
//! yet; those are natural extensions once this baseline is solid.
//!
//! # Locking around the actual switch
//!
//! The lock is held only long enough to pick the next task and extract
//! two raw pointers — never across the `task::switch` call itself. That
//! call may not return for an arbitrarily long time (until this task's
//! next turn), so holding the lock across it would freeze every other
//! caller for just as long. The pattern is: lock, mutate the queue,
//! extract pointers, unlock, *then* switch.

use crate::cpu::write_cr3;
use crate::memory::{MapError, ADDR_MASK};
use crate::process::Process;
use crate::task::TaskKind;
use crate::sync::Mutex;
use crate::task::{Task, TaskState};
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

/// Kernel root page table captured before the first user address space
/// is activated. Tasks with `cr3 == 0` switch back to this table.
static KERNEL_CR3: AtomicU64 = AtomicU64::new(0);

/// Exited user tasks waiting for their address space and kernel stack
/// to be torn down. Once a task has switched away, its old CR3 is inactive
/// and its kernel stack is no longer in use, so syscall/exit/spawn context
/// can free both. Reaping runs with interrupts disabled to keep those
/// frees atomic with respect to preemption.
static REAP_QUEUE: Mutex<Vec<(usize, u64)>> = Mutex::new(Vec::new());

fn queue_reap(process: *mut Process, stack_base: u64) {
    if process.is_null() && stack_base == 0 {
        return;
    }
    REAP_QUEUE.lock().push((process as usize, stack_base));
}

/// Free the address spaces, user frames and kernel stacks of processes
/// that have exited. Safe to call from any task context whose CR3 and
/// kernel stack are not among those queued.
pub fn reap_pending() {
    crate::cpu::without_interrupts(|| loop {
        let item = {
            let mut q = REAP_QUEUE.lock();
            q.pop()
        };
        let Some((process, stack_base)) = item else {
            break;
        };
        if process != 0 {
            unsafe {
                drop(Box::from_raw(process as *mut Process));
            }
        }
        if stack_base != 0 {
            crate::task::release_kernel_stack(stack_base);
        }
    });
}

struct SchedulerState {
    /// Tasks waiting for a turn. The running task is deliberately not
    /// in here — it's tracked by `current` — so a task can never appear
    /// twice no matter how this interleaves with the timer interrupt.
    ready_queue: VecDeque<Box<Task>>,
    current: Option<Box<Task>>,
}

impl SchedulerState {
    const fn new() -> Self {
        SchedulerState {
            ready_queue: VecDeque::new(),
            current: None,
        }
    }
}

static SCHEDULER: Mutex<SchedulerState> = Mutex::new(SchedulerState::new());

/// Add a task to the ready queue. Safe to call before or after the
/// scheduler has started running.
pub fn spawn(
    name: &'static str,
    entry: extern "C" fn(u64) -> !,
    arg: u64,
) -> Result<(), MapError> {
    spawn_with_pid(
        0,
        name,
        entry,
        arg,
        TaskKind::KernelThread,
        0,
        core::ptr::null_mut(),
    )
}

pub fn spawn_with_pid(
    pid: u64,
    name: &'static str,
    entry: extern "C" fn(u64) -> !,
    arg: u64,
    kind: TaskKind,
    cr3: u64,
    process: *mut crate::process::Process,
) -> Result<(), MapError> {
    let task = if pid == 0 {
        Box::new(Task::new(name, entry, arg)?)
    } else {
        let id = crate::task::next_id();
        Box::new(Task::new_extended(
            id, pid, name, entry, arg, kind, cr3, process,
        )?)
    };
    crate::cpu::without_interrupts(|| {
        SCHEDULER.lock().ready_queue.push_back(task);
    });
    Ok(())
}

pub fn spawn_user_process(proc: Process) -> Result<(), MapError> {
    let pid = proc.pid;
    let name = proc.name;
    let cr3 = proc.address_space.cr3();
    let ptr = crate::process::leak_process_box(proc) as *mut Process;
    let result = spawn_with_pid(
        pid,
        name,
        crate::process::user_process_wrapper,
        ptr as u64,
        TaskKind::User,
        cr3,
        ptr,
    );
    if result.is_err() {
        // spawn_with_pid never took ownership of the process box when
        // task/stack creation failed; release the address space now.
        unsafe {
            drop(Box::from_raw(ptr));
        }
    }
    result
}

/// Start multitasking: take the first ready task and switch onto its
/// stack. Called once, from `kernel_main`, after every other subsystem
/// is up and at least one task has been spawned.
///
/// # Safety
/// Must be called exactly once, with interrupts already enabled. This
/// never returns: the calling stack (kernel_main's boot-time stack) is
/// not itself a `Task` the scheduler knows about, so nothing will ever
/// switch back to it.
pub unsafe fn start() -> ! {
    // Keep IRQs masked from before `current` is published until the
    // switch has actually happened. A timer tick landing after
    // `current = Some(next)` but before `task::switch` would otherwise
    // treat the boot stack as `next`'s task stack and corrupt it (or
    // deadlock on SCHEDULER if it lands inside the lock). The first
    // task's `task_trampoline` re-enables interrupts with `sti`.
    crate::cpu::disable_interrupts();
    KERNEL_CR3.store(crate::cpu::read_cr3() & ADDR_MASK, Ordering::Relaxed);
    let mut discard_rsp: u64 = 0;

    let (next_rsp, next_cr3, next_kstack_top) = {
        let mut sched = SCHEDULER.lock();
        let mut next = sched
            .ready_queue
            .pop_front()
            .expect("scheduler::start called with no tasks spawned");
        next.state = TaskState::Running;
        let rsp = next.saved_rsp();
        let cr3 = next.cr3;
        let kstack_top = next.kernel_stack_top;
        sched.current = Some(next);
        (rsp, cr3, kstack_top)
    };

    activate_task(next_kstack_top, next_cr3);
    crate::task::switch(&mut discard_rsp as *mut u64, next_rsp);

    unreachable!("kernel_main's boot stack is never scheduled back to");
}

/// Called from the timer interrupt handler on every tick, after the
/// PIC has already been sent its EOI (see the comment in
/// `interrupts::timer_interrupt_handler`) — this may not return for
/// many ticks, and the PIC will not deliver IRQ0 again until it has
/// been acknowledged.
pub fn on_timer_tick() {
    let (current_rsp_slot, next_rsp, next_cr3, next_kstack_top) = {
        let mut sched = SCHEDULER.lock();

        // Nothing to do until start() has run and there's someone else
        // to switch to.
        if sched.current.is_none() || sched.ready_queue.is_empty() {
            return;
        }

        let mut current = sched.current.take().unwrap();
        // User tasks take part in the same round robin as kernel tasks.
        // A user task switched out here was interrupted by the timer
        // (its saved rsp points into its own kernel stack, holding the
        // interrupt frame); kernel tasks were interrupted on their own
        // stacks. Resuming either returns through its iretq.
        current.state = TaskState::Ready;

        let mut next = sched.ready_queue.pop_front().unwrap();
        next.state = TaskState::Running;
        let next_rsp = next.saved_rsp();

        // The pointer handed to task::switch must stay valid after this
        // lock is dropped, so the Task it points into must not move.
        // Box gives it a stable heap address; leaking that address out
        // while an owning Box lives on in the queue is exactly the
        // documented use for into_raw/from_raw.
        let current_ptr = Box::into_raw(current);
        sched
            .ready_queue
            .push_back(unsafe { Box::from_raw(current_ptr) });
        let current_rsp_slot = unsafe { (*current_ptr).rsp_slot() };

        let next_cr3 = next.cr3;
        let next_kstack_top = next.kernel_stack_top;
        sched.current = Some(next);

        (current_rsp_slot, next_rsp, next_cr3, next_kstack_top)
    };

    activate_task(next_kstack_top, next_cr3);
    unsafe {
        crate::task::switch(current_rsp_slot, next_rsp);
    }
    // Execution resumes here only when this task is scheduled again,
    // possibly many other tasks' turns later. Falling off the end of
    // this function returns into timer_interrupt_handler's own
    // epilogue — see boot/context_switch.S's header comment for why
    // that's what restores this task's interrupt-flag state.
}

/// Total number of tasks known to the scheduler (running + ready).
pub fn task_count() -> usize {
    crate::cpu::without_interrupts(|| {
        let sched = SCHEDULER.lock();
        sched.ready_queue.len() + sched.current.is_some() as usize
    })
}

pub fn current_task_id() -> Option<u64> {
    crate::cpu::without_interrupts(|| {
        SCHEDULER.lock().current.as_ref().map(|t| t.id)
    })
}

pub fn current_pid() -> Option<u64> {
    crate::cpu::without_interrupts(|| {
        SCHEDULER.lock().current.as_ref().map(|t| t.pid)
    })
}

/// Run `f` with a mutable reference to the current task's `Process`
/// while interrupts are disabled and the task cannot be switched out.
/// Returns `None` for kernel threads or before the scheduler starts.
pub fn with_current_process<R>(f: impl FnOnce(&mut Process) -> R) -> Option<R> {
    crate::cpu::without_interrupts(|| {
        let sched = SCHEDULER.lock();
        let task = sched.current.as_ref()?;
        if task.process.is_null() {
            return None;
        }
        Some(f(unsafe { &mut *task.process }))
    })
}

pub fn current_process_kind() -> Option<TaskKind> {
    crate::cpu::without_interrupts(|| {
        SCHEDULER.lock().current.as_ref().map(|t| t.kind)
    })
}

/// Point the privilege-stack machinery at the task that is about to
/// run: TSS.RSP0 for ring-3 interrupts and the syscall-stub stack top
/// for ring-3 `syscall`, then load its address space (or the kernel
/// root table when `cr3 == 0`).
///
/// Must be called with interrupts disabled, immediately before the
/// context switch.
fn activate_task(kernel_stack_top: u64, cr3: u64) {
    crate::gdt::set_kernel_stack(kernel_stack_top);
    crate::syscall::set_kernel_stack(kernel_stack_top);
    activate_cr3(cr3);
}

fn activate_cr3(cr3: u64) {
    let target = if cr3 != 0 {
        cr3
    } else {
        let saved = KERNEL_CR3.load(Ordering::Relaxed);
        if saved != 0 {
            saved
        } else {
            crate::cpu::read_cr3() & ADDR_MASK
        }
    };
    unsafe {
        write_cr3(target);
    }
}

extern "C" {
    fn xdos_exit_to_next(next_rsp: u64, target_cr3: u64) -> !;
}

/// Permanently retire the currently running user task (called from the
/// exit syscall or from a ring-3 fault handler) and switch to the next
/// ready task. Never returns to the exiting process.
///
/// This runs on the exiting task's kernel stack with interrupts
/// disabled (SYSCALL masks IF via SFMASK, and interrupt gates clear IF
/// on entry). The task's `Process` (including its address space) and its
/// kernel stack are queued for deferred reaping: the address space stays
/// active until the trampoline loads the next CR3, and the stack stays in
/// use until the context switch has moved off it.
pub fn exit_current_user() -> ! {
    // Reap earlier exits while still in ordinary task context (never
    // from the timer interrupt, whose interrupted kernel code might
    // hold the frame allocator lock). The currently exiting task's own
    // CR3 is still active, but every queued process belongs to some
    // other, already-dead address space.
    reap_pending();
    crate::cpu::disable_interrupts();
    let (next_rsp, next_cr3, next_kstack_top, old_process, old_stack_base) = {
        let mut sched = SCHEDULER.lock();
        let current = sched
            .current
            .take()
            .expect("exit_current_user called without a current task");
        debug_assert_eq!(current.kind, TaskKind::User);
        let old_process = current.process;
        let old_stack_base = current.kernel_stack_top - crate::task::STACK_SIZE;
        drop(current);

        let next = sched.ready_queue.pop_front();
        let mut next = match next {
            Some(task) => task,
            None => {
                drop(sched);
                // Nothing left to run. Switch off the exiting page
                // tables before dropping them, then halt for good.
                let kernel = KERNEL_CR3.load(Ordering::Relaxed);
                if kernel != 0 {
                    unsafe {
                        write_cr3(kernel);
                    }
                }
                if !old_process.is_null() {
                    unsafe {
                        drop(Box::from_raw(old_process));
                    }
                }
                reap_pending();
                crate::cpu::halt_loop();
            }
        };
        next.state = TaskState::Running;
        let rsp = next.saved_rsp();
        let cr3 = next.cr3;
        let kstack_top = next.kernel_stack_top;
        sched.current = Some(next);
        (rsp, cr3, kstack_top, old_process, old_stack_base)
    };

    // The exiting process's box and kernel stack are freed only after
    // its CR3 is inactive and execution has moved off its stack (see
    // `reap_pending`); queue them and switch away without touching the
    // exiting address space again.
    queue_reap(old_process, old_stack_base);

    // Publish the next task's privilege/syscall stacks now; the CR3
    // switch happens inside xdos_exit_to_next after it has moved onto
    // its own static stack, so it never runs on memory from the
    // exiting address space while loading the next CR3.
    crate::gdt::set_kernel_stack(next_kstack_top);
    crate::syscall::set_kernel_stack(next_kstack_top);

    let target_cr3 = if next_cr3 != 0 {
        next_cr3
    } else {
        KERNEL_CR3.load(Ordering::Relaxed)
    };
    unsafe {
        xdos_exit_to_next(next_rsp, target_cr3);
    }
}

/// Terminate a user process that is waiting in the ready queue (Ctrl+C).
/// The task is removed under the scheduler lock; its address space and
/// kernel stack are queued for deferred reaping. Returns false if the pid
/// is not currently runnable (already exited or unknown).
pub fn kill_user_process(pid: u64) -> bool {
    crate::cpu::without_interrupts(|| {
        let removed = {
            let mut sched = SCHEDULER.lock();
            let pos = sched
                .ready_queue
                .iter()
                .position(|t| t.kind == TaskKind::User && t.pid == pid);
            pos.and_then(|i| sched.ready_queue.remove(i))
        };
        if let Some(task) = removed {
            let proc_ptr = task.process;
            let stack_base = task.kernel_stack_top - crate::task::STACK_SIZE;
            queue_reap(proc_ptr, stack_base);
            true
        } else {
            false
        }
    })
}

/// Permanently retire the currently running kernel thread and switch to
/// the next ready task. Never returns to the caller; the old kernel stack
/// is queued for deferred reaping.
pub fn exit_current_kernel() -> ! {
    reap_pending();
    crate::cpu::disable_interrupts();
    let (next_rsp, next_cr3, next_kstack_top, old_stack_base) = {
        let mut sched = SCHEDULER.lock();
        let current = sched
            .current
            .take()
            .expect("exit_current_kernel called without a current task");
        let old_stack_base = current.kernel_stack_top - crate::task::STACK_SIZE;
        drop(current);

        let next = sched.ready_queue.pop_front();
        let Some(mut next) = next else {
            // Nothing left to run. Idle with interrupts on; there is no
            // task to switch to.
            drop(sched);
            crate::cpu::enable_interrupts();
            crate::cpu::halt_loop();
        };
        next.state = TaskState::Running;
        let rsp = next.saved_rsp();
        let cr3 = next.cr3;
        let kstack_top = next.kernel_stack_top;
        sched.current = Some(next);
        (rsp, cr3, kstack_top, old_stack_base)
    };

    queue_reap(core::ptr::null_mut(), old_stack_base);
    activate_task(next_kstack_top, next_cr3);
    let mut discard_rsp: u64 = 0;
    unsafe {
        crate::task::switch(&mut discard_rsp as *mut u64, next_rsp);
    }
    unreachable!("retired kernel thread was scheduled again");
}

/// Snapshot of one scheduler task for `tasklist`.
#[derive(Clone, Copy)]
pub struct TaskInfo {
    pub id: u64,
    pub pid: u64,
    pub name: &'static str,
    pub kind: TaskKind,
    pub running: bool,
}

pub fn list_tasks() -> Vec<TaskInfo> {
    crate::cpu::without_interrupts(|| {
        let sched = SCHEDULER.lock();
        let mut out = Vec::new();
        if let Some(t) = sched.current.as_ref() {
            out.push(TaskInfo {
                id: t.id,
                pid: t.pid,
                name: t.name,
                kind: t.kind,
                running: true,
            });
        }
        for t in sched.ready_queue.iter() {
            out.push(TaskInfo {
                id: t.id,
                pid: t.pid,
                name: t.name,
                kind: t.kind,
                running: false,
            });
        }
        out
    })
}

/// Name of the currently running task, if the scheduler has started.
pub fn current_task_name() -> Option<&'static str> {
    crate::cpu::without_interrupts(|| {
        SCHEDULER.lock().current.as_ref().map(|t| t.name)
    })
}
