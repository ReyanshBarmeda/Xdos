//! Processes — address space + user/kernel mode metadata.

use crate::address_space::AddressSpace;
use crate::elf::{load, ElfError};
use crate::gdt::USER_DATA_SELECTOR;
use crate::memory::{MapError, PAGE_SIZE};
use crate::pe::{self, PeError};
use crate::scheduler;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};

static NEXT_PID: AtomicU64 = AtomicU64::new(2);

extern "C" {
    fn enter_user_mode(entry: u64, stack: u64) -> !;
}

/// Opaque `HANDLE` returned by `GetProcessHeap` and accepted by the
/// heap API thunks.
pub const WIN32_PROCESS_HEAP: u64 = 1;

/// Win32 `INVALID_HANDLE_VALUE`.
pub const INVALID_HANDLE_VALUE: u64 = u64::MAX;

const GENERIC_READ: u32 = 0x8000_0000;
const GENERIC_WRITE: u32 = 0x4000_0000;
/// First pseudo-handle assigned to files opened by `CreateFileA/W`.
const WIN_FILE_HANDLE_START: u64 = 0x100;
/// First pseudo-handle assigned to `FindFirstFileA` searches.
const WIN_FIND_HANDLE_START: u64 = 0x1000_0000;

const ERR_FILE_NOT_FOUND: u32 = 2;
const ERR_PATH_NOT_FOUND: u32 = 3;
const ERR_ACCESS_DENIED: u32 = 5;
const ERR_INVALID_HANDLE: u32 = 6;
const ERR_NO_MORE_FILES: u32 = 18;
const ERR_FILE_EXISTS: u32 = 80;
const ERR_INVALID_PARAMETER: u32 = 87;
const ERR_DISK_FULL: u32 = 112;
const ERR_INVALID_NAME: u32 = 123;
const ERR_NEGATIVE_SEEK: u32 = 131;
const ERR_DIR_NOT_EMPTY: u32 = 145;
const ERR_ALREADY_EXISTS: u32 = 183;
const ERR_DIRECTORY: u32 = 267;

/// Win32 process startup state supplied by the shell when a PE starts.
pub struct WinStartup {
    pub module: String,
    pub cwd: String,
    pub env: BTreeMap<String, String>,
    pub text_attr: u16,
}

impl WinStartup {
    fn minimal(module: &str) -> Self {
        WinStartup {
            module: String::from(module),
            cwd: String::from("/"),
            env: BTreeMap::new(),
            text_attr: 0x07,
        }
    }
}

struct WinFileHandle {
    path: String,
    access: u32,
    pos: u64,
}

struct WinFindHandle {
    entries: Vec<crate::vfs::DirEntry>,
    index: usize,
}

const USER_HEAP_BASE: u64 = 0x0000_0000_9000_0000;
const USER_HEAP_LIMIT: u64 = 0x0000_0000_C000_0000;
const VIRTUAL_VA_MIN: u64 = 0x0000_0001_0000_0000;
const VIRTUAL_VA_LIMIT: u64 = 0x0000_8000_0000_0000;
const VIRTUAL_SEARCH_BASE: u64 = 0x0000_2000_0000_0000;
const MAX_COMMIT_SIZE: u64 = 128 * 1024 * 1024;
const MAX_RESERVE_SIZE: u64 = 1024 * 1024 * 1024;

const MEM_COMMIT: u32 = 0x1000;
const MEM_RESERVE: u32 = 0x2000;
const MEM_DECOMMIT: u32 = 0x4000;
const MEM_RELEASE: u32 = 0x8000;

const HEAP_ZERO_MEMORY: u32 = 0x0000_0008;

pub struct Process {
    pub pid: u64,
    pub name: &'static str,
    pub kind: crate::task::TaskKind,
    pub address_space: AddressSpace,
    pub user_entry: u64,
    pub user_stack: u64,
    // --- Minimal Win32 user-memory state ---
    /// Reserved `VirtualAlloc` ranges as `(base, end)` (page aligned).
    reservations: Vec<(u64, u64)>,
    /// Next candidate base for `VirtualAlloc(NULL, ...)`.
    valloc_next: u64,
    /// Bump frontier of the process heap arena.
    heap_next: u64,
    /// Free heap blocks as `(address, size)`, kept sorted/coalesced.
    heap_free: Vec<(u64, u64)>,
    /// Live heap blocks keyed by returned address -> aligned size.
    heap_live: BTreeMap<u64, u64>,
    // --- Win32 per-process runtime state (v0.4.1) ---
    win_last_error: u32,
    win_cwd: String,
    win_module: String,
    win_env: BTreeMap<String, String>,
    win_console_in_mode: u32,
    win_console_out_mode: u32,
    win_text_attr: u16,
    win_files: BTreeMap<u64, WinFileHandle>,
    win_finds: BTreeMap<u64, WinFindHandle>,
    win_next_file: u64,
    win_next_find: u64,
}

