//! Text output to the process's serial console (fd 1).

use core::fmt::{self, Write};

/// Write all of `data` to `fd`, retrying short writes.
pub fn write_all(fd: u64, mut data: &[u8]) {
    while !data.is_empty() {
        let n = crate::sys::write(fd, data);
        if n <= 0 {
            break;
        }
        data = &data[n as usize..];
    }
}

struct Stdout;

impl Write for Stdout {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        write_all(1, s.as_bytes());
        Ok(())
    }
}

/// Format and write directly to the serial console without allocating.
pub fn _print(args: fmt::Arguments) {
    let _ = Stdout.write_fmt(args);
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {
        $crate::io::_print(core::format_args!($($arg)*));
    };
}

#[macro_export]
macro_rules! println {
    () => {
        $crate::io::_print(core::format_args!("\n"));
    };
    ($($arg:tt)*) => {
        $crate::io::_print(core::format_args!("{}\n", core::format_args!($($arg)*)));
    };
}

pub fn print_panic(info: &core::panic::PanicInfo) {
    let mut out = Stdout;
    let _ = writeln!(out, "zeybros: panic: {}", info);
}

pub fn print_alloc_error(layout: core::alloc::Layout) {
    let mut out = Stdout;
    let _ = writeln!(
        out,
        "zeybros: out of memory ({} bytes, align {})",
        layout.size(),
        layout.align()
    );
}
