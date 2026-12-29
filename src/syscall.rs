//! System call dispatch — see `userland/abi/syscall_numbers.json`.

use crate::task::TaskKind;
use crate::{ipc, keyboard, print, println, scheduler, security, serial, vfs};
use alloc::string::String;
use alloc::vec::Vec;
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
pub const SYS_WIN_WRITECONSOLEA: u64 = 0x108;
pub const SYS_WIN_WRITECONSOLEW: u64 = 0x109;
pub const SYS_WIN_READFILE: u64 = 0x10A;
pub const SYS_WIN_READCONSOLEA: u64 = 0x10B;
pub const SYS_WIN_GETCONSOLEMODE: u64 = 0x10C;
pub const SYS_WIN_SETCONSOLEMODE: u64 = 0x10D;
pub const SYS_WIN_GETCONSOLEBUFFERINFO: u64 = 0x10E;
pub const SYS_WIN_SETCONSOLETEXTATTRIBUTE: u64 = 0x10F;
pub const SYS_WIN_GETCOMMANDLINEA: u64 = 0x110;
pub const SYS_WIN_GETCOMMANDLINEW: u64 = 0x111;
pub const SYS_WIN_GETENVIRONMENTVARIABLEA: u64 = 0x112;
pub const SYS_WIN_GETENVIRONMENTVARIABLEW: u64 = 0x113;
pub const SYS_WIN_SETENVIRONMENTVARIABLEA: u64 = 0x114;
pub const SYS_WIN_SETENVIRONMENTVARIABLEW: u64 = 0x115;
pub const SYS_WIN_GETCURRENTDIRECTORYA: u64 = 0x116;
pub const SYS_WIN_GETCURRENTDIRECTORYW: u64 = 0x117;
pub const SYS_WIN_SETCURRENTDIRECTORYA: u64 = 0x118;
pub const SYS_WIN_SETCURRENTDIRECTORYW: u64 = 0x119;
pub const SYS_WIN_GETMODULEFILENAMEA: u64 = 0x11A;
pub const SYS_WIN_GETSTARTUPINFOA: u64 = 0x11B;
pub const SYS_WIN_GETSTARTUPINFOW: u64 = 0x11C;
pub const SYS_WIN_GETCURRENTPROCESSID: u64 = 0x11D;
pub const SYS_WIN_GETCURRENTTHREADID: u64 = 0x11E;
pub const SYS_WIN_CREATEFILEA: u64 = 0x11F;
pub const SYS_WIN_CREATEFILEW: u64 = 0x120;
pub const SYS_WIN_SETFILEPOINTER: u64 = 0x121;
pub const SYS_WIN_GETFILESIZE: u64 = 0x122;
pub const SYS_WIN_CLOSEHANDLE: u64 = 0x123;
pub const SYS_WIN_GETFILEATTRIBUTESA: u64 = 0x124;
pub const SYS_WIN_DELETEFILEA: u64 = 0x125;
pub const SYS_WIN_CREATEDIRECTORYA: u64 = 0x126;
pub const SYS_WIN_FINDFIRSTFILEA: u64 = 0x127;
pub const SYS_WIN_FINDNEXTFILEA: u64 = 0x128;
pub const SYS_WIN_FINDCLOSE: u64 = 0x129;
pub const SYS_WIN_GETLASTERROR: u64 = 0x12A;
pub const SYS_WIN_SETLASTERROR: u64 = 0x12B;
pub const SYS_WIN_GETTICKCOUNT: u64 = 0x12C;
pub const SYS_WIN_GETTICKCOUNT64: u64 = 0x12D;
pub const SYS_WIN_QUERYPERFORMANCECOUNTER: u64 = 0x12E;
pub const SYS_WIN_SLEEP: u64 = 0x12F;
pub const SYS_WIN_GETSYSTEMTIME: u64 = 0x130;
pub const SYS_WIN_GETLOCALTIME: u64 = 0x131;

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
        SYS_WIN_WRITEFILE => sys_win_writefile(a1, a2, a3, a4, a5),
        SYS_WIN_EXITPROCESS => sys_exit(a1),
        SYS_WIN_GETPROCESSHEAP => sys_win_getprocessheap(),
        SYS_WIN_HEAPALLOC => sys_win_heapalloc(a1, a2, a3),
        SYS_WIN_HEAPFREE => sys_win_heapfree(a1, a2, a3),
        SYS_WIN_VIRTUALALLOC => sys_win_virtualalloc(a1, a2, a3, a4),
        SYS_WIN_VIRTUALFREE => sys_win_virtualfree(a1, a2, a3),
        SYS_WIN_WRITECONSOLEA => sys_win_writeconsole_a(a1, a2, a3, a4, a5),
        SYS_WIN_WRITECONSOLEW => sys_win_writeconsole_w(a1, a2, a3, a4, a5),
        SYS_WIN_READFILE => sys_win_readfile(a1, a2, a3, a4, a5),
        SYS_WIN_READCONSOLEA => sys_win_readconsole_a(a1, a2, a3, a4, a5),
        SYS_WIN_GETCONSOLEMODE => sys_win_getconsolemode(a1, a2),
        SYS_WIN_SETCONSOLEMODE => sys_win_setconsolemode(a1, a2),
        SYS_WIN_GETCONSOLEBUFFERINFO => sys_win_getconsolebufferinfo(a1, a2),
        SYS_WIN_SETCONSOLETEXTATTRIBUTE => sys_win_setconsoletextattribute(a1, a2),
        SYS_WIN_GETCOMMANDLINEA => sys_win_getcommandline_a(),
        SYS_WIN_GETCOMMANDLINEW => sys_win_getcommandline_w(),
        SYS_WIN_GETENVIRONMENTVARIABLEA => sys_win_getenv_a(a1, a2, a3),
        SYS_WIN_GETENVIRONMENTVARIABLEW => sys_win_getenv_w(a1, a2, a3),
        SYS_WIN_SETENVIRONMENTVARIABLEA => sys_win_setenv_a(a1, a2),
        SYS_WIN_SETENVIRONMENTVARIABLEW => sys_win_setenv_w(a1, a2),
        SYS_WIN_GETCURRENTDIRECTORYA => sys_win_getcwd_a(a1, a2),
        SYS_WIN_GETCURRENTDIRECTORYW => sys_win_getcwd_w(a1, a2),
        SYS_WIN_SETCURRENTDIRECTORYA => sys_win_setcwd_a(a1),
        SYS_WIN_SETCURRENTDIRECTORYW => sys_win_setcwd_w(a1),
        SYS_WIN_GETMODULEFILENAMEA => sys_win_getmodulefilename_a(a1, a2, a3),
        SYS_WIN_GETSTARTUPINFOA | SYS_WIN_GETSTARTUPINFOW => sys_win_getstartupinfo(a1),
        SYS_WIN_GETCURRENTPROCESSID | SYS_WIN_GETCURRENTTHREADID => sys_win_current_id(),
        SYS_WIN_CREATEFILEA => sys_win_createfile_a(a1, a2, a3, a4, a5, a6),
        SYS_WIN_CREATEFILEW => sys_win_createfile_w(a1, a2, a3, a4, a5, a6),
        SYS_WIN_SETFILEPOINTER => sys_win_setfilepointer(a1, a2, a3, a4),
        SYS_WIN_GETFILESIZE => sys_win_getfilesize(a1, a2),
        SYS_WIN_CLOSEHANDLE => sys_win_closehandle(a1),
        SYS_WIN_GETFILEATTRIBUTESA => sys_win_getfileattributes_a(a1),
        SYS_WIN_DELETEFILEA => sys_win_deletefile_a(a1),
        SYS_WIN_CREATEDIRECTORYA => sys_win_createdirectory_a(a1, a2),
        SYS_WIN_FINDFIRSTFILEA => sys_win_findfirstfile_a(a1, a2),
        SYS_WIN_FINDNEXTFILEA => sys_win_findnextfile_a(a1, a2),
        SYS_WIN_FINDCLOSE => sys_win_findclose(a1),
        SYS_WIN_GETLASTERROR => sys_win_getlasterror(),
        SYS_WIN_SETLASTERROR => sys_win_setlasterror(a1),
        SYS_WIN_GETTICKCOUNT => sys_win_gettickcount(),
        SYS_WIN_GETTICKCOUNT64 => sys_win_gettickcount64(),
        SYS_WIN_QUERYPERFORMANCECOUNTER => sys_win_queryperformancecounter(a1),
        SYS_WIN_SLEEP => sys_win_sleep(a1),
        SYS_WIN_GETSYSTEMTIME | SYS_WIN_GETLOCALTIME => sys_win_getsystemtime(a1),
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

