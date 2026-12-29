//! Syscall numbers and shared error codes for the Xdos kernel ABI.
//!
//! Native syscalls use the low numbers, keeping Linux's numbering where a
//! matching call exists so the mental model stays familiar. Win64 API
//! thunk syscalls (used by the PE loader's stub page) live in
//! `0x100..=0x131`, one per emulated `KERNEL32.DLL` function.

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

/// Error returns are negated (e.g. `-ENOSYS`).
pub const ENOSYS: i64 = 38;
pub const EINVAL: i64 = 22;
pub const EFAULT: i64 = 14;

/// Well-known native file descriptors for processes started with the
/// built-in console binding: stdin reads the keyboard, serial writes the
/// debug port (`write(1, ..)`), VGA writes the kernel console.
pub const FD_STDIN: u64 = 0;
pub const FD_SERIAL: u64 = 1;
pub const FD_VGA: u64 = 2;
