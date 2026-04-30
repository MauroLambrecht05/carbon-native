//! Byte-compatible reimplementation of `cli/src/cache.ts`.
//!
//! The cache JSON file (`<projectDir>/dist/.carbon-cache.json`) must round-trip
//! identically through this Rust impl and the TS impl so users can switch
//! between the two CLIs freely. The hashing algorithm must produce the same
//! hex string the TS CLI produces for the same on-disk inputs.
//!
//! Wire format (JSON):
//!   { "key": "<32-hex>", "artifacts": [...], "builtAt": "<ISO-8601>" }
//!
//! Hash inputs (in order, all UTF-8 unless noted):
//!   1. `backend=<name>\n`
//!   2. `bytecode=<0|1>\n`
//!   3. For each tracked file (sorted absolute path):
//!        `F\t<rel-with-forward-slashes>\t` + raw bytes + `\n`
//!   4. If runtime binary exists:
//!        `RT\t<size>\t<mtimeMs as integer string>\n`
//!   5. CLI fingerprint:
//!        `CLI\tcompiled\t<size>\t<mtimeMs>\n`              (compiled mode)
//!     or for each cli/src/* tracked file:
//!        `CLI\t<rel>\t<size>\t<mtimeMs>\n`                 (source mode)
//!
//! Final key = first 32 hex chars of sha256 digest.
//!
//! IMPORTANT: file walk must match TS exactly:
//!   - tracked extensions: tsx, ts, jsx, js, mjs, css, svg, html, toml, json
//!   - always-include filenames: package.json, carbon.toml, tsconfig.json,
//!     vite.config.{ts,js,mjs}
//!   - skip directories: node_modules, dist, .carbon-cache, target, .git
//!   - additionally skip any directory whose name starts with '.'
//!   - sort the returned list (TS uses Array.sort default = string sort)

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::paths::{runtime_binary_path, Backend};

const CACHE_FILE_NAME: &str = ".carbon-cache.json";

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct CacheEntry {
    pub key: String,
    pub artifacts: Vec<String>,
    #[serde(rename = "builtAt")]
    pub built_at: String,
}

fn tracked_exts() -> &'static [&'static str] {
    // Matches TRACKED_EXTS in cache.ts (the leading dot is stripped here for
    // comparison via Path::extension which yields the value sans dot).
    &["tsx", "ts", "jsx", "js", "mjs", "css", "svg", "html", "toml", "json"]
}

fn always_include() -> &'static [&'static str] {
    &[
        "package.json",
        "carbon.toml",
        "tsconfig.json",
        "vite.config.ts",
        "vite.config.js",
        "vite.config.mjs",
    ]
}

fn skip_dirs() -> &'static [&'static str] {
    &["node_modules", "dist", ".carbon-cache", "target", ".git"]
}

/// Walk the project dir, return absolute paths of tracked files. Sorted
/// to match the TS impl's `Array#sort` default (lexicographic by code unit).
///
/// We can't use walkdir's filter_entry alone because the TS impl applies
/// "skip dotfiles" only to *directories*, not files (regular files like
/// `.gitignore` would never be tracked anyway, since they fail the ext check).
pub fn walk_sources(root: &Path) -> Vec<PathBuf> {
    let exts: HashSet<&'static str> = tracked_exts().iter().copied().collect();
    let always: HashSet<&'static str> = always_include().iter().copied().collect();
    let skip: HashSet<&'static str> = skip_dirs().iter().copied().collect();

    let mut out: Vec<PathBuf> = Vec::new();

    // Manual recursive walk so the directory-skip + dotdir-skip rules match
    // the TS impl exactly (depth-first, mtime/order independent).
    let mut stack: Vec<PathBuf> = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let name = entry.file_name();
            let name_str = match name.to_str() {
                Some(s) => s,
                None => continue,
            };
            let md = match entry.metadata() {
                Ok(m) => m,
                Err(_) => continue,
            };
            if md.is_dir() {
                if skip.contains(name_str) {
                    continue;
                }
                if name_str.starts_with('.') {
                    continue;
                }
                stack.push(path);
            } else if md.is_file() {
                let ext = path
                    .extension()
                    .and_then(OsStr::to_str)
                    .unwrap_or("");
                if exts.contains(ext) || always.contains(name_str) {
                    out.push(path);
                }
            }
        }
    }
    // Match JS Array.sort default = lexicographic by UTF-16 code unit. For ASCII
    // paths, raw byte order is equivalent to UTF-16 code-unit order so sort_by
    // on the OS string lossy form is fine in practice (project paths are ASCII).
    // We sort by absolute path string the same way TS does (Array.sort on
    // absolute paths).
    out.sort_by(|a, b| {
        let a = a.to_string_lossy();
        let b = b.to_string_lossy();
        a.cmp(&b)
    });
    out
}

