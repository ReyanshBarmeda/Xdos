//! Embed the real git commit count and short hash of the checkout in the
//! Zeybros runtime, so every userland binary can display its build.

use std::path::Path;
use std::process::Command;

fn git(args: &[&str]) -> Option<String> {
    let out = Command::new("git").args(args).output().ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8(out.stdout).ok()?;
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn main() {
    println!("cargo:rerun-if-env-changed=ZEYBROS_BUILD_COUNT");
    println!("cargo:rerun-if-env-changed=ZEYBROS_BUILD_HASH");
    let manifest_dir = std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default();
    for rel in ["../../.git/HEAD", "../../.git/refs/heads/main"] {
        let path = Path::new(&manifest_dir).join(rel);
        if path.exists() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }

    let count = std::env::var("ZEYBROS_BUILD_COUNT")
        .ok()
        .or_else(|| std::env::var("XDOS_BUILD_COUNT").ok())
        .or_else(|| git(&["-C", &manifest_dir, "rev-list", "--count", "HEAD"]))
        .unwrap_or_else(|| "0".to_string());
    let hash = std::env::var("ZEYBROS_BUILD_HASH")
        .ok()
        .or_else(|| std::env::var("XDOS_BUILD_HASH").ok())
        .or_else(|| git(&["-C", &manifest_dir, "rev-parse", "--short=7", "HEAD"]))
        .unwrap_or_else(|| "unknown".to_string());

    println!("cargo:rustc-env=ZEYBROS_BUILD_COUNT={count}");
    println!("cargo:rustc-env=ZEYBROS_BUILD_HASH={hash}");
}
