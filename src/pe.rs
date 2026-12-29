//! Minimal PE32+ (Windows x86_64 `.exe`) loader with sparse image
//! mapping, base relocations and the small Win32 console/heap API set.
//!
//! Scope: freestanding console executables. The loader:
//!
//! * validates the DOS/NT/PE32+ headers, AMD64 machine type, section
//!   table and image size limits;
//! * maps only pages covered by the headers or section spans; virtual
//!   gaps between sections are never backed, headers and raw section
//!   data are copied in, and zero-fill (`.bss`) portions are mapped as
//!   zeroed pages (eagerly, within the mapped-byte limit);
//! * loads at the preferred image base when it is usable, or relocates
//!   the image to the default x64 base (`0x140000000`) by applying
//!   `IMAGE_REL_BASED_DIR64`/`HIGHLOW`/`HIGH`/`LOW` base relocations;
//! * maps a user executable stub page containing Win64 -> Xdos syscall
//!   thunks and patches the import address table (IAT).
//!
//! Supported `KERNEL32.DLL` imports (v0.4.1): the original console/heap
//! set (`GetStdHandle`, `WriteFile`, `ExitProcess`, `GetProcessHeap`,
//! `HeapAlloc`, `HeapFree`, `VirtualAlloc`, `VirtualFree`) plus console
//! I/O/mode/attribute (`WriteConsoleA/W`, `ReadFile`, `ReadConsoleA`,
//! `GetConsoleMode`, `SetConsoleMode`, `GetConsoleScreenBufferInfo`,
//! `SetConsoleTextAttribute`), process environment/paths/command line
//! (`GetCommandLineA/W`, `Get/SetEnvironmentVariableA/W`,
//! `Get/SetCurrentDirectoryA/W`, `GetModuleFileNameA`,
//! `GetStartupInfoA/W`, `GetCurrentProcessId`, `GetCurrentThreadId`),
//! files (`CreateFileA/W`, `SetFilePointer`, `GetFileSize`,
//! `CloseHandle`, `GetFileAttributesA`, `DeleteFileA`,
//! `CreateDirectoryA`, `FindFirstFileA`, `FindNextFileA`, `FindClose`),
//! errors, time and sleeping (`GetLastError`, `SetLastError`,
//! `GetTickCount`, `GetTickCount64`, `QueryPerformanceCounter`, `Sleep`,
//! `GetSystemTime`, `GetLocalTime`). Dynamic DLL loading, TLS, SEH and
//! the rest of Win32 are not supported.

use crate::address_space::AddressSpace;
use crate::memory::{MapError, PAGE_SIZE};

const DOS_MAGIC: u16 = 0x5A4D;
const PE_SIGNATURE: u32 = 0x0000_4550;
const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
const IMAGE_FILE_RELOCS_STRIPPED: u16 = 0x0001;
const PE32_PLUS_MAGIC: u16 = 0x020B;
const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;
const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;

const MAX_IMAGE_SIZE: u64 = 1024 * 1024 * 1024;
const MAX_IMAGE_MAPPED_BYTES: u64 = 128 * 1024 * 1024;
const MAX_IMAGE_PAGES: u64 = MAX_IMAGE_MAPPED_BYTES / PAGE_SIZE;
const MAX_PAGE_ENTRIES: u64 = MAX_IMAGE_PAGES * 4;
const MAX_RELOCATIONS: usize = 1_000_000;
const MAX_SECTIONS: usize = 96;
const MAX_IMPORT_DESCRIPTORS: usize = 64;
const MAX_IMPORTS_PER_DLL: usize = 256;

const USER_VA_LIMIT: u64 = 0x0000_8000_0000_0000;
const MIN_IMAGE_BASE: u64 = 0x0000_0001_0000_0000;
const DEFAULT_RELOCATED_BASE: u64 = 0x0000_0001_4000_0000;
const USER_HEAP_BASE: u64 = 0x0000_0000_9000_0000;
const USER_HEAP_LIMIT: u64 = 0x0000_0000_C000_0000;

/// Where the user-mode Win32 API thunk page is mapped. Above 1 GiB so
/// it lives in ordinary private 4 KiB page tables (not the kernel
/// identity map), below the 2 GiB stack top.
pub const STUB_BASE: u64 = 0x0000_0000_7000_0000;

/// Per-process Win32 command-line page, right after the stub page.
/// `GetCommandLineA` returns `CMDLINE_A`; `GetCommandLineW` returns
/// `CMDLINE_W`. Each half is 2 KiB (ANSI bytes / UTF-16 code units).
pub const CMDLINE_BASE: u64 = STUB_BASE + PAGE_SIZE;
pub const CMDLINE_A: u64 = CMDLINE_BASE;
pub const CMDLINE_W: u64 = CMDLINE_BASE + 0x800;

// The stub immediates below must match syscall::SYS_WIN_*.

/// Spacing between stubs in the stub page. 48 bytes leaves room for two
/// stack-argument loads, RDI/RSI save/restore and the longest stub.
const STUB_STRIDE: usize = 48;

