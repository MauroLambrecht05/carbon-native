//! Locates the carbon-native repo root + runtime binary paths.
//!
//! Mirrors `cli/src/paths.ts`. The carbon root is computed relative to the
//! Rust binary location, which lives at:
//!   <CARBON_ROOT>/cli/rust/target/release/carbon{.exe}
//! so the root is three levels up.
//!
//! Honors `CARBON_ROOT` env var as an override (useful for in-place dev runs
//! and for the wrapper script that may know the right answer already).

use std::path::{Path, PathBuf};

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum Backend {
    Webview2,
    Mini,
    Verso,
    Term,
}

impl Backend {
    pub fn from_str(s: &str) -> Option<Self> {
        match s {
            "webview2" => Some(Self::Webview2),
            "mini" => Some(Self::Mini),
            "verso" => Some(Self::Verso),
            "term" => Some(Self::Term),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Webview2 => "webview2",
            Self::Mini => "mini",
            Self::Verso => "verso",
            Self::Term => "term",
        }
    }

    pub fn dir(self) -> &'static str {
        match self {
            Self::Webview2 => "webview2",
            Self::Mini => "mini",
            Self::Verso => "verso",
            Self::Term => "term",
        }
    }

    pub fn bin(self) -> &'static str {
        match self {
            Self::Webview2 => "carbon-runtime.exe",
            Self::Mini => "carbon-mini.exe",
            Self::Verso => "carbon-runtime-verso.exe",
            Self::Term => "carbon-term.exe",
        }
    }
}

/// Walk up from the executable until we find a directory containing both
/// `runtimes/` and `cli/`. Falls back to env override.
pub fn carbon_root() -> PathBuf {
    if let Ok(root) = std::env::var("CARBON_ROOT") {
        return PathBuf::from(root);
    }
    // Try from current exe location.
    if let Ok(exe) = std::env::current_exe() {
        let mut cursor: Option<&Path> = exe.parent();
        while let Some(p) = cursor {
            if p.join("runtimes").is_dir() && p.join("cli").is_dir() {
                return p.to_path_buf();
            }
            cursor = p.parent();
        }
    }
    // Last resort: cwd.
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn runtimes_dir(root: &Path) -> PathBuf {
    root.join("runtimes")
}

pub fn runtime_binary_path(root: &Path, backend: Backend) -> PathBuf {
    runtimes_dir(root)
        .join(backend.dir())
        .join("target")
        .join("release")
        .join(backend.bin())
}

pub fn runtime_cargo_dir(root: &Path, backend: Backend) -> PathBuf {
    runtimes_dir(root).join(backend.dir())
}

pub fn runtime_binary_exists(root: &Path, backend: Backend) -> bool {
    runtime_binary_path(root, backend).exists()
}
