//! Virtual filesystem — hierarchical in-memory ramfs.
//!
//! Paths are canonical Unix-style (`/home/admin/notes.txt`), matched
//! case-insensitively so they behave like a Windows filesystem while
//! keeping `/` as the separator users type in the Terminal. Entries
//! carry creation/modification timestamps from the CMOS RTC and
//! Windows-style attribute bits (read-only, hidden, system, archive).

pub mod initrd;
mod ramfs;

use crate::rtc::{self, DateTime};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// Home directory shown as `~` in the Terminal prompt.
pub const HOME: &str = "/home/admin";
/// Total addressable size of the in-memory volume (for `dir` free space).
pub const VOLUME_BYTES: usize = 16 * 1024 * 1024;
pub const VOLUME_LABEL: &str = "XDOS";
pub const VOLUME_SERIAL: &str = "5844-4F53";

pub const ATTR_READONLY: u8 = 0x01;
pub const ATTR_HIDDEN: u8 = 0x02;
pub const ATTR_SYSTEM: u8 = 0x04;
pub const ATTR_ARCHIVE: u8 = 0x20;
pub const ATTR_VALID: u8 = ATTR_READONLY | ATTR_HIDDEN | ATTR_SYSTEM | ATTR_ARCHIVE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VfsError {
    NotFound,
    Exists,
    NotDir,
    IsDir,
    NotEmpty,
    ReadOnly,
    NoSpace,
    InvalidName,
}

impl VfsError {
    pub fn message(self) -> &'static str {
        match self {
            VfsError::NotFound => "The system cannot find the file specified.",
            VfsError::Exists => "Cannot create a file when that file already exists.",
            VfsError::NotDir => "The directory name is invalid.",
            VfsError::IsDir => "Access is denied.",
            VfsError::NotEmpty => "The directory is not empty.",
            VfsError::ReadOnly => "Access is denied.",
            VfsError::NoSpace => "There is not enough space on the disk.",
            VfsError::InvalidName => "The filename, directory name, or volume label syntax is incorrect.",
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Meta {
    pub created: DateTime,
    pub modified: DateTime,
    pub attrs: u8,
}

#[derive(Clone, Debug)]
struct Entry {
    /// Display name with original casing.
    name: String,
    node: Node,
}

#[derive(Clone, Debug)]
enum Node {
    File { data: Vec<u8>, meta: Meta },
    Dir { children: BTreeMap<String, Entry>, meta: Meta },
}

/// Metadata snapshot of a filesystem entry.
#[derive(Clone, Debug)]
pub struct Stat {
    pub path: String,
    pub name: String,
    pub is_dir: bool,
    pub size: usize,
    pub created: DateTime,
    pub modified: DateTime,
    pub attrs: u8,
}

/// One directory entry as returned by `list_dir`.
#[derive(Clone, Debug)]
pub struct DirEntry {
    pub name: String,
    pub is_dir: bool,
    pub size: usize,
    pub modified: DateTime,
    pub attrs: u8,
}

/// Normalise a path to canonical absolute form: forward slashes, no
/// trailing slash (except `/`), `.` removed and `..` collapsed. Does
/// not resolve `~` or touch the filesystem.
pub fn normalize_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split(|c| c == '/' || c == '\\') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    let mut out = String::from("/");
    for (i, p) in parts.iter().enumerate() {
        if i > 0 {
            out.push('/');
        }
        out.push_str(p);
    }
    out
}

/// Expand `~`, resolve a possibly relative path against `base_dir`, and
/// normalise it. Surrounding double quotes are stripped.
pub fn resolve_path(base_dir: &str, input: &str) -> String {
    let mut p = input.trim();
    if p.len() >= 2 && p.starts_with('"') && p.ends_with('"') {
        p = &p[1..p.len() - 1];
    }
    if p == "~" {
        return String::from(HOME);
    }
    if let Some(rest) = p.strip_prefix("~/").or_else(|| p.strip_prefix("~\\")) {
        return normalize_path(&format!("{}/{}", HOME, rest));
    }
    if p.starts_with('/') || p.starts_with('\\') {
        normalize_path(p)
    } else {
        normalize_path(&format!("{}/{}", base_dir, p))
    }
}

/// Replace a leading home directory with `~` for prompt / display.
pub fn contract_home(path: &str) -> String {
    if path == HOME {
        return String::from("~");
    }
    if let Some(rest) = path.strip_prefix(HOME) {
        if rest.starts_with('/') {
            return format!("~{}", rest);
        }
    }
    String::from(path)
}

pub fn attrs_string(attrs: u8) -> String {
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

pub fn file_name_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(idx) => &path[idx + 1..],
        None => path,
    }
}

