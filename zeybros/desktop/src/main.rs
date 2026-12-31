//! Zeybros Desktop: the ring-3 compositor, window manager and application
//! host for the Zeybros userland layer. Draws into the Xdos display
//! backbuffer through `zeybros-gfx` and runs entirely on the `zeybros-abi`
//! syscall surface.

#![no_std]
#![no_main]

extern crate alloc;

mod cursor;
mod desktop;

zeybros_runtime::entry!(main);

fn main() -> i32 {
    desktop::run();
}
