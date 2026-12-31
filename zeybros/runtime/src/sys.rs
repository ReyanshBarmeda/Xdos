//! Typed wrappers around the Xdos syscall interface.

use alloc::vec::Vec;
use core::arch::asm;
use zeybros_abi::syscall::*;
use zeybros_abi::types::*;

/// Issue one raw syscall with up to six arguments.
#[inline(always)]
pub unsafe fn syscall6(num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64) -> i64 {
    let ret: i64;
    asm!(
        "syscall",
        inlateout("rax") num as i64 => ret,
        in("rdi") a1,
        in("rsi") a2,
        in("rdx") a3,
        in("r10") a4,
        in("r8") a5,
        in("r9") a6,
        lateout("rcx") _,
        lateout("r11") _,
        options(nostack),
    );
    ret
}

/// NUL-terminated copy of `s` for path arguments.
pub(crate) fn cstring(s: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(s.len() + 1);
    for &b in s.as_bytes() {
        if b == 0 {
            break;
        }
        out.push(b);
    }
    out.push(0);
    out
}

// --- Files -----------------------------------------------------------

pub fn open(path: &str) -> i64 {
    let p = cstring(path);
    unsafe { syscall6(SYS_OPEN, p.as_ptr() as u64, 0, 0, 0, 0, 0) }
}

pub fn open_flags(path: &str, flags: u64) -> i64 {
    let p = cstring(path);
    unsafe { syscall6(SYS_OPEN_FLAGS, p.as_ptr() as u64, flags, 0, 0, 0, 0) }
}

pub fn close(fd: u64) -> i64 {
    unsafe { syscall6(SYS_CLOSE, fd, 0, 0, 0, 0, 0) }
}

pub fn read(fd: u64, buf: &mut [u8]) -> i64 {
    unsafe {
        syscall6(
            SYS_READ,
            fd,
            buf.as_mut_ptr() as u64,
            buf.len() as u64,
            0,
            0,
            0,
        )
    }
}

pub fn write(fd: u64, buf: &[u8]) -> i64 {
    unsafe {
        syscall6(
            SYS_WRITE,
            fd,
            buf.as_ptr() as u64,
            buf.len() as u64,
            0,
            0,
            0,
        )
    }
}

pub fn stat(path: &str) -> Result<StatInfo, i64> {
    let p = cstring(path);
    let mut info = StatInfo::default();
    let r = unsafe {
        syscall6(
            SYS_STAT,
            p.as_ptr() as u64,
            &mut info as *mut StatInfo as u64,
            0,
            0,
            0,
            0,
        )
    };
    if r < 0 {
        Err(r)
    } else {
        Ok(info)
    }
}

/// Read entry `index` of a directory into `buf`; returns the name length
/// or 0 when the index is past the last entry.
pub fn readdir(path: &str, index: u64, buf: &mut [u8]) -> i64 {
    let p = cstring(path);
    unsafe {
        syscall6(
            SYS_READDIR,
            p.as_ptr() as u64,
            index,
            buf.as_mut_ptr() as u64,
            buf.len() as u64,
            0,
            0,
        )
    }
}

pub fn mkdir(path: &str) -> i64 {
    let p = cstring(path);
    unsafe { syscall6(SYS_MKDIR, p.as_ptr() as u64, 0, 0, 0, 0, 0) }
}

pub fn unlink(path: &str) -> i64 {
    let p = cstring(path);
    unsafe { syscall6(SYS_UNLINK, p.as_ptr() as u64, 0, 0, 0, 0, 0) }
}

pub fn rmdir(path: &str) -> i64 {
    let p = cstring(path);
    unsafe { syscall6(SYS_RMDIR, p.as_ptr() as u64, 0, 0, 0, 0, 0) }
}

pub fn rename(from: &str, to: &str) -> i64 {
    let a = cstring(from);
    let b = cstring(to);
    unsafe { syscall6(SYS_RENAME, a.as_ptr() as u64, b.as_ptr() as u64, 0, 0, 0, 0) }
}

// --- Time ------------------------------------------------------------

pub fn clock() -> Result<ClockInfo, i64> {
    let mut info = ClockInfo::default();
    let r = unsafe {
        syscall6(
            SYS_CLOCK,
            &mut info as *mut ClockInfo as u64,
            0,
            0,
            0,
            0,
            0,
        )
    };
    if r < 0 {
        Err(r)
    } else {
        Ok(info)
    }
}

pub fn sleep_ms(ms: u64) -> i64 {
    unsafe { syscall6(SYS_SLEEP, ms, 0, 0, 0, 0, 0) }
}

// --- Processes -------------------------------------------------------

pub fn yield_now() -> i64 {
    unsafe { syscall6(SYS_YIELD, 0, 0, 0, 0, 0, 0) }
}

pub fn getpid() -> u64 {
    unsafe { syscall6(SYS_GETPID, 0, 0, 0, 0, 0, 0) as u64 }
}

pub fn exit(code: u64) -> ! {
    unsafe {
        syscall6(SYS_EXIT, code, 0, 0, 0, 0, 0);
        loop {
            asm!("ud2", options(noreturn));
        }
    }
}

pub fn kill(pid: u64, sig: u64) -> i64 {
    unsafe { syscall6(SYS_KILL, pid, sig, 0, 0, 0, 0) }
}

