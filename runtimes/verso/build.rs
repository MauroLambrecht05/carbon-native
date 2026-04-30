// Downloads the pre-built versoview.exe at build time, then zstd-compresses it
// into versoview.exe.zst alongside the host binary. The host extracts the
// archive into %LOCALAPPDATA%\carbon-runtime-verso\<verso-version>\ on first
// launch (~150 ms) and reuses the cached binary on every subsequent launch
// (zero overhead vs uncompressed).
//
// Why this layout vs UPX-in-place:
//   UPX-LZMA on a 100 MB binary is ~1500 ms decompression *per launch*
//   and breaks page-sharing with the OS file cache (RSS doubled).
//   zstd-as-archive pays the cost ONCE (first launch), and subsequent
//   launches hit the OS file cache exactly like the uncompressed binary.
//
// Set CARBON_VERSO_NO_COMPRESS=1 to skip compression (useful when
// developing the build script itself).

use std::path::{Path, PathBuf};

const VERSOVIEW_VERSION: &str = "0.0.9";

fn main() {
    let out = versoview_build::default_output_directory();
    if let Err(e) = versoview_build::download_and_extract_verso(&out) {
        println!("cargo:warning=versoview_build failed: {e}");
        return;
    }
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=CARBON_VERSO_NO_COMPRESS");
    println!("cargo:rustc-env=CARBON_VERSOVIEW_VERSION={VERSOVIEW_VERSION}");
    println!("cargo:warning=versoview extracted to {}", out.display());

    let extension = if cfg!(windows) { ".exe" } else { "" };
    let versoview_path = Path::new(&out).join(format!("versoview{extension}"));
    if !versoview_path.exists() {
        println!(
            "cargo:warning=versoview binary not found at {} (skipping compress)",
            versoview_path.display()
        );
        return;
    }

    if std::env::var("CARBON_VERSO_NO_COMPRESS").is_ok() {
        println!("cargo:warning=skipping compression (CARBON_VERSO_NO_COMPRESS set)");
        // Make sure no stale .zst is around to confuse the runtime.
        let zst_path = versoview_path.with_extension("exe.zst");
        let _ = std::fs::remove_file(&zst_path);
        return;
    }

    // Detect if this versoview is already UPX-compressed (from a previous
    // build of this script that used UPX). If so, we need a fresh download.
    // UPX'd binaries have very different magic bytes; the sentinel is
    // "UPX!" near offset 0x100. For simplicity, just check the file size
    // (real versoview is ~101 MB; UPX'd is <40 MB).
    let bin_size = std::fs::metadata(&versoview_path)
        .map(|m| m.len())
        .unwrap_or(0);
    if bin_size < 80 * 1024 * 1024 {
        println!(
            "cargo:warning=versoview at {} is unexpectedly small ({} bytes); \
             likely UPX'd from a previous build — re-download manually if you \
             need a fresh source",
            versoview_path.display(),
            bin_size
        );
        // Fall through and use the existing binary; zstd of an UPX'd binary
        // won't compress further but the result is still tiny.
    }

    let zst_path = versoview_path.with_extension("exe.zst");
    let zst_stamp = Path::new(&out).join(".versoview-zst-stamp");

    // Skip recompression if the .zst already exists and our stamp matches the
    // versoview version. We don't compare mtimes because versoview_build
    // re-extracts (touching mtime) on every invocation; the stamp's contents
    // is the authoritative source.
    if zst_path.exists() && zst_stamp.exists() {
        if let Ok(stamp_contents) = std::fs::read_to_string(&zst_stamp) {
            if stamp_contents.trim() == VERSOVIEW_VERSION {
                let zst_size = std::fs::metadata(&zst_path)
                    .map(|m| m.len())
                    .unwrap_or(0);
                println!(
                    "cargo:warning=versoview.exe.zst already up to date for v{VERSOVIEW_VERSION} ({})",
                    human_size(zst_size)
                );
                delete_uncompressed_if_safe(&versoview_path);
                return;
            }
        }
    }

    // Compress versoview.exe -> versoview.exe.zst at level 22 (max).
    println!(
        "cargo:warning=compressing versoview.exe ({}) with zstd -22...",
        human_size(bin_size)
    );
    let t0 = std::time::Instant::now();
    let result = compress_zstd(&versoview_path, &zst_path);
    match result {
        Ok(post) => {
            let _ = std::fs::write(&zst_stamp, VERSOVIEW_VERSION);
            println!(
                "cargo:warning=versoview compressed in {:?}: {} -> {} ({:.1}%)",
                t0.elapsed(),
                human_size(bin_size),
                human_size(post),
                (post as f64 / bin_size as f64) * 100.0
            );
            // Drop the uncompressed binary from the deploy dir; the runtime
            // extracts the .zst into the user cache on first launch. Keeping
            // both would defeat the size win.
            delete_uncompressed_if_safe(&versoview_path);
        }
        Err(e) => {
            println!("cargo:warning=zstd compression failed: {e}");
        }
    }
}

fn compress_zstd(src: &Path, dst: &Path) -> std::io::Result<u64> {
    let mut input = std::fs::File::open(src)?;
    let output = std::fs::File::create(dst)?;
    let mut encoder = zstd::stream::Encoder::new(output, 22)?;
    // Use long mode for better ratio on >100 MB content.
    encoder.long_distance_matching(true)?;
    encoder.include_checksum(false)?;
    std::io::copy(&mut input, &mut encoder)?;
    encoder.finish()?;
    let size = std::fs::metadata(dst)?.len();
    Ok(size)
}

fn delete_uncompressed_if_safe(versoview_path: &Path) {
    // Only delete if the .zst is present and non-trivially sized.
    let zst_path = versoview_path.with_extension("exe.zst");
    if let Ok(m) = std::fs::metadata(&zst_path) {
        if m.len() > 1024 * 1024 {
            let _ = std::fs::remove_file(versoview_path);
        }
    }
}

fn human_size(b: u64) -> String {
    if b >= 1024 * 1024 {
        format!("{:.2} MB", b as f64 / (1024.0 * 1024.0))
    } else if b >= 1024 {
        format!("{:.1} KB", b as f64 / 1024.0)
    } else {
        format!("{b} B")
    }
}

#[allow(dead_code)]
fn _unused_pathbuf_marker(_: &PathBuf) {}
