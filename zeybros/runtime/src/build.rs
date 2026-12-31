//! Compile-time build identity for the Zeybros userland.
//!
//! `build.rs` reads the real git commit count and short hash from the
//! checkout (or the `ZEYBROS_BUILD_COUNT` / `ZEYBROS_BUILD_HASH` environment
//! variables) and falls back to `0` / `unknown` outside git.

use core::fmt;

/// Zeybros userland version (`zeybros/runtime/Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const COUNT: &str = match option_env!("ZEYBROS_BUILD_COUNT") {
    Some(v) => v,
    None => "0",
};

const HASH: &str = match option_env!("ZEYBROS_BUILD_HASH") {
    Some(v) => v,
    None => "unknown",
};

/// Number of git commits in the tree this build came from.
pub fn commit_count() -> &'static str {
    COUNT
}

/// Short hash of the commit this build came from.
pub fn commit_hash() -> &'static str {
    HASH
}

/// Human-readable build stamp, e.g. `build 120 (a1b2c3d)`.
pub struct Stamp;

impl fmt::Display for Stamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "build {} ({})", commit_count(), commit_hash())
    }
}

/// Returns the lazy build stamp for `{}` formatting.
pub fn stamp() -> Stamp {
    Stamp
}
