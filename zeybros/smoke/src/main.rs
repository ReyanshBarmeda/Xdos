//! Zeybros Stage 1 native-ABI smoke test (ring-3 ELF).
//!
//! Packed into `zeybros.initrd` by `tools/make-initrd.py` and spawned by
//! the kernel after boot. It exercises every Stage 1 syscall surface:
//! handles/files, mmap/mprotect/munmap, spawn/wait/kill, channels (same
//! process and across processes via stdio), display backbuffer + present,
//! non-blocking input, argument passing, exit statuses and fault
//! isolation. Each check prints only on failure; the kernel serial log
//! receives the final PASS/FAIL summary.
//!
//! The same binary doubles as the test child: `--echo` echoes stdin to
//! stdout over inherited channel handles, `--exit7` exits with 7,
//! `--sleep` yields forever (for SYS_KILL) and `--fault` faults in ring 3.

#![no_std]
#![no_main]

use core::arch::{asm, global_asm};
use core::panic::PanicInfo;
use zeybros_abi::syscall::*;
use zeybros_abi::types::*;

global_asm!(
    ".section .text._start",
    ".global _start",
    "_start:",
    "xor rbp, rbp",
    "mov rdi, [rsp]",
    "lea rsi, [rsp + 8]",
    "and rsp, -16",
    "call rust_main",
    "ud2",
);

#[inline(always)]
unsafe fn syscall6(num: u64, a1: u64, a2: u64, a3: u64, a4: u64, a5: u64, a6: u64) -> i64 {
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

fn sys_write(fd: u64, buf: *const u8, len: u64) -> i64 {
    unsafe { syscall6(SYS_WRITE, fd, buf as u64, len, 0, 0, 0) }
}
fn sys_read(fd: u64, buf: *mut u8, len: u64) -> i64 {
    unsafe { syscall6(SYS_READ, fd, buf as u64, len, 0, 0, 0) }
}
fn sys_open(path: *const u8) -> i64 {
    unsafe { syscall6(SYS_OPEN, path as u64, 0, 0, 0, 0, 0) }
}
fn sys_open_flags(path: *const u8, flags: u64) -> i64 {
    unsafe { syscall6(SYS_OPEN_FLAGS, path as u64, flags, 0, 0, 0, 0) }
}
fn sys_stat(path: *const u8, info: *mut StatInfo) -> i64 {
    unsafe { syscall6(SYS_STAT, path as u64, info as u64, 0, 0, 0, 0) }
}
fn sys_readdir(path: *const u8, index: u64, buf: *mut u8, len: u64) -> i64 {
    unsafe { syscall6(SYS_READDIR, path as u64, index, buf as u64, len, 0, 0) }
}
fn sys_mkdir(path: *const u8) -> i64 {
    unsafe { syscall6(SYS_MKDIR, path as u64, 0, 0, 0, 0, 0) }
}
fn sys_unlink(path: *const u8) -> i64 {
    unsafe { syscall6(SYS_UNLINK, path as u64, 0, 0, 0, 0, 0) }
}
fn sys_rmdir(path: *const u8) -> i64 {
    unsafe { syscall6(SYS_RMDIR, path as u64, 0, 0, 0, 0, 0) }
}
fn sys_rename(from: *const u8, to: *const u8) -> i64 {
    unsafe { syscall6(SYS_RENAME, from as u64, to as u64, 0, 0, 0, 0) }
}
fn sys_close(fd: u64) -> i64 {
    unsafe { syscall6(SYS_CLOSE, fd, 0, 0, 0, 0, 0) }
}
fn sys_yield() -> i64 {
    unsafe { syscall6(SYS_YIELD, 0, 0, 0, 0, 0, 0) }
}
fn sys_getpid() -> i64 {
    unsafe { syscall6(SYS_GETPID, 0, 0, 0, 0, 0, 0) }
}
fn sys_mmap(addr: u64, len: u64, prot: u64, flags: u64) -> i64 {
    unsafe { syscall6(SYS_MMAP, addr, len, prot, flags, u64::MAX, 0) }
}
fn sys_mprotect(addr: u64, len: u64, prot: u64) -> i64 {
    unsafe { syscall6(SYS_MPROTECT, addr, len, prot, 0, 0, 0) }
}
fn sys_munmap(addr: u64, len: u64) -> i64 {
    unsafe { syscall6(SYS_MUNMAP, addr, len, 0, 0, 0, 0) }
}
fn sys_spawn(
    path: *const u8,
    argv: *const *const u8,
    envp: *const *const u8,
    stdio: *const StdioHandles,
    flags: u64,
) -> i64 {
    unsafe {
        syscall6(
            SYS_SPAWN,
            path as u64,
            argv as u64,
            envp as u64,
            stdio as u64,
            flags,
            0,
        )
    }
}
fn sys_wait(pid: u64, status: *mut u32) -> i64 {
    unsafe { syscall6(SYS_WAIT, pid, status as u64, 0, 0, 0, 0) }
}
fn sys_kill(pid: u64, sig: u64) -> i64 {
    unsafe { syscall6(SYS_KILL, pid, sig, 0, 0, 0, 0) }
}
fn sys_channel_create(pair: *mut ChannelPair) -> i64 {
    unsafe { syscall6(SYS_CHANNEL_CREATE, pair as u64, 0, 0, 0, 0, 0) }
}
fn sys_channel_send(fd: u64, buf: *const u8, len: u64, flags: u64) -> i64 {
    unsafe { syscall6(SYS_CHANNEL_SEND, fd, buf as u64, len, flags, 0, 0) }
}
fn sys_channel_recv(fd: u64, buf: *mut u8, len: u64, flags: u64) -> i64 {
    unsafe { syscall6(SYS_CHANNEL_RECV, fd, buf as u64, len, flags, 0, 0) }
}
fn sys_display_info(info: *mut DisplayInfo) -> i64 {
    unsafe { syscall6(SYS_DISPLAY_INFO, info as u64, 0, 0, 0, 0, 0) }
}
fn sys_display_map(flags: u64) -> i64 {
    unsafe { syscall6(SYS_DISPLAY_MAP, flags, 0, 0, 0, 0, 0) }
}
fn sys_display_present(rects: *const DamageRect, count: u64, flags: u64) -> i64 {
    unsafe { syscall6(SYS_DISPLAY_PRESENT, rects as u64, count, flags, 0, 0, 0) }
}
fn sys_input_read(events: *mut InputEvent, max: u64, flags: u64) -> i64 {
    unsafe { syscall6(SYS_INPUT_READ, events as u64, max, flags, 0, 0, 0) }
}
fn sys_clock(info: *mut ClockInfo) -> i64 {
    unsafe { syscall6(SYS_CLOCK, info as u64, 0, 0, 0, 0, 0) }
}
fn sys_sleep(ms: u64) -> i64 {
    unsafe { syscall6(SYS_SLEEP, ms, 0, 0, 0, 0, 0) }
}
fn sys_exit(code: i64) -> ! {
    unsafe {
        syscall6(SYS_EXIT, code as u64, 0, 0, 0, 0, 0);
        loop {
            asm!("ud2", options(noreturn));
        }
    }
}

fn out_str(s: &str) {
    let _ = sys_write(1, s.as_ptr(), s.len() as u64);
}

fn out_i64(v: i64) {
    let mut buf = [0u8; 24];
    let mut i = buf.len();
    let neg = v < 0;
    let mut mag: u64 = if neg { (-(v + 1)) as u64 + 1 } else { v as u64 };
    if mag == 0 {
        i -= 1;
        buf[i] = b'0';
    }
    while mag > 0 {
        i -= 1;
        buf[i] = b'0' + (mag % 10) as u8;
        mag /= 10;
    }
    if neg {
        i -= 1;
        buf[i] = b'-';
    }
    let _ = sys_write(1, buf[i..].as_ptr(), (buf.len() - i) as u64);
}

fn arg_bytes(argv: *const *const u8, idx: u64) -> Option<&'static [u8]> {
    unsafe {
        let p = *argv.add(idx as usize);
        if p.is_null() {
            return None;
        }
        let mut len = 0usize;
        while *p.add(len) != 0 {
            len += 1;
        }
        Some(core::slice::from_raw_parts(p, len))
    }
}