/// Build a Win64 ABI -> Xdos syscall thunk.
///
/// Win64 integer argument registers are RCX, RDX, R8, R9, then stack
/// slots `[rsp+0x28]` and `[rsp+0x30]`. The Xdos syscall convention takes
/// up to six arguments in RDI, RSI, RDX, R10, R8, R9. RDI and RSI are
/// non-volatile in the Win64 ABI, so the thunk pushes and restores them;
/// RCX/RDX/R8/R9/R10/R11/RAX are all volatile under Win64. The 7th
/// Win32 argument (only `CreateFileA/W`'s template handle) is ignored.
const fn make_stub(syscall: u32, nargs: u8, exits: bool) -> [u8; STUB_STRIDE] {
    let mut b = [0x90u8; STUB_STRIDE];
    let mut i = 0usize;
    // Stack arguments (5th/6th) are read before pushing rdi/rsi changes
    // rsp. They are parked in r11/rax so that the incoming r8/r9 (args
    // 3/4) can be copied to rdx/r10 before r8/r9 are overwritten.
    if nargs >= 5 {
        // mov r11, [rsp+0x28]
        b[i] = 0x4C;
        b[i + 1] = 0x8B;
        b[i + 2] = 0x5C;
        b[i + 3] = 0x24;
        b[i + 4] = 0x28;
        i += 5;
    }
    if nargs >= 6 {
        // mov rax, [rsp+0x30]
        b[i] = 0x48;
        b[i + 1] = 0x8B;
        b[i + 2] = 0x44;
        b[i + 3] = 0x24;
        b[i + 4] = 0x30;
        i += 5;
    }
    if !exits {
        b[i] = 0x57; // push rdi
        b[i + 1] = 0x56; // push rsi
        i += 2;
    }
    if nargs >= 1 {
        // mov rdi, rcx
        b[i] = 0x48;
        b[i + 1] = 0x89;
        b[i + 2] = 0xCF;
        i += 3;
    }
    if nargs >= 2 {
        // mov rsi, rdx
        b[i] = 0x48;
        b[i + 1] = 0x89;
        b[i + 2] = 0xD6;
        i += 3;
    }
    if nargs >= 3 {
        // mov rdx, r8
        b[i] = 0x4C;
        b[i + 1] = 0x89;
        b[i + 2] = 0xC2;
        i += 3;
    }
    if nargs >= 4 {
        // mov r10, r9
        b[i] = 0x4D;
        b[i + 1] = 0x89;
        b[i + 2] = 0xCA;
        i += 3;
    }
    if nargs >= 5 {
        // mov r8, r11
        b[i] = 0x4D;
        b[i + 1] = 0x89;
        b[i + 2] = 0xD8;
        i += 3;
    }
    if nargs >= 6 {
        // mov r9, rax
        b[i] = 0x49;
        b[i + 1] = 0x89;
        b[i + 2] = 0xC1;
        i += 3;
    }
    // mov eax, syscall
    b[i] = 0xB8;
    b[i + 1] = (syscall & 0xFF) as u8;
    b[i + 2] = ((syscall >> 8) & 0xFF) as u8;
    b[i + 3] = 0;
    b[i + 4] = 0;
    i += 5;
    b[i] = 0x0F; // syscall
    b[i + 1] = 0x05;
    i += 2;
    if exits {
        b[i] = 0xEB; // jmp $
        b[i + 1] = 0xFE;
    } else {
        b[i] = 0x5E; // pop rsi
        b[i + 1] = 0x5F; // pop rdi
        b[i + 2] = 0xC3; // ret
    }
    b
}

struct WinApi {
    name: &'static [u8],
    stub: [u8; STUB_STRIDE],
}