/// DOS-style wildcard match (`*` matches any run, `?` one character),
/// case-insensitive. A pattern without wildcards must match exactly.
pub fn wildcard_match(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let n: Vec<char> = name.to_ascii_lowercase().chars().collect();
    let (mut pi, mut ni) = (0usize, 0usize);
    let mut star: Option<usize> = None;
    let mut mark = 0usize;
    while ni < n.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == n[ni]) {
            pi += 1;
            ni += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some(pi);
            pi += 1;
            mark = ni;
        } else if let Some(s) = star {
            pi = s + 1;
            mark += 1;
            ni = mark;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

fn split_segs(path: &str) -> Vec<&str> {
    path.split('/').filter(|s| !s.is_empty()).collect()
}

fn split_parent(path: &str) -> Option<(String, String)> {
    if path == "/" {
        return None;
    }
    let idx = path.rfind('/')?;
    let parent = if idx == 0 {
        String::from("/")
    } else {
        String::from(&path[..idx])
    };
    let name = &path[idx + 1..];
    if name.is_empty() {
        None
    } else {
        Some((parent, String::from(name)))
    }
}

fn new_meta(attrs: u8) -> Meta {
    let t = rtc::now();
    Meta {
        created: t,
        modified: t,
        attrs,
    }
}

fn dir_meta() -> Meta {
    // Directories carry the hidden/system bits off; attribute display
    // shows <DIR> instead of a size.
    new_meta(ATTR_ARCHIVE)
}

fn root_node() -> Node {
    Node::Dir {
        children: BTreeMap::new(),
        meta: dir_meta(),
    }
}

fn lookup_node<'a>(node: &'a Node, segs: &[&str]) -> Option<&'a Node> {
    let mut cur = node;
    for seg in segs {
        match cur {
            Node::Dir { children, .. } => {
                let entry = children.get(&seg.to_ascii_lowercase())?;
                cur = &entry.node;
            }
            Node::File { .. } => return None,
        }
    }
    Some(cur)
}

fn lookup_children_mut<'a>(
    node: &'a mut Node,
    segs: &[&str],
) -> Option<&'a mut BTreeMap<String, Entry>> {
    match node {
        Node::Dir { children, .. } => {
            if segs.is_empty() {
                return Some(children);
            }
            let entry = children.get_mut(&segs[0].to_ascii_lowercase())?;
            lookup_children_mut(&mut entry.node, &segs[1..])
        }
        Node::File { .. } => None,
    }
}

fn lookup_entry_mut<'a>(node: &'a mut Node, segs: &[&str]) -> Option<&'a mut Entry> {
    match node {
        Node::Dir { children, .. } => {
            let (last, rest) = segs.split_last()?;
            let mut map = children;
            for seg in rest {
                let entry = map.get_mut(&seg.to_ascii_lowercase())?;
                match &mut entry.node {
                    Node::Dir { children, .. } => map = children,
                    Node::File { .. } => return None,
                }
            }
            map.get_mut(&last.to_ascii_lowercase())
        }
        Node::File { .. } => None,
    }
}

fn node_meta(node: &Node) -> &Meta {
    match node {
        Node::File { meta, .. } | Node::Dir { meta, .. } => meta,
    }
}

fn node_meta_mut(node: &mut Node) -> &mut Meta {
    match node {
        Node::File { meta, .. } | Node::Dir { meta, .. } => meta,
    }
}

fn node_size(node: &Node) -> usize {
    match node {
        Node::File { data, .. } => data.len(),
        Node::Dir { .. } => 0,
    }
}

