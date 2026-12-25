//! System call dispatch — see `userland/abi/syscall_numbers.json`.

use crate::task::TaskKind;
use crate::{ipc, keyboard, print, println, scheduler, security, serial, vfs};
use core::slice;

pub const SYS_WRITE: u64 = 1;
pub const SYS_READ: u64 = 2;
pub const SYS_YIELD: u64 = 3;
pub const SYS_OPEN: u64 = 5;
pub const SYS_CLOSE: u64 = 6;
pub const SYS_IPC_SEND: u64 = 24;
pub const SYS_IPC_RECV: u64 = 25;
pub const SYS_GETPID: u64 = 39;
pub const SYS_EXIT: u64 = 60;

// Win64 API thunk syscalls used by the PE loader's stub page.
pub const SYS_WIN_GETSTDHANDLE: u64 = 0x100;
pub const SYS_WIN_WRITEFILE: u64 = 0x101;
pub const SYS_WIN_EXITPROCESS: u64 = 0x102;
pub const SYS_WIN_GETPROCESSHEAP: u64 = 0x103;
pub const SYS_WIN_HEAPALLOC: u64 = 0x104;
pub const SYS_WIN_HEAPFREE: u64 = 0x105;
pub const SYS_WIN_VIRTUALALLOC: u64 = 0x106;
pub const SYS_WIN_VIRTUALFREE: u64 = 0x107;

pub const ENOSYS: i64 = 38;
pub const EINVAL: i64 = 22;
pub const EFAULT: i64 = 14;

const FD_SERIAL: u64 = 1;
const FD_VGA: u64 = 2;
const FD_STDIN: u64 = 0;

extern "C" {
    fn syscall_entry();
}

/// Top of the current task's kernel stack. `syscall_entry` loads RSP
/// from here right after a ring-3 `syscall` (the CPU does not switch
/// stacks for SYSCALL). Updated by the scheduler before every switch,
/// with interrupts disabled and with no syscall in progress on another
/// context (SYSCALL masks IF, and the GDT/TSS RSP0 tracks the same
/// task).
#[no_mangle]
pub static mut SYSCALL_KERNEL_STACK_TOP: u64 = 0;

/// Scratch slot used for the first few instructions of `syscall_entry`
/// to move RSP off the user stack. SFMASK clears IF on SYSCALL, so no
/// interrupt or other context can observe it before the value is pushed
/// onto the task's own kernel stack.
#[no_mangle]
pub static mut SYSCALL_SCRATCH_RSP: u64 = 0;

/// Point the SYSCALL entry stub at `top`, the (16-byte aligned) top of
/// the task's kernel stack. Must be called with interrupts disabled,
/// before switching to that task.
pub fn set_kernel_stack(top: u64) {
    unsafe {
        core::ptr::addr_of_mut!(SYSCALL_KERNEL_STACK_TOP).write_volatile(top);
    }
}

pub fn init() {
    unsafe {
        crate::cpu::init_syscall_msrs(
            syscall_entry as *const () as u64,
            crate::gdt::KERNEL_CODE_SELECTOR,
            crate::gdt::USER_CODE_SELECTOR,
            crate::gdt::USER_DATA_SELECTOR,
        );
    }
    println!("[ ok ] syscalls enabled (amd64 syscall/sysret)");
}

