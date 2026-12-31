//! Syscall numbers and shared error codes for the Xdos kernel ABI.
//!
//! Native syscalls use the low numbers, keeping Linux's numbering where a
//! matching call exists so the mental model stays familiar. Win64 API
//! thunk syscalls (used by the PE loader's stub page) live in
//! `0x100..=0x131`, one per emulated `KERNEL32.DLL` function, and the
//! Zeybros desktop/IPC calls live in `0x200..`.
//!
//! All syscalls return either a non-negative result or `-errno`.

// --- Process and descriptor syscalls ---------------------------------
pub const SYS_WRITE: u64 = 1;
pub const SYS_READ: u64 = 2;
pub const SYS_YIELD: u64 = 3;
pub const SYS_OPEN: u64 = 5;
pub const SYS_CLOSE: u64 = 6;
pub const SYS_MMAP: u64 = 9;
pub const SYS_MPROTECT: u64 = 10;
pub const SYS_MUNMAP: u64 = 11;
pub const SYS_IPC_SEND: u64 = 24;
pub const SYS_IPC_RECV: u64 = 25;
pub const SYS_GETPID: u64 = 39;
/// `spawn(path_ptr, argv_ptr, envp_ptr, stdio_ptr, flags) -> pid`
pub const SYS_SPAWN: u64 = 56;
/// `exit(status)`: never returns.
pub const SYS_EXIT: u64 = 60;
/// `wait(pid, status_ptr) -> pid`: blocks until a child exits.
pub const SYS_WAIT: u64 = 61;
/// `kill(pid, sig) -> 0`
pub const SYS_KILL: u64 = 62;

// --- Channels (byte streams between processes) -----------------------
/// `channel_create(pair_ptr) -> 0`, writes `[endpoint_a, endpoint_b]`.
pub const SYS_CHANNEL_CREATE: u64 = 64;
/// `channel_send(handle, buf_ptr, len, flags) -> bytes written`
pub const SYS_CHANNEL_SEND: u64 = 65;
/// `channel_recv(handle, buf_ptr, len, flags) -> bytes read` (0 = EOF)
pub const SYS_CHANNEL_RECV: u64 = 66;

// --- Display and input (Zeybros compositor) --------------------------
/// `display_info(info_ptr) -> 0`
pub const SYS_DISPLAY_INFO: u64 = 0x200;
/// `display_map(flags) -> user virtual address of the 32bpp backbuffer`
pub const SYS_DISPLAY_MAP: u64 = 0x201;
/// `display_present(rects_ptr, count, flags) -> 0`
pub const SYS_DISPLAY_PRESENT: u64 = 0x202;
/// `input_read(events_ptr, max_events, flags) -> event count`
pub const SYS_INPUT_READ: u64 = 0x203;
/// `clock(info_ptr) -> 0`: monotonic uptime and wall-clock time.
pub const SYS_CLOCK: u64 = 0x204;
/// `open_flags(path_ptr, flags) -> fd`: open or create a file.
pub const SYS_OPEN_FLAGS: u64 = 0x205;
/// `stat(path_ptr, info_ptr) -> 0`: file metadata and modification time.
pub const SYS_STAT: u64 = 0x206;
/// `readdir(path_ptr, index, buf_ptr, buf_len) -> name length`, 0 at the
/// end of the directory, or `-ERANGE` when the buffer is too small.
pub const SYS_READDIR: u64 = 0x207;
/// `mkdir(path_ptr) -> 0`: create a directory.
pub const SYS_MKDIR: u64 = 0x208;
/// `unlink(path_ptr) -> 0`: remove a file.
pub const SYS_UNLINK: u64 = 0x209;
/// `rmdir(path_ptr) -> 0`: remove an empty directory.
pub const SYS_RMDIR: u64 = 0x20A;
/// `rename(old_path_ptr, new_path_ptr) -> 0`: move or rename an entry.
pub const SYS_RENAME: u64 = 0x20B;
/// `sleep(ms) -> 0`: block until at least `ms` milliseconds have elapsed.
pub const SYS_SLEEP: u64 = 0x20C;

// --- File open flags (SYS_OPEN_FLAGS) --------------------------------
/// Access mode mask; the low two bits select read/write access.
pub const O_ACCMODE: u64 = 0x3;
pub const O_RDONLY: u64 = 0;
pub const O_WRONLY: u64 = 1;
pub const O_RDWR: u64 = 2;
/// Create the file if it does not exist.
pub const O_CREAT: u64 = 0x40;
/// Truncate the file to zero bytes before opening (requires write access).
pub const O_TRUNC: u64 = 0x200;
/// Writes always append to the current end of the file.
pub const O_APPEND: u64 = 0x400;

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

// --- Errors: error returns are negated (e.g. `-ENOSYS`) --------------
pub const EPERM: i64 = 1;
pub const ENOENT: i64 = 2;
pub const ESRCH: i64 = 3;
pub const EINTR: i64 = 4;
pub const EIO: i64 = 5;
pub const ENOEXEC: i64 = 8;
pub const EBADF: i64 = 9;
pub const ECHILD: i64 = 10;
pub const EAGAIN: i64 = 11;
pub const ENOMEM: i64 = 12;
pub const EACCES: i64 = 13;
pub const EFAULT: i64 = 14;
pub const EBUSY: i64 = 16;
pub const EEXIST: i64 = 17;
pub const ENODEV: i64 = 19;
pub const ENOTDIR: i64 = 20;
pub const EISDIR: i64 = 21;
pub const EINVAL: i64 = 22;
pub const ENFILE: i64 = 23;
pub const EMFILE: i64 = 24;
pub const ENOSPC: i64 = 28;
pub const ESPIPE: i64 = 29;
pub const EPIPE: i64 = 32;
pub const ERANGE: i64 = 34;
pub const ENAMETOOLONG: i64 = 36;
pub const ENOSYS: i64 = 38;
pub const ENOTEMPTY: i64 = 39;
pub const EOVERFLOW: i64 = 75;
pub const ENOTSUP: i64 = 95;
pub const ETIMEDOUT: i64 = 110;

/// Signals accepted by `SYS_KILL`.
pub const SIGKILL: u64 = 9;
pub const SIGTERM: u64 = 15;

// --- Memory protection and mapping flags -----------------------------
pub const PROT_NONE: u64 = 0;
pub const PROT_READ: u64 = 1;
pub const PROT_WRITE: u64 = 2;
pub const PROT_EXEC: u64 = 4;

pub const MAP_SHARED: u64 = 0x01;
pub const MAP_PRIVATE: u64 = 0x02;
pub const MAP_FIXED: u64 = 0x10;
pub const MAP_ANONYMOUS: u64 = 0x20;

// --- Syscall option flags --------------------------------------------
/// Shared by `channel_send`/`channel_recv`/`input_read`: never block.
pub const CALL_NONBLOCK: u64 = 0x01;
/// `spawn` flags (reserved; must be 0 in ABI v1).
pub const SPAWN_FLAGS_NONE: u64 = 0;

/// Capacity in bytes of one direction of a channel.
pub const CHANNEL_CAPACITY: u64 = 64 * 1024;

/// Well-known native file descriptors for processes started with the
/// built-in console binding: stdin reads the keyboard, serial writes the
/// debug port (`write(1, ..)`), VGA writes the kernel console.
pub const FD_STDIN: u64 = 0;
pub const FD_SERIAL: u64 = 1;
pub const FD_VGA: u64 = 2;