struct OpenFile {
    path: String,
    offset: usize,
}

pub struct Vfs {
    root: Node,
    next_fd: u32,
    open: BTreeMap<u32, OpenFile>,
}

impl Vfs {
    const fn new() -> Self {
        // A const-friendly empty root; `mount_builtin` replaces meta.
        Vfs {
            root: Node::Dir {
                children: BTreeMap::new(),
                meta: Meta {
                    created: DateTime {
                        year: 2026,
                        month: 1,
                        day: 1,
                        hour: 0,
                        minute: 0,
                        second: 0,
                    },
                    modified: DateTime {
                        year: 2026,
                        month: 1,
                        day: 1,
                        hour: 0,
                        minute: 0,
                        second: 0,
                    },
                    attrs: ATTR_ARCHIVE,
                },
            },
            next_fd: 3,
            open: BTreeMap::new(),
        }
    }

    pub fn mount_builtin(&mut self) {
        self.root = root_node();
        ramfs::seed(self);
    }

    fn lookup(&self, path: &str) -> Option<&Node> {
        lookup_node(&self.root, &split_segs(path))
    }

    fn lookup_mut(&mut self, path: &str) -> Option<&mut Node> {
        lookup_entry_mut(&mut self.root, &split_segs(path)).map(|e| &mut e.node)
    }

    pub fn stat(&self, path: &str) -> Option<Stat> {
        let segs = split_segs(path);
        let node = lookup_node(&self.root, &segs)?;
        let meta = node_meta(node);
        Some(Stat {
            path: String::from(path),
            name: String::from(segs.last().copied().unwrap_or("/")),
            is_dir: matches!(node, Node::Dir { .. }),
            size: node_size(node),
            created: meta.created,
            modified: meta.modified,
            attrs: meta.attrs,
        })
    }

    pub fn list_dir(&self, path: &str) -> Result<Vec<DirEntry>, VfsError> {
        let node = self.lookup(path).ok_or(VfsError::NotFound)?;
        match node {
            Node::Dir { children, .. } => {
                let mut out = Vec::with_capacity(children.len());
                for entry in children.values() {
                    let meta = node_meta(&entry.node);
                    out.push(DirEntry {
                        name: entry.name.clone(),
                        is_dir: matches!(entry.node, Node::Dir { .. }),
                        size: node_size(&entry.node),
                        modified: meta.modified,
                        attrs: meta.attrs,
                    });
                }
                Ok(out)
            }
            Node::File { .. } => Err(VfsError::NotDir),
        }
    }

    fn used_bytes_in(node: &Node) -> usize {
        match node {
            Node::File { data, .. } => data.len(),
            Node::Dir { children, .. } => {
                children.values().map(|e| Self::used_bytes_in(&e.node)).sum()
            }
        }
    }

    pub fn used_bytes(&self) -> usize {
        Self::used_bytes_in(&self.root)
    }

    fn read_data(&self, path: &str) -> Option<Vec<u8>> {
        match self.lookup(path)? {
            Node::File { data, .. } => Some(data.clone()),
            Node::Dir { .. } => None,
        }
    }

    /// Create or overwrite `path`. Read-only files and directories are
    /// rejected; the parent directory must exist.
    pub fn write_file(&mut self, path: &str, data: &[u8]) -> Result<(), VfsError> {
        let (parent, name) = split_parent(path).ok_or(VfsError::IsDir)?;
        if name.is_empty() || name == "." || name == ".." {
            return Err(VfsError::InvalidName);
        }
        let used = Self::used_bytes_in(&self.root);
        let parent_segs = split_segs(&parent);
        let children = lookup_children_mut(&mut self.root, &parent_segs).ok_or(VfsError::NotFound)?;
        let key = name.to_ascii_lowercase();
        let old_len = children
            .get(&key)
            .map(|e| node_size(&e.node))
            .unwrap_or(0);
        if used - old_len + data.len() > VOLUME_BYTES {
            return Err(VfsError::NoSpace);
        }

        if let Some(entry) = children.get_mut(&key) {
            match &mut entry.node {
                Node::File { data: buf, meta } => {
                    if meta.attrs & ATTR_READONLY != 0 {
                        return Err(VfsError::ReadOnly);
                    }
                    buf.clear();
                    buf.extend_from_slice(data);
                    meta.modified = rtc::now();
                    meta.attrs |= ATTR_ARCHIVE;
                    return Ok(());
                }
                Node::Dir { .. } => return Err(VfsError::IsDir),
            }
        }

        let meta = new_meta(ATTR_ARCHIVE);
        children.insert(
            key,
            Entry {
                name,
                node: Node::File {
                    data: data.to_vec(),
                    meta,
                },
            },
        );
        Ok(())
    }