/// `WriteFile(hFile, lpBuffer, nNumberOfBytesToWrite, lpNumberOfBytesWritten, lpOverlapped)`.
/// Console handles 1/2 stream to COM1 + the live sink/buffer; handles
/// created by `CreateFileA/W` write into the VFS. Returns a Win32 BOOL and
/// stores the byte count through `lpNumberOfBytesWritten`.
fn sys_win_writefile(handle: u64, buf_ptr: u64, len: u64, written_ptr: u64, _overlapped: u64) -> i64 {
    if written_ptr != 0 && !user_ok(written_ptr, 4) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    if handle == 1 || handle == 2 {
        let count = len.min(16 * 1024 * 1024) as usize;
        if !user_ok(buf_ptr, count as u64) {
            win_set_error(ERR_INVALID_PARAMETER);
            return 0;
        }
        if count > 0 {
            let buf = unsafe { slice::from_raw_parts(buf_ptr as *const u8, count) };
            for chunk in buf.chunks(16 * 1024) {
                crate::win32::write_console_bytes(handle, chunk);
            }
        }
        if written_ptr != 0 {
            store_u32(written_ptr, count as u32);
        }
        1
    } else if handle == 0 {
        win_set_error(ERR_INVALID_HANDLE);
        0
    } else {
        let count = len.min(vfs::VOLUME_BYTES as u64) as usize;
        if !user_ok(buf_ptr, count as u64) {
            win_set_error(ERR_INVALID_PARAMETER);
            return 0;
        }
        let result = scheduler::with_current_process(|p| {
            if count == 0 {
                p.win_write_file(handle, &[])
            } else {
                let data = unsafe { slice::from_raw_parts(buf_ptr as *const u8, count) };
                p.win_write_file(handle, data)
            }
        });
        match result {
            Some(Some(n)) => {
                if written_ptr != 0 {
                    store_u32(written_ptr, n as u32);
                }
                1
            }
            _ => 0,
        }
    }
}