fn mtime_ms(meta: &fs::Metadata) -> u64 {
    // Match Bun/Node `stat.mtimeMs.toFixed(0)`. Empirically, Node on Windows
    // computes mtimeMs by dividing the NT-FILETIME (100ns ticks since 1601)
    // by 10000.0 and stripping the sub-millisecond portion implicitly via
    // float precision. The result is then `toFixed(0)` which rounds half
    // away from zero — but for windows fs the sub-ms part is essentially
    // zero, so toFixed produces exactly the integer ms count.
    //
    // The simplest equivalent: integer-divide nanos by 1_000_000, no rounding
    // up. This matches observed bun/Node output to the millisecond.
    let dur = meta
        .modified()
        .ok()
        .and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok());
    match dur {
        Some(d) => {
            // ms = secs * 1000 + nanos / 1_000_000 (integer truncation).
            d.as_secs()
                .saturating_mul(1000)
                .saturating_add((d.subsec_nanos() / 1_000_000) as u64)
        }
        None => 0,
    }
}

/// Replicates TS `relative(projectDir, abs).replace(/\\/g, "/")`.
fn rel_forward(root: &Path, abs: &Path) -> String {
    let rel = abs.strip_prefix(root).unwrap_or(abs);
    rel.to_string_lossy().replace('\\', "/")
}

/// Detect whether the running binary is the Rust CLI; in that case the CLI
/// fingerprint is single `CLI\tcompiled\t<size>\t<mtime>` line over the rust
/// binary itself. This matches the TS IS_COMPILED branch byte-for-byte for
/// caches written by the compiled bun build (so cache hits still work cross
/// CLIs as long as they run from the same compiled binary). When the user is
/// running the bun-source TS CLI, *its* CLI fingerprint hashes cli/src/. The
/// two sets of fingerprints will not match each other — that's by design (a
/// CLI swap should invalidate the cache, just like in the TS CLI).
pub fn compute_cache_key(
    project_dir: &Path,
    backend: Backend,
    bytecode: bool,
    carbon_root: &Path,
) -> Result<String> {
    let mut h = Sha256::new();

    // Cache-semantic markers.
    h.update(format!("backend={}\n", backend.as_str()).as_bytes());
    h.update(format!("bytecode={}\n", if bytecode { "1" } else { "0" }).as_bytes());

    // Source files.
    let files = walk_sources(project_dir);
    for abs in &files {
        let rel = rel_forward(project_dir, abs);
        h.update(format!("F\t{}\t", rel).as_bytes());
        let bytes = fs::read(abs)
            .with_context(|| format!("reading {}", abs.display()))?;
        h.update(&bytes);
        h.update(b"\n");
    }

    // Runtime binary fingerprint.
    let exe = runtime_binary_path(carbon_root, backend);
    if exe.exists() {
        if let Ok(meta) = fs::metadata(&exe) {
            let size = meta.len();
            let mtime = mtime_ms(&meta);
            h.update(format!("RT\t{}\t{}\n", size, mtime).as_bytes());
        }
    }

    // CLI fingerprint.
    //
    // To make caches interoperable between the Rust and TS CLIs, by default we
    // emit the SAME fingerprint segment the bun-source TS CLI emits — namely,
    // a per-file `CLI\t<rel>\t<size>\t<mtime>\n` walk of `cli/src/`. This way
    // a cache written by either CLI is a HIT for the other — which is the
    // whole point of staying byte-compatible.
    //
    // Override with `CARBON_CLI_FINGERPRINT=compiled` to instead stat the
    // running binary (matches the TS CLI's IS_COMPILED branch when running
    // the bun-build --compile artifact). Useful for diagnosing cache-key
    // mismatches.
    let mode = std::env::var("CARBON_CLI_FINGERPRINT").ok();
    let debug = std::env::var("CARBON_DEBUG_CACHEKEY").is_ok();
    match mode.as_deref() {
        Some("compiled") => {
            if let Ok(exe) = std::env::current_exe() {
                if let Ok(meta) = fs::metadata(&exe) {
                    let line = format!(
                        "CLI\tcompiled\t{}\t{}\n",
                        meta.len(),
                        mtime_ms(&meta)
                    );
                    if debug {
                        eprintln!("[carbon-rust] CLI fingerprint: {}", line.trim_end());
                    }
                    h.update(line.as_bytes());
                }
            } else if debug {
                eprintln!("[carbon-rust] no CLI fingerprint (current_exe failed)");
            }
        }
        _ => {
            // Walk cli/src/ exactly the way TS does. Tracked file rules and
            // sort order must match — same walk_sources.
            let cli_dir = carbon_root.join("cli").join("src");
            let cli_files = walk_sources(&cli_dir);
            for f in &cli_files {
                if let Ok(meta) = fs::metadata(f) {
                    let rel = rel_forward(&cli_dir, f);
                    let line = format!(
                        "CLI\t{}\t{}\t{}\n",
                        rel,
                        meta.len(),
                        mtime_ms(&meta)
                    );
                    if debug {
                        eprintln!("[carbon-rust] CLI fingerprint: {}", line.trim_end());
                    }
                    h.update(line.as_bytes());
                }
            }
        }
    }

    let digest = h.finalize();
    let hex = format!("{:x}", digest);
    Ok(hex.chars().take(32).collect())
}