#[no_mangle]
pub extern "C" fn syscall_dispatch(
    num: u64,
    a1: u64,
    a2: u64,
    a3: u64,
    a4: u64,
    a5: u64,
    a6: u64,
) -> i64 {
    let _ = (a4, a5, a6);
    // Safe context for freeing exited address spaces: entered directly
    // from ring 3 with IF masked and no kernel lock held.
    crate::scheduler::reap_pending();
    match num {
        SYS_WRITE => sys_write(a1, a2, a3),
        SYS_READ => sys_read(a1, a2, a3),
        SYS_YIELD => sys_yield(),
        SYS_OPEN => sys_open(a1),
        SYS_CLOSE => sys_close(a1),
        SYS_IPC_SEND => sys_ipc_send(a1, a2),
        SYS_IPC_RECV => sys_ipc_recv(a1, a2),
        SYS_GETPID => sys_getpid(),
        SYS_EXIT => sys_exit(a1),
        SYS_WIN_GETSTDHANDLE => sys_win_getstdhandle(a1),
        SYS_WIN_WRITEFILE => sys_win_writefile(a1, a2, a3, a4),
        SYS_WIN_EXITPROCESS => sys_exit(a1),
        SYS_WIN_GETPROCESSHEAP => sys_win_getprocessheap(),
        SYS_WIN_HEAPALLOC => sys_win_heapalloc(a1, a2, a3),
        SYS_WIN_HEAPFREE => sys_win_heapfree(a1, a2, a3),
        SYS_WIN_VIRTUALALLOC => sys_win_virtualalloc(a1, a2, a3, a4),
        SYS_WIN_VIRTUALFREE => sys_win_virtualfree(a1, a2, a3),
        _ => -ENOSYS,
    }
}

fn sys_write(fd: u64, buf_ptr: u64, len: u64) -> i64 {
    if security::verify_user_buffer(buf_ptr, len).is_err() {
        return -EFAULT;
    }
    if len == 0 {
        return 0;
    }
    let buf = unsafe { slice::from_raw_parts(buf_ptr as *const u8, len as usize) };
    match fd {
        FD_SERIAL => {
            for &b in buf {
                serial::write_byte(b);
            }
            len as i64
        }
        FD_VGA => {
            for &b in buf {
                print!("{}", b as char);
            }
            len as i64
        }
        _ => -EINVAL,
    }
}

fn sys_read(fd: u64, buf_ptr: u64, len: u64) -> i64 {
    if security::verify_user_buffer(buf_ptr, len).is_err() {
        return -EFAULT;
    }
    if len == 0 {
        return 0;
    }
    match fd {
        FD_STDIN => match keyboard::pop_char() {
            Some(ch) => {
                unsafe {
                    *(buf_ptr as *mut u8) = ch as u8;
                }
                1
            }
            None => 0,
        },
        _ => {
            let buf = unsafe { slice::from_raw_parts_mut(buf_ptr as *mut u8, len as usize) };
            match vfs::read(fd as u32, buf) {
                Ok(n) => n as i64,
                Err(e) => e,
            }
        }
    }
}

fn sys_open(path_ptr: u64) -> i64 {
    if path_ptr == 0 {
        return -EFAULT;
    }
    let path = match user_cstr(path_ptr) {
        Some(p) => p,
        None => return -EFAULT,
    };
    match vfs::open(path) {
        Ok(fd) => fd as i64,
        Err(e) => e,
    }
}

fn sys_close(fd: u64) -> i64 {
    match vfs::close(fd as u32) {
        Ok(()) => 0,
        Err(e) => e,
    }
}

fn sys_ipc_send(buf_ptr: u64, len: u64) -> i64 {
    if security::verify_user_buffer(buf_ptr, len).is_err() {
        return -EFAULT;
    }
    let buf = unsafe { slice::from_raw_parts(buf_ptr as *const u8, len as usize) };
    match ipc::send(buf) {
        Ok(()) => 0,
        Err(e) => e,
    }
}

fn sys_ipc_recv(buf_ptr: u64, len: u64) -> i64 {
    if security::verify_user_buffer(buf_ptr, len).is_err() {
        return -EFAULT;
    }
    let buf = unsafe { slice::from_raw_parts_mut(buf_ptr as *mut u8, len as usize) };
    match ipc::recv(buf) {
        Ok(n) => n as i64,
        Err(e) => e,
    }
}

fn sys_yield() -> i64 {
    // SYSCALL masks IF on entry, so a bare `hlt` would never wake.
    // Enabling interrupts lets the PIT preempt/wake us; syscall_entry
    // masks IF again before returning to ring 3.
    crate::cpu::enable_interrupts();
    crate::cpu::hlt();
    0
}

fn sys_getpid() -> i64 {
    scheduler::current_pid().map(|pid| pid as i64).unwrap_or(-1)
}