/// `WriteConsoleA(hConsoleOutput, lpBuffer, nNumberOfCharsToWrite,
/// lpNumberOfCharsWritten, lpReserved)`.
fn sys_win_writeconsole_a(
    handle: u64,
    buf_ptr: u64,
    chars: u64,
    written_ptr: u64,
    _reserved: u64,
) -> i64 {
    if handle != 1 && handle != 2 {
        win_set_error(ERR_INVALID_HANDLE);
        return 0;
    }
    if written_ptr != 0 && !user_ok(written_ptr, 4) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let count = chars.min(1024 * 1024) as usize;
    if !user_ok(buf_ptr, count as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    if count > 0 {
        let buf = unsafe { slice::from_raw_parts(buf_ptr as *const u8, count) };
        for chunk in buf.chunks(16 * 1024) {
            crate::win32::write_console_bytes(handle, chunk);
        }
    }
    if written_ptr != 0 {
        store_u32(written_ptr, count as u32);
    }
    1
}

/// `WriteConsoleW(hConsoleOutput, lpBuffer, nNumberOfCharsToWrite,
/// lpNumberOfCharsWritten, lpReserved)`. UTF-16 code units are decoded and
/// emitted as UTF-8 for the Terminal.
fn sys_win_writeconsole_w(
    handle: u64,
    buf_ptr: u64,
    chars: u64,
    written_ptr: u64,
    _reserved: u64,
) -> i64 {
    if handle != 1 && handle != 2 {
        win_set_error(ERR_INVALID_HANDLE);
        return 0;
    }
    if written_ptr != 0 && !user_ok(written_ptr, 4) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let count = chars.min(512 * 1024) as usize;
    if !user_ok(buf_ptr, (count * 2) as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    if count > 0 {
        let mut units: Vec<u16> = Vec::with_capacity(count);
        for i in 0..count {
            units.push(unsafe {
                core::ptr::read_unaligned(
                    buf_ptr.wrapping_add((i * 2) as u64) as *const u16
                )
            });
        }
        let text = String::from_utf16_lossy(&units);
        for chunk in text.as_bytes().chunks(16 * 1024) {
            crate::win32::write_console_bytes(handle, chunk);
        }
    }
    if written_ptr != 0 {
        store_u32(written_ptr, count as u32);
    }
    1
}

/// Shared console-stdin reader for `ReadFile(stdin)` / `ReadConsoleA`.
fn win_read_console(buf_ptr: u64, len: u64, written_ptr: u64) -> i64 {
    if written_ptr != 0 && !user_ok(written_ptr, 4) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let count = len.min(64 * 1024) as usize;
    if count == 0 {
        if written_ptr != 0 {
            store_u32(written_ptr, 0);
        }
        return 1;
    }
    if !user_ok(buf_ptr, count as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let mut tmp = alloc::vec![0u8; count];
    let n = crate::win32::read_console_input(&mut tmp);
    if n > 0 {
        unsafe {
            core::ptr::copy_nonoverlapping(tmp.as_ptr(), buf_ptr as *mut u8, n);
        }
    }
    if written_ptr != 0 {
        store_u32(written_ptr, n as u32);
    }
    1
}

/// `ReadFile(hFile, lpBuffer, nNumberOfBytesToRead, lpNumberOfBytesRead,
/// lpOverlapped)`.
fn sys_win_readfile(handle: u64, buf_ptr: u64, len: u64, read_ptr: u64, _overlapped: u64) -> i64 {
    if read_ptr != 0 && !user_ok(read_ptr, 4) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    if handle == 0 {
        return win_read_console(buf_ptr, len, read_ptr);
    }
    if handle == 1 || handle == 2 {
        win_set_error(ERR_INVALID_HANDLE);
        return 0;
    }
    let count = len.min(vfs::VOLUME_BYTES as u64) as usize;
    if !user_ok(buf_ptr, count as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let result = scheduler::with_current_process(|p| {
        if count == 0 {
            p.win_read_file(handle, &mut [])
        } else {
            let out = unsafe { slice::from_raw_parts_mut(buf_ptr as *mut u8, count) };
            p.win_read_file(handle, out)
        }
    });
    match result {
        Some(Some(n)) => {
            if read_ptr != 0 {
                store_u32(read_ptr, n as u32);
            }
            1
        }
        _ => 0,
    }
}

/// `ReadConsoleA(hConsoleInput, lpBuffer, nNumberOfCharsToRead,
/// lpNumberOfCharsRead, pInputControl)`.
fn sys_win_readconsole_a(
    handle: u64,
    buf_ptr: u64,
    len: u64,
    read_ptr: u64,
    _control: u64,
) -> i64 {
    if handle != 0 {
        win_set_error(ERR_INVALID_HANDLE);
        return 0;
    }
    win_read_console(buf_ptr, len, read_ptr)
}

/// `GetConsoleMode(hConsoleHandle, lpMode)`.
fn sys_win_getconsolemode(handle: u64, mode_ptr: u64) -> i64 {
    if mode_ptr == 0 || !user_ok(mode_ptr, 4) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let mode = scheduler::with_current_process(|p| match handle {
        0 => Some(p.win_console_in_mode()),
        1 | 2 => Some(p.win_console_out_mode()),
        _ => None,
    })
    .flatten();
    match mode {
        Some(m) => {
            store_u32(mode_ptr, m);
            1
        }
        None => {
            win_set_error(ERR_INVALID_HANDLE);
            0
        }
    }
}

/// `SetConsoleMode(hConsoleHandle, dwMode)`.
fn sys_win_setconsolemode(handle: u64, mode: u64) -> i64 {
    let ok = scheduler::with_current_process(|p| p.win_set_console_mode(handle, mode as u32))
        .unwrap_or(false);
    if ok {
        1
    } else {
        0
    }
}

/// `GetConsoleScreenBufferInfo(hConsoleOutput, lpConsoleScreenBufferInfo)`
/// for an 80x25 console window. The 22-byte layout is:
/// `dwSize(4) dwCursorPosition(4) wAttributes(2) srWindow(8)
/// dwMaximumWindowSize(4)`.
fn sys_win_getconsolebufferinfo(handle: u64, info_ptr: u64) -> i64 {
    if handle != 1 && handle != 2 {
        win_set_error(ERR_INVALID_HANDLE);
        return 0;
    }
    if info_ptr == 0 || !user_ok(info_ptr, 22) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let attr = scheduler::with_current_process(|p| p.win_text_attr()).unwrap_or(0x07);
    let mut info = [0u8; 22];
    info[0..2].copy_from_slice(&80i16.to_le_bytes());
    info[2..4].copy_from_slice(&25i16.to_le_bytes());
    // cursor at column 0, row 0
    info[8..10].copy_from_slice(&attr.to_le_bytes());
    // srWindow: left 0, top 0, right 79, bottom 24
    info[14..16].copy_from_slice(&79i16.to_le_bytes());
    info[16..18].copy_from_slice(&24i16.to_le_bytes());
    info[18..20].copy_from_slice(&80i16.to_le_bytes());
    info[20..22].copy_from_slice(&25i16.to_le_bytes());
    unsafe {
        core::ptr::copy_nonoverlapping(info.as_ptr(), info_ptr as *mut u8, 22);
    }
    1
}

/// `SetConsoleTextAttribute(hConsoleOutput, wAttributes)`: remember the
/// attribute and, on a live Terminal, emit the matching ANSI SGR sequence.
fn sys_win_setconsoletextattribute(handle: u64, attr: u64) -> i64 {
    if handle != 1 && handle != 2 {
        win_set_error(ERR_INVALID_HANDLE);
        return 0;
    }
    let attr = (attr as u16) & 0x00FF;
    let ok = scheduler::with_current_process(|p| {
        p.win_set_text_attr(attr);
        true
    })
    .unwrap_or(false);
    if !ok {
        return 0;
    }
    crate::win32::write_attr_sgr(attr);
    1
}

fn sys_win_getcommandline_a() -> i64 {
    crate::pe::CMDLINE_A as i64
}

fn sys_win_getcommandline_w() -> i64 {
    crate::pe::CMDLINE_W as i64
}

// --- environment, current directory, module name ---------------------

fn sys_win_getenv_a(name_ptr: u64, buf_ptr: u64, size: u64) -> i64 {
    let Some(name) = read_user_cstr(name_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    if size > u32::MAX as u64 {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let cap = size as usize;
    let Some(value) = scheduler::with_current_process(|p| p.win_env_get(name)).flatten() else {
        win_set_error(ERR_ENVVAR_NOT_FOUND);
        return 0;
    };
    let bytes = value.as_bytes();
    let needed = bytes.len() + 1;
    if cap == 0 || buf_ptr == 0 {
        return needed as i64;
    }
    let touch = cap.min(needed);
    if !user_ok(buf_ptr, touch as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    if cap < needed {
        let n = cap - 1;
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf_ptr as *mut u8, n);
            *(buf_ptr as *mut u8).add(n) = 0;
        }
        win_set_error(ERR_INSUFFICIENT_BUFFER);
        return needed as i64;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf_ptr as *mut u8, bytes.len());
        *(buf_ptr as *mut u8).add(bytes.len()) = 0;
    }
    bytes.len() as i64
}

fn sys_win_getenv_w(name_ptr: u64, buf_ptr: u64, size: u64) -> i64 {
    let Some(name) = read_user_wide(name_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    if size > u32::MAX as u64 {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let cap = size as usize;
    let Some(value) = scheduler::with_current_process(|p| p.win_env_get(&name)).flatten() else {
        win_set_error(ERR_ENVVAR_NOT_FOUND);
        return 0;
    };
    let units: Vec<u16> = value.encode_utf16().collect();
    let needed = units.len() + 1;
    if cap == 0 || buf_ptr == 0 {
        return needed as i64;
    }
    let touch = cap.min(needed);
    if !user_ok(buf_ptr, (touch * 2) as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    if cap < needed {
        let n = cap - 1;
        for (i, u) in units.iter().take(n).enumerate() {
            store_u16(buf_ptr.wrapping_add((i * 2) as u64), *u);
        }
        store_u16(buf_ptr.wrapping_add((n * 2) as u64), 0);
        win_set_error(ERR_INSUFFICIENT_BUFFER);
        return needed as i64;
    }
    for (i, u) in units.iter().enumerate() {
        store_u16(buf_ptr.wrapping_add((i * 2) as u64), *u);
    }
    store_u16(buf_ptr.wrapping_add((units.len() * 2) as u64), 0);
    units.len() as i64
}

fn valid_env_name(name: &str) -> bool {
    !name.is_empty() && !name.contains('=') && !name.contains('\0')
}

fn sys_win_setenv_a(name_ptr: u64, value_ptr: u64) -> i64 {
    let Some(name) = read_user_cstr(name_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    if !valid_env_name(name) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let value: Option<String> = if value_ptr == 0 {
        None
    } else {
        match read_user_cstr(value_ptr) {
            Some(v) => Some(String::from(v)),
            None => {
                win_set_error(ERR_INVALID_PARAMETER);
                return 0;
            }
        }
    };
    let _ = scheduler::with_current_process(|p| p.win_env_set(name, value.as_deref()));
    1
}

fn sys_win_setenv_w(name_ptr: u64, value_ptr: u64) -> i64 {
    let Some(name) = read_user_wide(name_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    if !valid_env_name(&name) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let value: Option<String> = if value_ptr == 0 {
        None
    } else {
        match read_user_wide(value_ptr) {
            Some(v) => Some(v),
            None => {
                win_set_error(ERR_INVALID_PARAMETER);
                return 0;
            }
        }
    };
    let _ = scheduler::with_current_process(|p| p.win_env_set(&name, value.as_deref()));
    1
}

fn current_process_cwd() -> Option<String> {
    scheduler::with_current_process(|p| String::from(p.win_cwd()))
}

fn sys_win_getcwd_a(size: u64, buf_ptr: u64) -> i64 {
    if size > u32::MAX as u64 {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let cap = size as usize;
    let Some(cwd) = current_process_cwd() else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    let bytes = cwd.as_bytes();
    let needed = bytes.len() + 1;
    if cap == 0 || buf_ptr == 0 {
        return needed as i64;
    }
    let touch = cap.min(needed);
    if !user_ok(buf_ptr, touch as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    if cap < needed {
        let n = cap - 1;
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf_ptr as *mut u8, n);
            *(buf_ptr as *mut u8).add(n) = 0;
        }
        win_set_error(ERR_INSUFFICIENT_BUFFER);
        return needed as i64;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf_ptr as *mut u8, bytes.len());
        *(buf_ptr as *mut u8).add(bytes.len()) = 0;
    }
    bytes.len() as i64
}

fn sys_win_getcwd_w(size: u64, buf_ptr: u64) -> i64 {
    if size > u32::MAX as u64 {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let cap = size as usize;
    let Some(cwd) = current_process_cwd() else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    let units: Vec<u16> = cwd.encode_utf16().collect();
    let needed = units.len() + 1;
    if cap == 0 || buf_ptr == 0 {
        return needed as i64;
    }
    let touch = cap.min(needed);
    if !user_ok(buf_ptr, (touch * 2) as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    if cap < needed {
        let n = cap - 1;
        for (i, u) in units.iter().take(n).enumerate() {
            store_u16(buf_ptr.wrapping_add((i * 2) as u64), *u);
        }
        store_u16(buf_ptr.wrapping_add((n * 2) as u64), 0);
        win_set_error(ERR_INSUFFICIENT_BUFFER);
        return needed as i64;
    }
    for (i, u) in units.iter().enumerate() {
        store_u16(buf_ptr.wrapping_add((i * 2) as u64), *u);
    }
    store_u16(buf_ptr.wrapping_add((units.len() * 2) as u64), 0);
    units.len() as i64
}

fn sys_win_setcwd_a(path_ptr: u64) -> i64 {
    let Some(path) = read_user_cstr(path_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    let ok = scheduler::with_current_process(|p| p.win_set_cwd(path)).unwrap_or(false);
    if ok {
        1
    } else {
        0
    }
}

fn sys_win_setcwd_w(path_ptr: u64) -> i64 {
    let Some(path) = read_user_wide(path_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    let ok = scheduler::with_current_process(|p| p.win_set_cwd(&path)).unwrap_or(false);
    if ok {
        1
    } else {
        0
    }
}

fn sys_win_getmodulefilename_a(_module: u64, buf_ptr: u64, size: u64) -> i64 {
    if size > u32::MAX as u64 {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let cap = size as usize;
    let Some(module) = scheduler::with_current_process(|p| String::from(p.win_module())) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    let bytes = module.as_bytes();
    if cap == 0 || buf_ptr == 0 {
        win_set_error(ERR_INSUFFICIENT_BUFFER);
        return 0;
    }
    let touch = cap.min(bytes.len() + 1);
    if !user_ok(buf_ptr, touch as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    if cap <= bytes.len() {
        // Truncated to nSize - 1 characters plus NUL.
        let n = cap - 1;
        unsafe {
            core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf_ptr as *mut u8, n);
            *(buf_ptr as *mut u8).add(n) = 0;
        }
        win_set_error(ERR_INSUFFICIENT_BUFFER);
        return cap as i64;
    }
    unsafe {
        core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf_ptr as *mut u8, bytes.len());
        *(buf_ptr as *mut u8).add(bytes.len()) = 0;
    }
    bytes.len() as i64
}

/// `GetStartupInfoA/W`: zero the 104-byte `STARTUPINFO` and set `cb`.
fn sys_win_getstartupinfo(info_ptr: u64) -> i64 {
    if info_ptr == 0 || !user_ok(info_ptr, 104) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let mut info = [0u8; 104];
    info[0..4].copy_from_slice(&104u32.to_le_bytes());
    unsafe {
        core::ptr::copy_nonoverlapping(info.as_ptr(), info_ptr as *mut u8, 104);
    }
    0
}

fn sys_win_current_id() -> i64 {
    scheduler::current_pid().unwrap_or(0) as i64
}

// --- files, directories and find handles -----------------------------

fn create_file_common(raw: &str, access: u64, disposition: u64) -> i64 {
    if access > u32::MAX as u64 || disposition > u32::MAX as u64 {
        win_set_error(ERR_INVALID_PARAMETER);
        return -1;
    }
    let handle = scheduler::with_current_process(|p| {
        p.win_create_file(raw, access as u32, disposition as u32)
    });
    match handle {
        Some(h) => h as i64,
        None => {
            win_set_error(ERR_INVALID_PARAMETER);
            -1
        }
    }
}

fn sys_win_createfile_a(
    name_ptr: u64,
    access: u64,
    _share: u64,
    _security: u64,
    disposition: u64,
    _flags: u64,
) -> i64 {
    let Some(raw) = read_user_cstr(name_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return -1;
    };
    create_file_common(raw, access, disposition)
}

fn sys_win_createfile_w(
    name_ptr: u64,
    access: u64,
    _share: u64,
    _security: u64,
    disposition: u64,
    _flags: u64,
) -> i64 {
    let Some(raw) = read_user_wide(name_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return -1;
    };
    create_file_common(&raw, access, disposition)
}

/// `SetFilePointer(hFile, lDistanceToMove, lpDistanceToMoveHigh,
/// dwMoveMethod)`.
fn sys_win_setfilepointer(handle: u64, dist_low: u64, dist_high_ptr: u64, method: u64) -> i64 {
    if method > u32::MAX as u64 {
        win_set_error(ERR_INVALID_PARAMETER);
        return -1;
    }
    let offset: i64 = if dist_high_ptr != 0 {
        if !user_ok(dist_high_ptr, 4) {
            win_set_error(ERR_INVALID_PARAMETER);
            return -1;
        }
        let high = unsafe { core::ptr::read_unaligned(dist_high_ptr as *const u32) } as i64;
        (high << 32) | ((dist_low as u32) as i64)
    } else {
        // Without the high word the distance is a signed 32-bit LONG.
        ((dist_low as u32) as i32) as i64
    };
    let result = scheduler::with_current_process(|p| {
        p.win_file_seek(handle, offset, method as u32)
    });
    match result {
        Some(Some(pos)) => {
            if dist_high_ptr != 0 {
                store_u32(dist_high_ptr, (pos >> 32) as u32);
            }
            ((pos as u32) as i64) & 0xFFFF_FFFF
        }
        Some(None) => -1,
        None => {
            win_set_error(ERR_INVALID_PARAMETER);
            -1
        }
    }
}

/// `GetFileSize(hFile, lpFileSizeHigh)`.
fn sys_win_getfilesize(handle: u64, high_ptr: u64) -> i64 {
    if high_ptr != 0 && !user_ok(high_ptr, 4) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0xFFFF_FFFF;
    }
    let result = scheduler::with_current_process(|p| p.win_file_size(handle));
    match result {
        Some(Some(size)) => {
            if high_ptr != 0 {
                store_u32(high_ptr, (size >> 32) as u32);
            }
            (size as u32) as i64
        }
        _ => 0xFFFF_FFFF,
    }
}

fn sys_win_closehandle(handle: u64) -> i64 {
    let ok = scheduler::with_current_process(|p| p.win_close_handle(handle)).unwrap_or(false);
    if ok {
        1
    } else {
        0
    }
}

fn sys_win_getfileattributes_a(path_ptr: u64) -> i64 {
    let Some(path) = read_user_cstr(path_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0xFFFF_FFFF;
    };
    let result = scheduler::with_current_process(|p| p.win_file_attributes(path));
    match result {
        Some(Some(attrs)) => attrs as i64,
        _ => 0xFFFF_FFFF,
    }
}

fn sys_win_deletefile_a(path_ptr: u64) -> i64 {
    let Some(path) = read_user_cstr(path_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    let ok = scheduler::with_current_process(|p| p.win_delete_file(path)).unwrap_or(false);
    if ok {
        1
    } else {
        0
    }
}

fn sys_win_createdirectory_a(path_ptr: u64, _security: u64) -> i64 {
    let Some(path) = read_user_cstr(path_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    };
    let ok = scheduler::with_current_process(|p| p.win_create_directory(path)).unwrap_or(false);
    if ok {
        1
    } else {
        0
    }
}

const WIN32_FIND_DATAA_SIZE: usize = 320;

/// Convert a wall-clock date to a Windows FILETIME (100 ns ticks since
/// 1601-01-01 UTC).
fn datetime_to_filetime(dt: &crate::rtc::DateTime) -> u64 {
    let y = dt.year as i64;
    let m = dt.month as i64;
    let d = dt.day as i64;
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = if y2 >= 0 { y2 } else { y2 - 399 } / 400;
    let yoe = y2 - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days_since_1970 = era * 146_097 + doe - 719_468;
    let days_since_1601 = days_since_1970 + 134_774;
    if days_since_1601 < 0 {
        return 0;
    }
    let secs = days_since_1601 as u64 * 86_400
        + dt.hour as u64 * 3_600
        + dt.minute as u64 * 60
        + dt.second as u64;
    secs * 10_000_000
}

/// Fill a 320-byte `WIN32_FIND_DATAA` from a directory entry.
fn fill_win32_find_data_a(ptr: u64, e: &vfs::DirEntry) -> bool {
    if ptr == 0 || !user_ok(ptr, WIN32_FIND_DATAA_SIZE as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return false;
    }
    let mut data = [0u8; WIN32_FIND_DATAA_SIZE];
    let attrs: u32 = if e.is_dir {
        0x10 | (e.attrs & (vfs::ATTR_READONLY | vfs::ATTR_HIDDEN | vfs::ATTR_SYSTEM)) as u32
    } else {
        let a = (e.attrs
            & (vfs::ATTR_READONLY | vfs::ATTR_HIDDEN | vfs::ATTR_SYSTEM | vfs::ATTR_ARCHIVE))
            as u32;
        if a == 0 {
            0x80
        } else {
            a
        }
    };
    data[0..4].copy_from_slice(&attrs.to_le_bytes());
    let ft = datetime_to_filetime(&e.modified);
    data[4..12].copy_from_slice(&ft.to_le_bytes());
    data[12..20].copy_from_slice(&ft.to_le_bytes());
    data[20..28].copy_from_slice(&ft.to_le_bytes());
    let size = e.size as u64;
    data[28..32].copy_from_slice(&((size >> 32) as u32).to_le_bytes());
    data[32..36].copy_from_slice(&(size as u32).to_le_bytes());
    let name = e.name.as_bytes();
    let n = name.len().min(259);
    data[44..44 + n].copy_from_slice(&name[..n]);
    unsafe {
        core::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, WIN32_FIND_DATAA_SIZE);
    }
    true
}

fn sys_win_findfirstfile_a(pattern_ptr: u64, data_ptr: u64) -> i64 {
    let Some(pattern) = read_user_cstr(pattern_ptr) else {
        win_set_error(ERR_INVALID_PARAMETER);
        return -1;
    };
    if data_ptr == 0 || !user_ok(data_ptr, WIN32_FIND_DATAA_SIZE as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return -1;
    }
    let result = scheduler::with_current_process(|p| p.win_find_first(pattern));
    match result {
        Some(Ok((handle, entry))) => {
            if fill_win32_find_data_a(data_ptr, &entry) {
                handle as i64
            } else {
                let _ = scheduler::with_current_process(|p| p.win_find_close(handle));
                -1
            }
        }
        _ => -1,
    }
}

fn sys_win_findnextfile_a(handle: u64, data_ptr: u64) -> i64 {
    if data_ptr == 0 || !user_ok(data_ptr, WIN32_FIND_DATAA_SIZE as u64) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let result = scheduler::with_current_process(|p| p.win_find_next(handle));
    match result {
        Some(Ok(Some(entry))) => {
            if fill_win32_find_data_a(data_ptr, &entry) {
                1
            } else {
                0
            }
        }
        _ => 0,
    }
}

fn sys_win_findclose(handle: u64) -> i64 {
    let ok = scheduler::with_current_process(|p| p.win_find_close(handle)).unwrap_or(false);
    if ok {
        1
    } else {
        0
    }
}

// --- errors, clock, sleep --------------------------------------------

fn sys_win_getlasterror() -> i64 {
    scheduler::with_current_process(|p| p.win_last_error() as i64).unwrap_or(0)
}

fn sys_win_setlasterror(code: u64) -> i64 {
    let _ = scheduler::with_current_process(|p| p.win_set_last_error(code as u32));
    0
}

fn sys_win_gettickcount() -> i64 {
    (crate::pit::uptime_ms() as u32) as i64
}

fn sys_win_gettickcount64() -> i64 {
    crate::pit::uptime_ms() as i64
}

fn sys_win_queryperformancecounter(ptr: u64) -> i64 {
    if ptr == 0 || !user_ok(ptr, 8) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let tsc = unsafe { core::arch::x86_64::_rdtsc() };
    store_u64(ptr, tsc);
    1
}

/// `Sleep(dwMilliseconds)`: interruptible busy-halt until the PIT uptime
/// has advanced. Ctrl+C can retire the process while it waits.
fn sys_win_sleep(ms: u64) -> i64 {
    let millis = (ms as u32) as u64;
    if millis == 0 {
        return 0;
    }
    let target = crate::pit::uptime_ms().saturating_add(millis);
    while crate::pit::uptime_ms() < target {
        crate::cpu::enable_interrupts();
        crate::cpu::hlt();
    }
    0
}

/// `GetSystemTime` / `GetLocalTime`: write a 16-byte `SYSTEMTIME`
/// (year, month, day-of-week, day, hour, minute, second, milliseconds).
fn sys_win_getsystemtime(ptr: u64) -> i64 {
    if ptr == 0 || !user_ok(ptr, 16) {
        win_set_error(ERR_INVALID_PARAMETER);
        return 0;
    }
    let dt = crate::rtc::now();
    let mut st = [0u8; 16];
    st[0..2].copy_from_slice(&dt.year.to_le_bytes());
    st[2..4].copy_from_slice(&(dt.month as u16).to_le_bytes());
    st[4..6].copy_from_slice(&(dt.weekday() as u16).to_le_bytes());
    st[6..8].copy_from_slice(&(dt.day as u16).to_le_bytes());
    st[8..10].copy_from_slice(&(dt.hour as u16).to_le_bytes());
    st[10..12].copy_from_slice(&(dt.minute as u16).to_le_bytes());
    st[12..14].copy_from_slice(&(dt.second as u16).to_le_bytes());
    unsafe {
        core::ptr::copy_nonoverlapping(st.as_ptr(), ptr as *mut u8, 16);
    }
    0
}

// --- small user-memory helpers ---------------------------------------

const ERR_INVALID_HANDLE: u32 = 6;
const ERR_INVALID_PARAMETER: u32 = 87;
const ERR_INSUFFICIENT_BUFFER: u32 = 122;
const ERR_ENVVAR_NOT_FOUND: u32 = 203;
const WIN_MAX_STRING: usize = 4096;

fn win_set_error(code: u32) {
    let _ = scheduler::with_current_process(|p| p.win_set_last_error(code));
}

fn user_ok(ptr: u64, len: u64) -> bool {
    security::verify_user_buffer(ptr, len).is_ok()
}

fn store_u32(ptr: u64, v: u32) {
    unsafe {
        core::ptr::write_unaligned(ptr as *mut u32, v);
    }
}

fn store_u64(ptr: u64, v: u64) {
    unsafe {
        core::ptr::write_unaligned(ptr as *mut u64, v);
    }
}

fn store_u16(ptr: u64, v: u16) {
    unsafe {
        core::ptr::write_unaligned(ptr as *mut u16, v);
    }
}

/// Bounded NUL-terminated ANSI/UTF-8 string read from user memory.
fn read_user_cstr(ptr: u64) -> Option<&'static str> {
    if ptr == 0 {
        return None;
    }
    let mut len = 0usize;
    loop {
        if len >= WIN_MAX_STRING {
            return None;
        }
        if security::verify_user_buffer(ptr.wrapping_add(len as u64), 1).is_err() {
            return None;
        }
        let b = unsafe { *(ptr as *const u8).add(len) };
        if b == 0 {
            break;
        }
        len += 1;
    }
    let bytes = unsafe { slice::from_raw_parts(ptr as *const u8, len) };
    core::str::from_utf8(bytes).ok()
}

/// Bounded NUL-terminated UTF-16LE string read from user memory.
fn read_user_wide(ptr: u64) -> Option<String> {
    if ptr == 0 {
        return None;
    }
    let mut units: Vec<u16> = Vec::new();
    loop {
        if units.len() >= WIN_MAX_STRING {
            return None;
        }
        let off = (units.len() * 2) as u64;
        if security::verify_user_buffer(ptr.wrapping_add(off), 2).is_err() {
            return None;
        }
        let u = unsafe { core::ptr::read_unaligned(ptr.wrapping_add(off) as *const u16) };
        if u == 0 {
            break;
        }
        units.push(u);
    }
    String::from_utf16(&units).ok()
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