    pub fn append_file(&mut self, path: &str, data: &[u8]) -> Result<(), VfsError> {
        let (parent, name) = split_parent(path).ok_or(VfsError::IsDir)?;
        let used = Self::used_bytes_in(&self.root);
        let parent_segs = split_segs(&parent);
        let key = name.to_ascii_lowercase();
        let children = lookup_children_mut(&mut self.root, &parent_segs).ok_or(VfsError::NotFound)?;
        let old_len = children.get(&key).map(|e| node_size(&e.node)).unwrap_or(0);
        if used - old_len + old_len + data.len() > VOLUME_BYTES {
            return Err(VfsError::NoSpace);
        }
        if let Some(entry) = children.get_mut(&key) {
            match &mut entry.node {
                Node::File { data: buf, meta } => {
                    if meta.attrs & ATTR_READONLY != 0 {
                        return Err(VfsError::ReadOnly);
                    }
                    buf.extend_from_slice(data);
                    meta.modified = rtc::now();
                    meta.attrs |= ATTR_ARCHIVE;
                    return Ok(());
                }
                Node::Dir { .. } => return Err(VfsError::IsDir),
            }
        }
        let meta = new_meta(ATTR_ARCHIVE);
        children.insert(
            key,
            Entry {
                name,
                node: Node::File {
                    data: data.to_vec(),
                    meta,
                },
            },
        );
        Ok(())
    }

    pub fn mkdir(&mut self, path: &str) -> Result<(), VfsError> {
        let (parent, name) = split_parent(path).ok_or(VfsError::Exists)?;
        if name.is_empty() || name == "." || name == ".." {
            return Err(VfsError::InvalidName);
        }
        let parent_segs = split_segs(&parent);
        let children = lookup_children_mut(&mut self.root, &parent_segs).ok_or(VfsError::NotFound)?;
        let key = name.to_ascii_lowercase();
        if children.contains_key(&key) {
            return Err(VfsError::Exists);
        }
        children.insert(
            key,
            Entry {
                name,
                node: Node::Dir {
                    children: BTreeMap::new(),
                    meta: dir_meta(),
                },
            },
        );
        Ok(())
    }

    pub fn mkdir_all(&mut self, path: &str) -> Result<(), VfsError> {
        let segs = split_segs(path);
        let mut children = match &mut self.root {
            Node::Dir { children, .. } => children,
            _ => unreachable!(),
        };
        for seg in segs {
            let key = seg.to_ascii_lowercase();
            let needs_insert = !children.contains_key(&key);
            if needs_insert {
                children.insert(
                    key.clone(),
                    Entry {
                        name: String::from(seg),
                        node: Node::Dir {
                            children: BTreeMap::new(),
                            meta: dir_meta(),
                        },
                    },
                );
            }
            let entry = children.get_mut(&key).ok_or(VfsError::NotDir)?;
            match &mut entry.node {
                Node::Dir { children: next, .. } => children = next,
                Node::File { .. } => return Err(VfsError::NotDir),
            }
        }
        Ok(())
    }

    pub fn remove_file(&mut self, path: &str) -> Result<(), VfsError> {
        let (parent, name) = split_parent(path).ok_or(VfsError::IsDir)?;
        let parent_segs = split_segs(&parent);
        let key = name.to_ascii_lowercase();
        let children = lookup_children_mut(&mut self.root, &parent_segs).ok_or(VfsError::NotFound)?;
        let entry = children.get(&key).ok_or(VfsError::NotFound)?;
        match &entry.node {
            Node::Dir { .. } => return Err(VfsError::IsDir),
            Node::File { meta, .. } if meta.attrs & ATTR_READONLY != 0 => {
                return Err(VfsError::ReadOnly)
            }
            Node::File { .. } => {}
        }
        children.remove(&key);
        Ok(())
    }

