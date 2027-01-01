//! System call dispatch — numbers and shared error codes live in the
//! `zeybros-abi` crate (`zeybros/abi/src/syscall.rs`).

use crate::handle::Handle;
use crate::memory::{MapError, PAGE_SIZE};
use crate::process::{HandleKind, Process, WaitProbe};
use crate::task::{TaskKind, WaitReason};
use crate::{
    channel, display, input, ipc, keyboard, print, println, scheduler, security, serial, vfs,
};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::slice;
use core::mem::size_of;
use zeybros_abi::types::{
    ChannelPair, ClockInfo, DamageRect, DisplayInfo, InputEvent, StatInfo, StdioHandles,
    FILE_KIND_DIR, FILE_KIND_FILE,
};

pub use zeybros_abi::syscall::*;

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
        SYS_OPEN_FLAGS => sys_open_flags(a1, a2),
        SYS_STAT => sys_stat(a1, a2),
        SYS_READDIR => sys_readdir(a1, a2, a3, a4),
        SYS_MKDIR => sys_mkdir(a1),
        SYS_UNLINK => sys_unlink(a1),
        SYS_RMDIR => sys_rmdir(a1),
        SYS_RENAME => sys_rename(a1, a2),
        SYS_CLOSE => sys_close(a1),
        SYS_MMAP => sys_mmap(a1, a2, a3, a4, a5, a6),
        SYS_MPROTECT => sys_mprotect(a1, a2, a3),
        SYS_MUNMAP => sys_munmap(a1, a2),
        SYS_IPC_SEND => sys_ipc_send(a1, a2),
        SYS_IPC_RECV => sys_ipc_recv(a1, a2),
        SYS_GETPID => sys_getpid(),
        SYS_SPAWN => sys_spawn(a1, a2, a3, a4, a5),
        SYS_EXIT => sys_exit(a1),
        SYS_WAIT => sys_wait(a1, a2),
        SYS_KILL => sys_kill(a1, a2),
        SYS_CHANNEL_CREATE => sys_channel_create(a1),
        SYS_CHANNEL_SEND => sys_channel_send(a1, a2, a3, a4),
        SYS_CHANNEL_RECV => sys_channel_recv(a1, a2, a3, a4),
        SYS_DISPLAY_INFO => sys_display_info(a1),
        SYS_DISPLAY_MAP => sys_display_map(a1),
        SYS_DISPLAY_PRESENT => sys_display_present(a1, a2, a3),
        SYS_INPUT_READ => sys_input_read(a1, a2, a3),
        SYS_CLOCK => sys_clock(a1),
        SYS_SLEEP => sys_sleep(a1),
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

const MAX_IO_CHUNK: usize = CHANNEL_CAPACITY as usize;
const MAX_NATIVE_PATH: usize = 1024;
const MAX_NATIVE_ARG: usize = 4096;

/// Copy a bounded NUL-terminated UTF-8 string out of user memory, checking
/// every byte with the page-table-backed user pointer validator.
fn copy_user_string(ptr: u64, max: usize) -> Result<String, i64> {
    if ptr == 0 {
        return Err(-EFAULT);
    }
    let mut bytes = Vec::new();
    loop {
        if bytes.len() >= max {
            return Err(-ENAMETOOLONG);
        }
        let addr = ptr.checked_add(bytes.len() as u64).ok_or(-EFAULT)?;
        if !user_ok(addr, 1) {
            return Err(-EFAULT);
        }
        let b = unsafe { *(addr as *const u8) };
        if b == 0 {
            break;
        }
        bytes.push(b);
    }
    String::from_utf8(bytes).map_err(|_| -EINVAL)
}

/// Read a NULL-terminated user array of string pointers.
fn copy_user_string_array(ptr: u64, max_entries: usize) -> Result<Vec<String>, i64> {
    let mut out = Vec::new();
    if ptr == 0 {
        return Ok(out);
    }
    for i in 0..max_entries {
        let slot = ptr
            .checked_add((i * 8) as u64)
            .ok_or(-EFAULT)?;
        if !user_ok(slot, 8) {
            return Err(-EFAULT);
        }
        let str_ptr = unsafe { core::ptr::read_unaligned(slot as *const u64) };
        if str_ptr == 0 {
            return Ok(out);
        }
        out.push(copy_user_string(str_ptr, MAX_NATIVE_ARG)?);
    }
    Err(-EINVAL)
}

fn map_mem_errno(e: MapError) -> i64 {
    match e {
        MapError::OutOfFrames | MapError::NotMapped => -ENOMEM,
        MapError::AlreadyMapped | MapError::InvalidAddress => -EINVAL,
        MapError::ParentIsHugePage | MapError::KernelReserved => -EPERM,
    }
}