pub fn wait(pid: u64) -> Result<(u64, i32), i64> {
    let mut status = 0u32;
    let r = unsafe {
        syscall6(
            SYS_WAIT,
            pid,
            &mut status as *mut u32 as u64,
            0,
            0,
            0,
            0,
        )
    };
    if r < 0 {
        Err(r)
    } else {
        Ok((r as u64, status as i32))
    }
}

/// Spawn an ELF or PE image from the VFS. `stdio` entries are handles in
/// the caller which the kernel duplicates into the child's fds 0..=2.
pub fn spawn(
    path: &str,
    argv: &[&str],
    envp: &[&str],
    stdio: Option<&StdioHandles>,
) -> Result<u64, i64> {
    let cp = cstring(path);
    let cargv: Vec<Vec<u8>> = argv.iter().map(|s| cstring(s)).collect();
    let cenvp: Vec<Vec<u8>> = envp.iter().map(|s| cstring(s)).collect();
    let mut argv_ptrs: Vec<u64> = cargv.iter().map(|s| s.as_ptr() as u64).collect();
    argv_ptrs.push(0);
    let mut envp_ptrs: Vec<u64> = cenvp.iter().map(|s| s.as_ptr() as u64).collect();
    envp_ptrs.push(0);
    let stdio_ptr = match stdio {
        Some(s) => s as *const StdioHandles as u64,
        None => 0,
    };
    let r = unsafe {
        syscall6(
            SYS_SPAWN,
            cp.as_ptr() as u64,
            argv_ptrs.as_ptr() as u64,
            envp_ptrs.as_ptr() as u64,
            stdio_ptr,
            SPAWN_FLAGS_NONE,
            0,
        )
    };
    if r < 0 {
        Err(r)
    } else {
        Ok(r as u64)
    }
}

// --- Channels --------------------------------------------------------

pub fn channel_create() -> Result<ChannelPair, i64> {
    let mut pair = ChannelPair::default();
    let r = unsafe {
        syscall6(
            SYS_CHANNEL_CREATE,
            &mut pair as *mut ChannelPair as u64,
            0,
            0,
            0,
            0,
            0,
        )
    };
    if r < 0 {
        Err(r)
    } else {
        Ok(pair)
    }
}

pub fn channel_send(fd: u64, data: &[u8], nonblock: bool) -> i64 {
    let flags = if nonblock { CALL_NONBLOCK } else { 0 };
    unsafe {
        syscall6(
            SYS_CHANNEL_SEND,
            fd,
            data.as_ptr() as u64,
            data.len() as u64,
            flags,
            0,
            0,
        )
    }
}

pub fn channel_recv(fd: u64, buf: &mut [u8], nonblock: bool) -> i64 {
    let flags = if nonblock { CALL_NONBLOCK } else { 0 };
    unsafe {
        syscall6(
            SYS_CHANNEL_RECV,
            fd,
            buf.as_mut_ptr() as u64,
            buf.len() as u64,
            flags,
            0,
            0,
        )
    }
}

// --- Memory ----------------------------------------------------------

pub fn mmap_anon(len: u64, prot: u64) -> Result<u64, i64> {
    let r = unsafe {
        syscall6(
            SYS_MMAP,
            0,
            len,
            prot,
            MAP_PRIVATE | MAP_ANONYMOUS,
            u64::MAX,
            0,
        )
    };
    if r < 0 {
        Err(r)
    } else {
        Ok(r as u64)
    }
}

pub fn munmap(addr: u64, len: u64) -> i64 {
    unsafe { syscall6(SYS_MUNMAP, addr, len, 0, 0, 0, 0) }
}

// --- Display and input -----------------------------------------------

pub fn display_info() -> Result<DisplayInfo, i64> {
    let mut info = DisplayInfo::default();
    let r = unsafe {
        syscall6(
            SYS_DISPLAY_INFO,
            &mut info as *mut DisplayInfo as u64,
            0,
            0,
            0,
            0,
            0,
        )
    };
    if r < 0 {
        Err(r)
    } else {
        Ok(info)
    }
}

pub fn display_map() -> Result<u64, i64> {
    let r = unsafe { syscall6(SYS_DISPLAY_MAP, 0, 0, 0, 0, 0, 0) };
    if r < 0 {
        Err(r)
    } else {
        Ok(r as u64)
    }
}

pub fn display_present(rects: &[DamageRect]) -> i64 {
    let (ptr, count) = if rects.is_empty() {
        (0, 0)
    } else {
        (rects.as_ptr() as u64, rects.len() as u64)
    };
    unsafe { syscall6(SYS_DISPLAY_PRESENT, ptr, count, 0, 0, 0, 0) }
}

/// Read pending input events. With `nonblock` returns `-EAGAIN` when the
/// queue is empty; otherwise returns the event count.
pub fn input_read(events: &mut [InputEvent], nonblock: bool) -> i64 {
    let flags = if nonblock { CALL_NONBLOCK } else { 0 };
    unsafe {
        syscall6(
            SYS_INPUT_READ,
            events.as_mut_ptr() as u64,
            events.len() as u64,
            flags,
            0,
            0,
            0,
        )
    }
}