struct Ctx {
    pass: u32,
    fail: u32,
}

impl Ctx {
    fn new() -> Self {
        Ctx { pass: 0, fail: 0 }
    }

    fn ok(&mut self, cond: bool, name: &str) {
        if cond {
            self.pass += 1;
        } else {
            self.fail += 1;
            out_str("[smoke] FAIL ");
            out_str(name);
            out_str("\n");
        }
    }

    fn eq(&mut self, got: i64, want: i64, name: &str) {
        if got == want {
            self.pass += 1;
        } else {
            self.fail += 1;
            out_str("[smoke] FAIL ");
            out_str(name);
            out_str(" got=");
            out_i64(got);
            out_str(" want=");
            out_i64(want);
            out_str("\n");
        }
    }
}

// --- Paths and child-mode arguments ----------------------------------
static PATH_SELF: &[u8] = b"/bin/zeybros-smoke\0";
static PATH_HELLO: &[u8] = b"/home/admin/hello.exe\0";
static PATH_MOTD: &[u8] = b"/etc/motd\0";
static PATH_MISSING: &[u8] = b"/no/such/file\0";
static PATH_DIR: &[u8] = b"/bin\0";
static PATH_HOME: &[u8] = b"/home/admin\0";

static ARG_ECHO: &[u8] = b"--echo\0";
static ARG_EXIT7: &[u8] = b"--exit7\0";
static ARG_SLEEP: &[u8] = b"--sleep\0";
static ARG_FAULT: &[u8] = b"--fault\0";

fn child_echo() -> ! {
    let mut buf = [0u8; 64];
    loop {
        let n = sys_read(0, buf.as_mut_ptr(), buf.len() as u64);
        if n <= 0 {
            sys_exit(if n == 0 { 0 } else { 1 });
        }
        let mut off = 0usize;
        while off < n as usize {
            let w = sys_write(1, buf[off..].as_ptr(), (n as usize - off) as u64);
            if w <= 0 {
                sys_exit(2);
            }
            off += w as usize;
        }
    }
}

fn child_sleep() -> ! {
    loop {
        let _ = sys_yield();
    }
}

fn child_fault() -> ! {
    // Ring-3 write to an unmapped, supervisor-only low address must raise
    // #PF; the kernel terminates only this process with status 139.
    unsafe {
        core::ptr::write_volatile(0x10 as *mut u64, 0xDEAD_BEEF);
    }
    sys_exit(99);
}