fn write_user_bytes(ptr: u64, src: &[u8]) {
    if !src.is_empty() {
        unsafe {
            core::ptr::copy_nonoverlapping(src.as_ptr(), ptr as *mut u8, src.len());
        }
    }
}

fn current_handle_kind(fd: u64) -> Result<HandleKind, i64> {
    match scheduler::with_current_process(|p| p.handle_kind(fd)) {
        Some(Some(kind)) => Ok(kind),
        _ => Err(-EBADF),
    }
}

fn channel_send_ep(ep: crate::channel::ChannelEndpoint, data: &[u8], nonblock: bool) -> i64 {
    loop {
        match channel::try_send(ep, data) {
            channel::SendOutcome::Wrote(n) => return n as i64,
            channel::SendOutcome::Closed => return -EPIPE,
            channel::SendOutcome::WouldBlock => {
                if nonblock {
                    return -EAGAIN;
                }
                scheduler::block_current(WaitReason::Channel);
            }
        }
    }
}

fn channel_recv_ep(ep: crate::channel::ChannelEndpoint, buf: &mut [u8], nonblock: bool) -> i64 {
    loop {
        match channel::try_recv(ep, buf) {
            channel::RecvOutcome::Read(n) => return n as i64,
            channel::RecvOutcome::Eof => return 0,
            channel::RecvOutcome::WouldBlock => {
                if nonblock {
                    return -EAGAIN;
                }
                scheduler::block_current(WaitReason::Channel);
            }
        }
    }
}

fn sys_write(fd: u64, buf_ptr: u64, len: u64) -> i64 {
    let kind = match current_handle_kind(fd) {
        Ok(k) => k,
        Err(e) => return e,
    };
    if len == 0 {
        return 0;
    }
    match kind {
        HandleKind::Serial => {
            if !user_ok(buf_ptr, len) {
                return -EFAULT;
            }
            let buf = unsafe { slice::from_raw_parts(buf_ptr as *const u8, len as usize) };
            for &b in buf {
                serial::write_byte(b);
            }
            len as i64
        }
        HandleKind::Vga => {
            if !user_ok(buf_ptr, len) {
                return -EFAULT;
            }
            let buf = unsafe { slice::from_raw_parts(buf_ptr as *const u8, len as usize) };
            for &b in buf {
                print!("{}", b as char);
            }
            len as i64
        }
        HandleKind::Channel(ep) => {
            let n = (len as usize).min(MAX_IO_CHUNK);
            if !user_ok(buf_ptr, n as u64) {
                return -EFAULT;
            }
            let data = unsafe { slice::from_raw_parts(buf_ptr as *const u8, n) }.to_vec();
            channel_send_ep(ep, &data, false)
        }
        HandleKind::File => {
            let n = (len as usize).min(MAX_IO_CHUNK);
            if !user_ok(buf_ptr, n as u64) {
                return -EFAULT;
            }
            let data = unsafe { slice::from_raw_parts(buf_ptr as *const u8, n) };
            match scheduler::with_current_process(|p| p.write_file_handle(fd, data)) {
                Some(Ok(written)) => written as i64,
                Some(Err(e)) => e,
                None => -EBADF,
            }
        }
        HandleKind::Stdin | HandleKind::Other => -EBADF,
    }
}

fn sys_read(fd: u64, buf_ptr: u64, len: u64) -> i64 {
    let kind = match current_handle_kind(fd) {
        Ok(k) => k,
        Err(e) => return e,
    };
    if len == 0 {
        return 0;
    }
    match kind {
        HandleKind::Stdin => {
            if !user_ok(buf_ptr, 1) {
                return -EFAULT;
            }
            match keyboard::pop_char() {
                Some(ch) => {
                    unsafe {
                        *(buf_ptr as *mut u8) = ch;
                    }
                    1
                }
                None => 0,
            }
        }
        HandleKind::File => {
            let n = (len as usize).min(MAX_IO_CHUNK);
            if !user_ok(buf_ptr, n as u64) {
                return -EFAULT;
            }
            let mut tmp = vec![0u8; n];
            let result = scheduler::with_current_process(|p| p.read_file_handle(fd, &mut tmp));
            match result {
                Some(Ok(got)) => {
                    write_user_bytes(buf_ptr, &tmp[..got]);
                    got as i64
                }
                Some(Err(e)) => e,
                None => -EBADF,
            }
        }
        HandleKind::Channel(ep) => {
            let n = (len as usize).min(MAX_IO_CHUNK);
            if !user_ok(buf_ptr, n as u64) {
                return -EFAULT;
            }
            let mut tmp = vec![0u8; n];
            let got = channel_recv_ep(ep, &mut tmp, false);
            if got > 0 {
                write_user_bytes(buf_ptr, &tmp[..got as usize]);
            }
            got
        }
        HandleKind::Serial | HandleKind::Vga | HandleKind::Other => -EBADF,
    }
}

