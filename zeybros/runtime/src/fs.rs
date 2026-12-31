//! File and directory helpers built on the native VFS syscalls.

use alloc::string::String;
use alloc::vec::Vec;
use zeybros_abi::syscall::*;
use zeybros_abi::types::{StatInfo, FILE_KIND_DIR};

/// Default home directory for the interactive user.
pub const HOME: &str = "/home/admin";

/// File attribute bits reported by `SYS_STAT` (same bits as FAT).
pub const ATTR_READONLY: u32 = 0x01;
pub const ATTR_HIDDEN: u32 = 0x02;
pub const ATTR_SYSTEM: u32 = 0x04;
pub const ATTR_ARCHIVE: u32 = 0x20;

/// A wall-clock or file-modification timestamp.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct DateTime {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl DateTime {
    /// `MM/DD/YYYY`
    pub fn date_mdy(&self) -> String {
        alloc::format!("{:02}/{:02}/{}", self.month, self.day, self.year)
    }

    /// `HH:MM AM/PM` (en-US short time, as used by file listings).
    pub fn time_ampm(&self) -> String {
        let (h12, suffix) = if self.hour == 0 {
            (12, "AM")
        } else if self.hour < 12 {
            (self.hour, "AM")
        } else if self.hour == 12 {
            (12, "PM")
        } else {
            (self.hour - 12, "PM")
        };
        alloc::format!("{:02}:{:02} {}", h12, self.minute, suffix)
    }

    /// `HH:MM:SS` in 24-hour form.
    pub fn time_hms(&self) -> String {
        alloc::format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second)
    }
}

impl core::fmt::Display for DateTime {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "{:02}/{:02}/{:04} {:02}:{:02}:{:02}",
            self.month, self.day, self.year, self.hour, self.minute, self.second
        )
    }
}

/// One directory entry returned by `list_dir`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: u64,
    pub modified: DateTime,
    pub attrs: u32,
}

/// Compact attribute letters (`R`, `H`, `S`, `A`), or `-` when none are set.
pub fn attrs_string(attrs: u32) -> String {
    let mut s = String::new();
    if attrs & ATTR_READONLY != 0 {
        s.push('R');
    }
    if attrs & ATTR_HIDDEN != 0 {
        s.push('H');
    }
    if attrs & ATTR_SYSTEM != 0 {
        s.push('S');
    }
    if attrs & ATTR_ARCHIVE != 0 {
        s.push('A');
    }
    if s.is_empty() {
        s.push('-');
    }
    s
}

/// `~` shorthand for paths under `HOME`.
pub fn contract_home(path: &str) -> String {
    if path == HOME {
        return String::from("~");
    }
    if let Some(rest) = path.strip_prefix(HOME) {
        if rest.starts_with('/') {
            return alloc::format!("~{}", rest);
        }
    }
    String::from(path)
}

fn entry_from_stat(name: String, st: &StatInfo) -> DirEntry {
    DirEntry {
        name,
        is_dir: st.kind == FILE_KIND_DIR,
        size: st.size,
        modified: DateTime {
            year: st.year,
            month: st.month,
            day: st.day,
            hour: st.hour,
            minute: st.minute,
            second: st.second,
        },
        attrs: st.attrs,
    }
}

/// Read a whole file into memory.
pub fn read_file(path: &str) -> Result<Vec<u8>, i64> {
    let fd = crate::sys::open(path);
    if fd < 0 {
        return Err(fd);
    }
    let fd = fd as u64;
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = crate::sys::read(fd, &mut buf);
        if n < 0 {
            let _ = crate::sys::close(fd);
            return Err(n);
        }
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n as usize]);
    }
    let _ = crate::sys::close(fd);
    Ok(out)
}

