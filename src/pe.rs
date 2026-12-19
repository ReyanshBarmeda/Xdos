//! Minimal PE32+ (Windows x86_64 `.exe`) loader.
//!
//! Scope: small freestanding console executables linked with the
//! default x64 image base and importing a handful of `KERNEL32.DLL`
//! entry points. The loader:
//!
//! * validates the DOS/NT/PE32+ headers and AMD64 machine type;
//! * maps every page of `[ImageBase, ImageBase + SizeOfImage)` as user
//!   memory, copies headers and section raw data, and leaves the rest
//!   zeroed;
//! * maps a user executable stub page containing Win64 -> Xdos syscall
//!   thunks and patches the image's import address table (IAT);
//! * returns the entry point with its preferred image base (no base
//!   relocations are applied).
//!
//! Only three imports are implemented (`GetStdHandle`, `WriteFile`,
//! `ExitProcess`). Dynamic DLL loading, TLS, SEH, relocations and the
//! rest of Win32 are not supported.

use crate::address_space::AddressSpace;
use crate::memory::{self, MapError, PAGE_SIZE};

const DOS_MAGIC: u16 = 0x5A4D;
const PE_SIGNATURE: u32 = 0x0000_4550;
const IMAGE_FILE_MACHINE_AMD64: u16 = 0x8664;
const PE32_PLUS_MAGIC: u16 = 0x020B;
const IMAGE_SUBSYSTEM_WINDOWS_CUI: u16 = 3;
const IMAGE_SCN_MEM_EXECUTE: u32 = 0x2000_0000;

const MAX_IMAGE_SIZE: u64 = 32 * 1024 * 1024;
const MAX_SECTIONS: usize = 96;
const MAX_IMPORT_DESCRIPTORS: usize = 64;
const MAX_IMPORTS_PER_DLL: usize = 256;

/// Where the user-mode Win32 API thunk page is mapped. Above 1 GiB so
/// it lives in ordinary 4 KiB page tables (not the kernel identity map).
pub const STUB_BASE: u64 = 0x0000_0000_7000_0000;

// The stub immediates below must match syscall::SYS_WIN_* (0x100..0x102).

/// Win64 ABI thunk -> Linux-style Xdos syscall register mapping.
///
/// GetStdHandle(HANDLE nStdHandle in RCX) -> rdi=RCX, rax=0x100.
const STUB_GETSTDHANDLE: &[u8] = &[
    0x48, 0x89, 0xCF, // mov rdi, rcx
    0xB8, 0x00, 0x01, 0x00, 0x00, // mov eax, 0x100
    0x0F, 0x05, // syscall
    0xC3, // ret
];

/// WriteFile(hFile=RCX, lpBuffer=RDX, nBytes=R8, lpWritten=R9)
///          -> rdi=RCX, rsi=RDX, rdx=R8, r10=R9, rax=0x101.
const STUB_WRITEFILE: &[u8] = &[
    0x48, 0x89, 0xCF, // mov rdi, rcx
    0x48, 0x89, 0xD6, // mov rsi, rdx
    0x4C, 0x89, 0xC2, // mov rdx, r8
    0x4D, 0x89, 0xCA, // mov r10, r9
    0xB8, 0x01, 0x01, 0x00, 0x00, // mov eax, 0x101
    0x0F, 0x05, // syscall
    0xC3, // ret
];

/// ExitProcess(UINT uExitCode in RCX) -> rdi=RCX, rax=0x102.
/// The syscall never returns; `jmp $` is a safety net.
const STUB_EXITPROCESS: &[u8] = &[
    0x48, 0x89, 0xCF, // mov rdi, rcx
    0xB8, 0x02, 0x01, 0x00, 0x00, // mov eax, 0x102
    0x0F, 0x05, // syscall
    0xEB, 0xFE, // jmp $
];

struct WinApi {
    name: &'static [u8],
    stub: &'static [u8],
}