fn sys_open(path_ptr: u64) -> i64 {
    let raw = match copy_user_string(path_ptr, MAX_NATIVE_PATH) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let path = vfs::normalize_path(&raw);
    match scheduler::with_current_process(|p| p.open_file_handle(&path)) {
        Some(Ok(fd)) => fd as i64,
        Some(Err(e)) => e,
        None => -EBADF,
    }
}

/// `SYS_OPEN_FLAGS`: open or create a file with read/write access flags.
fn sys_open_flags(path_ptr: u64, flags: u64) -> i64 {
    let raw = match copy_user_string(path_ptr, MAX_NATIVE_PATH) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let path = vfs::normalize_path(&raw);
    match scheduler::with_current_process(|p| p.open_file_handle_flags(&path, flags)) {
        Some(Ok(fd)) => fd as i64,
        Some(Err(e)) => e,
        None => -EBADF,
    }
}

/// `SYS_STAT`: metadata and modification time for a path.
fn sys_stat(path_ptr: u64, info_ptr: u64) -> i64 {
    let raw = match copy_user_string(path_ptr, MAX_NATIVE_PATH) {
        Ok(p) => p,
        Err(e) => return e,
    };
    if !user_ok(info_ptr, size_of::<StatInfo>() as u64) {
        return -EFAULT;
    }
    let path = vfs::normalize_path(&raw);
    let Some(stat) = vfs::stat(&path) else {
        return -ENOENT;
    };
    let info = StatInfo {
        size: stat.size as u64,
        attrs: stat.attrs as u32,
        kind: if stat.is_dir {
            FILE_KIND_DIR
        } else {
            FILE_KIND_FILE
        },
        year: stat.modified.year,
        month: stat.modified.month,
        day: stat.modified.day,
        hour: stat.modified.hour,
        minute: stat.modified.minute,
        second: stat.modified.second,
        reserved: 0,
    };
    unsafe {
        core::ptr::write_unaligned(info_ptr as *mut StatInfo, info);
    }
    0
}

/// `SYS_READDIR`: copy the name of entry `index` in a directory into the
/// caller's buffer. Returns 0 past the last entry and `-ERANGE` when the
/// buffer cannot hold the whole name.
fn sys_readdir(path_ptr: u64, index: u64, buf_ptr: u64, buf_len: u64) -> i64 {
    let raw = match copy_user_string(path_ptr, MAX_NATIVE_PATH) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let path = vfs::normalize_path(&raw);
    let entries = match vfs::list_dir(&path) {
        Ok(e) => e,
        Err(e) => return crate::process::map_vfs_errno(e),
    };
    let Ok(i) = usize::try_from(index) else {
        return 0;
    };
    let Some(entry) = entries.get(i) else {
        return 0;
    };
    let name = entry.name.as_bytes();
    if name.len() as u64 > buf_len {
        return -ERANGE;
    }
    if !user_ok(buf_ptr, name.len() as u64) {
        return -EFAULT;
    }
    write_user_bytes(buf_ptr, name);
    name.len() as i64
}

/// `SYS_MKDIR`: create one directory level under an existing parent.
fn sys_mkdir(path_ptr: u64) -> i64 {
    let raw = match copy_user_string(path_ptr, MAX_NATIVE_PATH) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let path = vfs::normalize_path(&raw);
    match vfs::mkdir(&path) {
        Ok(()) => 0,
        Err(e) => crate::process::map_vfs_errno(e),
    }
}

/// `SYS_UNLINK`: remove a regular file. Directories need `SYS_RMDIR`.
fn sys_unlink(path_ptr: u64) -> i64 {
    let raw = match copy_user_string(path_ptr, MAX_NATIVE_PATH) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let path = vfs::normalize_path(&raw);
    match vfs::remove_file(&path) {
        Ok(()) => 0,
        Err(e) => crate::process::map_vfs_errno(e),
    }
}

/// `SYS_RMDIR`: remove a single empty directory. Use `SYS_UNLINK` for files.
fn sys_rmdir(path_ptr: u64) -> i64 {
    let raw = match copy_user_string(path_ptr, MAX_NATIVE_PATH) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let path = vfs::normalize_path(&raw);
    match vfs::remove_dir(&path, false) {
        Ok(()) => 0,
        Err(e) => crate::process::map_vfs_errno(e),
    }
}