pub fn cache_path(project_dir: &Path) -> PathBuf {
    project_dir.join("dist").join(CACHE_FILE_NAME)
}

pub fn read_cache(project_dir: &Path) -> Option<CacheEntry> {
    let path = cache_path(project_dir);
    let text = fs::read_to_string(&path).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn artifacts_exist(project_dir: &Path, artifacts: &[String]) -> bool {
    artifacts.iter().all(|rel| project_dir.join(rel).exists())
}

#[allow(dead_code)]
pub fn write_cache(project_dir: &Path, key: &str, artifacts: &[String]) -> Result<()> {
    let path = cache_path(project_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).ok();
    }
    let entry = CacheEntry {
        key: key.to_string(),
        artifacts: artifacts.to_vec(),
        built_at: now_iso8601(),
    };
    // Match TS JSON.stringify(entry, null, 2) — 2-space indent, no trailing
    // newline — for byte-compatible output.
    let json = serde_json::to_string_pretty(&entry)?;
    fs::write(&path, json)?;
    Ok(())
}

/// ISO-8601 UTC with millisecond precision matching `new Date().toISOString()`.
/// Format: `YYYY-MM-DDTHH:MM:SS.sssZ`.
#[allow(dead_code)]
fn now_iso8601() -> String {
    let dur = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default();
    let secs = dur.as_secs() as i64;
    let ms = dur.subsec_millis();

    // Convert epoch seconds to broken-down UTC manually (avoid chrono dep).
    let (y, mo, d, h, mi, s) = epoch_to_utc(secs);
    format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z",
        y, mo, d, h, mi, s, ms
    )
}

#[allow(dead_code)]
fn epoch_to_utc(secs: i64) -> (i32, u32, u32, u32, u32, u32) {
    // Days since Unix epoch.
    let days = secs.div_euclid(86_400) as i64;
    let rem = secs.rem_euclid(86_400) as u32;
    let h = rem / 3600;
    let mi = (rem % 3600) / 60;
    let s = rem % 60;
    let (y, mo, d) = days_to_ymd(days);
    (y, mo, d, h, mi, s)
}

/// Convert days since 1970-01-01 to (year, month, day) Gregorian.
/// Howard Hinnant's "civil_from_days" algorithm.
#[allow(dead_code)]
fn days_to_ymd(z: i64) -> (i32, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = if m <= 2 { y + 1 } else { y };
    (y as i32, m, d)
}