const WIN_APIS: [WinApi; 50] = [
    WinApi { name: b"GetStdHandle", stub: make_stub(0x100, 1, false) },
    WinApi { name: b"WriteFile", stub: make_stub(0x101, 4, false) },
    WinApi { name: b"ExitProcess", stub: make_stub(0x102, 1, true) },
    WinApi { name: b"GetProcessHeap", stub: make_stub(0x103, 0, false) },
    WinApi { name: b"HeapAlloc", stub: make_stub(0x104, 3, false) },
    WinApi { name: b"HeapFree", stub: make_stub(0x105, 3, false) },
    WinApi { name: b"VirtualAlloc", stub: make_stub(0x106, 4, false) },
    WinApi { name: b"VirtualFree", stub: make_stub(0x107, 3, false) },
    WinApi { name: b"WriteConsoleA", stub: make_stub(0x108, 5, false) },
    WinApi { name: b"WriteConsoleW", stub: make_stub(0x109, 5, false) },
    WinApi { name: b"ReadFile", stub: make_stub(0x10A, 5, false) },
    WinApi { name: b"ReadConsoleA", stub: make_stub(0x10B, 5, false) },
    WinApi { name: b"GetConsoleMode", stub: make_stub(0x10C, 2, false) },
    WinApi { name: b"SetConsoleMode", stub: make_stub(0x10D, 2, false) },
    WinApi { name: b"GetConsoleScreenBufferInfo", stub: make_stub(0x10E, 2, false) },
    WinApi { name: b"SetConsoleTextAttribute", stub: make_stub(0x10F, 2, false) },
    WinApi { name: b"GetCommandLineA", stub: make_stub(0x110, 0, false) },
    WinApi { name: b"GetCommandLineW", stub: make_stub(0x111, 0, false) },
    WinApi { name: b"GetEnvironmentVariableA", stub: make_stub(0x112, 3, false) },
    WinApi { name: b"GetEnvironmentVariableW", stub: make_stub(0x113, 3, false) },
    WinApi { name: b"SetEnvironmentVariableA", stub: make_stub(0x114, 2, false) },
    WinApi { name: b"SetEnvironmentVariableW", stub: make_stub(0x115, 2, false) },
    WinApi { name: b"GetCurrentDirectoryA", stub: make_stub(0x116, 2, false) },
    WinApi { name: b"GetCurrentDirectoryW", stub: make_stub(0x117, 2, false) },
    WinApi { name: b"SetCurrentDirectoryA", stub: make_stub(0x118, 1, false) },
    WinApi { name: b"SetCurrentDirectoryW", stub: make_stub(0x119, 1, false) },
    WinApi { name: b"GetModuleFileNameA", stub: make_stub(0x11A, 3, false) },
    WinApi { name: b"GetStartupInfoA", stub: make_stub(0x11B, 1, false) },
    WinApi { name: b"GetStartupInfoW", stub: make_stub(0x11C, 1, false) },
    WinApi { name: b"GetCurrentProcessId", stub: make_stub(0x11D, 0, false) },
    WinApi { name: b"GetCurrentThreadId", stub: make_stub(0x11E, 0, false) },
    WinApi { name: b"CreateFileA", stub: make_stub(0x11F, 6, false) },
    WinApi { name: b"CreateFileW", stub: make_stub(0x120, 6, false) },
    WinApi { name: b"SetFilePointer", stub: make_stub(0x121, 4, false) },
    WinApi { name: b"GetFileSize", stub: make_stub(0x122, 2, false) },
    WinApi { name: b"CloseHandle", stub: make_stub(0x123, 1, false) },
    WinApi { name: b"GetFileAttributesA", stub: make_stub(0x124, 1, false) },
    WinApi { name: b"DeleteFileA", stub: make_stub(0x125, 1, false) },
    WinApi { name: b"CreateDirectoryA", stub: make_stub(0x126, 2, false) },
    WinApi { name: b"FindFirstFileA", stub: make_stub(0x127, 2, false) },
    WinApi { name: b"FindNextFileA", stub: make_stub(0x128, 2, false) },
    WinApi { name: b"FindClose", stub: make_stub(0x129, 1, false) },
    WinApi { name: b"GetLastError", stub: make_stub(0x12A, 0, false) },
    WinApi { name: b"SetLastError", stub: make_stub(0x12B, 1, false) },
    WinApi { name: b"GetTickCount", stub: make_stub(0x12C, 0, false) },
    WinApi { name: b"GetTickCount64", stub: make_stub(0x12D, 0, false) },
    WinApi { name: b"QueryPerformanceCounter", stub: make_stub(0x12E, 1, false) },
    WinApi { name: b"Sleep", stub: make_stub(0x12F, 1, false) },
    WinApi { name: b"GetSystemTime", stub: make_stub(0x130, 1, false) },
    WinApi { name: b"GetLocalTime", stub: make_stub(0x131, 1, false) },
];

#[derive(Debug)]
pub enum PeError {
    TooSmall,
    BadDosMagic,
    BadPeSignature,
    NotPe32Plus,
    WrongMachine,
    BadOptionalHeader,
    BadSection,
    UnsupportedSubsystem,
    UnsupportedImageBase,
    UnsupportedAlignment,
    ImageTooLarge,
    BadEntry,
    BadRelocation,
    UnsupportedRelocation,
    RelocationRequired,
    BadImport,
    UnsupportedDll,
    UnsupportedImport,
    UnsupportedOrdinal,
    OutOfMemory,
    Map(MapError),
}

impl From<MapError> for PeError {
    fn from(e: MapError) -> Self {
        PeError::Map(e)
    }
}

impl core::fmt::Display for PeError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            PeError::TooSmall => write!(f, "image too small"),
            PeError::BadDosMagic => write!(f, "missing MZ header"),
            PeError::BadPeSignature => write!(f, "missing PE signature"),
            PeError::NotPe32Plus => write!(f, "not a PE32+ (64-bit) image"),
            PeError::WrongMachine => write!(f, "not an x86_64 image"),
            PeError::BadOptionalHeader => write!(f, "malformed optional header"),
            PeError::BadSection => write!(f, "malformed section table"),
            PeError::UnsupportedSubsystem => {
                write!(f, "unsupported subsystem (need a console/CUI image)")
            }
            PeError::UnsupportedImageBase => write!(f, "image base outside the user address space"),
            PeError::UnsupportedAlignment => write!(f, "unsupported section alignment"),
            PeError::ImageTooLarge => write!(
                f,
                "image too large (limit: 1 GiB span, 128 MiB mapped pages)"
            ),
            PeError::BadEntry => write!(f, "entry point outside mapped image pages"),
            PeError::BadRelocation => write!(f, "malformed base relocation table"),
            PeError::UnsupportedRelocation => write!(
                f,
                "unsupported base relocation type"
            ),
            PeError::RelocationRequired => write!(
                f,
                "unsupported preferred image base and no usable base relocation table"
            ),
            PeError::BadImport => write!(f, "malformed import table"),
            PeError::UnsupportedDll => {
                write!(f, "unsupported import DLL (only KERNEL32.DLL)")
            }
            PeError::UnsupportedImport => write!(
                f,
                "unsupported import (not in the supported KERNEL32.DLL console/file API set)"
            ),
            PeError::UnsupportedOrdinal => write!(f, "ordinal imports are not supported"),
            PeError::OutOfMemory => write!(f, "out of physical memory"),
            PeError::Map(e) => write!(f, "page mapping failed: {:?}", e),
        }
    }
}

