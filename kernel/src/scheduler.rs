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
use crate::task::{Task, TaskState, WaitReason};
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
    /// Tasks blocked inside a syscall (see `block_current`). Wakers move
    /// them back onto `ready_queue`; nothing here is scheduled directly.
    blocked: Vec<Box<Task>>,
}

impl SchedulerState {
    const fn new() -> Self {
        SchedulerState {
            ready_queue: VecDeque::new(),
            current: None,
            blocked: Vec::new(),
        }
    }
}

/// Move blocked tasks to the back of the ready queue. With `reason == None`
/// every blocked task is woken; otherwise only tasks blocked for that
/// reason. Woken tasks re-check their own condition and block again if it
/// is not met, which keeps wakeup logic free of per-wait queues.
fn wake_reason_locked(sched: &mut SchedulerState, reason: Option<WaitReason>) {
    let mut i = 0;
    while i < sched.blocked.len() {
        let matches = reason.map_or(true, |r| sched.blocked[i].blocked_on == Some(r));
        if matches {
            let mut task = sched.blocked.remove(i);
            task.blocked_on = None;
            task.state = TaskState::Ready;
            sched.ready_queue.push_back(task);
        } else {
            i += 1;
        }
    }
}

fn wake_all_locked(sched: &mut SchedulerState) {
    wake_reason_locked(sched, None);
}

/// Wake every blocked task. Safe to call from ordinary kernel/syscall
/// context and from interrupt handlers that run with interrupts disabled.
pub fn wake_all_blocked() {
    crate::cpu::without_interrupts(|| {
        let mut sched = SCHEDULER.lock();
        wake_all_locked(&mut sched);
    });
}

