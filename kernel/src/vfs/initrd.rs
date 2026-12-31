//! Zeybros initrd (`.initrd`) parser and mount into the in-memory VFS.
//!
//! The archive is produced by `tools/make-initrd.py` and loaded by GRUB as
//! a Multiboot2 module (`module2`). Layout (all integers little-endian):
//!
//! ```text
//! header (16 bytes):
//!   magic:       [u8; 8] = "XINITRD1"
//!   entry_count: u32
//!   reserved:    u32 (0)
//! entries (entry_count times, variable length):
//!   path_len:    u16
//!   reserved:    u16 (0)
//!   data_offset: u32   byte offset of payload from archive start
//!   data_size:   u32   payload length in bytes
//!   path:        [u8; path_len]  absolute UTF-8 path starting with '/'
//! payloads:
//!   raw file bytes at the offsets named by the directory entries
//! ```
//!
//! The whole archive is validated before any file is written, so a
//! truncated or malformed module can never leave a half-mounted tree.

use super::{mkdir_all, normalize_path, write_file};
use crate::memory::phys_to_virt;
use alloc::string::String;
use alloc::vec::Vec;

const MAGIC: &[u8; 8] = b"XINITRD1";
const HEADER_LEN: usize = 16;
const ENTRY_HEADER_LEN: usize = 12;
const MAX_ENTRIES: usize = 4096;
const MAX_ARCHIVE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_PATH_LEN: usize = 512;

struct ParsedEntry {
    path: String,
    offset: usize,
    size: usize,
}

fn read_u16(data: &[u8], off: usize) -> Option<u16> {
    let bytes = data.get(off..off + 2)?;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn read_u32(data: &[u8], off: usize) -> Option<u32> {
    let bytes = data.get(off..off + 4)?;
    Some(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Parse and validate one archive image. Returns the entries and the total
/// payload size in bytes.
fn parse(data: &[u8]) -> Result<(Vec<ParsedEntry>, usize), &'static str> {
    if data.len() < HEADER_LEN {
        return Err("archive too small");
    }
    if &data[..8] != MAGIC {
        return Err("bad magic");
    }
    let count = read_u32(data, 8).ok_or("truncated header")? as usize;
    if count == 0 || count > MAX_ENTRIES {
        return Err("bad entry count");
    }
    let mut entries = Vec::with_capacity(count);
    let mut cursor = HEADER_LEN;
    let mut total_payload = 0usize;
    for _ in 0..count {
        let path_len = read_u16(data, cursor).ok_or("truncated entry")? as usize;
        let offset = read_u32(data, cursor + 4).ok_or("truncated entry")? as usize;
        let size = read_u32(data, cursor + 8).ok_or("truncated entry")? as usize;
        if path_len == 0 || path_len > MAX_PATH_LEN {
            return Err("bad path length");
        }
        let path_start = cursor + ENTRY_HEADER_LEN;
        let path_end = path_start.checked_add(path_len).ok_or("overflow")?;
        let raw_path = data.get(path_start..path_end).ok_or("truncated path")?;
        if raw_path[0] != b'/' || raw_path.contains(&0) || raw_path.contains(&b'\\') {
            return Err("bad path");
        }
        let path_str = core::str::from_utf8(raw_path).map_err(|_| "non-UTF-8 path")?;
        let path = normalize_path(path_str);
        if path == "/" || path.ends_with('/') {
            return Err("bad path");
        }
        // Reject ".." escaping: normalize_path would have collapsed it, so
        // a normalized path that differs from the raw one means the input
        // contained dot segments we do not want to mount silently.
        if path != path_str {
            return Err("non-canonical path");
        }
        let data_end = offset.checked_add(size).ok_or("overflow")?;
        if data_end > data.len() {
            return Err("payload out of bounds");
        }
        total_payload = total_payload.saturating_add(size);
        entries.push(ParsedEntry { path, offset, size });
        cursor = path_end;
    }
    Ok((entries, total_payload))
}

/// Look for `XINITRD1` archives among the Multiboot2 boot modules and
/// mount their files into the ramfs.
pub fn mount_boot_modules() {
    let boot = crate::boot_info::get();
    for i in 0..boot.module_count {
        let module = boot.modules[i];
        if module.start == 0 || module.end <= module.start {
            continue;
        }
        let len = module.end - module.start;
        if len > MAX_ARCHIVE_BYTES {
            crate::serial_println!(
                "[warn] boot module {} too large for initrd ({} KiB)",
                i,
                len / 1024
            );
            continue;
        }
        let data = unsafe {
            core::slice::from_raw_parts(phys_to_virt(module.start) as *const u8, len as usize)
        };
        if data.len() < MAGIC.len() || &data[..8] != MAGIC {
            continue;
        }
        match parse(data) {
            Ok((entries, total)) => {
                let mut mounted = 0usize;
                let mut failed = 0usize;
                for entry in &entries {
                    let payload = &data[entry.offset..entry.offset + entry.size];
                    let parent = super::parent_of(&entry.path).unwrap_or_else(|| String::from("/"));
                    if parent != "/" {
                        if let Err(_) = mkdir_all(&parent) {
                            failed += 1;
                            continue;
                        }
                    }
                    match write_file(&entry.path, payload) {
                        Ok(()) => mounted += 1,
                        Err(_) => failed += 1,
                    }
                }
                if failed == 0 {
                    crate::println!(
                        "[ ok ] initrd: {} files ({} KiB) mounted",
                        mounted,
                        total / 1024
                    );
                } else {
                    crate::println!(
                        "[warn] initrd: {} files mounted, {} failed",
                        mounted,
                        failed
                    );
                }
            }
            Err(why) => {
                crate::serial_println!("[warn] initrd module {} rejected: {}", i, why);
            }
        }
    }
}