const WIN_APIS: [WinApi; 3] = [
    WinApi {
        name: b"GetStdHandle",
        stub: STUB_GETSTDHANDLE,
    },
    WinApi {
        name: b"WriteFile",
        stub: STUB_WRITEFILE,
    },
    WinApi {
        name: b"ExitProcess",
        stub: STUB_EXITPROCESS,
    },
];

/// Spacing between stubs in the stub page.
const STUB_STRIDE: u64 = 32;

static ZERO_PAGE: [u8; PAGE_SIZE as usize] = [0; PAGE_SIZE as usize];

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
            PeError::UnsupportedImageBase => write!(
                f,
                "unsupported image base (need >= 4 GiB, page aligned, below 128 TiB)"
            ),
            PeError::UnsupportedAlignment => write!(f, "unsupported section alignment"),
            PeError::ImageTooLarge => write!(f, "image too large (limit 32 MiB)"),
            PeError::BadEntry => write!(f, "entry point outside the image"),
            PeError::BadImport => write!(f, "malformed import table"),
            PeError::UnsupportedDll => {
                write!(f, "unsupported import DLL (only KERNEL32.DLL)")
            }
            PeError::UnsupportedImport => write!(
                f,
                "unsupported import (only GetStdHandle, WriteFile, ExitProcess)"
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

pub fn load(aspace: &AddressSpace, image: &[u8]) -> Result<LoadedPe, PeError> {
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
    if size_image == 0 || (size_image as u64) > MAX_IMAGE_SIZE {
        return Err(PeError::ImageTooLarge);
    }
    if size_headers < 0x40
        || size_headers > size_image
        || size_headers as usize > image.len()
    {
        return Err(PeError::BadOptionalHeader);
    }
    // User mappings cannot subdivide the kernel's low 1 GiB 2 MiB huge
    // pages, and the stub page sits at 1.75 GiB / stack at 2 GiB.
    // Requiring ImageBase >= 4 GiB keeps every image clear of both and
    // matches the normal Windows x64 default of 0x140000000.
    if image_base < 0x1_0000_0000
        || image_base & (PAGE_SIZE - 1) != 0
        || image_base >= 0x0000_8000_0000_0000
    {
        return Err(PeError::UnsupportedImageBase);
    }
    let image_end = image_base
        .checked_add(size_image as u64)
        .ok_or(PeError::UnsupportedImageBase)?;
    if image_end >= 0x0000_8000_0000_0000 {
        return Err(PeError::UnsupportedImageBase);
    }
    if entry_rva == 0 || entry_rva >= size_image {
        return Err(PeError::BadEntry);
    }
    if image_base + entry_rva as u64 >= image_end {
        return Err(PeError::BadEntry);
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

    // --- Map image pages (all writable for copying, NX unless a section
    //     covering the page asks for execute) and fill contents. ---
    let aligned_size = ((size_image as u64) + PAGE_SIZE - 1) & !(PAGE_SIZE - 1);
    let page_count = aligned_size / PAGE_SIZE;
    if aligned_size > MAX_IMAGE_SIZE {
        return Err(PeError::ImageTooLarge);
    }
    for i in 0..page_count {
        let va = image_base + i * PAGE_SIZE;
        let page_lo = (i * PAGE_SIZE) as u32;
        let page_hi = page_lo + PAGE_SIZE as u32;
        let executable = sections.iter().any(|s| {
            if !s.executable {
                return false;
            }
            let lo = s.va;
            let hi = s.va.saturating_add(s.vsize.max(s.raw_size));
            lo < page_hi && hi > page_lo
        });
        let frame = memory::FRAME_ALLOCATOR
            .lock()
            .allocate()
            .ok_or(PeError::OutOfMemory)?;
        aspace.map_user(va, frame, executable)?;
        aspace.write_bytes(va, &ZERO_PAGE);
    }

    let headers_len = (size_headers as usize).min(image.len());
    aspace.write_bytes(image_base, &image[..headers_len]);
    for s in &sections {
        if s.raw_size == 0 {
            continue;
        }
        let lo = s.raw_off as usize;
        let hi = lo + s.raw_size as usize;
        if hi > image.len() {
            return Err(PeError::BadSection);
        }
        aspace.write_bytes(image_base + s.va as u64, &image[lo..hi]);
    }

    // --- Stub page + imports ---
    map_stub_page(aspace)?;

    let mut imports = 0usize;
    let dirs_off = opt + 112;
    if num_dirs > 1 && dirs_off + 16 <= opt_end {
        let import_rva = rd_u32(image, dirs_off + 8).ok_or(PeError::BadImport)?;
        let import_size = rd_u32(image, dirs_off + 12).ok_or(PeError::BadImport)?;
        if import_rva != 0 && import_size != 0 {
            imports = load_imports(
                aspace,
                image,
                &sections,
                size_headers,
                image_base,
                import_rva,
            )?;
        }
    }

    Ok(LoadedPe {
        entry: image_base + entry_rva as u64,
        image_base,
        size_of_image: size_image as u64,
        imports,
    })
}

fn map_stub_page(aspace: &AddressSpace) -> Result<(), PeError> {
    let frame = memory::FRAME_ALLOCATOR
        .lock()
        .allocate()
        .ok_or(PeError::OutOfMemory)?;
    aspace.map_user(STUB_BASE, frame, true)?;
    aspace.write_bytes(STUB_BASE, &ZERO_PAGE);
    for (i, api) in WIN_APIS.iter().enumerate() {
        aspace.write_bytes(STUB_BASE + i as u64 * STUB_STRIDE, api.stub);
    }
    Ok(())
}

fn api_stub(name: &[u8]) -> Option<u64> {
    for (i, api) in WIN_APIS.iter().enumerate() {
        if name == api.name {
            return Some(STUB_BASE + i as u64 * STUB_STRIDE);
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

fn read_cstr(image: &[u8], off: usize, max_len: usize) -> Option<&[u8]> {
    let end = off.checked_add(max_len)?.min(image.len());
    if off >= end {
        return None;
    }
    let slice = &image[off..end];
    let len = slice.iter().position(|&b| b == 0)?;
    Some(&slice[..len])
}

fn load_imports(
    aspace: &AddressSpace,
    image: &[u8],
    sections: &[Section],
    size_headers: u32,
    image_base: u64,
    import_rva: u32,
) -> Result<usize, PeError> {
    let mut resolved = 0usize;

    for i in 0..MAX_IMPORT_DESCRIPTORS {
        let desc_rva = import_rva
            .checked_add((i * 20) as u32)
            .ok_or(PeError::BadImport)?;
        let desc_off =
            rva_to_offset(sections, size_headers, desc_rva).ok_or(PeError::BadImport)?;
        let oft = rd_u32(image, desc_off).ok_or(PeError::BadImport)?;
        let name_rva = rd_u32(image, desc_off + 12).ok_or(PeError::BadImport)?;
        let ft = rd_u32(image, desc_off + 16).ok_or(PeError::BadImport)?;

        if oft == 0 && name_rva == 0 && ft == 0 {
            break; // null terminator descriptor
        }
        if oft == 0 || name_rva == 0 || ft == 0 {
            return Err(PeError::BadImport);
        }

        let dll_off = rva_to_offset(sections, size_headers, name_rva)
            .ok_or(PeError::BadImport)?;
        let dll = read_cstr(image, dll_off, 64).ok_or(PeError::BadImport)?;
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
            let int_off =
                rva_to_offset(sections, size_headers, int_rva).ok_or(PeError::BadImport)?;
            let thunk = rd_u64(image, int_off).ok_or(PeError::BadImport)?;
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
            let name_off = rva_to_offset(sections, size_headers, hint_rva)
                .and_then(|off| off.checked_add(2))
                .ok_or(PeError::BadImport)?;
            let func = read_cstr(image, name_off, 128).ok_or(PeError::UnsupportedImport)?;
            let stub = api_stub(func).ok_or(PeError::UnsupportedImport)?;

            // IAT entries must lie in section raw data; section bounds
            // were validated against SizeOfImage, so the mapped VA is
            // guaranteed to be present.
            rva_to_offset(sections, size_headers, iat_rva).ok_or(PeError::BadImport)?;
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
