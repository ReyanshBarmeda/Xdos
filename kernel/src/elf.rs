//! Minimal ELF64 loader (`ET_EXEC`/`ET_DYN` with fixed `PT_LOAD` addrs).
//!
//! Every loadable segment's `p_flags` are honored: `PF_W` controls
//! `PAGE_WRITABLE`, `PF_X` controls `PAGE_NO_EXECUTE`, and pages are
//! mapped writable only while the loader copies file bytes and zeroes
//! `.bss`, then locked down to their final permissions.

use crate::address_space::AddressSpace;
use crate::memory::{MapError, PAGE_SIZE};
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

const ELF_MAGIC: [u8; 4] = [0x7F, b'E', b'L', b'F'];
const PT_LOAD: u32 = 1;
const EM_X86_64: u16 = 62;
const PF_X: u32 = 1;
const PF_W: u32 = 2;

#[derive(Debug)]
pub enum ElfError {
    BadMagic,
    Not64,
    NotExec,
    WrongArch,
    BadPhdr,
    Map(MapError),
}

impl From<MapError> for ElfError {
    fn from(e: MapError) -> Self {
        ElfError::Map(e)
    }
}

#[repr(C)]
struct Elf64Ehdr {
    e_ident: [u8; 16],
    e_type: u16,
    e_machine: u16,
    e_version: u32,
    e_entry: u64,
    e_phoff: u64,
    e_shoff: u64,
    e_flags: u32,
    e_ehsize: u16,
    e_phentsize: u16,
    e_phnum: u16,
    e_shentsize: u16,
    e_shnum: u16,
    e_shstrndx: u16,
}

#[repr(C)]
struct Elf64Phdr {
    p_type: u32,
    p_flags: u32,
    p_offset: u64,
    p_vaddr: u64,
    p_paddr: u64,
    p_filesz: u64,
    p_memsz: u64,
    p_align: u64,
}

pub struct LoadedElf {
    pub entry: u64,
}

pub fn load(aspace: &mut AddressSpace, image: &[u8]) -> Result<LoadedElf, ElfError> {
    if image.len() < core::mem::size_of::<Elf64Ehdr>() {
        return Err(ElfError::BadMagic);
    }
    let ehdr = unsafe { &*(image.as_ptr() as *const Elf64Ehdr) };
    if ehdr.e_ident[..4] != ELF_MAGIC {
        return Err(ElfError::BadMagic);
    }
    if ehdr.e_ident[4] != 2 {
        return Err(ElfError::Not64);
    }
    if ehdr.e_type != 2 && ehdr.e_type != 3 {
        return Err(ElfError::NotExec);
    }
    if ehdr.e_machine != EM_X86_64 {
        return Err(ElfError::WrongArch);
    }
    if ehdr.e_phentsize as usize != core::mem::size_of::<Elf64Phdr>() {
        return Err(ElfError::BadPhdr);
    }

    let mut segments: Vec<&Elf64Phdr> = Vec::new();
    for i in 0..ehdr.e_phnum as usize {
        let off = (ehdr.e_phoff as usize)
            .checked_add(i.checked_mul(ehdr.e_phentsize as usize).ok_or(ElfError::BadPhdr)?)
            .ok_or(ElfError::BadPhdr)?;
        let end = off
            .checked_add(core::mem::size_of::<Elf64Phdr>())
            .ok_or(ElfError::BadPhdr)?;
        if end > image.len() {
            return Err(ElfError::BadPhdr);
        }
        let ph = unsafe { &*(image.as_ptr().add(off) as *const Elf64Phdr) };
        if ph.p_type != PT_LOAD || ph.p_memsz == 0 {
            continue;
        }
        if ph.p_filesz > ph.p_memsz {
            return Err(ElfError::BadPhdr);
        }
        let file_end = ph
            .p_offset
            .checked_add(ph.p_filesz)
            .ok_or(ElfError::BadPhdr)?;
        if file_end > image.len() as u64 {
            return Err(ElfError::BadPhdr);
        }
        if ph.p_vaddr.checked_add(ph.p_memsz).is_none() {
            return Err(ElfError::BadPhdr);
        }
        segments.push(ph);
    }

    // First pass: collect every page covered by a PT_LOAD and merge the
    // requested permissions (a page shared by two segments gets the union).
    let mut pages: BTreeMap<u64, (bool, bool)> = BTreeMap::new();
    for &ph in &segments {
        let start = ph.p_vaddr & !(PAGE_SIZE - 1);
        let raw_end = ph
            .p_vaddr
            .checked_add(ph.p_memsz)
            .and_then(|e| e.checked_add(PAGE_SIZE - 1))
            .ok_or(ElfError::BadPhdr)?;
        let end = raw_end & !(PAGE_SIZE - 1);
        if end <= start {
            return Err(ElfError::BadPhdr);
        }
        let writable = ph.p_flags & PF_W != 0;
        let executable = ph.p_flags & PF_X != 0;
        let mut virt = start;
        while virt < end {
            let entry = pages.entry(virt).or_insert((false, false));
            entry.0 |= writable;
            entry.1 |= executable;
            virt = virt.checked_add(PAGE_SIZE).ok_or(ElfError::BadPhdr)?;
        }
    }
    // Reject absurdly large images before allocating frames.
    if pages.len() > 32768 {
        return Err(ElfError::BadPhdr);
    }

    // Map every page writable for the loading pass; final permissions are
    // applied after all file bytes and zero fill have been written.
    for (&virt, &(_w, executable)) in &pages {
        aspace
            .alloc_user_page_with_perms(virt, true, executable)
            .map_err(ElfError::Map)?;
    }

    for &ph in &segments {
        if ph.p_filesz > 0 {
            let start = ph.p_offset as usize;
            let end = (ph.p_offset + ph.p_filesz) as usize;
            aspace.write_bytes(ph.p_vaddr, &image[start..end]);
        }
        if ph.p_memsz > ph.p_filesz {
            aspace.zero_bytes(ph.p_vaddr + ph.p_filesz, (ph.p_memsz - ph.p_filesz) as usize);
        }
    }

    for (&virt, &(writable, executable)) in &pages {
        aspace
            .set_user_page_perms(virt, writable, executable)
            .map_err(ElfError::Map)?;
    }

    Ok(LoadedElf { entry: ehdr.e_entry })
}