    pub fn remove_dir(&mut self, path: &str, recursive: bool) -> Result<(), VfsError> {
        let (parent, name) = split_parent(path).ok_or(VfsError::InvalidName)?;
        let parent_segs = split_segs(&parent);
        let key = name.to_ascii_lowercase();
        let children = lookup_children_mut(&mut self.root, &parent_segs).ok_or(VfsError::NotFound)?;
        let entry = children.get(&key).ok_or(VfsError::NotFound)?;
        match &entry.node {
            Node::File { .. } => return Err(VfsError::NotDir),
            Node::Dir { children: kids, .. } => {
                if !kids.is_empty() && !recursive {
                    return Err(VfsError::NotEmpty);
                }
            }
        }
        children.remove(&key);
        Ok(())
    }

    pub fn rename(&mut self, from: &str, to: &str) -> Result<(), VfsError> {
        if from == "/" || to == "/" {
            return Err(VfsError::InvalidName);
        }
        if from == to {
            return Ok(());
        }
        if self.lookup(from).is_none() {
            return Err(VfsError::NotFound);
        }
        // Reject moving a directory inside itself.
        if to.starts_with(&format!("{}/", from)) {
            return Err(VfsError::InvalidName);
        }
        let (fp, fnm) = split_parent(from).ok_or(VfsError::InvalidName)?;
        let (tp, tnm) = split_parent(to).ok_or(VfsError::InvalidName)?;
        let tp_segs = split_segs(&tp);
        match lookup_node(&self.root, &tp_segs) {
            Some(Node::Dir { .. }) => {}
            Some(Node::File { .. }) => return Err(VfsError::NotDir),
            None => return Err(VfsError::NotFound),
        }
        // A pure case change in the same directory targets the same entry.
        let case_only = fp == tp && fnm.eq_ignore_ascii_case(&tnm);
        if !case_only && lookup_node(&self.root, &split_segs(to)).is_some() {
            return Err(VfsError::Exists);
        }
        let fp_segs = split_segs(&fp);
        let fkey = fnm.to_ascii_lowercase();
        let mut entry = {
            let fchildren =
                lookup_children_mut(&mut self.root, &fp_segs).ok_or(VfsError::NotFound)?;
            fchildren.remove(&fkey).ok_or(VfsError::NotFound)?
        };
        entry.name = tnm.clone();
        let tchildren = lookup_children_mut(&mut self.root, &tp_segs).ok_or(VfsError::NotFound)?;
        tchildren.insert(tnm.to_ascii_lowercase(), entry);
        Ok(())
    }

    pub fn copy_file(&mut self, from: &str, to: &str) -> Result<(), VfsError> {
        let data = match self.lookup(from).ok_or(VfsError::NotFound)? {
            Node::File { data, .. } => data.clone(),
            Node::Dir { .. } => return Err(VfsError::IsDir),
        };
        let src_attrs = node_meta(self.lookup(from).unwrap()).attrs;
        self.write_file(to, &data)?;
        if src_attrs & ATTR_READONLY != 0 {
            let _ = self.set_attrs(to, src_attrs);
        }
        Ok(())
    }

    pub fn set_attrs(&mut self, path: &str, attrs: u8) -> Result<(), VfsError> {
        let node = self.lookup_mut(path).ok_or(VfsError::NotFound)?;
        node_meta_mut(node).attrs = attrs & ATTR_VALID;
        Ok(())
    }

    /// Every file in the volume as `(absolute_path, size)`, sorted by
    /// path. Used by the Files app and legacy shell helpers.
    fn collect_files(node: &Node, prefix: &str, out: &mut Vec<(String, usize)>) {
        if let Node::Dir { children, .. } = node {
            for entry in children.values() {
                let path = if prefix == "/" {
                    format!("/{}", entry.name)
                } else {
                    format!("{}/{}", prefix, entry.name)
                };
                match &entry.node {
                    Node::File { data, .. } => out.push((path, data.len())),
                    Node::Dir { .. } => Self::collect_files(&entry.node, &path, out),
                }
            }
        }
    }