/// Read a whole file as UTF-8 text (lossy for non-UTF-8 bytes).
pub fn read_to_string(path: &str) -> Result<String, i64> {
    let bytes = read_file(path)?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

/// Create or truncate `path` and write `data` to it.
pub fn write_file(path: &str, data: &[u8]) -> Result<(), i64> {
    let fd = crate::sys::open_flags(path, O_WRONLY | O_CREAT | O_TRUNC);
    if fd < 0 {
        return Err(fd);
    }
    let fd = fd as u64;
    let mut pos = 0usize;
    while pos < data.len() {
        let end = (pos + 16384).min(data.len());
        let n = crate::sys::write(fd, &data[pos..end]);
        if n <= 0 {
            let _ = crate::sys::close(fd);
            return Err(if n == 0 { -EIO } else { n });
        }
        pos += n as usize;
    }
    let _ = crate::sys::close(fd);
    Ok(())
}

/// Append `data` to `path`, creating it when missing.
pub fn append_file(path: &str, data: &[u8]) -> Result<(), i64> {
    let fd = crate::sys::open_flags(path, O_WRONLY | O_CREAT | O_APPEND);
    if fd < 0 {
        return Err(fd);
    }
    let fd = fd as u64;
    let mut pos = 0usize;
    while pos < data.len() {
        let end = (pos + 16384).min(data.len());
        let n = crate::sys::write(fd, &data[pos..end]);
        if n <= 0 {
            let _ = crate::sys::close(fd);
            return Err(if n == 0 { -EIO } else { n });
        }
        pos += n as usize;
    }
    let _ = crate::sys::close(fd);
    Ok(())
}

/// List the names in a directory using `SYS_READDIR`.
pub fn list_dir(path: &str) -> Result<Vec<DirEntry>, i64> {
    let mut out = Vec::new();
    let mut index = 0u64;
    let mut buf = [0u8; 256];
    loop {
        let n = crate::sys::readdir(path, index, &mut buf);
        if n < 0 {
            return Err(n);
        }
        if n == 0 {
            break;
        }
        let name = String::from_utf8_lossy(&buf[..n as usize]).into_owned();
        let full = join(path, &name);
        let entry = match crate::sys::stat(&full) {
            Ok(st) => entry_from_stat(name, &st),
            Err(_) => DirEntry {
                name,
                is_dir: false,
                size: 0,
                modified: DateTime::default(),
                attrs: 0,
            },
        };
        out.push(entry);
        index += 1;
    }
    Ok(out)
}

pub fn exists(path: &str) -> bool {
    crate::sys::stat(path).is_ok()
}

pub fn is_dir(path: &str) -> bool {
    crate::sys::stat(path)
        .map(|s| s.kind == zeybros_abi::types::FILE_KIND_DIR)
        .unwrap_or(false)
}

/// Join a directory path and a child name.
pub fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() || dir == "/" {
        let mut s = String::from("/");
        s.push_str(name);
        s
    } else if name.is_empty() {
        String::from(dir)
    } else {
        let mut s = String::from(dir);
        if !s.ends_with('/') {
            s.push('/');
        }
        s.push_str(name);
        s
    }
}

/// Collapse `//`, `.` and `..` segments in an absolute path. Relative
/// paths are treated as rooted at `/`.
pub fn normalize(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    if parts.is_empty() {
        return String::from("/");
    }
    let mut out = String::new();
    for p in parts {
        out.push('/');
        out.push_str(p);
    }
    out
}

/// Resolve `path` against `cwd` and normalize it.
pub fn resolve(cwd: &str, path: &str) -> String {
    if path.starts_with('/') {
        normalize(path)
    } else {
        normalize(&join(cwd, path))
    }
}

/// Parent directory of a normalized absolute path (`/` for top level).
pub fn parent(path: &str) -> &str {
    match path.rfind('/') {
        Some(0) | None => "/",
        Some(i) => &path[..i],
    }
}

/// Parent directory, or `None` when `path` is already the root.
pub fn parent_of(path: &str) -> Option<String> {
    if path == "/" {
        return None;
    }
    let idx = path.rfind('/')?;
    if idx == 0 {
        Some(String::from("/"))
    } else {
        Some(String::from(&path[..idx]))
    }
}

/// Last component of a path.
pub fn basename(path: &str) -> &str {
    match path.rfind('/') {
        Some(i) => &path[i + 1..],
        None => path,
    }
}
