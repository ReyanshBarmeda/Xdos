//! Compile-time build identity.
//!
//! The build scripts read the real git commit count and short hash from the
//! checkout and pass them in as `XDOS_BUILD_COUNT` / `XDOS_BUILD_HASH`.
//! Source snapshots built outside git fall back to `0` / `unknown`.

use core::fmt;

/// Kernel package version (`kernel/Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const COUNT: &str = match option_env!("XDOS_BUILD_COUNT") {
    Some(v) => v,
    None => "0",
};

const HASH: &str = match option_env!("XDOS_BUILD_HASH") {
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

/// Human-readable build stamp, e.g. `build 57 (3958456)`.
///
/// Formats directly into the caller's writer so it can be printed before
/// the kernel heap exists.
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