impl Process {
    pub fn spawn_kernel_thread(
        name: &'static str,
        entry: extern "C" fn(u64) -> !,
        arg: u64,
    ) -> Result<u64, crate::memory::MapError> {
        let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
        scheduler::spawn_with_pid(
            pid,
            name,
            entry,
            arg,
            crate::task::TaskKind::KernelThread,
            0,
            core::ptr::null_mut(),
        )?;
        Ok(pid)
    }

    pub fn spawn_elf(name: &'static str, image: &'static [u8]) -> Result<u64, ElfError> {
        scheduler::reap_pending();
        let mut aspace = AddressSpace::new().map_err(ElfError::Map)?;
        let loaded = load(&mut aspace, image)?;
        let stack = aspace.map_user_stack().map_err(ElfError::Map)?;
        let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);

        let proc = Process::new_user(
            pid,
            name,
            aspace,
            loaded.entry,
            stack,
            WinStartup::minimal(name),
        );

        scheduler::spawn_user_process(proc)?;
        Ok(pid)
    }

    /// Load a PE32+ `.exe` into a fresh address space and schedule it as
    /// a ring-3 user process. Returns the metadata the shell reports.
    pub fn spawn_pe(
        name: &'static str,
        image: &[u8],
        cmdline: &str,
        startup: WinStartup,
    ) -> Result<PeProcess, PeError> {
        scheduler::reap_pending();
        let mut aspace = AddressSpace::new().map_err(PeError::Map)?;
        let loaded = pe::load(&mut aspace, image)?;
        let stack_top = aspace.map_user_stack().map_err(PeError::Map)?;

        // Command-line page: ANSI bytes then UTF-16LE, each half 2 KiB.
        let (cmd_a, cmd_w) = encode_cmdline(cmdline);
        aspace
            .alloc_user_page(pe::CMDLINE_BASE, false)
            .map_err(PeError::Map)?;
        aspace.write_bytes(pe::CMDLINE_A, &cmd_a);
        aspace.write_bytes(pe::CMDLINE_W, &cmd_w);

        // Windows x64 functions expect RSP % 16 == 8 on entry, as if a
        // CALL had just pushed a return address. Seed that slot with 0.
        let entry_rsp = stack_top - 8;
        aspace.write_bytes(entry_rsp, &[0u8; 8]);

        let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
        let proc = Process::new_user(pid, name, aspace, loaded.entry, entry_rsp, startup);

        scheduler::spawn_user_process(proc).map_err(PeError::Map)?;
        Ok(PeProcess {
            pid,
            entry: loaded.entry,
            image_base: loaded.image_base,
            preferred_base: loaded.preferred_base,
            relocations: loaded.relocations,
            size_of_image: loaded.size_of_image,
            imports: loaded.imports,
        })
    }

    fn new_user(
        pid: u64,
        name: &'static str,
        address_space: AddressSpace,
        user_entry: u64,
        user_stack: u64,
        startup: WinStartup,
    ) -> Self {
        Process {
            pid,
            name,
            kind: crate::task::TaskKind::User,
            address_space,
            user_entry,
            user_stack,
            reservations: Vec::new(),
            valloc_next: VIRTUAL_SEARCH_BASE,
            heap_next: USER_HEAP_BASE,
            heap_free: Vec::new(),
            heap_live: BTreeMap::new(),
            win_last_error: 0,
            win_cwd: startup.cwd,
            win_module: startup.module,
            win_env: startup.env,
            // ENABLE_PROCESSED_INPUT | ENABLE_LINE_INPUT | ENABLE_ECHO_INPUT
            win_console_in_mode: 0x0007,
            // ENABLE_PROCESSED_OUTPUT | ENABLE_WRAP_AT_EOL_OUTPUT
            win_console_out_mode: 0x0003,
            win_text_attr: startup.text_attr,
            win_files: BTreeMap::new(),
            win_finds: BTreeMap::new(),
            win_next_file: WIN_FILE_HANDLE_START,
            win_next_find: WIN_FIND_HANDLE_START,
        }
    }

    // -----------------------------------------------------------------
    // Minimal Win32 memory APIs (VirtualAlloc/VirtualFree, Heap*)
    // -----------------------------------------------------------------

    /// `VirtualAlloc(lpAddress, dwSize, flAllocationType, flProtect)`.
    /// Returns the base address or 0 on failure.
    pub fn win32_virtual_alloc(
        &mut self,
        address: u64,
        size: u64,
        alloc_type: u32,
        protect: u32,
    ) -> u64 {
        if size == 0 {
            return 0;
        }
        let aligned = match round_up_page(size) {
            Some(v) => v,
            None => return 0,
        };
        let want_reserve = alloc_type & MEM_RESERVE != 0;
        let want_commit = alloc_type & MEM_COMMIT != 0;
        if !want_reserve && !want_commit {
            return 0;
        }
        if alloc_type & !(MEM_RESERVE | MEM_COMMIT | 0x0020_0000) != 0 {
            // Accept only reserve/commit (MEM_WRITE_WATCH is ignored).
            return 0;
        }
        if want_reserve && aligned > MAX_RESERVE_SIZE {
            return 0;
        }
        if want_commit && aligned > MAX_COMMIT_SIZE {
            return 0;
        }
        let perms = if want_commit {
            match protection_perms(protect) {
                Some(p) => Some(p),
                None => return 0,
            }
        } else {
            None
        };

        if address == 0 {
            // A NULL base requires a fresh reservation.
            if !want_reserve {
                return 0;
            }
            let base = match self.find_free_virtual_range(aligned) {
                Some(v) => v,
                None => return 0,
            };
            self.reservations.push((base, base + aligned));
            if want_commit {
                let (w, x) = perms.unwrap();
                if self.map_virtual_pages(base, aligned, w, x).is_err() {
                    self.reservations.pop();
                    return 0;
                }
            }
            return base;
        }

        if address < VIRTUAL_VA_MIN
            || address & (PAGE_SIZE - 1) != 0
            || address > VIRTUAL_VA_LIMIT
        {
            return 0;
        }
        let end = match address.checked_add(aligned) {
            Some(e) if e <= VIRTUAL_VA_LIMIT => e,
            _ => return 0,
        };

        match (want_reserve, want_commit) {
            (true, _) => {
                // Reserving a fresh explicit range.
                if !self.range_is_free(address, end) {
                    return 0;
                }
                self.reservations.push((address, end));
                if want_commit {
                    let (w, x) = perms.unwrap();
                    if self.map_virtual_pages(address, aligned, w, x).is_err() {
                        self.reservations.pop();
                        return 0;
                    }
                }
                address
            }
            (false, true) => {
                // Committing pages inside an existing reservation.
                if self.reservation_containing(address, end).is_none() {
                    return 0;
                }
                let (w, x) = perms.unwrap();
                if self.map_virtual_pages(address, aligned, w, x).is_err() {
                    return 0;
                }
                address
            }
            _ => 0,
        }
    }

    /// `VirtualFree(lpAddress, dwSize, dwFreeType)` -> BOOL.
    pub fn win32_virtual_free(&mut self, address: u64, size: u64, free_type: u32) -> bool {
        match free_type {
            MEM_DECOMMIT => {
                if address < VIRTUAL_VA_MIN
                    || address & (PAGE_SIZE - 1) != 0
                    || size == 0
                {
                    return false;
                }
                let aligned = match round_up_page(size) {
                    Some(v) => v,
                    None => return false,
                };
                let end = match address.checked_add(aligned) {
                    Some(e) if e <= VIRTUAL_VA_LIMIT => e,
                    _ => return false,
                };
                if self.reservation_containing(address, end).is_none() {
                    return false;
                }
                self.address_space.free_user_range(address, aligned);
                true
            }
            MEM_RELEASE => {
                if size != 0 {
                    return false;
                }
                let Some(index) = self
                    .reservations
                    .iter()
                    .position(|&(base, _)| base == address)
                else {
                    return false;
                };
                let (base, end) = self.reservations.remove(index);
                self.address_space.free_user_range(base, end - base);
                true
            }
            _ => false,
        }
    }

    /// `GetProcessHeap()`.
    pub fn win32_get_process_heap(&self) -> u64 {
        WIN32_PROCESS_HEAP
    }

    /// `HeapAlloc(hHeap, dwFlags, dwBytes)` -> pointer or 0.
    pub fn win32_heap_alloc(&mut self, flags: u32, bytes: u64) -> u64 {
        if flags & !HEAP_ZERO_MEMORY != 0 {
            return 0;
        }
        let requested = bytes.max(1);
        let need = match requested.checked_add(15) {
            Some(v) => v & !15,
            None => return 0,
        };
        if need == 0 {
            return 0;
        }

        // First-fit reuse of a freed block, otherwise grow at the frontier.
        let mut reused = None;
        for (i, &(_, size)) in self.heap_free.iter().enumerate() {
            if size >= need {
                reused = Some(i);
                break;
            }
        }
        let (addr, from_free) = if let Some(i) = reused {
            let (addr, size) = self.heap_free.remove(i);
            if size > need {
                self.heap_free.push((addr + need, size - need));
                self.heap_free.sort_unstable_by_key(|b| b.0);
            }
            (addr, true)
        } else {
            let addr = self.heap_next;
            let end = match addr.checked_add(need) {
                Some(e) if e <= USER_HEAP_LIMIT => e,
                _ => return 0,
            };
            self.heap_next = end;
            (addr, false)
        };

        let page_start = addr & !(PAGE_SIZE - 1);
        let page_end = match (addr + need).checked_add(PAGE_SIZE - 1) {
            Some(v) => v & !(PAGE_SIZE - 1),
            None => {
                if from_free {
                    self.release_heap_block(addr, need);
                }
                return 0;
            }
        };
        let mut newly_mapped: Vec<u64> = Vec::new();
        let mut page = page_start;
        while page < page_end {
            match self.address_space.ensure_user_page(page, true, false) {
                Ok(true) => newly_mapped.push(page),
                Ok(false) => {}
                Err(_) => {
                    for p in newly_mapped {
                        self.address_space.free_user_page(p);
                    }
                    if from_free {
                        self.release_heap_block(addr, need);
                    } else {
                        self.heap_next = addr;
                    }
                    return 0;
                }
            }
            page += PAGE_SIZE;
        }

        if flags & HEAP_ZERO_MEMORY != 0 {
            self.address_space.zero_bytes(addr, need as usize);
        }
        self.heap_live.insert(addr, need);
        addr
    }

    /// `HeapFree(hHeap, dwFlags, lpMem)` -> BOOL.
    pub fn win32_heap_free(&mut self, ptr: u64) -> bool {
        if ptr == 0 {
            return true;
        }
        let Some(size) = self.heap_live.remove(&ptr) else {
            return false;
        };
        self.release_heap_block(ptr, size);
        true
    }

    fn release_heap_block(&mut self, addr: u64, size: u64) {
        self.heap_free.push((addr, size));
        self.heap_free.sort_unstable_by_key(|b| b.0);
        let mut merged: Vec<(u64, u64)> = Vec::with_capacity(self.heap_free.len());
        for (a, s) in self.heap_free.drain(..) {
            if let Some(last) = merged.last_mut() {
                if last.0.checked_add(last.1) == Some(a) {
                    last.1 = last.1.saturating_add(s);
                    continue;
                }
            }
            merged.push((a, s));
        }
        self.heap_free = merged;
    }

    fn reservation_containing(&self, start: u64, end: u64) -> Option<usize> {
        self.reservations
            .iter()
            .position(|&(base, r_end)| base <= start && end <= r_end)
    }

    fn range_is_free(&self, start: u64, end: u64) -> bool {
        // The process heap is a private bump arena, not a reservation, so
        // an explicit VirtualAlloc range must never be allowed to overlap
        // it: the heap would otherwise hand out addresses inside pages
        // that VirtualAlloc already mapped.
        if start < USER_HEAP_LIMIT && USER_HEAP_BASE < end {
            return false;
        }
        if self
            .reservations
            .iter()
            .any(|&(base, r_end)| start < r_end && base < end)
        {
            return false;
        }
        !self.address_space.any_page_mapped_in(start, end)
    }

    fn find_free_virtual_range(&mut self, size: u64) -> Option<u64> {
        let mut candidate = self.valloc_next.max(VIRTUAL_SEARCH_BASE);
        candidate = (candidate + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        loop {
            let end = candidate.checked_add(size)?;
            if end > VIRTUAL_VA_LIMIT {
                return None;
            }
            if let Some(&(base, r_end)) = self
                .reservations
                .iter()
                .find(|&&(base, r_end)| candidate < r_end && base < end)
            {
                candidate = (r_end + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
                let _ = base;
                continue;
            }
            // Walk the candidate range looking for an existing user page
            // (image, stack, explicit VirtualAlloc, etc.).
            let mut collision = None;
            let mut page = candidate;
            while page < end {
                if self.address_space.is_user_page_mapped(page) {
                    collision = Some(page);
                    break;
                }
                page += PAGE_SIZE;
            }
            if let Some(page) = collision {
                candidate = (page + 0x20_0000) & !(0x20_0000 - 1);
                continue;
            }
            self.valloc_next = end;
            return Some(candidate);
        }
    }

    fn map_virtual_pages(
        &mut self,
        base: u64,
        size: u64,
        writable: bool,
        executable: bool,
    ) -> Result<(), MapError> {
        let mut newly_mapped: Vec<u64> = Vec::new();
        let mut page = base;
        let end = base + size;
        while page < end {
            match self
                .address_space
                .ensure_user_page(page, writable, executable)
            {
                Ok(true) => newly_mapped.push(page),
                Ok(false) => {}
                Err(e) => {
                    for p in newly_mapped {
                        self.address_space.free_user_page(p);
                    }
                    return Err(e);
                }
            }
            page += PAGE_SIZE;
        }
        Ok(())
    }
}

fn encode_cmdline(cmdline: &str) -> (Vec<u8>, Vec<u8>) {
    let mut ansi = Vec::new();
    for ch in cmdline.chars() {
        let mut buf = [0u8; 4];
        let len = ch.encode_utf8(&mut buf).len();
        if ansi.len() + len > 2047 {
            break;
        }
        ansi.extend_from_slice(&buf[..len]);
    }
    ansi.push(0);

    let mut wide = Vec::new();
    for unit in cmdline.encode_utf16() {
        if wide.len() / 2 >= 1023 {
            break;
        }
        wide.extend_from_slice(&unit.to_le_bytes());
    }
    wide.extend_from_slice(&[0, 0]);
    (ansi, wide)
}

fn map_vfs_error(e: crate::vfs::VfsError) -> u32 {
    use crate::vfs::VfsError;
    match e {
        VfsError::NotFound | VfsError::NotDir => ERR_PATH_NOT_FOUND,
        VfsError::Exists => ERR_ALREADY_EXISTS,
        VfsError::IsDir | VfsError::ReadOnly => ERR_ACCESS_DENIED,
        VfsError::NotEmpty => ERR_DIR_NOT_EMPTY,
        VfsError::NoSpace => ERR_DISK_FULL,
        VfsError::InvalidName => ERR_INVALID_NAME,
    }
}

fn wants_read(access: u32) -> bool {
    access & (GENERIC_READ | 0x0001) != 0
}

fn wants_write(access: u32) -> bool {
    access & (GENERIC_WRITE | 0x0002 | 0x0004) != 0
}

impl Process {
    // -----------------------------------------------------------------
    // Win32 per-process runtime APIs (v0.4.1)
    // -----------------------------------------------------------------

    pub fn win_last_error(&self) -> u32 {
        self.win_last_error
    }

    pub fn win_set_last_error(&mut self, code: u32) {
        self.win_last_error = code;
    }

    pub fn win_cwd(&self) -> &str {
        &self.win_cwd
    }

    pub fn win_module(&self) -> &str {
        &self.win_module
    }

    /// `SetCurrentDirectoryA/W`: resolve against the process cwd and
    /// require an existing directory.
    pub fn win_set_cwd(&mut self, raw: &str) -> bool {
        if raw.trim().is_empty() {
            self.win_last_error = ERR_PATH_NOT_FOUND;
            return false;
        }
        let abs = crate::vfs::resolve_path(&self.win_cwd, raw);
        match crate::vfs::stat(&abs) {
            Some(st) if st.is_dir => {
                self.win_cwd = abs;
                true
            }
            Some(_) => {
                self.win_last_error = ERR_DIRECTORY;
                false
            }
            None => {
                self.win_last_error = ERR_PATH_NOT_FOUND;
                false
            }
        }
    }

    /// Case-insensitive environment lookup in the process's private copy.
    pub fn win_env_get(&self, name: &str) -> Option<String> {
        let key = name.to_ascii_uppercase();
        self.win_env.get(&key).cloned()
    }

    pub fn win_env_set(&mut self, name: &str, value: Option<&str>) {
        let key = name.to_ascii_uppercase();
        match value {
            Some(v) => {
                self.win_env.insert(key, String::from(v));
            }
            None => {
                self.win_env.remove(&key);
            }
        }
    }

    pub fn win_console_in_mode(&self) -> u32 {
        self.win_console_in_mode
    }

    pub fn win_console_out_mode(&self) -> u32 {
        self.win_console_out_mode
    }

    pub fn win_set_console_mode(&mut self, handle: u64, mode: u32) -> bool {
        match handle {
            0 => {
                self.win_console_in_mode = mode;
                true
            }
            1 | 2 => {
                self.win_console_out_mode = mode;
                true
            }
            _ => {
                self.win_last_error = ERR_INVALID_HANDLE;
                false
            }
        }
    }

    pub fn win_text_attr(&self) -> u16 {
        self.win_text_attr
    }

    pub fn win_set_text_attr(&mut self, attr: u16) {
        self.win_text_attr = attr;
    }

    /// `CreateFileA/W` open/create/truncate against the ramfs.
    pub fn win_create_file(&mut self, raw: &str, access: u32, disposition: u32) -> u64 {
        let path = crate::vfs::resolve_path(&self.win_cwd, raw);
        if path == "/" {
            self.win_last_error = ERR_ACCESS_DENIED;
            return INVALID_HANDLE_VALUE;
        }
        let exists = crate::vfs::stat(&path);
        let is_dir = exists.as_ref().map(|s| s.is_dir).unwrap_or(false);
        let readonly = exists
            .as_ref()
            .map(|s| s.attrs & crate::vfs::ATTR_READONLY != 0)
            .unwrap_or(false);
        let write = wants_write(access);

        let fail = |p: &mut Process, code: u32| -> u64 {
            p.win_last_error = code;
            INVALID_HANDLE_VALUE
        };

        match disposition {
            1 => {
                // CREATE_NEW
                if exists.is_some() {
                    return fail(self, ERR_FILE_EXISTS);
                }
                if let Err(e) = crate::vfs::write_file(&path, &[]) {
                    return fail(self, map_vfs_error(e));
                }
            }
            2 => {
                // CREATE_ALWAYS
                if is_dir {
                    return fail(self, ERR_ACCESS_DENIED);
                }
                if readonly && write {
                    return fail(self, ERR_ACCESS_DENIED);
                }
                if let Err(e) = crate::vfs::write_file(&path, &[]) {
                    return fail(self, map_vfs_error(e));
                }
            }
            3 => {
                // OPEN_EXISTING
                match &exists {
                    None => return fail(self, ERR_FILE_NOT_FOUND),
                    Some(st) if st.is_dir => return fail(self, ERR_ACCESS_DENIED),
                    Some(_) => {}
                }
                if write && readonly {
                    return fail(self, ERR_ACCESS_DENIED);
                }
            }
            4 => {
                // OPEN_ALWAYS
                if is_dir {
                    return fail(self, ERR_ACCESS_DENIED);
                }
                if exists.is_none() {
                    if let Err(e) = crate::vfs::write_file(&path, &[]) {
                        return fail(self, map_vfs_error(e));
                    }
                } else if write && readonly {
                    return fail(self, ERR_ACCESS_DENIED);
                }
            }
            5 => {
                // TRUNCATE_EXISTING
                match &exists {
                    None => return fail(self, ERR_FILE_NOT_FOUND),
                    Some(st) if st.is_dir => return fail(self, ERR_ACCESS_DENIED),
                    Some(_) => {}
                }
                if !write || readonly {
                    return fail(self, ERR_ACCESS_DENIED);
                }
                if let Err(e) = crate::vfs::write_file(&path, &[]) {
                    return fail(self, map_vfs_error(e));
                }
            }
            _ => return fail(self, ERR_INVALID_PARAMETER),
        }

        let handle = self.win_next_file;
        self.win_next_file += 1;
        self.win_files.insert(
            handle,
            WinFileHandle {
                path,
                access,
                pos: 0,
            },
        );
        handle
    }

    /// `CloseHandle`. Console pseudo-handles 0..=2 are a harmless no-op.
    pub fn win_close_handle(&mut self, handle: u64) -> bool {
        if handle <= 2 {
            return true;
        }
        if self.win_files.remove(&handle).is_some() || self.win_finds.remove(&handle).is_some() {
            return true;
        }
        self.win_last_error = ERR_INVALID_HANDLE;
        false
    }

    pub fn win_find_close(&mut self, handle: u64) -> bool {
        if self.win_finds.remove(&handle).is_some() {
            return true;
        }
        self.win_last_error = ERR_INVALID_HANDLE;
        false
    }

    /// `ReadFile` on a file handle: copy from the current position.
    pub fn win_read_file(&mut self, handle: u64, buf: &mut [u8]) -> Option<usize> {
        let (path, pos, readable) = match self.win_files.get(&handle) {
            Some(f) => (f.path.clone(), f.pos, wants_read(f.access)),
            None => {
                self.win_last_error = ERR_INVALID_HANDLE;
                return None;
            }
        };
        if !readable {
            self.win_last_error = ERR_ACCESS_DENIED;
            return None;
        }
        let data = match crate::vfs::read_file(&path) {
            Some(d) => d,
            None => {
                self.win_last_error = ERR_FILE_NOT_FOUND;
                return None;
            }
        };
        if pos >= data.len() as u64 {
            return Some(0);
        }
        let start = pos as usize;
        let n = (data.len() - start).min(buf.len());
        buf[..n].copy_from_slice(&data[start..start + n]);
        if let Some(f) = self.win_files.get_mut(&handle) {
            f.pos = pos + n as u64;
        }
        Some(n)
    }

    /// `WriteFile` on a file handle: overwrite/extend from the current
    /// position and persist straight into the ramfs.
    pub fn win_write_file(&mut self, handle: u64, data: &[u8]) -> Option<usize> {
        let (path, pos, writable) = match self.win_files.get(&handle) {
            Some(f) => (f.path.clone(), f.pos, wants_write(f.access)),
            None => {
                self.win_last_error = ERR_INVALID_HANDLE;
                return None;
            }
        };
        if !writable {
            self.win_last_error = ERR_ACCESS_DENIED;
            return None;
        }
        let mut content = crate::vfs::read_file(&path).unwrap_or_default();
        let start = match usize::try_from(pos) {
            Ok(v) => v,
            Err(_) => {
                self.win_last_error = ERR_DISK_FULL;
                return None;
            }
        };
        let end = match start.checked_add(data.len()) {
            Some(e) if e <= crate::vfs::VOLUME_BYTES => e,
            _ => {
                self.win_last_error = ERR_DISK_FULL;
                return None;
            }
        };
        if start > content.len() {
            content.resize(start, 0);
        }
        if start == content.len() {
            content.extend_from_slice(data);
        } else if end <= content.len() {
            content[start..end].copy_from_slice(data);
        } else {
            content.truncate(start);
            content.extend_from_slice(data);
        }
        if let Err(e) = crate::vfs::write_file(&path, &content) {
            self.win_last_error = map_vfs_error(e);
            return None;
        }
        if let Some(f) = self.win_files.get_mut(&handle) {
            f.pos = end as u64;
        }
        Some(data.len())
    }

    pub fn win_file_size(&mut self, handle: u64) -> Option<u64> {
        let path = match self.win_files.get(&handle) {
            Some(f) => f.path.clone(),
            None => {
                self.win_last_error = ERR_INVALID_HANDLE;
                return None;
            }
        };
        match crate::vfs::stat(&path) {
            Some(st) => Some(st.size as u64),
            None => {
                self.win_last_error = ERR_FILE_NOT_FOUND;
                None
            }
        }
    }

    /// `SetFilePointer` with an already-combined signed 64-bit offset.
    pub fn win_file_seek(&mut self, handle: u64, offset: i64, method: u32) -> Option<u64> {
        let (path, cur_pos) = match self.win_files.get(&handle) {
            Some(f) => (f.path.clone(), f.pos),
            None => {
                self.win_last_error = ERR_INVALID_HANDLE;
                return None;
            }
        };
        let size = crate::vfs::stat(&path).map(|s| s.size as i64).unwrap_or(0);
        let base = match method {
            0 => 0i64,
            1 => cur_pos as i64,
            2 => size,
            _ => {
                self.win_last_error = ERR_INVALID_PARAMETER;
                return None;
            }
        };
        let new_pos = match base.checked_add(offset) {
            Some(v) if v >= 0 => v,
            Some(_) => {
                self.win_last_error = ERR_NEGATIVE_SEEK;
                return None;
            }
            None => {
                self.win_last_error = ERR_INVALID_PARAMETER;
                return None;
            }
        };
        if let Some(f) = self.win_files.get_mut(&handle) {
            f.pos = new_pos as u64;
        }
        Some(new_pos as u64)
    }

    pub fn win_file_attributes(&mut self, raw: &str) -> Option<u32> {
        let abs = crate::vfs::resolve_path(&self.win_cwd, raw);
        match crate::vfs::stat(&abs) {
            Some(st) => {
                if st.is_dir {
                    let dir_attrs = st.attrs
                        & (crate::vfs::ATTR_READONLY | crate::vfs::ATTR_HIDDEN | crate::vfs::ATTR_SYSTEM);
                    return Some(0x10 | dir_attrs as u32);
                }
                let attrs = st.attrs
                    & (crate::vfs::ATTR_READONLY
                        | crate::vfs::ATTR_HIDDEN
                        | crate::vfs::ATTR_SYSTEM
                        | crate::vfs::ATTR_ARCHIVE);
                Some(if attrs == 0 { 0x80 } else { attrs as u32 })
            }
            None => {
                self.win_last_error = ERR_FILE_NOT_FOUND;
                None
            }
        }
    }

    pub fn win_delete_file(&mut self, raw: &str) -> bool {
        let abs = crate::vfs::resolve_path(&self.win_cwd, raw);
        match crate::vfs::stat(&abs) {
            None => {
                self.win_last_error = ERR_FILE_NOT_FOUND;
                return false;
            }
            Some(st) if st.is_dir => {
                self.win_last_error = ERR_ACCESS_DENIED;
                return false;
            }
            Some(_) => {}
        }
        match crate::vfs::remove_file(&abs) {
            Ok(()) => true,
            Err(e) => {
                self.win_last_error = map_vfs_error(e);
                false
            }
        }
    }

    pub fn win_create_directory(&mut self, raw: &str) -> bool {
        let abs = crate::vfs::resolve_path(&self.win_cwd, raw);
        match crate::vfs::mkdir(&abs) {
            Ok(()) => true,
            Err(crate::vfs::VfsError::Exists) => {
                self.win_last_error = ERR_ALREADY_EXISTS;
                false
            }
            Err(e) => {
                self.win_last_error = map_vfs_error(e);
                false
            }
        }
    }

    /// `FindFirstFileA`: resolve the pattern, snapshot matching entries,
    /// return the handle plus the first match.
    pub fn win_find_first(
        &mut self,
        pattern: &str,
    ) -> Result<(u64, crate::vfs::DirEntry), u32> {
        let abs = crate::vfs::resolve_path(&self.win_cwd, pattern);
        let (parent, leaf) = match crate::vfs::parent_of(&abs) {
            Some(p) => (p, String::from(crate::vfs::file_name_of(&abs))),
            None => {
                self.win_last_error = ERR_PATH_NOT_FOUND;
                return Err(ERR_PATH_NOT_FOUND);
            }
        };
        if leaf.is_empty() {
            self.win_last_error = ERR_PATH_NOT_FOUND;
            return Err(ERR_PATH_NOT_FOUND);
        }
        let pat = if leaf == "*.*" || leaf == "*" {
            "*"
        } else {
            leaf.as_str()
        };
        let entries = match crate::vfs::list_dir(&parent) {
            Ok(v) => v,
            Err(e) => {
                let code = map_vfs_error(e);
                self.win_last_error = code;
                return Err(code);
            }
        };
        let matched: Vec<crate::vfs::DirEntry> = entries
            .into_iter()
            .filter(|e| crate::vfs::wildcard_match(pat, &e.name))
            .collect();
        let Some(first) = matched.first().cloned() else {
            self.win_last_error = ERR_FILE_NOT_FOUND;
            return Err(ERR_FILE_NOT_FOUND);
        };
        let handle = self.win_next_find;
        self.win_next_find += 1;
        self.win_finds.insert(
            handle,
            WinFindHandle {
                entries: matched,
                index: 1,
            },
        );
        Ok((handle, first))
    }

    /// `FindNextFileA`. Sets error 18 when exhausted, 6 for a bad handle.
    pub fn win_find_next(&mut self, handle: u64) -> Result<Option<crate::vfs::DirEntry>, u32> {
        let Some(f) = self.win_finds.get_mut(&handle) else {
            self.win_last_error = ERR_INVALID_HANDLE;
            return Err(ERR_INVALID_HANDLE);
        };
        if f.index < f.entries.len() {
            let entry = f.entries[f.index].clone();
            f.index += 1;
            Ok(Some(entry))
        } else {
            self.win_last_error = ERR_NO_MORE_FILES;
            Ok(None)
        }
    }
}

fn round_up_page(size: u64) -> Option<u64> {
    size.checked_add(PAGE_SIZE - 1)
        .map(|v| v & !(PAGE_SIZE - 1))
}

/// Translate a Win32 `PAGE_*` protection constant into `(writable, executable)`.
fn protection_perms(protect: u32) -> Option<(bool, bool)> {
    match protect & 0xFF {
        0x02 => Some((false, false)),             // PAGE_READONLY
        0x04 | 0x08 => Some((true, false)),      // PAGE_READWRITE / WRITECOPY
        0x10 | 0x20 => Some((false, true)),      // PAGE_EXECUTE / EXECUTE_READ
        0x40 | 0x80 => Some((true, true)),       // PAGE_EXECUTE_READWRITE / WRITECOPY
        _ => None,
    }
}

/// Summary of a loaded PE32+ process.
pub struct PeProcess {
    pub pid: u64,
    pub entry: u64,
    pub image_base: u64,
    pub preferred_base: u64,
    pub relocations: usize,
    pub size_of_image: u64,
    pub imports: usize,
}

pub extern "C" fn user_process_wrapper(proc_ptr: u64) -> ! {
    user_launch_trampoline(proc_ptr as *const Process);
}

/// Trampoline task: activate process CR3 and iretq into user code.
pub(crate) fn user_launch_trampoline(proc: *const Process) -> ! {
    let proc = unsafe { &*proc };
    proc.address_space.activate();
    unsafe {
        // Load user data segments before iretq (ignored in 64-bit user except SS).
        core::arch::asm!(
            "mov ds, {ds:x}",
            "mov es, {ds:x}",
            ds = in(reg) USER_DATA_SELECTOR,
            options(nostack, preserves_flags),
        );
        enter_user_mode(proc.user_entry, proc.user_stack);
    }
}

/// Hand the process to the scheduler on the heap. The task records this
/// pointer and the scheduler frees the box (dropping the address space
/// and returning every user frame) when the task exits or faults.
pub fn leak_process_box(p: Process) -> *const Process {
    let b = alloc::boxed::Box::new(p);
    alloc::boxed::Box::into_raw(b)
}