fn run_suite() -> ! {
    let mut ctx = Ctx::new();
    out_str("[zeybros-smoke] start\n");

    // --- identity / misc ---------------------------------------------
    ctx.ok(sys_getpid() > 0, "getpid > 0");
    ctx.eq(
        unsafe { syscall6(0x7FFF_FFFF, 0, 0, 0, 0, 0, 0) },
        -ENOSYS,
        "unknown syscall -> -ENOSYS",
    );

    // --- write -------------------------------------------------------
    let hello = b"hello";
    ctx.eq(sys_write(1, hello.as_ptr(), 5), 5, "write serial 5 bytes");
    ctx.eq(sys_write(1, hello.as_ptr(), 0), 0, "zero-length write -> 0");
    ctx.eq(sys_write(2, hello.as_ptr(), 0), 0, "zero-length vga write -> 0");
    ctx.eq(sys_write(999, hello.as_ptr(), 5), -EBADF, "write bad handle -> -EBADF");
    ctx.eq(
        sys_write(1, 0x10 as *const u8, 4),
        -EFAULT,
        "write bad pointer -> -EFAULT",
    );
    ctx.eq(
        sys_read(0, 0x10 as *mut u8, 4),
        -EFAULT,
        "read stdin bad pointer -> -EFAULT",
    );

    // --- open / read / close -----------------------------------------
    let fd = sys_open(PATH_MOTD.as_ptr());
    ctx.ok(fd >= 3, "open /etc/motd returns handle");
    let mut fbuf = [0u8; 256];
    ctx.eq(sys_read(fd as u64, fbuf.as_mut_ptr(), 5), 5, "read 5 bytes");
    let mut total = 5i64;
    let mut guard = 0;
    loop {
        let n = sys_read(fd as u64, fbuf.as_mut_ptr(), fbuf.len() as u64);
        if n <= 0 {
            break;
        }
        total += n;
        guard += 1;
        if guard > 64 {
            break;
        }
    }
    ctx.ok(total > 5, "read to EOF totals full file");
    ctx.eq(
        sys_read(fd as u64, fbuf.as_mut_ptr(), 16),
        0,
        "read at EOF returns 0",
    );
    ctx.eq(sys_close(fd as u64), 0, "close file handle");
    ctx.eq(sys_close(fd as u64), -EBADF, "double close -> -EBADF");
    ctx.eq(sys_open(PATH_MISSING.as_ptr()), -ENOENT, "open missing -> -ENOENT");
    ctx.eq(sys_open(PATH_DIR.as_ptr()), -EISDIR, "open directory -> -EISDIR");
    ctx.eq(
        sys_open(0x10 as *const u8),
        -EFAULT,
        "open bad pointer -> -EFAULT",
    );
    ctx.eq(
        sys_read(999, fbuf.as_mut_ptr(), 1),
        -EBADF,
        "read bad handle -> -EBADF",
    );
    ctx.eq(
        sys_read(1, fbuf.as_mut_ptr(), 1),
        -EBADF,
        "read serial handle -> -EBADF",
    );

    // --- open flags: create, write, truncate and append --------------
    let tmp_a = b"/tmp/zbio.txt\0";
    let tmp_b = b"/tmp/zbio-append.txt\0";
    ctx.eq(
        sys_open_flags(PATH_MISSING.as_ptr(), O_RDONLY),
        -ENOENT,
        "open_flags missing without O_CREAT -> -ENOENT",
    );
    ctx.eq(
        sys_open_flags(PATH_DIR.as_ptr(), O_RDONLY | O_CREAT),
        -EISDIR,
        "open_flags directory -> -EISDIR",
    );
    ctx.eq(
        sys_open_flags(tmp_a.as_ptr(), O_RDONLY | O_TRUNC),
        -EINVAL,
        "open_flags O_TRUNC without write -> -EINVAL",
    );
    ctx.eq(
        sys_open_flags(tmp_a.as_ptr(), 0x8000),
        -EINVAL,
        "open_flags unknown bit -> -EINVAL",
    );
    ctx.eq(
        sys_open_flags(tmp_a.as_ptr(), O_ACCMODE),
        -EINVAL,
        "open_flags invalid access mode -> -EINVAL",
    );

    let wfd = sys_open_flags(tmp_a.as_ptr(), O_WRONLY | O_CREAT | O_TRUNC);
    ctx.ok(wfd >= 3, "open_flags create /tmp/zbio.txt");
    ctx.eq(
        sys_write(wfd as u64, b"hello".as_ptr(), 5),
        5,
        "write file handle",
    );
    ctx.eq(
        sys_write(wfd as u64, b" world".as_ptr(), 6),
        6,
        "sequential write extends file",
    );
    ctx.eq(
        sys_write(wfd as u64, 0x10 as *const u8, 4),
        -EFAULT,
        "write file bad pointer -> -EFAULT",
    );
    ctx.eq(sys_close(wfd as u64), 0, "close writable file handle");

    let rfd = sys_open(tmp_a.as_ptr());
    ctx.ok(rfd >= 3, "reopen created file");
    let mut fbuf2 = [0u8; 32];
    ctx.eq(
        sys_read(rfd as u64, fbuf2.as_mut_ptr(), 32),
        11,
        "read back 11 bytes",
    );
    ctx.ok(&fbuf2[..11] == b"hello world", "read back file content");
    ctx.eq(
        sys_write(rfd as u64, b"x".as_ptr(), 1),
        -EACCES,
        "write read-only file handle -> -EACCES",
    );
    ctx.eq(sys_close(rfd as u64), 0, "close read-only handle");

    let wfd = sys_open_flags(tmp_a.as_ptr(), O_WRONLY);
    ctx.ok(wfd >= 3, "open existing file for overwrite");
    ctx.eq(
        sys_read(wfd as u64, fbuf2.as_mut_ptr(), 1),
        -EBADF,
        "read write-only handle -> -EBADF",
    );
    ctx.eq(
        sys_write(wfd as u64, b"HELLO".as_ptr(), 5),
        5,
        "overwrite file prefix in place",
    );
    ctx.eq(sys_close(wfd as u64), 0, "close overwrite handle");

    let tfd = sys_open_flags(tmp_a.as_ptr(), O_RDWR | O_TRUNC);
    ctx.ok(tfd >= 3, "open O_RDWR | O_TRUNC");
    ctx.eq(
        sys_write(tfd as u64, b"abc".as_ptr(), 3),
        3,
        "write after truncate",
    );
    ctx.eq(sys_close(tfd as u64), 0, "close truncate handle");
    let rfd = sys_open(tmp_a.as_ptr());
    let mut fbuf3 = [0u8; 32];
    ctx.eq(
        sys_read(rfd as u64, fbuf3.as_mut_ptr(), 32),
        3,
        "truncated file is 3 bytes",
    );
    ctx.ok(&fbuf3[..3] == b"abc", "truncated file content");
    let _ = sys_close(rfd as u64);

    let afd = sys_open_flags(tmp_b.as_ptr(), O_WRONLY | O_CREAT | O_TRUNC | O_APPEND);
    ctx.ok(afd >= 3, "open append handle");
    ctx.eq(
        sys_write(afd as u64, b"one".as_ptr(), 3),
        3,
        "append write one",
    );
    let afd2 = sys_open_flags(tmp_b.as_ptr(), O_WRONLY | O_APPEND);
    ctx.ok(afd2 >= 3, "second append handle");
    ctx.eq(
        sys_write(afd2 as u64, b"two".as_ptr(), 3),
        3,
        "append write two",
    );
    ctx.eq(sys_close(afd as u64), 0, "close first append handle");
    ctx.eq(sys_close(afd2 as u64), 0, "close second append handle");
    let rfd = sys_open(tmp_b.as_ptr());
    let mut fbuf4 = [0u8; 32];
    ctx.eq(
        sys_read(rfd as u64, fbuf4.as_mut_ptr(), 32),
        6,
        "appended file is 6 bytes",
    );
    ctx.ok(&fbuf4[..6] == b"onetwo", "O_APPEND writes both go to end");
    let _ = sys_close(rfd as u64);

    // --- stat: kind, size, attributes and mtime ----------------------
    let mut st = StatInfo::default();
    ctx.eq(sys_stat(PATH_MOTD.as_ptr(), &mut st), 0, "stat /etc/motd");
    ctx.eq(st.kind as i64, FILE_KIND_FILE as i64, "stat motd kind file");
    ctx.ok(st.size > 0, "stat motd size > 0");
    ctx.eq(st.reserved as i64, 0, "stat reserved byte is zero");
    ctx.ok(
        st.year >= 2024 && st.year <= 2100 && (1..=12).contains(&st.month),
        "stat motd mtime plausible",
    );
    ctx.eq(sys_stat(PATH_DIR.as_ptr(), &mut st), 0, "stat /bin");
    ctx.eq(st.kind as i64, FILE_KIND_DIR as i64, "stat /bin kind directory");
    ctx.eq(st.size as i64, 0, "stat directory size is zero");
    ctx.eq(
        sys_stat(tmp_a.as_ptr(), &mut st),
        0,
        "stat created temp file",
    );
    ctx.eq(st.size as i64, 3, "stat sees truncated-and-rewritten size");
    ctx.eq(
        sys_stat(PATH_MISSING.as_ptr(), &mut st),
        -ENOENT,
        "stat missing path -> -ENOENT",
    );
    ctx.eq(
        sys_stat(PATH_MOTD.as_ptr(), 0x10 as *mut StatInfo),
        -EFAULT,
        "stat bad info pointer -> -EFAULT",
    );
    ctx.eq(
        sys_stat(0x10 as *const u8, &mut st),
        -EFAULT,
        "stat bad path pointer -> -EFAULT",
    );

    // --- readdir: iterate a directory by index -----------------------
    let mut tiny = [0u8; 4];
    ctx.eq(
        sys_readdir(PATH_HOME.as_ptr(), 0, tiny.as_mut_ptr(), 4),
        -ERANGE,
        "readdir short buffer -> -ERANGE",
    );
    ctx.eq(
        sys_readdir(PATH_MOTD.as_ptr(), 0, tiny.as_mut_ptr(), 4),
        -ENOTDIR,
        "readdir on a file -> -ENOTDIR",
    );
    ctx.eq(
        sys_readdir(PATH_MISSING.as_ptr(), 0, tiny.as_mut_ptr(), 4),
        -ENOENT,
        "readdir on missing path -> -ENOENT",
    );
    ctx.eq(
        sys_readdir(PATH_HOME.as_ptr(), 0, 0x10 as *mut u8, 16),
        -EFAULT,
        "readdir bad buffer -> -EFAULT",
    );
    let mut names = 0usize;
    let mut saw_hello = false;
    let mut saw_docs = false;
    let mut idx = 0u64;
    loop {
        let mut name = [0u8; 128];
        let n = sys_readdir(PATH_HOME.as_ptr(), idx, name.as_mut_ptr(), 128);
        if n <= 0 {
            break;
        }
        let name = &name[..n as usize];
        if name == b"hello.exe" {
            saw_hello = true;
        }
        if name == b"Documents" {
            saw_docs = true;
        }
        names += 1;
        idx += 1;
        if idx > 64 {
            break;
        }
    }
    ctx.ok(names >= 4, "readdir /home/admin lists entries");
    ctx.ok(saw_hello, "readdir finds hello.exe");
    ctx.ok(saw_docs, "readdir finds Documents");
    ctx.eq(
        sys_readdir(PATH_HOME.as_ptr(), idx, tiny.as_mut_ptr(), 4),
        0,
        "readdir past last entry -> 0",
    );

    // --- mkdir, unlink, rmdir and rename -----------------------------
    let zdir = b"/tmp/zdir\0";
    let zsub = b"/tmp/zdir/sub\0";
    let zsub2 = b"/tmp/zdir/sub2\0";
    let zf = b"/tmp/zdir/f.txt\0";
    let zg = b"/tmp/zdir/g.txt\0";
    let zh = b"/tmp/zdir/h.txt\0";
    let zbad_parent = b"/no/such/dir\0";
    let zroot = b"/\0";
    ctx.eq(sys_mkdir(zdir.as_ptr()), 0, "mkdir /tmp/zdir");
    ctx.eq(sys_mkdir(zdir.as_ptr()), -EEXIST, "mkdir existing -> -EEXIST");
    ctx.eq(
        sys_mkdir(zbad_parent.as_ptr()),
        -ENOENT,
        "mkdir missing parent -> -ENOENT",
    );
    ctx.eq(sys_mkdir(zroot.as_ptr()), -EEXIST, "mkdir / -> -EEXIST");
    ctx.eq(
        sys_mkdir(0x10 as *const u8),
        -EFAULT,
        "mkdir bad pointer -> -EFAULT",
    );
    ctx.eq(sys_mkdir(zsub.as_ptr()), 0, "mkdir nested /tmp/zdir/sub");
    ctx.eq(sys_stat(zdir.as_ptr(), &mut st), 0, "stat created directory");
    ctx.eq(st.kind as i64, FILE_KIND_DIR as i64, "created path is directory");
    ctx.eq(
        sys_rmdir(zdir.as_ptr()),
        -ENOTEMPTY,
        "rmdir non-empty directory -> -ENOTEMPTY",
    );
    ctx.eq(
        sys_rmdir(PATH_MOTD.as_ptr()),
        -ENOTDIR,
        "rmdir file -> -ENOTDIR",
    );
    ctx.eq(sys_rmdir(zroot.as_ptr()), -EINVAL, "rmdir / -> -EINVAL");
    ctx.eq(
        sys_rmdir(PATH_MISSING.as_ptr()),
        -ENOENT,
        "rmdir missing -> -ENOENT",
    );
    ctx.eq(
        sys_rmdir(0x10 as *const u8),
        -EFAULT,
        "rmdir bad pointer -> -EFAULT",
    );

    let ffd = sys_open_flags(zf.as_ptr(), O_WRONLY | O_CREAT | O_TRUNC);
    ctx.ok(ffd >= 3, "create /tmp/zdir/f.txt");
    ctx.eq(sys_write(ffd as u64, b"data".as_ptr(), 4), 4, "write f.txt");
    let _ = sys_close(ffd as u64);
    ctx.eq(
        sys_unlink(zdir.as_ptr()),
        -EISDIR,
        "unlink directory -> -EISDIR",
    );
    ctx.eq(
        sys_unlink(PATH_MISSING.as_ptr()),
        -ENOENT,
        "unlink missing -> -ENOENT",
    );
    ctx.eq(
        sys_unlink(0x10 as *const u8),
        -EFAULT,
        "unlink bad pointer -> -EFAULT",
    );

    ctx.eq(
        sys_rename(zf.as_ptr(), zg.as_ptr()),
        0,
        "rename f.txt to g.txt",
    );
    ctx.eq(
        sys_stat(zf.as_ptr(), &mut st),
        -ENOENT,
        "old name gone after rename",
    );
    ctx.eq(sys_stat(zg.as_ptr(), &mut st), 0, "new name exists after rename");
    ctx.eq(st.size as i64, 4, "renamed file keeps content size");
    ctx.eq(st.kind as i64, FILE_KIND_FILE as i64, "renamed file is a file");
    let hfd = sys_open_flags(zh.as_ptr(), O_WRONLY | O_CREAT | O_TRUNC);
    let _ = sys_close(hfd as u64);
    ctx.eq(
        sys_rename(zg.as_ptr(), zh.as_ptr()),
        -EEXIST,
        "rename onto existing -> -EEXIST",
    );
    ctx.eq(
        sys_rename(PATH_MISSING.as_ptr(), zg.as_ptr()),
        -ENOENT,
        "rename missing source -> -ENOENT",
    );
    ctx.eq(
        sys_rename(zdir.as_ptr(), zsub.as_ptr()),
        -EINVAL,
        "rename directory into itself -> -EINVAL",
    );
    ctx.eq(
        sys_rename(0x10 as *const u8, zg.as_ptr()),
        -EFAULT,
        "rename bad source pointer -> -EFAULT",
    );
    ctx.eq(
        sys_rename(zg.as_ptr(), 0x10 as *const u8),
        -EFAULT,
        "rename bad target pointer -> -EFAULT",
    );
    ctx.eq(
        sys_rename(zsub.as_ptr(), zsub2.as_ptr()),
        0,
        "rename empty directory",
    );
    ctx.eq(
        sys_stat(zsub.as_ptr(), &mut st),
        -ENOENT,
        "old directory name gone",
    );
    ctx.eq(sys_stat(zsub2.as_ptr(), &mut st), 0, "stat renamed directory");
    ctx.eq(st.kind as i64, FILE_KIND_DIR as i64, "renamed dir is directory");
    ctx.eq(sys_rmdir(zsub2.as_ptr()), 0, "rmdir renamed empty dir");
    ctx.eq(sys_unlink(zg.as_ptr()), 0, "unlink g.txt");
    ctx.eq(sys_unlink(zh.as_ptr()), 0, "unlink h.txt");
    ctx.eq(sys_rmdir(zdir.as_ptr()), 0, "rmdir now-empty /tmp/zdir");
    ctx.eq(
        sys_stat(zdir.as_ptr(), &mut st),
        -ENOENT,
        "removed directory is gone",
    );

    // --- mmap / mprotect / munmap ------------------------------------
    let p = sys_mmap(0, 8192, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS);
    ctx.ok(p > 0 && (p as u64) % 4096 == 0, "mmap 2 pages RW");
    if p > 0 {
        let base = p as *mut u64;
        unsafe {
            core::ptr::write_volatile(base, 0x1122_3344_5566_7788);
            core::ptr::write_volatile(base.add(512), 0xAABB_CCDD_EEFF_0011);
        }
        ctx.ok(
            unsafe {
                core::ptr::read_volatile(base) == 0x1122_3344_5566_7788
                    && core::ptr::read_volatile(base.add(512)) == 0xAABB_CCDD_EEFF_0011
            },
            "mmap pages writable/readable",
        );
        ctx.eq(
            sys_mprotect(p as u64, 4096, PROT_READ),
            0,
            "mprotect read-only",
        );
        ctx.eq(
            sys_mprotect(p as u64, 4096, PROT_READ | PROT_WRITE),
            0,
            "mprotect read-write",
        );
        unsafe {
            core::ptr::write_volatile(base, 0x55);
        }
        ctx.ok(unsafe { core::ptr::read_volatile(base) == 0x55 }, "write after mprotect");
        ctx.eq(
            sys_mprotect(p as u64, 0, PROT_READ),
            -EINVAL,
            "mprotect zero length -> -EINVAL",
        );
        ctx.eq(
            sys_munmap(p as u64, 8192),
            0,
            "munmap 2 pages",
        );
    }
    ctx.eq(
        sys_mmap(0, 4096, PROT_READ, 0),
        -EINVAL,
        "mmap no shared/private -> -EINVAL",
    );
    ctx.eq(
        sys_mmap(0, 4096, PROT_READ, MAP_PRIVATE),
        -ENODEV,
        "mmap non-anonymous -> -ENODEV",
    );
    ctx.eq(
        sys_mmap(0, 256 * 1024 * 1024, PROT_READ, MAP_PRIVATE | MAP_ANONYMOUS),
        -ENOMEM,
        "mmap over limit -> -ENOMEM",
    );
    ctx.eq(
        sys_munmap(0x1234, 4096),
        -EINVAL,
        "munmap unaligned -> -EINVAL",
    );
    let q = sys_mmap(
        0x2_0000_0000,
        4096,
        PROT_READ | PROT_WRITE,
        MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED,
    );
    ctx.eq(q, 0x2_0000_0000, "mmap MAP_FIXED at 8 GiB");
    if q > 0 {
        ctx.eq(
            sys_mmap(
                q as u64,
                4096,
                PROT_READ | PROT_WRITE,
                MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED,
            ),
            -EEXIST,
            "mmap MAP_FIXED overlap -> -EEXIST",
        );
        unsafe {
            core::ptr::write_volatile(q as *mut u64, 0xFEED);
        }
        ctx.ok(unsafe { core::ptr::read_volatile(q as *const u64) == 0xFEED }, "MAP_FIXED page usable");
        ctx.eq(sys_munmap(q as u64, 4096), 0, "munmap MAP_FIXED page");
    }
    let np = sys_mmap(0, 4096, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS);
    ctx.ok(np > 0, "mmap PROT_NONE");
    if np > 0 {
        ctx.eq(
            sys_mprotect(np as u64, 4096, PROT_READ | PROT_WRITE),
            0,
            "mprotect PROT_NONE -> RW",
        );
        unsafe {
            core::ptr::write_volatile(np as *mut u64, 0x99);
        }
        ctx.ok(unsafe { core::ptr::read_volatile(np as *const u64) == 0x99 }, "PROT_NONE page usable after mprotect");
        ctx.eq(sys_munmap(np as u64, 4096), 0, "munmap PROT_NONE page");
    }

    // --- display / input ---------------------------------------------
    let mut info = DisplayInfo::default();
    let info_res = sys_display_info(&mut info);
    if info_res == 0 {
        ctx.ok(
            info.width > 0
                && info.height > 0
                && info.stride == info.width
                && info.format == DISPLAY_FORMAT_XRGB8888,
            "display_info values",
        );
        let base = sys_display_map(0);
        ctx.ok(base > 0 && (base as u64) % 4096 == 0, "display_map address");
        ctx.eq(sys_display_map(0), base, "display_map idempotent");
        ctx.eq(sys_display_map(1), -EINVAL, "display_map bad flags -> -EINVAL");
        if base > 0 {
            let pixels = base as *mut u32;
            let stride = info.stride as usize;
            let x0 = (info.width as usize).saturating_sub(4);
            let y0 = (info.height as usize).saturating_sub(4);
            let mut rb_ok = true;
            for dy in 0..4usize {
                for dx in 0..4usize {
                    let idx = (y0 + dy) * stride + x0 + dx;
                    let val = 0x0011_2233 + (dy * 4 + dx) as u32;
                    unsafe {
                        core::ptr::write_volatile(pixels.add(idx), val);
                    }
                }
            }
            for dy in 0..4usize {
                for dx in 0..4usize {
                    let idx = (y0 + dy) * stride + x0 + dx;
                    let val = 0x0011_2233 + (dy * 4 + dx) as u32;
                    if unsafe { core::ptr::read_volatile(pixels.add(idx)) } != val {
                        rb_ok = false;
                    }
                }
            }
            ctx.ok(rb_ok, "display backbuffer write/read");
            // A rect that hangs off the bottom-right edge: only its
            // in-bounds 2x2 corner is copied to the framebuffer.
            let rect = DamageRect {
                x: info.width as i32 - 2,
                y: info.height as i32 - 2,
                width: 4,
                height: 4,
            };
            ctx.eq(
                sys_display_present(&rect, 1, 0),
                0,
                "display_present clipped rect",
            );
            let off = DamageRect {
                x: info.width as i32 + 10,
                y: info.height as i32 + 10,
                width: 8,
                height: 8,
            };
            ctx.eq(
                sys_display_present(&off, 1, 0),
                0,
                "display_present offscreen rect",
            );
            ctx.eq(
                sys_display_present(0x10 as *const DamageRect, 1, 0),
                -EFAULT,
                "display_present bad pointer -> -EFAULT",
            );
            ctx.eq(
                sys_display_present(core::ptr::null(), 300, 0),
                -EINVAL,
                "display_present too many rects -> -EINVAL",
            );
            // Display range must be protected from mmap/mprotect/munmap.
            ctx.eq(
                sys_mmap(
                    base as u64,
                    4096,
                    PROT_READ | PROT_WRITE,
                    MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED,
                ),
                -EBUSY,
                "mmap onto display range -> -EBUSY",
            );
            ctx.eq(
                sys_mprotect(base as u64, 4096, PROT_READ),
                -EBUSY,
                "mprotect display range -> -EBUSY",
            );
            ctx.eq(
                sys_munmap(base as u64, 4096),
                -EBUSY,
                "munmap display range -> -EBUSY",
            );
        }
    } else {
        ctx.eq(info_res, -ENODEV, "display_info without framebuffer -> -ENODEV");
        out_str("[smoke] display unavailable, skipping display checks\n");
    }
    ctx.eq(sys_display_info(0x10 as *mut DisplayInfo), -EFAULT, "display_info bad pointer -> -EFAULT");

    let mut events = [InputEvent::default(); 4];
    let ev = sys_input_read(events.as_mut_ptr(), 4, CALL_NONBLOCK);
    ctx.ok(ev == -EAGAIN || ev >= 0, "input_read nonblocking");
    ctx.eq(
        sys_input_read(events.as_mut_ptr(), 4, 0x80),
        -EINVAL,
        "input_read bad flags -> -EINVAL",
    );
    ctx.eq(
        sys_input_read(events.as_mut_ptr(), 0, 0),
        0,
        "input_read zero max -> 0",
    );
    ctx.eq(
        sys_input_read(0x10 as *mut InputEvent, 1, CALL_NONBLOCK),
        -EFAULT,
        "input_read bad pointer -> -EFAULT",
    );

    // --- wall clock and monotonic uptime -----------------------------
    let mut clock = ClockInfo::default();
    ctx.eq(sys_clock(&mut clock), 0, "clock snapshot");
    ctx.ok(
        clock.year >= 2024 && clock.year <= 2100,
        "clock year plausible",
    );
    ctx.ok((1..=12).contains(&clock.month), "clock month 1..=12");
    ctx.ok((1..=31).contains(&clock.day), "clock day 1..=31");
    ctx.ok(
        clock.hour <= 23 && clock.minute <= 59 && clock.second <= 59,
        "clock time fields in range",
    );
    ctx.eq(clock.reserved as i64, 0, "clock reserved byte is zero");
    let mut later = ClockInfo::default();
    let mut advanced = false;
    for _ in 0..200 {
        let _ = sys_yield();
        if sys_clock(&mut later) == 0 && later.uptime_ms > clock.uptime_ms {
            advanced = true;
            break;
        }
    }
    ctx.ok(advanced, "clock uptime advances");
    ctx.eq(
        sys_clock(0x10 as *mut ClockInfo),
        -EFAULT,
        "clock bad pointer -> -EFAULT",
    );
    ctx.eq(sys_sleep(0), 0, "sleep zero returns immediately");
    let mut before = ClockInfo::default();
    let mut after = ClockInfo::default();
    ctx.eq(sys_clock(&mut before), 0, "clock before sleep");
    ctx.eq(sys_sleep(25), 0, "sleep 25 ms");
    ctx.eq(sys_clock(&mut after), 0, "clock after sleep");
    let slept = after.uptime_ms.saturating_sub(before.uptime_ms);
    ctx.ok(slept >= 20, "sleep 25 ms advances uptime by at least 20 ms");
    ctx.ok(slept < 5000, "sleep 25 ms does not stall for seconds");

    // --- channels, same process --------------------------------------
    let mut pair = ChannelPair::default();
    ctx.eq(sys_channel_create(&mut pair), 0, "channel_create");
    ctx.ok(
        pair.a >= 3 && pair.b >= 3 && pair.a != pair.b,
        "channel handles distinct",
    );
    ctx.eq(
        sys_channel_send(pair.a, b"ping".as_ptr(), 4, CALL_NONBLOCK),
        4,
        "channel_send a->b",
    );
    let mut cbuf = [0u8; 16];
    ctx.eq(
        sys_channel_recv(pair.b, cbuf.as_mut_ptr(), 16, CALL_NONBLOCK),
        4,
        "channel_recv b len",
    );
    ctx.ok(&cbuf[..4] == b"ping", "channel_recv b payload");
    ctx.eq(
        sys_channel_recv(pair.b, cbuf.as_mut_ptr(), 16, CALL_NONBLOCK),
        -EAGAIN,
        "channel_recv empty -> -EAGAIN",
    );
    ctx.eq(
        sys_channel_send(pair.b, b"pong".as_ptr(), 4, CALL_NONBLOCK),
        4,
        "channel_send b->a",
    );
    ctx.eq(
        sys_channel_recv(pair.a, cbuf.as_mut_ptr(), 16, CALL_NONBLOCK),
        4,
        "channel_recv a len",
    );
    ctx.ok(&cbuf[..4] == b"pong", "channel_recv a payload");
    ctx.eq(sys_close(pair.a), 0, "close channel endpoint a");
    ctx.eq(
        sys_channel_recv(pair.b, cbuf.as_mut_ptr(), 16, CALL_NONBLOCK),
        0,
        "channel EOF after peer close",
    );
    ctx.eq(
        sys_channel_send(pair.b, b"x".as_ptr(), 1, 0),
        -EPIPE,
        "channel send to closed peer -> -EPIPE",
    );
    ctx.eq(sys_close(pair.b), 0, "close channel endpoint b");
    ctx.eq(
        sys_channel_send(999, b"x".as_ptr(), 1, 0),
        -EBADF,
        "channel_send bad handle -> -EBADF",
    );
    ctx.eq(
        sys_channel_recv(999, cbuf.as_mut_ptr(), 16, 0),
        -EBADF,
        "channel_recv bad handle -> -EBADF",
    );
    ctx.eq(
        sys_channel_create(0x10 as *mut ChannelPair),
        -EFAULT,
        "channel_create bad pointer -> -EFAULT",
    );

    // --- spawn/wait/kill and cross-process channel stdio -------------
    let mut pair = ChannelPair::default();
    ctx.eq(sys_channel_create(&mut pair), 0, "echo channel_create");
    ctx.eq(
        sys_channel_send(pair.b, b"hello".as_ptr(), 5, CALL_NONBLOCK),
        5,
        "echo pre-queue",
    );
    let argv_echo: [*const u8; 3] = [PATH_SELF.as_ptr(), ARG_ECHO.as_ptr(), core::ptr::null()];
    let envp_empty: [*const u8; 1] = [core::ptr::null()];
    let stdio = StdioHandles {
        stdin: pair.a,
        stdout: pair.a,
        stderr: pair.a,
    };
    let echo_pid = sys_spawn(
        PATH_SELF.as_ptr(),
        argv_echo.as_ptr(),
        envp_empty.as_ptr(),
        &stdio,
        0,
    );
    ctx.ok(echo_pid > 0, "spawn --echo with channel stdio");
    if echo_pid > 0 {
        ctx.eq(sys_close(pair.a), 0, "parent closes its a endpoint");
        let mut reply = [0u8; 16];
        let n = sys_channel_recv(pair.b, reply.as_mut_ptr(), 16, 0);
        ctx.eq(n, 5, "echo child reply length");
        ctx.ok(&reply[..5] == b"hello", "echo child reply payload");
        ctx.eq(sys_close(pair.b), 0, "parent closes b -> child sees EOF");
        let mut status = 0xDEAD_u32;
        ctx.eq(
            sys_wait(echo_pid as u64, &mut status),
            echo_pid,
            "wait echo child",
        );
        ctx.eq(status as i64, 0, "echo child exit status 0");
    } else {
        let _ = sys_close(pair.a);
        let _ = sys_close(pair.b);
    }

    // --- spawn --exit7, envp, argument passing -----------------------
    let argv7: [*const u8; 3] = [PATH_SELF.as_ptr(), ARG_EXIT7.as_ptr(), core::ptr::null()];
    let envp: [*const u8; 2] = [b"XDOS=1\0".as_ptr(), core::ptr::null()];
    let mut status = 0xDEAD_u32;
    let pid7 = sys_spawn(
        PATH_SELF.as_ptr(),
        argv7.as_ptr(),
        envp.as_ptr(),
        core::ptr::null(),
        0,
    );
    ctx.ok(pid7 > 0, "spawn --exit7");
    if pid7 > 0 {
        ctx.eq(sys_wait(pid7 as u64, &mut status), pid7, "wait --exit7");
        ctx.eq(status as i64, 7, "exit status 7");
        ctx.eq(sys_wait(pid7 as u64, &mut status), -ECHILD, "re-wait reaped child -> -ECHILD");
    }

    // --- ring-3 PE32+ child through the same SYS_SPAWN path -----------
    let mut hstatus = 0xDEAD_u32;
    let hpid = sys_spawn(
        PATH_HELLO.as_ptr(),
        core::ptr::null(),
        core::ptr::null(),
        core::ptr::null(),
        0,
    );
    ctx.ok(hpid > 0, "spawn /home/admin/hello.exe");
    if hpid <= 0 {
        out_str("[smoke] hello.exe spawn errno=");
        out_i64(-hpid);
        out_str("\n");
    }
    if hpid > 0 {
        ctx.eq(
            sys_wait(hpid as u64, &mut hstatus),
            hpid,
            "wait hello.exe",
        );
        ctx.eq(hstatus as i64, 0, "hello.exe exit status 0");
    }

    ctx.eq(
        sys_spawn(PATH_MISSING.as_ptr(), core::ptr::null(), core::ptr::null(), core::ptr::null(), 0),
        -ENOENT,
        "spawn missing -> -ENOENT",
    );
    ctx.eq(
        sys_spawn(PATH_DIR.as_ptr(), core::ptr::null(), core::ptr::null(), core::ptr::null(), 0),
        -EISDIR,
        "spawn directory -> -EISDIR",
    );
    ctx.eq(
        sys_spawn(PATH_SELF.as_ptr(), core::ptr::null(), core::ptr::null(), core::ptr::null(), 1),
        -EINVAL,
        "spawn bad flags -> -EINVAL",
    );
    let bad_stdio = StdioHandles {
        stdin: 999,
        stdout: 999,
        stderr: 999,
    };
    ctx.eq(
        sys_spawn(PATH_SELF.as_ptr(), core::ptr::null(), core::ptr::null(), &bad_stdio, 0),
        -EBADF,
        "spawn bad stdio -> -EBADF",
    );
    ctx.eq(sys_wait(999_999, &mut status), -ECHILD, "wait unknown pid -> -ECHILD");

    // --- kill a yielding child ---------------------------------------
    let argv_sleep: [*const u8; 3] = [PATH_SELF.as_ptr(), ARG_SLEEP.as_ptr(), core::ptr::null()];
    let spid = sys_spawn(
        PATH_SELF.as_ptr(),
        argv_sleep.as_ptr(),
        core::ptr::null(),
        core::ptr::null(),
        0,
    );
    ctx.ok(spid > 0, "spawn --sleep");
    if spid > 0 {
        ctx.eq(sys_yield(), 0, "yield 1");
        ctx.eq(sys_yield(), 0, "yield 2");
        ctx.eq(sys_kill(spid as u64, SIGKILL), 0, "kill --sleep child");
        ctx.eq(sys_wait(spid as u64, &mut status), spid, "wait killed child");
        ctx.eq(
            status as i64,
            128 + SIGKILL as i64,
            "killed child status 137",
        );
    }
    ctx.eq(sys_kill(999_999, SIGKILL), -ESRCH, "kill unknown pid -> -ESRCH");
    ctx.eq(sys_kill(spid.max(1) as u64, 1234), -EINVAL, "kill bad signal -> -EINVAL");

    // --- ring-3 fault isolation --------------------------------------
    let argv_fault: [*const u8; 3] = [PATH_SELF.as_ptr(), ARG_FAULT.as_ptr(), core::ptr::null()];
    let fpid = sys_spawn(
        PATH_SELF.as_ptr(),
        argv_fault.as_ptr(),
        core::ptr::null(),
        core::ptr::null(),
        0,
    );
    ctx.ok(fpid > 0, "spawn --fault");
    if fpid > 0 {
        let mut fstatus = 0u32;
        ctx.eq(sys_wait(fpid as u64, &mut fstatus), fpid, "wait faulted child");
        ctx.eq(fstatus as i64, 139, "faulted child status 139");
    }

    let total_checks = ctx.pass + ctx.fail;
    out_str("[zeybros-smoke] ");
    out_str(if ctx.fail == 0 { "PASS" } else { "FAIL" });
    out_str(" checks=");
    out_i64(total_checks as i64);
    out_str(" passed=");
    out_i64(ctx.pass as i64);
    out_str(" failed=");
    out_i64(ctx.fail as i64);
    out_str("\n");
    sys_exit(if ctx.fail == 0 { 0 } else { 1 });
}

#[no_mangle]
pub extern "C" fn rust_main(argc: u64, argv: *const *const u8) -> ! {
    if argc >= 2 {
        if let Some(arg) = arg_bytes(argv, 1) {
            if arg == b"--echo".as_slice() {
                child_echo();
            }
            if arg == b"--exit7".as_slice() {
                sys_exit(7);
            }
            if arg == b"--sleep".as_slice() {
                child_sleep();
            }
            if arg == b"--fault".as_slice() {
                child_fault();
            }
        }
    }
    run_suite()
}

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    out_str("[zeybros-smoke] panic\n");
    sys_exit(101);
}
