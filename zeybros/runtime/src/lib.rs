//! Zeybros ring-3 runtime.
//!
//! Startup glue, typed syscall wrappers, a heap allocator and small file,
//! time and display helpers shared by every Zeybros userland binary.
//! Everything here talks to the Xdos kernel only through the public
//! `zeybros-abi` contract.

#![no_std]
#![feature(alloc_error_handler)]

extern crate alloc;

pub mod build;
pub mod display;
pub mod fs;
pub mod heap;
pub mod input;
pub mod io;
pub mod process;
pub mod sys;
pub mod time;

use core::alloc::Layout;
use core::panic::PanicInfo;

/// Define the program entry point. The macro emits `_start` (placed first
/// by the Zeybros linker script), switches to a 16-byte aligned stack and
/// calls `main`, then exits with its return value.
#[macro_export]
macro_rules! entry {
    ($main:path) => {
        core::arch::global_asm!(
            ".section .text._start",
            ".global _start",
            "_start:",
            "xor rbp, rbp",
            "and rsp, -16",
            "call __zeybros_start",
            "ud2",
        );

        #[no_mangle]
        pub extern "C" fn __zeybros_start() -> ! {
            let code = $main();
            $crate::sys::exit(code as u64);
        }
    };
}

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    crate::io::print_panic(info);
    crate::sys::exit(101);
}

#[alloc_error_handler]
fn alloc_error(layout: Layout) -> ! {
    crate::io::print_alloc_error(layout);
    crate::sys::exit(102);
}