/// `SYS_RENAME`: move or rename a file or directory without overwriting.
fn sys_rename(from_ptr: u64, to_ptr: u64) -> i64 {
    let from_raw = match copy_user_string(from_ptr, MAX_NATIVE_PATH) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let to_raw = match copy_user_string(to_ptr, MAX_NATIVE_PATH) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let from = vfs::normalize_path(&from_raw);
    let to = vfs::normalize_path(&to_raw);
    match vfs::rename(&from, &to) {
        Ok(()) => 0,
        Err(e) => crate::process::map_vfs_errno(e),
    }
}

fn sys_close(fd: u64) -> i64 {
    let handle = scheduler::with_current_process(|p| p.take_handle(fd));
    match handle {
        Some(Some(h)) => {
            // Released outside the scheduler lock: dropping a channel
            // handle wakes channel waiters, which takes that lock again.
            h.release();
            0
        }
        _ => -EBADF,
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

// ---------------------------------------------------------------------
// Zeybros native ABI: memory, processes, channels, display, input
// ---------------------------------------------------------------------

const MMAP_SEARCH_BASE: u64 = 0x0000_0002_0000_0000;
const MMAP_SEARCH_LIMIT: u64 = 0x0000_0F00_0000_0000;
const MAX_MMAP_BYTES: u64 = 128 * 1024 * 1024;
const MAX_MEMORY_OP_BYTES: u64 = 1024 * 1024 * 1024;
const MAX_DAMAGE_RECTS: u64 = 256;
const MAX_INPUT_EVENTS: u64 = 64;
const MAX_SPAWN_ARGS: usize = 128;

fn page_up(len: u64) -> Option<u64> {
    len.checked_add(PAGE_SIZE - 1)
        .map(|v| v & !(PAGE_SIZE - 1))
}

fn prot_from_bits(prot: u64) -> Result<(bool, bool, bool), i64> {
    if prot & !(PROT_READ | PROT_WRITE | PROT_EXEC) != 0 {
        return Err(-EINVAL);
    }
    let accessible = prot & (PROT_READ | PROT_WRITE | PROT_EXEC) != 0;
    Ok((accessible, prot & PROT_WRITE != 0, prot & PROT_EXEC != 0))
}

fn display_range() -> Option<(u64, u64)> {
    let info = display::info()?;
    let size = display::mapping_size(info);
    Some((display::BACKBUFFER_VA, display::BACKBUFFER_VA + size))
}

fn overlaps_display(base: u64, len: u64) -> bool {
    let Some((start, end)) = display_range() else {
        return false;
    };
    let Some(base_end) = base.checked_add(len) else {
        return true;
    };
    base < end && start < base_end
}

fn find_free_mmap_range(aspace: &crate::address_space::AddressSpace, len: u64) -> Option<u64> {
    let pages = len / PAGE_SIZE;
    let mut base = MMAP_SEARCH_BASE;
    let mut run_start = base;
    let mut run_pages = 0u64;
    let mut scanned = 0u64;
    while base.checked_add(PAGE_SIZE)? <= MMAP_SEARCH_LIMIT && scanned < 4_000_000 {
        if aspace.is_user_page_mapped(base) || overlaps_display(base, PAGE_SIZE) {
            run_pages = 0;
            base += PAGE_SIZE;
            run_start = base;
        } else {
            if run_pages == 0 {
                run_start = base;
            }
            run_pages += 1;
            if run_pages >= pages {
                return Some(run_start);
            }
            base += PAGE_SIZE;
        }
        scanned += 1;
    }
    None
}

fn sys_mmap(addr: u64, len: u64, prot: u64, flags: u64, _fd: u64, offset: u64) -> i64 {
    let allowed = MAP_SHARED | MAP_PRIVATE | MAP_FIXED | MAP_ANONYMOUS;
    if flags & !allowed != 0 {
        return -EINVAL;
    }
    let shared = flags & MAP_SHARED != 0;
    let private = flags & MAP_PRIVATE != 0;
    if shared == private {
        return -EINVAL;
    }
    // Stage 1 supports anonymous mappings only; file-backed mappings will
    // arrive with file descriptors as mmap backing objects.
    if flags & MAP_ANONYMOUS == 0 {
        return -ENODEV;
    }
    if offset != 0 {
        return -EINVAL;
    }
    let (accessible, writable, executable) = match prot_from_bits(prot) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if len == 0 {
        return -EINVAL;
    }
    let len = match page_up(len) {
        Some(v) if v > 0 && v <= MAX_MMAP_BYTES => v,
        _ => return -ENOMEM,
    };

    let result = scheduler::with_current_process(|p| -> Result<u64, i64> {
        let base = if flags & MAP_FIXED != 0 {
            if addr == 0 || addr & (PAGE_SIZE - 1) != 0 {
                return Err(-EINVAL);
            }
            let end = addr.checked_add(len).ok_or(-EINVAL)?;
            if end > 0x0000_8000_0000_0000 {
                return Err(-EINVAL);
            }
            if overlaps_display(addr, len) {
                return Err(-EBUSY);
            }
            let mut v = addr;
            while v < end {
                if p.address_space.is_user_page_mapped(v) {
                    return Err(-EEXIST);
                }
                v += PAGE_SIZE;
            }
            addr
        } else {
            let hint = addr & !(PAGE_SIZE - 1);
            let mut use_hint = false;
            if addr != 0
                && hint == addr
                && hint >= MMAP_SEARCH_BASE
                && hint < MMAP_SEARCH_LIMIT
                && !overlaps_display(hint, len)
            {
                if let Some(end) = hint.checked_add(len) {
                    if end <= MMAP_SEARCH_LIMIT {
                        let mut free = true;
                        let mut v = hint;
                        while v < end {
                            if p.address_space.is_user_page_mapped(v)
                                || overlaps_display(v, PAGE_SIZE)
                            {
                                free = false;
                                break;
                            }
                            v += PAGE_SIZE;
                        }
                        use_hint = free;
                    }
                }
            }
            if use_hint {
                hint
            } else {
                find_free_mmap_range(&p.address_space, len).ok_or(-ENOMEM)?
            }
        };

        let pages = len / PAGE_SIZE;
        let mut i = 0u64;
        while i < pages {
            let virt = base + i * PAGE_SIZE;
            if let Err(e) = p
                .address_space
                .alloc_user_page_prot(virt, accessible, writable, executable)
            {
                if i > 0 {
                    p.address_space.free_user_range(base, i * PAGE_SIZE);
                }
                return Err(map_mem_errno(e));
            }
            i += 1;
        }
        Ok(base)
    });

    match result {
        Some(Ok(base)) => base as i64,
        Some(Err(e)) => e,
        None => -ENOMEM,
    }
}

fn sys_mprotect(addr: u64, len: u64, prot: u64) -> i64 {
    let (accessible, writable, executable) = match prot_from_bits(prot) {
        Ok(v) => v,
        Err(e) => return e,
    };
    if len == 0 || addr == 0 || addr & (PAGE_SIZE - 1) != 0 {
        return -EINVAL;
    }
    let len = match page_up(len) {
        Some(v) if v > 0 && v <= MAX_MEMORY_OP_BYTES => v,
        _ => return -EINVAL,
    };
    let result = scheduler::with_current_process(|p| -> Result<(), i64> {
        let end = addr.checked_add(len).ok_or(-EINVAL)?;
        if end > 0x0000_8000_0000_0000 {
            return Err(-EINVAL);
        }
        if overlaps_display(addr, len) {
            return Err(-EBUSY);
        }
        let mut v = addr;
        while v < end {
            if !p.address_space.is_user_page_mapped(v) {
                return Err(-ENOMEM);
            }
            v += PAGE_SIZE;
        }
        let mut v = addr;
        while v < end {
            p.address_space
                .set_user_page_prot(v, accessible, writable, executable)
                .map_err(map_mem_errno)?;
            v += PAGE_SIZE;
        }
        Ok(())
    });
    match result {
        Some(Ok(())) => 0,
        Some(Err(e)) => e,
        None => -ENOMEM,
    }
}

fn sys_munmap(addr: u64, len: u64) -> i64 {
    if len == 0 || addr == 0 || addr & (PAGE_SIZE - 1) != 0 {
        return -EINVAL;
    }
    let len = match page_up(len) {
        Some(v) if v > 0 && v <= MAX_MEMORY_OP_BYTES => v,
        _ => return -EINVAL,
    };
    let result = scheduler::with_current_process(|p| -> Result<(), i64> {
        let end = addr.checked_add(len).ok_or(-EINVAL)?;
        if end > 0x0000_8000_0000_0000 {
            return Err(-EINVAL);
        }
        if overlaps_display(addr, len) {
            return Err(-EBUSY);
        }
        let mut v = addr;
        while v < end {
            p.address_space.free_user_page(v);
            v += PAGE_SIZE;
        }
        Ok(())
    });
    match result {
        Some(Ok(())) => 0,
        Some(Err(e)) => e,
        None => -ENOMEM,
    }
}

fn sys_spawn(path_ptr: u64, argv_ptr: u64, envp_ptr: u64, stdio_ptr: u64, flags: u64) -> i64 {
    if flags != SPAWN_FLAGS_NONE {
        return -EINVAL;
    }
    let raw = match copy_user_string(path_ptr, MAX_NATIVE_PATH) {
        Ok(p) => p,
        Err(e) => return e,
    };
    let path = vfs::normalize_path(&raw);
    let argv = match copy_user_string_array(argv_ptr, MAX_SPAWN_ARGS) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let envp = match copy_user_string_array(envp_ptr, MAX_SPAWN_ARGS) {
        Ok(v) => v,
        Err(e) => return e,
    };
    let stat = match vfs::stat(&path) {
        Some(s) => s,
        None => return -ENOENT,
    };
    if stat.is_dir {
        return -EISDIR;
    }
    let image = match vfs::read_file(&path) {
        Some(d) => d,
        None => return -ENOENT,
    };

    let stdio = if stdio_ptr != 0 {
        if !user_ok(stdio_ptr, size_of::<StdioHandles>() as u64) {
            return -EFAULT;
        }
        let sh = unsafe { core::ptr::read_unaligned(stdio_ptr as *const StdioHandles) };
        let fds = [sh.stdin, sh.stdout, sh.stderr];
        let duped = scheduler::with_current_process(|p| {
            if fds.iter().any(|fd| p.handle_kind(*fd).is_none()) {
                return None;
            }
            let stdin = p.dup_handle(fds[0])?;
            let stdout = p.dup_handle(fds[1])?;
            let stderr = p.dup_handle(fds[2])?;
            Some([stdin, stdout, stderr])
        });
        match duped {
            Some(Some(hs)) => Some(hs),
            _ => return -EBADF,
        }
    } else {
        None
    };

    let parent_pid = match scheduler::current_pid() {
        Some(pid) => pid,
        None => {
            if let Some(hs) = stdio {
                for h in hs {
                    h.release();
                }
            }
            return -ESRCH;
        }
    };
    let name: &'static str = alloc::boxed::Box::leak(path.clone().into_boxed_str());
    // Keep the child from running (and exiting) between spawning and the
    // parent registering it in its child table.
    let result = crate::cpu::without_interrupts(|| -> Result<u64, i64> {
        let pid = Process::spawn_native(name, &image, &argv, &envp, parent_pid, stdio)?;
        scheduler::with_current_process(|p| p.add_child(pid));
        Ok(pid)
    });
    match result {
        Ok(pid) => pid as i64,
        Err(e) => e,
    }
}

fn sys_wait(pid_bits: u64, status_ptr: u64) -> i64 {
    if status_ptr != 0 && !user_ok(status_ptr, 4) {
        return -EFAULT;
    }
    let pid = pid_bits as i64;
    loop {
        match scheduler::with_current_process(|p| p.try_wait_child(pid)) {
            Some(WaitProbe::Reaped(child, status)) => {
                if status_ptr != 0 {
                    store_u32(status_ptr, status as i32 as u32);
                }
                return child as i64;
            }
            Some(WaitProbe::StillRunning) => {
                scheduler::block_current(WaitReason::Child);
            }
            Some(WaitProbe::NoChild) | None => return -ECHILD,
        }
    }
}

fn sys_kill(pid: u64, sig: u64) -> i64 {
    if sig != SIGKILL && sig != SIGTERM {
        return -EINVAL;
    }
    if pid == 0 {
        return -ESRCH;
    }
    if scheduler::current_pid() == Some(pid) {
        if scheduler::current_process_kind() == Some(TaskKind::User) {
            scheduler::exit_current_user_with_status(128 + sig as i64);
        }
        return -EPERM;
    }
    if scheduler::kill_user_process_with_signal(pid, sig) {
        0
    } else {
        -ESRCH
    }
}

fn sys_channel_create(pair_ptr: u64) -> i64 {
    if !user_ok(pair_ptr, size_of::<ChannelPair>() as u64) {
        return -EFAULT;
    }
    let (a, b) = channel::create();
    let handles = scheduler::with_current_process(|p| {
        (
            p.alloc_handle(Handle::Channel(a)),
            p.alloc_handle(Handle::Channel(b)),
        )
    });
    match handles {
        Some((fa, fb)) => {
            let pair = ChannelPair { a: fa, b: fb };
            unsafe {
                core::ptr::write_unaligned(pair_ptr as *mut ChannelPair, pair);
            }
            0
        }
        None => {
            channel::endpoint_unref(a);
            channel::endpoint_unref(b);
            -EPERM
        }
    }
}

fn channel_handle(fd: u64) -> Result<crate::channel::ChannelEndpoint, i64> {
    match scheduler::with_current_process(|p| p.channel_endpoint(fd)) {
        Some(Some(ep)) => Ok(ep),
        _ => Err(-EBADF),
    }
}

fn sys_channel_send(fd: u64, buf_ptr: u64, len: u64, flags: u64) -> i64 {
    if flags & !CALL_NONBLOCK != 0 {
        return -EINVAL;
    }
    let ep = match channel_handle(fd) {
        Ok(ep) => ep,
        Err(e) => return e,
    };
    if len == 0 {
        return 0;
    }
    let n = (len as usize).min(MAX_IO_CHUNK);
    if !user_ok(buf_ptr, n as u64) {
        return -EFAULT;
    }
    let data = unsafe { slice::from_raw_parts(buf_ptr as *const u8, n) }.to_vec();
    channel_send_ep(ep, &data, flags & CALL_NONBLOCK != 0)
}

fn sys_channel_recv(fd: u64, buf_ptr: u64, len: u64, flags: u64) -> i64 {
    if flags & !CALL_NONBLOCK != 0 {
        return -EINVAL;
    }
    let ep = match channel_handle(fd) {
        Ok(ep) => ep,
        Err(e) => return e,
    };
    if len == 0 {
        return 0;
    }
    let n = (len as usize).min(MAX_IO_CHUNK);
    if !user_ok(buf_ptr, n as u64) {
        return -EFAULT;
    }
    let mut tmp = vec![0u8; n];
    let got = channel_recv_ep(ep, &mut tmp, flags & CALL_NONBLOCK != 0);
    if got > 0 {
        write_user_bytes(buf_ptr, &tmp[..got as usize]);
    }
    got
}

fn sys_display_info(info_ptr: u64) -> i64 {
    if !user_ok(info_ptr, size_of::<DisplayInfo>() as u64) {
        return -EFAULT;
    }
    let Some(info) = display::info() else {
        return -ENODEV;
    };
    unsafe {
        core::ptr::write_unaligned(info_ptr as *mut DisplayInfo, info);
    }
    0
}

fn sys_display_map(flags: u64) -> i64 {
    if flags != 0 {
        return -EINVAL;
    }
    if display::info().is_none() {
        return -ENODEV;
    }
    let result = scheduler::with_current_process(|p| -> Result<u64, i64> {
        if let Some(base) = p.display_base {
            return Ok(base);
        }
        let base = display::map_backbuffer(&mut p.address_space).map_err(map_mem_errno)?;
        p.display_base = Some(base);
        Ok(base)
    });
    match result {
        Some(Ok(base)) => base as i64,
        Some(Err(e)) => e,
        None => -ENOMEM,
    }
}

fn sys_display_present(rects_ptr: u64, count: u64, flags: u64) -> i64 {
    if flags != 0 {
        return -EINVAL;
    }
    if count > MAX_DAMAGE_RECTS {
        return -EINVAL;
    }
    let mapped = scheduler::with_current_process(|p| p.display_base.is_some());
    if mapped != Some(true) {
        return -EACCES;
    }
    let mut rects = Vec::new();
    if count > 0 {
        let bytes = count
            .checked_mul(size_of::<DamageRect>() as u64)
            .unwrap_or(u64::MAX);
        if !user_ok(rects_ptr, bytes) {
            return -EFAULT;
        }
        for i in 0..count as usize {
            let r = unsafe {
                core::ptr::read_unaligned(
                    (rects_ptr as *const DamageRect).add(i),
                )
            };
            rects.push(r);
        }
    }
    match display::present(&rects) {
        Ok(()) => 0,
        Err(e) => e,
    }
}

fn sys_input_read(events_ptr: u64, max_events: u64, flags: u64) -> i64 {
    if flags & !CALL_NONBLOCK != 0 {
        return -EINVAL;
    }
    if max_events == 0 {
        return 0;
    }
    let max = (max_events.min(MAX_INPUT_EVENTS)) as usize;
    let bytes = max
        .checked_mul(size_of::<InputEvent>())
        .unwrap_or(usize::MAX);
    if !user_ok(events_ptr, bytes as u64) {
        return -EFAULT;
    }
    let nonblock = flags & CALL_NONBLOCK != 0;
    let mut events: Vec<InputEvent> = Vec::with_capacity(max);
    loop {
        events.clear();
        input::drain(&mut events, max);
        if !events.is_empty() {
            let out = unsafe {
                slice::from_raw_parts(events.as_ptr() as *const u8, events.len() * size_of::<InputEvent>())
            };
            write_user_bytes(events_ptr, out);
            return events.len() as i64;
        }
        if nonblock {
            return -EAGAIN;
        }
        scheduler::block_current(WaitReason::Input);
    }
}

/// `SYS_CLOCK`: one snapshot of monotonic uptime and wall-clock time, so
/// userland panels and timers do not need separate syscalls or RTC access.
fn sys_clock(info_ptr: u64) -> i64 {
    if !user_ok(info_ptr, size_of::<ClockInfo>() as u64) {
        return -EFAULT;
    }
    let wall = crate::rtc::now();
    let info = ClockInfo {
        uptime_ms: crate::pit::uptime_ms(),
        year: wall.year,
        month: wall.month,
        day: wall.day,
        hour: wall.hour,
        minute: wall.minute,
        second: wall.second,
        reserved: 0,
    };
    unsafe {
        core::ptr::write_unaligned(info_ptr as *mut ClockInfo, info);
    }
    0
}

/// `SYS_SLEEP`: block until the monotonic clock reaches `now + ms`. The
/// timer interrupt wakes timer waiters on every tick, so the loop checks
/// the deadline at 100 Hz without spinning.
fn sys_sleep(ms: u64) -> i64 {
    let deadline = crate::pit::uptime_ms().saturating_add(ms);
    while crate::pit::uptime_ms() < deadline {
        scheduler::block_current(WaitReason::Timer);
    }
    0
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

/// Write bytes produced by a Win32 console call. When handle 1/2 is bound
/// to a channel or file (`SYS_SPAWN` with piped stdio), the bytes go to
/// that handle; with the default console binding they take the serial/VGA
/// console path.
fn win_console_write(handle: u64, bytes: &[u8]) -> Result<(), i64> {
    match current_handle_kind(handle) {
        Ok(HandleKind::Channel(ep)) => {
            let mut rest = bytes;
            while !rest.is_empty() {
                let n = channel_send_ep(ep, rest, false);
                if n < 0 {
                    return Err(n);
                }
                if n == 0 {
                    return Err(-EPIPE);
                }
                rest = &rest[n as usize..];
            }
            Ok(())
        }
        Ok(HandleKind::Serial) => {
            for &b in bytes {
                serial::write_byte(b);
            }
            Ok(())
        }
        Ok(HandleKind::Vga) => {
            for &b in bytes {
                print!("{}", b as char);
            }
            Ok(())
        }
        Ok(HandleKind::File) => {
            match scheduler::with_current_process(|p| p.write_file_handle(handle, bytes)) {
                Some(Ok(_)) => Ok(()),
                Some(Err(e)) => Err(e),
                None => Err(-EBADF),
            }
        }
        _ => {
            crate::win32::write_console_bytes(handle, bytes);
            Ok(())
        }
    }
}

fn win_write_failed(e: i64) {
    win_set_error(if e == -EPIPE {
        ERR_BROKEN_PIPE
    } else {
        ERR_INVALID_HANDLE
    });
}

/// `WriteFile(hFile, lpBuffer, nNumberOfBytesToWrite, lpNumberOfBytesWritten, lpOverlapped)`.
/// Console handles 0/1/2 follow the process handle table (channel, file or
/// default console); handles created by `CreateFileA/W` write into the VFS.
/// Returns a Win32 BOOL and stores the byte count through
/// `lpNumberOfBytesWritten`.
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
                if let Err(e) = win_console_write(handle, chunk) {
                    win_write_failed(e);
                    return 0;
                }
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
            if let Err(e) = win_console_write(handle, chunk) {
                win_write_failed(e);
                return 0;
            }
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
            if let Err(e) = win_console_write(handle, chunk) {
                win_write_failed(e);
                return 0;
            }
        }
    }
    if written_ptr != 0 {
        store_u32(written_ptr, count as u32);
    }
    1
}

/// Read bytes for Win32 stdin (handle 0), following a channel or file
/// binding installed by `SYS_SPAWN`; default console stdin uses the
/// line-buffered console queue.
fn win_console_read(buf: &mut [u8]) -> usize {
    match current_handle_kind(0) {
        Ok(HandleKind::Channel(ep)) => {
            let n = channel_recv_ep(ep, buf, false);
            if n > 0 {
                n as usize
            } else {
                0
            }
        }
        Ok(HandleKind::File) => {
            match scheduler::with_current_process(|p| p.read_file_handle(0, buf)) {
                Some(Ok(n)) => n,
                _ => 0,
            }
        }
        _ => crate::win32::read_console_input(buf),
    }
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
    let n = win_console_read(&mut tmp);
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
const ERR_BROKEN_PIPE: u32 = 109;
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