/// Mirror cache.ts `expectedArtifacts` — only includes artifacts that
/// actually exist on disk after the build.
#[allow(dead_code)]
pub fn expected_artifacts(project_dir: &Path, bytecode: bool) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let candidates = ["dist/bundle.js", "dist/ui/index.html", "dist/shell.js"];
    for c in candidates {
        if project_dir.join(c).exists() {
            out.push(c.to_string());
        }
    }
    if bytecode {
        for c in ["dist/bundle.qbc.zst", "dist/shell.qbc.zst"] {
            if project_dir.join(c).exists() {
                out.push(c.to_string());
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    //! Determinism tests for the cache-key algorithm. We don't try to test the
    //! actual build pipeline (out of scope per spec), only the hash inputs.

    use super::*;
    use std::fs;
    use std::time::Duration;

    fn touch(path: &Path, content: &[u8]) {
        if let Some(p) = path.parent() {
            let _ = fs::create_dir_all(p);
        }
        fs::write(path, content).unwrap();
    }

    fn fresh_tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("carbon-rust-test-{}", name));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn key_is_stable_across_invocations() {
        let project = fresh_tmp("key_stable");
        touch(&project.join("carbon.toml"), b"[app]\nname=\"x\"\nversion=\"0.0.1\"\n");
        touch(&project.join("src").join("main.tsx"), b"const x = 1;\n");

        // Use the project itself as the carbon_root so the CLI walk hits an
        // empty cli/src/ subtree (no extra fingerprint noise).
        fs::create_dir_all(project.join("cli").join("src")).unwrap();
        let k1 = compute_cache_key(&project, Backend::Mini, false, &project).unwrap();
        let k2 = compute_cache_key(&project, Backend::Mini, false, &project).unwrap();
        assert_eq!(k1, k2, "same inputs must produce the same key");
        assert_eq!(k1.len(), 32, "key must be exactly 32 hex chars");
        assert!(k1.chars().all(|c| c.is_ascii_hexdigit()));
    }

    #[test]
    fn key_changes_on_source_change() {
        let project = fresh_tmp("key_changes");
        fs::create_dir_all(project.join("cli").join("src")).unwrap();
        touch(&project.join("carbon.toml"), b"[app]\nname=\"x\"\nversion=\"0.0.1\"\n");
        let entry = project.join("src").join("main.tsx");
        touch(&entry, b"const x = 1;\n");

        let k1 = compute_cache_key(&project, Backend::Mini, false, &project).unwrap();
        // Wait so mtime differs even if content is identical.
        std::thread::sleep(Duration::from_millis(20));
        touch(&entry, b"const x = 2;\n");
        let k2 = compute_cache_key(&project, Backend::Mini, false, &project).unwrap();

        assert_ne!(k1, k2, "edited file must change the cache key");
    }

    #[test]
    fn key_changes_with_bytecode_flag() {
        let project = fresh_tmp("key_bytecode");
        fs::create_dir_all(project.join("cli").join("src")).unwrap();
        touch(&project.join("carbon.toml"), b"[app]\nname=\"x\"\nversion=\"0.0.1\"\n");

        let k_off = compute_cache_key(&project, Backend::Mini, false, &project).unwrap();
        let k_on = compute_cache_key(&project, Backend::Mini, true, &project).unwrap();
        assert_ne!(k_off, k_on, "bytecode toggle must change the key");
    }

    #[test]
    fn key_changes_with_backend() {
        let project = fresh_tmp("key_backend");
        fs::create_dir_all(project.join("cli").join("src")).unwrap();
        touch(&project.join("carbon.toml"), b"[app]\nname=\"x\"\nversion=\"0.0.1\"\n");

        let k_mini = compute_cache_key(&project, Backend::Mini, false, &project).unwrap();
        let k_w2 = compute_cache_key(&project, Backend::Webview2, false, &project).unwrap();
        assert_ne!(k_mini, k_w2, "backend swap must change the key");
    }

    #[test]
    fn skip_dirs_are_actually_skipped() {
        let project = fresh_tmp("key_skip");
        fs::create_dir_all(project.join("cli").join("src")).unwrap();
        touch(&project.join("carbon.toml"), b"[app]\nname=\"x\"\nversion=\"0.0.1\"\n");
        touch(&project.join("src").join("main.tsx"), b"x\n");
        let k1 = compute_cache_key(&project, Backend::Mini, false, &project).unwrap();

        // Add files in skip directories — these should NOT change the key.
        touch(&project.join("node_modules").join("dep.ts"), b"trash\n");
        touch(&project.join("dist").join("artifact.js"), b"trash\n");
        touch(&project.join("target").join("debug").join("x.json"), b"trash\n");
        let k2 = compute_cache_key(&project, Backend::Mini, false, &project).unwrap();
        assert_eq!(k1, k2, "files in skip dirs must not affect key");
    }

    #[test]
    fn untracked_extensions_are_ignored() {
        let project = fresh_tmp("key_exts");
        fs::create_dir_all(project.join("cli").join("src")).unwrap();
        touch(&project.join("carbon.toml"), b"[app]\nname=\"x\"\nversion=\"0.0.1\"\n");
        touch(&project.join("src").join("main.tsx"), b"x\n");
        let k1 = compute_cache_key(&project, Backend::Mini, false, &project).unwrap();

        // Add files with unrelated extensions — should not affect.
        touch(&project.join("README.md"), b"hi\n");
        touch(&project.join("docs.txt"), b"hi\n");
        touch(&project.join("src").join("logo.png"), &[0xff, 0xd8, 0xff]);
        let k2 = compute_cache_key(&project, Backend::Mini, false, &project).unwrap();
        assert_eq!(k1, k2, "untracked extensions must not affect key");
    }

    #[test]
    fn artifacts_exist_check() {
        let project = fresh_tmp("artifacts_exist");
        fs::create_dir_all(project.join("dist")).unwrap();
        touch(&project.join("dist").join("bundle.js"), b"x");
        assert!(artifacts_exist(&project, &["dist/bundle.js".to_string()]));
        assert!(!artifacts_exist(&project, &["dist/missing.js".to_string()]));
    }
}