pub struct LoadedPe {
    pub entry: u64,
    pub image_base: u64,
    pub preferred_base: u64,
    pub relocations: usize,
    pub size_of_image: u64,
    pub imports: usize,
}

struct Section {
    va: u32,
    vsize: u32,
    raw_off: u32,
    raw_size: u32,
    executable: bool,
}

pub fn load(aspace: &mut AddressSpace, image: &[u8]) -> Result<LoadedPe, PeError> {
    // --- DOS header ---
    if image.len() < 0x40 {
        return Err(PeError::TooSmall);
    }
    if rd_u16(image, 0).ok_or(PeError::TooSmall)? != DOS_MAGIC {
        return Err(PeError::BadDosMagic);
    }
    let pe_off = rd_u32(image, 0x3C).ok_or(PeError::TooSmall)? as usize;
    let pe_end = pe_off.checked_add(4 + 20).ok_or(PeError::BadPeSignature)?;
    if pe_end > image.len() {
        return Err(PeError::BadPeSignature);
    }

    // --- PE signature + COFF header ---
    if rd_u32(image, pe_off).ok_or(PeError::BadPeSignature)? != PE_SIGNATURE {
        return Err(PeError::BadPeSignature);
    }
    let coff = pe_off + 4;
    if rd_u16(image, coff).ok_or(PeError::BadPeSignature)? != IMAGE_FILE_MACHINE_AMD64 {
        return Err(PeError::WrongMachine);
    }
    let section_count = rd_u16(image, coff + 2).ok_or(PeError::BadPeSignature)? as usize;
    if section_count == 0 || section_count > MAX_SECTIONS {
        return Err(PeError::BadSection);
    }
    let opt_size = rd_u16(image, coff + 16).ok_or(PeError::BadPeSignature)? as usize;
    let characteristics = rd_u16(image, coff + 18).ok_or(PeError::BadPeSignature)?;
    let opt = coff + 20;
    let opt_end = opt.checked_add(opt_size).ok_or(PeError::BadOptionalHeader)?;
    if opt_size < 112 || opt_end > image.len() {
        return Err(PeError::BadOptionalHeader);
    }

    // --- Optional header (PE32+) ---
    if rd_u16(image, opt).ok_or(PeError::BadOptionalHeader)? != PE32_PLUS_MAGIC {
        return Err(PeError::NotPe32Plus);
    }
    let entry_rva = rd_u32(image, opt + 16).ok_or(PeError::BadOptionalHeader)?;
    let image_base = rd_u64(image, opt + 24).ok_or(PeError::BadOptionalHeader)?;
    let section_alignment = rd_u32(image, opt + 32).ok_or(PeError::BadOptionalHeader)?;
    let size_image = rd_u32(image, opt + 56).ok_or(PeError::BadOptionalHeader)?;
    let size_headers = rd_u32(image, opt + 60).ok_or(PeError::BadOptionalHeader)?;
    let subsystem = rd_u16(image, opt + 68).ok_or(PeError::BadOptionalHeader)?;
    let num_dirs = rd_u32(image, opt + 108).ok_or(PeError::BadOptionalHeader)?;

    if subsystem != IMAGE_SUBSYSTEM_WINDOWS_CUI {
        return Err(PeError::UnsupportedSubsystem);
    }
    if section_alignment < PAGE_SIZE as u32 || section_alignment % PAGE_SIZE as u32 != 0 {
        return Err(PeError::UnsupportedAlignment);
    }
    if size_image == 0 || size_image as u64 > MAX_IMAGE_SIZE {
        return Err(PeError::ImageTooLarge);
    }
    if size_headers < 0x40
        || size_headers > size_image
        || size_headers as usize > image.len()
    {
        return Err(PeError::BadOptionalHeader);
    }
    if entry_rva == 0 || entry_rva >= size_image {
        return Err(PeError::BadEntry);
    }

    // Prefer the image's own base when it is in the user half, leaves
    // room for the whole image, and does not collide with Xdos's fixed
    // user-mode regions (stack, API stub page, process heap). Otherwise
    // relocate to the standard x64 base; that requires a base
    // relocation table (or fails below).
    let image_end = image_base.checked_add(size_image as u64);
    let preferred_valid = image_base >= MIN_IMAGE_BASE
        && image_base & (PAGE_SIZE - 1) == 0
        && image_end
            .map(|end| end < USER_VA_LIMIT)
            .unwrap_or(false)
        && !image_range_collides(image_base, image_end.unwrap_or(u64::MAX));
    let need_relocate = !preferred_valid;
    let actual_base = if need_relocate {
        DEFAULT_RELOCATED_BASE
    } else {
        image_base
    };
    if actual_base
        .checked_add(size_image as u64)
        .map(|end| end >= USER_VA_LIMIT)
        .unwrap_or(true)
    {
        return Err(PeError::UnsupportedImageBase);
    }

    // --- Section table ---
    let sec_table = opt_end;
    let sec_end = sec_table
        .checked_add(section_count * 40)
        .ok_or(PeError::BadSection)?;
    if sec_end > image.len() {
        return Err(PeError::BadSection);
    }
    let mut sections = alloc::vec::Vec::with_capacity(section_count);
    for i in 0..section_count {
        let off = sec_table + i * 40;
        let vsize = rd_u32(image, off + 8).ok_or(PeError::BadSection)?;
        let va = rd_u32(image, off + 12).ok_or(PeError::BadSection)?;
        let raw_size = rd_u32(image, off + 16).ok_or(PeError::BadSection)?;
        let raw_off = rd_u32(image, off + 20).ok_or(PeError::BadSection)?;
        let characteristics = rd_u32(image, off + 36).ok_or(PeError::BadSection)?;

        let span = vsize.max(raw_size) as u64;
        if span > 0 && va as u64 + span > size_image as u64 {
            return Err(PeError::BadSection);
        }
        if raw_size > 0 && raw_off as u64 + raw_size as u64 > image.len() as u64 {
            return Err(PeError::BadSection);
        }
        sections.push(Section {
            va,
            vsize,
            raw_off,
            raw_size,
            executable: characteristics & IMAGE_SCN_MEM_EXECUTE != 0,
        });
    }

    // --- Build the sparse page map (headers + every section span) ---
    let mut intervals: alloc::vec::Vec<(u32, u32, bool)> =
        alloc::vec::Vec::with_capacity(section_count + 1);
    let headers_pages_end =
        ((size_headers as u64) + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    intervals.push((0, headers_pages_end as u32, false));
    let mut total_entries = headers_pages_end / PAGE_SIZE;
    for s in &sections {
        let span = s.vsize.max(s.raw_size) as u64;
        if span == 0 {
            continue;
        }
        let start = (s.va as u64) & !(PAGE_SIZE - 1);
        let end = (s.va as u64 + span + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
        if end > MAX_IMAGE_SIZE {
            return Err(PeError::ImageTooLarge);
        }
        let pages = (end - start) / PAGE_SIZE;
        total_entries = total_entries.saturating_add(pages);
        if total_entries > MAX_PAGE_ENTRIES {
            return Err(PeError::ImageTooLarge);
        }
        intervals.push((start as u32, end as u32, s.executable));
    }

    // Bound the union of mapped pages, not just the sum of intervals.
    intervals.sort_unstable_by_key(|&(start, end, _)| (start, end));
    let mut union_pages = 0u64;
    {
        let mut i = 0usize;
        while i < intervals.len() {
            let (start, mut end, _) = intervals[i];
            i += 1;
            while i < intervals.len() && intervals[i].0 as u64 <= end as u64 {
                end = end.max(intervals[i].1);
                i += 1;
            }
            union_pages += (end - start) as u64 / PAGE_SIZE;
        }
    }
    if union_pages > MAX_IMAGE_PAGES {
        return Err(PeError::ImageTooLarge);
    }

    let mut page_entries: alloc::vec::Vec<(u32, bool)> =
        alloc::vec::Vec::with_capacity(total_entries as usize);
    for &(start, end, executable) in &intervals {
        let mut page = start;
        while page < end {
            page_entries.push((page, executable));
            page += PAGE_SIZE as u32;
        }
    }
    page_entries.sort_unstable_by_key(|&(page, _)| page);
    let mut mapped_pages: alloc::vec::Vec<(u32, bool)> =
        alloc::vec::Vec::with_capacity(page_entries.len());
    for (page, executable) in page_entries {
        if let Some(last) = mapped_pages.last_mut() {
            if last.0 == page {
                last.1 |= executable;
                continue;
            }
        }
        mapped_pages.push((page, executable));
    }

    let entry_page = entry_rva & !(PAGE_SIZE as u32 - 1);
    if !page_is_mapped(&mapped_pages, entry_page) {
        return Err(PeError::BadEntry);
    }

    // --- Map only mapped image pages at the chosen base ---
    for &(page_rva, executable) in &mapped_pages {
        aspace.alloc_user_page(actual_base + page_rva as u64, executable)?;
    }

    // Copy headers and raw section contents into the mapped pages.
    let headers_len = size_headers as usize;
    aspace.write_bytes(actual_base, &image[..headers_len]);
    for s in &sections {
        if s.raw_size == 0 {
            continue;
        }
        let lo = s.raw_off as usize;
        let hi = lo + s.raw_size as usize;
        if hi > image.len() {
            return Err(PeError::BadSection);
        }
        aspace.write_bytes(actual_base + s.va as u64, &image[lo..hi]);
    }

    // --- Data directories ---
    let dirs_off = opt + 112;
    let mut import_rva = 0u32;
    let mut import_size = 0u32;
    if num_dirs > 1 && dirs_off + 16 <= opt_end {
        import_rva = rd_u32(image, dirs_off + 8).ok_or(PeError::BadImport)?;
        import_size = rd_u32(image, dirs_off + 12).ok_or(PeError::BadImport)?;
    }
    let mut reloc_rva = 0u32;
    let mut reloc_size = 0u32;
    if num_dirs > 5 && dirs_off + 48 <= opt_end {
        reloc_rva = rd_u32(image, dirs_off + 40).ok_or(PeError::BadRelocation)?;
        reloc_size = rd_u32(image, dirs_off + 44).ok_or(PeError::BadRelocation)?;
    }

    let mut relocations = 0usize;
    if need_relocate {
        if characteristics & IMAGE_FILE_RELOCS_STRIPPED != 0
            || reloc_rva == 0
            || reloc_size == 0
        {
            return Err(PeError::RelocationRequired);
        }
        relocations = apply_relocations(
            aspace,
            image,
            &sections,
            size_headers,
            size_image,
            &mapped_pages,
            actual_base,
            image_base,
            reloc_rva,
            reloc_size,
        )?;
    }

    // --- Stub page + imports ---
    map_stub_page(aspace)?;

    let mut imports = 0usize;
    if num_dirs > 1 && dirs_off + 16 <= opt_end && import_rva != 0 && import_size != 0 {
        imports = load_imports(
            aspace,
            image,
            &sections,
            size_headers,
            &mapped_pages,
            actual_base,
            import_rva,
            import_size,
        )?;
    }

    Ok(LoadedPe {
        entry: actual_base + entry_rva as u64,
        image_base: actual_base,
        preferred_base: image_base,
        relocations,
        size_of_image: size_image as u64,
        imports,
    })
}

/// True when `[start, end)` overlaps one of the fixed user-mode regions
/// owned by the process layout (stack, API stub page, process heap).
fn image_range_collides(start: u64, end: u64) -> bool {
    let overlaps = |lo: u64, hi: u64| start < hi && lo < end;
    let stack_lo = crate::address_space::USER_STACK_TOP - crate::address_space::USER_STACK_SIZE;
    overlaps(stack_lo, crate::address_space::USER_STACK_TOP)
        || overlaps(STUB_BASE, STUB_BASE + 2 * PAGE_SIZE)
        || overlaps(USER_HEAP_BASE, USER_HEAP_LIMIT)
}

fn page_is_mapped(mapped: &[(u32, bool)], page_rva: u32) -> bool {
    mapped
        .binary_search_by_key(&page_rva, |&(page, _)| page)
        .is_ok()
}

fn mapped_range_ok(mapped: &[(u32, bool)], rva: u32, width: u32) -> bool {
    let Some(last) = rva.checked_add(width - 1) else {
        return false;
    };
    let mut page = rva & !(PAGE_SIZE as u32 - 1);
    let last_page = last & !(PAGE_SIZE as u32 - 1);
    loop {
        if !page_is_mapped(mapped, page) {
            return false;
        }
        if page == last_page {
            return true;
        }
        page += PAGE_SIZE as u32;
    }
}

/// Apply PE base relocations when the image is loaded away from its
/// preferred `image_base`. Supports ABSOLUTE, HIGH, LOW, HIGHLOW and
/// DIR64 entries; returns the number of non-padding fixups applied.
#[allow(clippy::too_many_arguments)]
fn apply_relocations(
    aspace: &AddressSpace,
    image: &[u8],
    sections: &[Section],
    size_headers: u32,
    size_image: u32,
    mapped_pages: &[(u32, bool)],
    actual_base: u64,
    preferred_base: u64,
    reloc_rva: u32,
    reloc_size: u32,
) -> Result<usize, PeError> {
    let directory_end = reloc_rva
        .checked_add(reloc_size)
        .ok_or(PeError::BadRelocation)?;
    if directory_end > size_image {
        return Err(PeError::BadRelocation);
    }
    let delta = actual_base.wrapping_sub(preferred_base);
    let mut applied = 0usize;
    let mut block_rva = reloc_rva;

    while block_rva < directory_end {
        let remaining = directory_end - block_rva;
        if remaining < 8 {
            return Err(PeError::BadRelocation);
        }
        let header =
            rva_slice(image, sections, size_headers, block_rva, 8).ok_or(PeError::BadRelocation)?;
        let page_rva = rd_u32(header, 0).ok_or(PeError::BadRelocation)?;
        let block_size = rd_u32(header, 4).ok_or(PeError::BadRelocation)?;
        if block_size < 8 || block_size % 4 != 0 || block_size > remaining {
            return Err(PeError::BadRelocation);
        }
        let entry_count = ((block_size - 8) / 2) as usize;
        let entries: &[u8] = if entry_count == 0 {
            &[]
        } else {
            let entries_rva = block_rva.checked_add(8).ok_or(PeError::BadRelocation)?;
            let entries_len = (entry_count * 2) as u32;
            rva_slice(image, sections, size_headers, entries_rva, entries_len)
                .ok_or(PeError::BadRelocation)?
        };

        for i in 0..entry_count {
            let raw = rd_u16(entries, i * 2).ok_or(PeError::BadRelocation)?;
            let kind = (raw >> 12) as u8;
            let offset = (raw & 0x0FFF) as u32;
            if kind == 0 {
                continue; // IMAGE_REL_BASED_ABSOLUTE padding
            }
            let width: u32 = match kind {
                1 | 2 => 2,  // HIGH / LOW
                3 => 4,      // HIGHLOW
                10 => 8,     // DIR64
                _ => return Err(PeError::UnsupportedRelocation),
            };
            let target_rva = page_rva.checked_add(offset).ok_or(PeError::BadRelocation)?;
            if target_rva
                .checked_add(width)
                .map(|end| end > size_image)
                .unwrap_or(true)
                || !mapped_range_ok(mapped_pages, target_rva, width)
            {
                return Err(PeError::BadRelocation);
            }
            let target_va = actual_base + target_rva as u64;
            match kind {
                1 => {
                    let mut b = [0u8; 2];
                    aspace.read_bytes(target_va, &mut b);
                    let v = u16::from_le_bytes(b).wrapping_add((delta >> 16) as u16);
                    aspace.write_bytes(target_va, &v.to_le_bytes());
                }
                2 => {
                    let mut b = [0u8; 2];
                    aspace.read_bytes(target_va, &mut b);
                    let v = u16::from_le_bytes(b).wrapping_add(delta as u16);
                    aspace.write_bytes(target_va, &v.to_le_bytes());
                }
                3 => {
                    let mut b = [0u8; 4];
                    aspace.read_bytes(target_va, &mut b);
                    let v = u32::from_le_bytes(b).wrapping_add(delta as u32);
                    aspace.write_bytes(target_va, &v.to_le_bytes());
                }
                10 => {
                    let mut b = [0u8; 8];
                    aspace.read_bytes(target_va, &mut b);
                    let v = u64::from_le_bytes(b).wrapping_add(delta);
                    aspace.write_bytes(target_va, &v.to_le_bytes());
                }
                _ => unreachable!(),
            }
            applied += 1;
            if applied > MAX_RELOCATIONS {
                return Err(PeError::BadRelocation);
            }
        }
        block_rva = block_rva
            .checked_add(block_size)
            .ok_or(PeError::BadRelocation)?;
    }

    Ok(applied)
}

fn map_stub_page(aspace: &mut AddressSpace) -> Result<(), PeError> {
    aspace.alloc_user_page(STUB_BASE, true)?;
    for (i, api) in WIN_APIS.iter().enumerate() {
        aspace.write_bytes(STUB_BASE + (i * STUB_STRIDE) as u64, &api.stub);
    }
    Ok(())
}

fn api_stub(name: &[u8]) -> Option<u64> {
    for (i, api) in WIN_APIS.iter().enumerate() {
        if name == api.name {
            return Some(STUB_BASE + (i * STUB_STRIDE) as u64);
        }
    }
    None
}

fn rva_to_offset(sections: &[Section], size_headers: u32, rva: u32) -> Option<usize> {
    if rva < size_headers {
        return Some(rva as usize);
    }
    for s in sections {
        let span = s.vsize.max(s.raw_size);
        if rva >= s.va && rva - s.va < span {
            let delta = rva - s.va;
            if delta < s.raw_size {
                return Some(s.raw_off as usize + delta as usize);
            }
            return None;
        }
    }
    None
}

/// Return `len` raw bytes starting at `rva`, requiring the whole slice
/// to lie inside the headers or one section's raw data.
fn rva_slice<'a>(
    image: &'a [u8],
    sections: &[Section],
    size_headers: u32,
    rva: u32,
    len: u32,
) -> Option<&'a [u8]> {
    let end_rva = rva.checked_add(len)?;
    let off = rva_to_offset(sections, size_headers, rva)?;
    let end_off = (off as u64).checked_add(len as u64)?;
    if end_off > image.len() as u64 {
        return None;
    }
    if rva < size_headers {
        if end_rva > size_headers {
            return None;
        }
    } else {
        let mut found = false;
        for s in sections {
            if rva >= s.va {
                let delta = (rva - s.va) as u64;
                if delta < s.raw_size as u64 {
                    if delta + len as u64 > s.raw_size as u64 {
                        return None;
                    }
                    found = true;
                    break;
                }
            }
        }
        if !found {
            return None;
        }
    }
    Some(&image[off as usize..end_off as usize])
}