    pub fn list(&self) -> Vec<(String, usize)> {
        let mut out = Vec::new();
        Self::collect_files(&self.root, "/", &mut out);
        out.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
        out
    }

    // --- Legacy descriptor API (used by syscalls and the PE loader) ---

    pub fn open(&mut self, path: &str) -> Result<u32, i64> {
        match self.lookup(path) {
            Some(Node::File { .. }) => {}
            Some(Node::Dir { .. }) => return Err(-21), // EISDIR
            None => return Err(-2),                   // ENOENT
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
        let path = match self.open.get(&fd) {
            Some(open) => open.path.clone(),
            None => return Err(-9),
        };
        let data = match self.lookup(&path) {
            Some(Node::File { data, .. }) => data.clone(),
            _ => return Err(-9),
        };
        let open = self.open.get_mut(&fd).ok_or(-9i64)?;
        if open.offset >= data.len() {
            return Ok(0);
        }
        let n = (data.len() - open.offset).min(buf.len());
        buf[..n].copy_from_slice(&data[open.offset..open.offset + n]);
        open.offset += n;
        Ok(n)
    }
}

static VFS: crate::sync::Mutex<Vfs> = crate::sync::Mutex::new(Vfs::new());

pub fn init() {
    let t = rtc::now();
    VFS.lock().mount_builtin();
    crate::println!(
        "[ ok ] VFS (ramfs) mounted ({} files, {})",
        VFS.lock().list().len(),
        t.date_mdy()
    );
}

pub fn stat(path: &str) -> Option<Stat> {
    VFS.lock().stat(path)
}

pub fn list_dir(path: &str) -> Result<Vec<DirEntry>, VfsError> {
    VFS.lock().list_dir(path)
}

pub fn read_file(path: &str) -> Option<Vec<u8>> {
    VFS.lock().read_data(path)
}

pub fn read_text(path: &str) -> Option<String> {
    let data = read_file(path)?;
    match String::from_utf8(data) {
        Ok(s) => Some(s),
        Err(e) => Some(String::from_utf8_lossy(e.as_bytes()).into_owned()),
    }
}

/// Create or overwrite a file. Returns `Err` for missing parents,
/// read-only targets or a full volume.
pub fn write_file(path: &str, data: &[u8]) -> Result<(), VfsError> {
    VFS.lock().write_file(path, data)
}

pub fn append_file(path: &str, data: &[u8]) -> Result<(), VfsError> {
    VFS.lock().append_file(path, data)
}

pub fn mkdir(path: &str) -> Result<(), VfsError> {
    VFS.lock().mkdir(path)
}

pub fn mkdir_all(path: &str) -> Result<(), VfsError> {
    VFS.lock().mkdir_all(path)
}

pub fn remove_file(path: &str) -> Result<(), VfsError> {
    VFS.lock().remove_file(path)
}

pub fn remove_dir(path: &str, recursive: bool) -> Result<(), VfsError> {
    VFS.lock().remove_dir(path, recursive)
}

pub fn rename(from: &str, to: &str) -> Result<(), VfsError> {
    VFS.lock().rename(from, to)
}

pub fn copy_file(from: &str, to: &str) -> Result<(), VfsError> {
    VFS.lock().copy_file(from, to)
}

pub fn set_attrs(path: &str, attrs: u8) -> Result<(), VfsError> {
    VFS.lock().set_attrs(path, attrs)
}

pub fn exists(path: &str) -> bool {
    VFS.lock().lookup(path).is_some()
}

pub fn is_dir(path: &str) -> bool {
    matches!(VFS.lock().lookup(path), Some(Node::Dir { .. }))
}

pub fn list() -> Vec<(String, usize)> {
    VFS.lock().list()
}

pub fn used_bytes() -> usize {
    VFS.lock().used_bytes()
}

pub fn free_bytes() -> usize {
    VOLUME_BYTES.saturating_sub(used_bytes())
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
