//! Virtual filesystem — RAMFS today; block devices later.

mod ramfs;

use crate::println;
use crate::sync::Mutex;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

pub struct Vfs {
    files: BTreeMap<String, Vec<u8>>,
    next_fd: u32,
    open: BTreeMap<u32, OpenFile>,
}

struct OpenFile {
    path: String,
    offset: usize,
}

impl Vfs {
    const fn new() -> Self {
        Vfs {
            files: BTreeMap::new(),
            next_fd: 3,
            open: BTreeMap::new(),
        }
    }

    pub fn mount_builtin(&mut self) {
        ramfs::seed(self);
    }

    pub fn open(&mut self, path: &str) -> Result<u32, i64> {
        if !self.files.contains_key(path) {
            return Err(-2); // ENOENT
        }
        let fd = self.next_fd;
        self.next_fd += 1;
        self.open.insert(
            fd,
            OpenFile {
                path: String::from(path),
                offset: 0,
            },
        );
        Ok(fd)
    }

    pub fn close(&mut self, fd: u32) -> Result<(), i64> {
        if self.open.remove(&fd).is_some() {
            Ok(())
        } else {
            Err(-9) // EBADF
        }
    }

    pub fn read(&mut self, fd: u32, buf: &mut [u8]) -> Result<usize, i64> {
        let open = self.open.get_mut(&fd).ok_or(-9i64)?;
        let data = self.files.get(&open.path).ok_or(-9i64)?;
        if open.offset >= data.len() {
            return Ok(0);
        }
        let n = (data.len() - open.offset).min(buf.len());
        buf[..n].copy_from_slice(&data[open.offset..open.offset + n]);
        open.offset += n;
        Ok(n)
    }

    pub fn write_file(&mut self, path: &str, data: Vec<u8>) {
        self.files.insert(String::from(path), data);
    }

    /// Sorted list of `(path, size)` pairs for the filesystem browser
    /// and shell `ls` command.
    pub fn list(&self) -> Vec<(String, usize)> {
        self.files
            .iter()
            .map(|(path, data)| (path.clone(), data.len()))
            .collect()
    }

    /// Read a whole file by path without opening a descriptor.
    pub fn read_file(&self, path: &str) -> Option<Vec<u8>> {
        self.files.get(path).cloned()
    }
}

static VFS: Mutex<Vfs> = Mutex::new(Vfs::new());

pub fn init() {
    VFS.lock().mount_builtin();
    println!("[ ok ] VFS (ramfs) mounted");
}

pub fn open(path: &str) -> Result<u32, i64> {
    VFS.lock().open(path)
}

pub fn close(fd: u32) -> Result<(), i64> {
    VFS.lock().close(fd)
}

pub fn read(fd: u32, buf: &mut [u8]) -> Result<usize, i64> {
    VFS.lock().read(fd, buf)
}

/// List every file as `(path, size_bytes)`.
pub fn list() -> Vec<(String, usize)> {
    VFS.lock().list()
}

/// Read a complete file by path (convenience for kernel apps).
pub fn read_file(path: &str) -> Option<Vec<u8>> {
    VFS.lock().read_file(path)
}

/// Create or replace a file in the ramfs.
pub fn write_file(path: &str, data: &[u8]) {
    VFS.lock().write_file(path, data.to_vec());
}

/// Normalise a user-supplied path to the rooted form used by ramfs
/// (e.g. `readme.txt` -> `/readme.txt`).
pub fn normalize_path(path: &str) -> String {
    let trimmed = path.trim();
    if trimmed.starts_with('/') {
        String::from(trimmed)
    } else {
        let mut s = String::from("/");
        s.push_str(trimmed);
        s
    }
}
