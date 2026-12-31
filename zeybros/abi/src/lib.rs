#![no_std]
//! Zeybros ABI — the contract between the Xdos kernel and ring-3 Zeybros
//! userland.
//!
//! Both sides depend on this crate: the Xdos kernel for syscall dispatch
//! and shared data layouts, and Zeybros runtime/desktop/apps for syscall
//! numbers and the same layouts. It stays `no_std` and dependency free so
//! it compiles for every target in the workspace.

pub mod syscall;
pub mod types;