/// Wake only tasks blocked for `reason` (the timer uses this for
/// `WaitReason::Input` so blocked input readers get a chance to poll the
/// mouse even though it has no IRQ handler).
pub fn wake_blocked_on(reason: WaitReason) {
    crate::cpu::without_interrupts(|| {
        let mut sched = SCHEDULER.lock();
        wake_reason_locked(&mut sched, Some(reason));
    });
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
        // First task starts with its pristine FPU state. Interrupts are
        // still disabled here, so the restore cannot be interrupted.
        unsafe {
            next.fpu.restore();
        }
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
        unsafe {
            current.fpu.save();
        }
        current.state = TaskState::Ready;

        let mut next = sched.ready_queue.pop_front().unwrap();
        next.state = TaskState::Running;
        unsafe {
            next.fpu.restore();
        }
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

/// Block the currently running task until a waker moves it back to the
/// ready queue. Returns when the task is scheduled again.
///
/// Must be called from ordinary task context without holding any lock
/// that a waker or the timer interrupt could want (in particular never
/// from inside `with_current_process`). Syscalls call this repeatedly
/// after re-checking their condition, so spurious wakeups are harmless.
pub fn block_current(reason: WaitReason) {
    let was_enabled = crate::cpu::interrupts_enabled();
    crate::cpu::disable_interrupts();
    let my_id = {
        let mut sched = SCHEDULER.lock();
        let mut current = sched
            .current
            .take()
            .expect("block_current called without a current task");
        let my_id = current.id;
        // Save the outgoing task's FPU state while its live registers
        // still belong to it (the next task's restore would overwrite
        // them).
        unsafe {
            current.fpu.save();
        }
        current.state = TaskState::Blocked;
        current.blocked_on = Some(reason);
        sched.blocked.push(current);
        my_id
    };

    enum Step {
        Resumed,
        Switch {
            rsp_slot: *mut u64,
            next_rsp: u64,
            next_cr3: u64,
            next_kstack_top: u64,
        },
        Idle,
    }

    loop {
        let step = {
            let mut sched = SCHEDULER.lock();
            let self_ready = sched.ready_queue.iter().position(|t| t.id == my_id);
            if let Some(pos) = self_ready {
                if pos == 0 {
                    // The waker moved us back to the head of the ready
                    // queue while we were idling on our own stack. Pop
                    // ourselves instead of context-switching to our stale
                    // saved stack pointer.
                    let mut me = sched.ready_queue.pop_front().unwrap();
                    me.state = TaskState::Running;
                    me.blocked_on = None;
                    unsafe {
                        me.fpu.restore();
                    }
                    sched.current = Some(me);
                    Step::Resumed
                } else {
                    // Woken while we were still unwinding the idle path
                    // and not at the front yet: switch to the task ahead
                    // of us, recording our current stack in our queued
                    // task so a later resume lands right after the switch.
                    let slot = sched
                        .ready_queue
                        .iter_mut()
                        .find(|t| t.id == my_id)
                        .map(|t| t.rsp_slot())
                        .unwrap();
                    let (next_rsp, next_cr3, next_kstack_top) =
                        pop_next_locked(&mut sched).unwrap();
                    Step::Switch {
                        rsp_slot: slot,
                        next_rsp,
                        next_cr3,
                        next_kstack_top,
                    }
                }
            } else if let Some(pos) = sched.blocked.iter().position(|t| t.id == my_id) {
                if sched.ready_queue.is_empty() {
                    Step::Idle
                } else {
                    let slot = sched.blocked[pos].rsp_slot();
                    let (next_rsp, next_cr3, next_kstack_top) =
                        pop_next_locked(&mut sched).unwrap();
                    Step::Switch {
                        rsp_slot: slot,
                        next_rsp,
                        next_cr3,
                        next_kstack_top,
                    }
                }
            } else {
                unreachable!("blocked task is in neither the ready queue nor the blocked list");
            }
        };

        match step {
            Step::Resumed => break,
            Step::Switch {
                rsp_slot,
                next_rsp,
                next_cr3,
                next_kstack_top,
            } => {
                activate_task(next_kstack_top, next_cr3);
                unsafe {
                    crate::task::switch(rsp_slot, next_rsp);
                }
                // Scheduled again: the task that popped us already made
                // us current, restored our FPU state and fixed up the
                // privilege-stack pointers before switching here.
                break;
            }
            Step::Idle => {
                // Everyone is blocked: idle with interrupts enabled until
                // an IRQ (timer, keyboard) wakes something.
                crate::cpu::enable_interrupts();
                crate::cpu::hlt();
                crate::cpu::disable_interrupts();
            }
        }
    }
    if was_enabled {
        crate::cpu::enable_interrupts();
    }
}

/// Record a child's exit status into its parent's Process (if the parent
/// is still alive) and move a blocked parent onto the ready queue.
fn deliver_child_exit_locked(
    sched: &mut SchedulerState,
    child_pid: u64,
    parent_pid: u64,
    status: i64,
) -> bool {
    if parent_pid == 0 {
        return false;
    }
    let record = |task: &Task| -> bool {
        if task.pid == parent_pid && !task.process.is_null() {
            // Exclusive access: the scheduler lock is held for the whole
            // lookup and no other task runs while we touch the Process.
            unsafe {
                (*task.process).record_child_exit(child_pid, status);
            }
            true
        } else {
            false
        }
    };

    if let Some(task) = sched.current.as_ref() {
        if record(task) {
            return true;
        }
    }
    if sched.ready_queue.iter().any(|t| record(t)) {
        return true;
    }
    if let Some(pos) = sched
        .blocked
        .iter()
        .position(|t| t.pid == parent_pid && !t.process.is_null())
    {
        record(&sched.blocked[pos]);
        let mut parent = sched.blocked.remove(pos);
        parent.blocked_on = None;
        parent.state = TaskState::Ready;
        sched.ready_queue.push_back(parent);
        return true;
    }
    false
}

/// Pop the next ready task, restore its FPU state, and make it current.
/// Returns `(saved_rsp, cr3, kernel_stack_top)` for the context switch.
fn pop_next_locked(sched: &mut SchedulerState) -> Option<(u64, u64, u64)> {
    let mut next = sched.ready_queue.pop_front()?;
    next.state = TaskState::Running;
    next.blocked_on = None;
    unsafe {
        next.fpu.restore();
    }
    let rsp = next.saved_rsp();
    let cr3 = next.cr3;
    let kstack_top = next.kernel_stack_top;
    sched.current = Some(next);
    Some((rsp, cr3, kstack_top))
}

/// Total number of tasks known to the scheduler (running + ready + blocked).
pub fn task_count() -> usize {
    crate::cpu::without_interrupts(|| {
        let sched = SCHEDULER.lock();
        sched.ready_queue.len() + sched.blocked.len() + sched.current.is_some() as usize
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
    exit_current_user_with_status(crate::win32::exit_code())
}

/// Like `exit_current_user`, but records `status` for a parent blocked in
/// `SYS_WAIT` (or already parked between waits) before switching away.
pub fn exit_current_user_with_status(status: i64) -> ! {
    // Reap earlier exits while still in ordinary task context (never
    // from the timer interrupt, whose interrupted kernel code might
    // hold the frame allocator lock). The currently exiting task's own
    // CR3 is still active, but every queued process belongs to some
    // other, already-dead address space.
    reap_pending();
    crate::cpu::disable_interrupts();

    let (next, old_process, old_stack_base) = {
        let mut sched = SCHEDULER.lock();
        let current = sched
            .current
            .take()
            .expect("exit_current_user called without a current task");
        debug_assert_eq!(current.kind, TaskKind::User);
        let old_process = current.process;
        let old_stack_base = current.kernel_stack_top - crate::task::STACK_SIZE;
        let child_pid = current.pid;
        let parent_pid = if old_process.is_null() {
            0
        } else {
            unsafe { (*old_process).parent_pid }
        };
        drop(current);

        // Record the exit status into the parent (moving a blocked parent
        // to the ready queue) before choosing the next task, so the parent
        // can observe the exit immediately.
        deliver_child_exit_locked(&mut sched, child_pid, parent_pid, status);
        let next = pop_next_locked(&mut sched);
        (next, old_process, old_stack_base)
    };

    let Some((next_rsp, next_cr3, next_kstack_top)) = next else {
        // Nothing is ready. Leave the exiting address space behind so its
        // frames can be released once we are off this stack, then idle
        // with interrupts enabled until a waker makes a task runnable.
        activate_cr3(0);
        let (next_rsp, next_cr3, next_kstack_top) = loop {
            crate::cpu::enable_interrupts();
            crate::cpu::hlt();
            crate::cpu::disable_interrupts();
            let mut sched = SCHEDULER.lock();
            if let Some(next) = pop_next_locked(&mut sched) {
                break next;
            }
        };
        queue_reap(old_process, old_stack_base);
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

/// Terminate a user process that is ready or blocked (Ctrl+C).
/// The task is removed under the scheduler lock; its address space and
/// kernel stack are queued for deferred reaping, and any parent blocked
/// in `SYS_WAIT` is told the child died from SIGKILL. Returns false if the
/// pid is not found (already exited or unknown).
pub fn kill_user_process(pid: u64) -> bool {
    kill_user_process_with_signal(pid, zeybros_abi::syscall::SIGKILL)
}

pub fn kill_user_process_with_signal(pid: u64, sig: u64) -> bool {
    crate::cpu::without_interrupts(|| {
        let mut sched = SCHEDULER.lock();
        let from_ready = sched
            .ready_queue
            .iter()
            .position(|t| t.kind == TaskKind::User && t.pid == pid)
            .and_then(|i| sched.ready_queue.remove(i));
        let task = match from_ready {
            Some(t) => Some(t),
            None => match sched
                .blocked
                .iter()
                .position(|t| t.kind == TaskKind::User && t.pid == pid)
            {
                Some(i) => Some(sched.blocked.remove(i)),
                None => None,
            },
        };
        let Some(task) = task else {
            return false;
        };
        let proc_ptr = task.process;
        let stack_base = task.kernel_stack_top - crate::task::STACK_SIZE;
        let parent_pid = if proc_ptr.is_null() {
            0
        } else {
            unsafe { (*proc_ptr).parent_pid }
        };
        queue_reap(proc_ptr, stack_base);
        drop(task);
        deliver_child_exit_locked(&mut sched, pid, parent_pid, 128 + sig as i64);
        true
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

        let mut next = pop_next_locked(&mut sched);
        drop(sched);
        let next = loop {
            if let Some(found) = next {
                break found;
            }
            // Nothing left to run. Idle with interrupts on until a waker
            // puts something on the ready queue (the timer handler leaves
            // the scheduler alone while `current` is empty).
            crate::cpu::enable_interrupts();
            crate::cpu::hlt();
            crate::cpu::disable_interrupts();
            let mut sched = SCHEDULER.lock();
            next = pop_next_locked(&mut sched);
        };
        let (rsp, cr3, kstack_top) = next;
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
        for t in sched.blocked.iter() {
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