/// Return a NUL-terminated ASCII string starting at `rva`, requiring the
/// entire string (including its terminator, at most `max_len` bytes) to
/// stay inside the headers or one section's raw data.
fn rva_cstr<'a>(
    image: &'a [u8],
    sections: &[Section],
    size_headers: u32,
    rva: u32,
    max_len: usize,
) -> Option<&'a [u8]> {
    let (start, region_end) = if rva < size_headers {
        (rva as usize, size_headers as usize)
    } else {
        let mut region = None;
        for s in sections {
            let span = s.vsize.max(s.raw_size);
            if rva >= s.va && rva - s.va < span {
                let delta = (rva - s.va) as usize;
                if delta < s.raw_size as usize {
                    region = Some((
                        s.raw_off as usize + delta,
                        s.raw_off as usize + s.raw_size as usize,
                    ));
                }
                break;
            }
        }
        region?
    };
    let end = region_end.min(image.len());
    if start >= end {
        return None;
    }
    let slice = &image[start..end];
    let scan = &slice[..slice.len().min(max_len + 1)];
    let len = scan.iter().position(|&b| b == 0)?;
    if len > max_len {
        return None;
    }
    Some(&slice[..len])
}

#[allow(clippy::too_many_arguments)]
fn load_imports(
    aspace: &AddressSpace,
    image: &[u8],
    sections: &[Section],
    size_headers: u32,
    mapped_pages: &[(u32, bool)],
    image_base: u64,
    import_rva: u32,
    import_size: u32,
) -> Result<usize, PeError> {
    let mut resolved = 0usize;
    let import_end = import_rva
        .checked_add(import_size)
        .ok_or(PeError::BadImport)?;

    for i in 0..MAX_IMPORT_DESCRIPTORS {
        let desc_rva = import_rva
            .checked_add((i * 20) as u32)
            .ok_or(PeError::BadImport)?;
        let desc_end = desc_rva.checked_add(20).ok_or(PeError::BadImport)?;
        if desc_end > import_end {
            return Err(PeError::BadImport);
        }
        let desc = rva_slice(image, sections, size_headers, desc_rva, 20)
            .ok_or(PeError::BadImport)?;
        let oft = rd_u32(desc, 0).ok_or(PeError::BadImport)?;
        let name_rva = rd_u32(desc, 12).ok_or(PeError::BadImport)?;
        let ft = rd_u32(desc, 16).ok_or(PeError::BadImport)?;

        if oft == 0 && name_rva == 0 && ft == 0 {
            break; // null terminator descriptor
        }
        if oft == 0 || name_rva == 0 || ft == 0 {
            return Err(PeError::BadImport);
        }

        let dll = rva_cstr(image, sections, size_headers, name_rva, 64)
            .ok_or(PeError::BadImport)?;
        if !dll.eq_ignore_ascii_case(b"kernel32.dll") {
            return Err(PeError::UnsupportedDll);
        }

        for j in 0..MAX_IMPORTS_PER_DLL {
            let int_rva = oft
                .checked_add((j * 8) as u32)
                .ok_or(PeError::BadImport)?;
            let iat_rva = ft
                .checked_add((j * 8) as u32)
                .ok_or(PeError::BadImport)?;
            let thunk_entry = rva_slice(image, sections, size_headers, int_rva, 8)
                .ok_or(PeError::BadImport)?;
            let thunk = rd_u64(thunk_entry, 0).ok_or(PeError::BadImport)?;
            if thunk == 0 {
                break;
            }
            if thunk & (1 << 63) != 0 {
                return Err(PeError::UnsupportedOrdinal);
            }
            if thunk > u32::MAX as u64 {
                return Err(PeError::BadImport);
            }
            let hint_rva = thunk as u32;
            let name_rva = hint_rva
                .checked_add(2)
                .ok_or(PeError::UnsupportedImport)?;
            let func = rva_cstr(image, sections, size_headers, name_rva, 128)
                .ok_or(PeError::UnsupportedImport)?;
            let stub = api_stub(func).ok_or(PeError::UnsupportedImport)?;

            // IAT entries must lie in mapped section raw data; the
            // patched slot is guaranteed present and writable by the
            // loader's mapped-page table.
            if !mapped_range_ok(mapped_pages, iat_rva, 8) {
                return Err(PeError::BadImport);
            }
            let iat_va = image_base + iat_rva as u64;
            aspace.write_bytes(iat_va, &stub.to_le_bytes());
            resolved += 1;
        }
    }

    Ok(resolved)
}

fn rd_u16(data: &[u8], off: usize) -> Option<u16> {
    let end = off.checked_add(2)?;
    if end > data.len() {
        return None;
    }
    Some(u16::from_le_bytes([data[off], data[off + 1]]))
}

fn rd_u32(data: &[u8], off: usize) -> Option<u32> {
    let end = off.checked_add(4)?;
    if end > data.len() {
        return None;
    }
    Some(u32::from_le_bytes([
        data[off],
        data[off + 1],
        data[off + 2],
        data[off + 3],
    ]))
}

fn rd_u64(data: &[u8], off: usize) -> Option<u64> {
    let end = off.checked_add(8)?;
    if end > data.len() {
        return None;
    }
    Some(u64::from_le_bytes([
        data[off],
        data[off + 1],
        data[off + 2],
        data[off + 3],
        data[off + 4],
        data[off + 5],
        data[off + 6],
        data[off + 7],
    ]))
}