fn sys_exit(code: u64) -> i64 {
    crate::win32::finish(code as i64);
    if scheduler::current_process_kind() == Some(TaskKind::User) {
        crate::serial_println!("[xdos] user process exited with code {}", code);
        scheduler::exit_current_user();
    }
    println!("[xdos] process exit {}", code);
    crate::cpu::halt_loop();
}

/// `GetStdHandle(nStdHandle)`: map the three Windows pseudo-handles
/// (STD_OUTPUT_HANDLE=-11, STD_ERROR_HANDLE=-10, STD_INPUT_HANDLE=-12)
/// onto Xdos console handles 1, 2 and 0. Match the low 32 bits so both
/// sign-extended 64-bit constants and zero-extended 32-bit `mov ecx, -11`
/// encodings work.
fn sys_win_getstdhandle(which: u64) -> i64 {
    match which as u32 {
        0xFFFF_FFF5 => 1, // -11 stdout
        0xFFFF_FFF6 => 2, // -10 stderr
        0xFFFF_FFF4 => 0, // -12 stdin
        _ => -1,
    }
}

/// `WriteFile(hFile, lpBuffer, nNumberOfBytesToWrite, lpNumberOfBytesWritten)`.
/// Bytes go to COM1 and the Win32 capture buffer; the count is stored
/// back through `lpNumberOfBytesWritten` when non-null.
fn sys_win_writefile(handle: u64, buf_ptr: u64, len: u64, written_ptr: u64) -> i64 {
    if handle != 1 && handle != 2 {
        return -EINVAL;
    }
    if security::verify_user_buffer(buf_ptr, len).is_err() {
        return -EFAULT;
    }
    if len > 64 * 1024 {
        return -EINVAL;
    }
    if len > 0 {
        let buf = unsafe { slice::from_raw_parts(buf_ptr as *const u8, len as usize) };
        for &b in buf {
            serial::write_byte(b);
        }
        if handle == 2 {
            crate::win32::write_stderr(buf);
        } else {
            crate::win32::write_stdout(buf);
        }
    }
    if written_ptr != 0 {
        if security::verify_user_buffer(written_ptr, 4).is_err() {
            return -EFAULT;
        }
        unsafe {
            *(written_ptr as *mut u32) = len as u32;
        }
    }
    len as i64
}

/// `GetProcessHeap()` -> opaque heap handle (0 for non-user callers).
fn sys_win_getprocessheap() -> i64 {
    scheduler::with_current_process(|p| p.win32_get_process_heap() as i64).unwrap_or(0)
}

fn sys_win_heapalloc(heap: u64, flags: u64, bytes: u64) -> i64 {
    if heap != crate::process::WIN32_PROCESS_HEAP || flags > u32::MAX as u64 {
        return 0;
    }
    scheduler::with_current_process(|p| p.win32_heap_alloc(flags as u32, bytes) as i64)
        .unwrap_or(0)
}

fn sys_win_heapfree(heap: u64, flags: u64, ptr: u64) -> i64 {
    if heap != crate::process::WIN32_PROCESS_HEAP || flags != 0 {
        return 0;
    }
    scheduler::with_current_process(|p| p.win32_heap_free(ptr) as i64).unwrap_or(0)
}

fn sys_win_virtualalloc(addr: u64, size: u64, alloc_type: u64, protect: u64) -> i64 {
    if alloc_type > u32::MAX as u64 || protect > u32::MAX as u64 {
        return 0;
    }
    scheduler::with_current_process(|p| {
        p.win32_virtual_alloc(addr, size, alloc_type as u32, protect as u32) as i64
    })
    .unwrap_or(0)
}

fn sys_win_virtualfree(addr: u64, size: u64, free_type: u64) -> i64 {
    if free_type > u32::MAX as u64 {
        return 0;
    }
    scheduler::with_current_process(|p| {
        p.win32_virtual_free(addr, size, free_type as u32) as i64
    })
    .unwrap_or(0)
}

fn user_cstr(ptr: u64) -> Option<&'static str> {
    unsafe {
        let mut len = 0usize;
        while *(ptr as *const u8).add(len) != 0 {
            len += 1;
            if len > 256 {
                return None;
            }
        }
        let bytes = slice::from_raw_parts(ptr as *const u8, len);
        core::str::from_utf8(bytes).ok()
    }
}
