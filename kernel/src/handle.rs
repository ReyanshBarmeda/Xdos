//! Per-process descriptor table entries.
//!
//! Handles 0, 1 and 2 are bound by default to the console devices so a
//! process spawned without explicit `StdioHandles` can still read the
//! keyboard and write to the serial port and VGA console. Every other
//! handle is allocated on demand from the owning `Process`'s table.

use crate::channel::ChannelEndpoint;
use alloc::string::String;

/// Open file handle with its own read/write offset.
#[derive(Clone, Debug)]
pub struct FileHandle {
    pub path: String,
    pub offset: u64,
    pub readable: bool,
    pub writable: bool,
    /// Writes always go to the current end of the file (`O_APPEND`).
    pub append: bool,
}

/// One entry in a process handle table.
#[derive(Clone, Debug)]
pub enum Handle {
    ConsoleStdin,
    ConsoleSerial,
    ConsoleVga,
    File(FileHandle),
    Channel(ChannelEndpoint),
}

impl Handle {
    /// Duplicate a handle, taking an extra channel endpoint reference when
    /// the source is a channel. The returned handle is independent and
    /// must eventually be released (by `Process` close/drop).
    pub fn dup(&self) -> Handle {
        match self {
            Handle::ConsoleStdin => Handle::ConsoleStdin,
            Handle::ConsoleSerial => Handle::ConsoleSerial,
            Handle::ConsoleVga => Handle::ConsoleVga,
            Handle::File(f) => Handle::File(f.clone()),
            Handle::Channel(ep) => {
                crate::channel::endpoint_ref(*ep);
                Handle::Channel(*ep)
            }
        }
    }

    /// Release this handle's ownership (drops the channel reference, if
    /// any). Called when a handle is closed or its process exits.
    pub fn release(self) {
        if let Handle::Channel(ep) = self {
            crate::channel::endpoint_unref(ep);
        }
    }
}

/// Cheap snapshot of what a descriptor number refers to, used by syscalls
/// that must drop the scheduler lock before blocking (channels, stdin).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HandleClass {
    Stdin,
    Serial,
    Vga,
    File,
    Channel(ChannelEndpoint),
    Bad,
}

/// The default 0/1/2 console binding for a fresh process.
pub fn default_console_handles() -> alloc::collections::BTreeMap<u64, Handle> {
    let mut handles = alloc::collections::BTreeMap::new();
    handles.insert(0, Handle::ConsoleStdin);
    handles.insert(1, Handle::ConsoleSerial);
    handles.insert(2, Handle::ConsoleVga);
    handles
}
