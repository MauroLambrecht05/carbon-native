//! `carbon refresh-extension` — re-sync the carbon-ctsx-vscode editor
//! extension into the user's VS Code extensions directory.
//!
//! Use this after editing `assets/logo.png`, the TextMate grammar, or
//! anything else under `packages/carbon-ctsx-vscode/`. VS Code caches
//! extension content at install time, so a plain "Reload Window"
//! doesn't pick up file changes — you need a fresh install at a
//! bumped version.
//!
//! What it does:
//!   1. Copy `assets/logo.png` → `packages/carbon-ctsx-vscode/icons/logo.png`
//!      (so the canonical asset wins over a stale extension copy)
//!   2. Bump the patch version in the extension's `package.json`
//!   3. Remove ALL existing carbon-mini.carbon-ctsx-vscode-* installs
//!   4. Copy the freshly-versioned extension into VS Code's extensions
//!      folder (`<home>/.vscode/extensions/<id>-<version>/`)
//!   5. Tell the user to fully quit + reopen VS Code (Reload Window
//!      isn't enough — VS Code holds icon caches in the renderer)

use anyhow::{anyhow, Result};
use image::{imageops, io::Reader as ImageReader, GenericImageView, RgbaImage};
use std::fs;
use std::path::{Path, PathBuf};

use crate::log;
use crate::paths::carbon_root;

/// Final icon canvas size in pixels. VS Code displays file icons at
/// 16×16 (default explorer) or 22×22 (Material), and scales whatever
/// we ship down to that. Producing a 128×128 source gives a high-DPI
/// result that downscales cleanly in both cases.
const ICON_SIZE: u32 = 128;

/// Per-side padding (canvas pixels) between the brand mark and each
/// edge of the icon canvas. Symmetric — left/right asymmetry is now
/// baked into the cropped source via `RIGHT_PAD_FRAC` (see below)
/// instead of inset math, because at small explorer sizes (16–22 px)
/// a few pixels of canvas inset round to nothing on the left.
const INSET_LEFT: u32 = 2;
const INSET_RIGHT: u32 = 2;
const INSET_TOP: u32 = 2;
const INSET_BOTTOM: u32 = 2;

/// After auto-cropping the brand mark to its opaque bounding box, we
/// extend the source on every side with transparent pixels equal to
/// these fractions of the cropped dimensions. The fit/center step
/// then scales the mark plus its baked-in margin together, so when
/// the icon downsamples to 16–22 px in the explorer, the margin
/// survives as actual visible pixels — INSET alone can't, because
/// 6 px on a 128 px canvas rounds to 0.75 px at display size.
///
/// Right is slightly larger than left to compensate for the carbon
/// mark reading a touch left-leaning.
const PAD_FRAC_LEFT: f32 = 0.60;
const PAD_FRAC_RIGHT: f32 = 0.0;
const PAD_FRAC_TOP: f32 = 0.0;
const PAD_FRAC_BOTTOM: f32 = 0.0;

/// Multiplicative brightness boost applied to RGB channels (alpha
/// untouched). 1.0 = unchanged; 1.71 ≈ +71% — current value is
/// 1.18 × 1.45, the result of one round of bump-it-up tuning.
const ICON_BRIGHTNESS: f32 = 1.71;

pub fn run(_rest: &[String]) -> Result<i32> {
    let root = carbon_root();
    let asset_logo = root.join("assets/logo.png");
    let ext_dir = root.join("packages/carbon-ctsx-vscode");
    let ext_logo = ext_dir.join("icons/logo.png");
    let ext_pkg = ext_dir.join("package.json");

    if !ext_dir.is_dir() {
        return Err(anyhow!(
            "carbon-ctsx-vscode not found at {} — nothing to refresh",
            ext_dir.display()
        ));
    }

    // 1. Process the master logo into a properly-sized icon. Raw
    //    assets/logo.png is typically a large image (>500 KB, often
    //    with transparent padding around the brand mark). Shipping it
    //    as-is to VS Code produces a file icon that's misaligned and
    //    sized differently from neighbors in the explorer. We:
    //      a. auto-crop the transparent borders so the brand mark is
    //         tight to the canvas edges
    //      b. resize to fit within ICON_SIZE × ICON_SIZE, preserving aspect
    //      c. center on a square ICON_SIZE × ICON_SIZE transparent canvas
    if asset_logo.exists() {
        process_icon(&asset_logo, &ext_logo)?;
        log::step(format!(
            "processed icon → {} ({}×{}, auto-cropped & centered)",
            log::dim(&ext_logo.display().to_string()),
            ICON_SIZE,
            ICON_SIZE,
        ));
    } else {
        log::warn(format!(
            "no asset logo at {} — skipping logo sync",
            asset_logo.display()
        ));
    }

    // 2. Bump the patch version. VS Code keys installed extensions on
    //    `<publisher>.<name>-<version>`, so the same version overwrites
    //    in place — we want a NEW version directory so VS Code treats
    //    the extension as freshly installed and rebuilds caches.
    let new_version = bump_patch_version(&ext_pkg)?;
    log::step(format!("bumped extension version → {}", log::cyan(&new_version)));

    // 3. Remove ALL existing carbon-mini.carbon-ctsx-vscode-* installs.
    //    Multiple versions may have accumulated from prior refreshes;
    //    leaving them around costs disk and can cause VS Code to load
    //    the wrong one. We sweep the entire family.
    let extensions_dir = vscode_extensions_dir()
        .ok_or_else(|| anyhow!("could not locate VS Code extensions directory"))?;
    let removed = remove_old_installs(&extensions_dir, "carbon-mini.carbon-ctsx-vscode-");
    if removed > 0 {
        log::step(format!(
            "removed {} stale install{}",
            removed,
            if removed == 1 { "" } else { "s" }
        ));
    }

    // 4. Copy the extension folder fresh.
    let install_path = extensions_dir.join(format!(
        "carbon-mini.carbon-ctsx-vscode-{}",
        new_version
    ));
    copy_dir_recursive(&ext_dir, &install_path)?;
    log::step(format!(
        "installed extension at {}",
        log::dim(&install_path.display().to_string()),
    ));

    // 5. Final instructions. Reload Window is NOT sufficient — VS Code
    //    caches extension icons in the renderer process and only flushes
    //    them on a real process restart.
    log::info("");
    log::info(format!(
        "{}",
        log::cyan("Fully quit VS Code and reopen — \"Reload Window\" alone won't pick up the new icon.")
    ));
    log::info("");

    Ok(0)
}

/// Read the extension's package.json, increment the patch version,
/// write it back, and return the new version string.
fn bump_patch_version(pkg_path: &Path) -> Result<String> {
    let text = fs::read_to_string(pkg_path)
        .map_err(|e| anyhow!("read {}: {}", pkg_path.display(), e))?;

    // Find the `"version": "x.y.z"` line. We do this with a regex-free
    // hand-walk so the rest of the file (formatting, comments-as-keys,
    // etc.) is preserved byte-for-byte.
    let key = "\"version\":";
    let key_at = text
        .find(key)
        .ok_or_else(|| anyhow!("no \"version\" key in {}", pkg_path.display()))?;
    let after_key = key_at + key.len();
    let q_open = text[after_key..]
        .find('"')
        .ok_or_else(|| anyhow!("malformed version field"))?
        + after_key;
    let q_close = text[q_open + 1..]
        .find('"')
        .ok_or_else(|| anyhow!("malformed version field"))?
        + q_open
        + 1;
    let current = &text[q_open + 1..q_close];

    // Parse "x.y.z" and bump z. If parsing fails, append "+1" (paranoid
    // fallback — should never trigger for our own template).
    let parts: Vec<&str> = current.split('.').collect();
    let new_version = if parts.len() == 3 {
        if let Ok(patch) = parts[2].parse::<u32>() {
            format!("{}.{}.{}", parts[0], parts[1], patch + 1)
        } else {
            format!("{}+1", current)
        }
    } else {
        format!("{}+1", current)
    };

    let new_text = format!(
        "{}{}{}",
        &text[..q_open + 1],
        new_version,
        &text[q_close..]
    );
    fs::write(pkg_path, new_text)
        .map_err(|e| anyhow!("write {}: {}", pkg_path.display(), e))?;
    Ok(new_version)
}

/// Find VS Code's per-user extensions directory. Doesn't differentiate
/// stable vs Insiders vs OSS — most users on most machines have plain
/// `.vscode/`. If both stable and Insiders are installed and the user
/// wants the other one, they can re-run init in a project that points
/// there explicitly. Out of scope for v0.1.
fn vscode_extensions_dir() -> Option<PathBuf> {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .ok()?;
    let dir = PathBuf::from(home).join(".vscode/extensions");
    if dir.exists() {
        Some(dir)
    } else {
        None
    }
}

/// Remove every directory in `extensions_dir` whose name starts with
/// `prefix` (e.g. `carbon-mini.carbon-ctsx-vscode-`). Returns count.
fn remove_old_installs(extensions_dir: &Path, prefix: &str) -> usize {
    let mut count = 0;
    let entries = match fs::read_dir(extensions_dir) {
        Ok(e) => e,
        Err(_) => return 0,
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        if name_str.starts_with(prefix) {
            let path = entry.path();
            if fs::remove_dir_all(&path).is_ok() {
                count += 1;
            }
        }
    }
    count
}

/// Read the source PNG, find the bounding box of non-transparent
/// content, crop to that, resize to fit `ICON_SIZE × ICON_SIZE`
/// preserving aspect ratio, then center on a square transparent
/// canvas of exactly that size. Result: a file icon that visually
/// matches sibling extensions in the VS Code explorer.
fn process_icon(src: &Path, dst: &Path) -> Result<()> {
    let img = ImageReader::open(src)
        .map_err(|e| anyhow!("open {}: {}", src.display(), e))?
        .with_guessed_format()
        .map_err(|e| anyhow!("guess format: {}", e))?
        .decode()
        .map_err(|e| anyhow!("decode {}: {}", src.display(), e))?
        .to_rgba8();

    // a. Auto-crop. Find smallest rect containing all opaque pixels.
    let bbox = opaque_bounding_box(&img);
    let cropped = match bbox {
        Some((x, y, w, h)) if w > 0 && h > 0 => {
            imageops::crop_imm(&img, x, y, w, h).to_image()
        }
        _ => img,
    };

    // a2. Extend the cropped image with transparent pixels on every
    //     side. This is the actual mechanism for getting visible
    //     margin at small icon sizes — see PAD_FRAC_* docs.
    let cropped = {
        let cw = cropped.width() as f32;
        let ch = cropped.height() as f32;
        let pad_l = (cw * PAD_FRAC_LEFT).round() as u32;
        let pad_r = (cw * PAD_FRAC_RIGHT).round() as u32;
        let pad_t = (ch * PAD_FRAC_TOP).round() as u32;
        let pad_b = (ch * PAD_FRAC_BOTTOM).round() as u32;
        let new_w = cropped.width() + pad_l + pad_r;
        let new_h = cropped.height() + pad_t + pad_b;
        let mut padded = RgbaImage::new(new_w, new_h);
        imageops::overlay(&mut padded, &cropped, pad_l as i64, pad_t as i64);
        padded
    };

    // b. Resize to fit the inner box defined by the per-side insets,
    //    preserving aspect. Per-side (rather than uniform) insets let
    //    us add extra room on the right to rebalance the slightly
    //    left-leaning brand mark — see INSET_* constants above.
    let inner_w = ICON_SIZE.saturating_sub(INSET_LEFT + INSET_RIGHT).max(1);
    let inner_h = ICON_SIZE.saturating_sub(INSET_TOP + INSET_BOTTOM).max(1);
    let (cw, ch) = (cropped.width(), cropped.height());
    let scale = (inner_w as f32 / cw as f32)
        .min(inner_h as f32 / ch as f32)
        .min(1.0);
    let new_w = ((cw as f32 * scale).round() as u32).max(1);
    let new_h = ((ch as f32 * scale).round() as u32).max(1);
    let mut resized = imageops::resize(
        &cropped,
        new_w,
        new_h,
        imageops::FilterType::Lanczos3,
    );

    // c. Brightness boost. Multiply each R/G/B channel by the factor,
    //    clamping to 255. Alpha is untouched so transparent areas stay
    //    transparent. Only premultiplies when the pixel actually has
    //    color — fully-transparent pixels are skipped.
    if (ICON_BRIGHTNESS - 1.0).abs() > f32::EPSILON {
        for pixel in resized.pixels_mut() {
            if pixel[3] == 0 {
                continue;
            }
            for ch in 0..3 {
                let v = (pixel[ch] as f32 * ICON_BRIGHTNESS).round();
                pixel[ch] = v.clamp(0.0, 255.0) as u8;
            }
        }
    }

    // d. Place on a square transparent canvas inside the inner box
    //    (centered within the per-side insets). Using overlay (not
    //    replace) is safe because the canvas starts fully transparent.
    let mut canvas = RgbaImage::new(ICON_SIZE, ICON_SIZE);
    let dx = INSET_LEFT as i64 + ((inner_w - new_w) / 2) as i64;
    let dy = INSET_TOP as i64 + ((inner_h - new_h) / 2) as i64;
    imageops::overlay(&mut canvas, &resized, dx, dy);

    canvas
        .save(dst)
        .map_err(|e| anyhow!("save {}: {}", dst.display(), e))?;
    Ok(())
}

/// Find the smallest rectangle `(x, y, w, h)` containing every pixel
/// whose alpha is above a small threshold. Returns None if the image
/// is fully transparent. Used to auto-trim padding from logo PNGs so
/// the brand mark fills the icon canvas instead of floating in a sea
/// of transparent pixels.
fn opaque_bounding_box(img: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let (w, h) = img.dimensions();
    let mut min_x = w;
    let mut min_y = h;
    let mut max_x = 0u32;
    let mut max_y = 0u32;
    let mut found = false;
    // 8 == ~3% alpha, lenient enough to ignore antialiasing fringe but
    // still catch any meaningful content.
    const ALPHA_THRESHOLD: u8 = 8;
    for y in 0..h {
        for x in 0..w {
            let px = img.get_pixel(x, y);
            if px[3] > ALPHA_THRESHOLD {
                if x < min_x {
                    min_x = x;
                }
                if y < min_y {
                    min_y = y;
                }
                if x > max_x {
                    max_x = x;
                }
                if y > max_y {
                    max_y = y;
                }
                found = true;
            }
        }
    }
    if !found {
        return None;
    }
    Some((min_x, min_y, max_x - min_x + 1, max_y - min_y + 1))
}

/// Recursive copy. Reused from the extension auto-install in init.rs;
/// kept locally here so this command is self-contained.
fn copy_dir_recursive(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).map_err(|e| anyhow!("mkdir {}: {}", to.display(), e))?;
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let src = entry.path();
        let dst = to.join(entry.file_name());
        let ty = entry.file_type()?;
        if ty.is_dir() {
            copy_dir_recursive(&src, &dst)?;
        } else if ty.is_file() {
            fs::copy(&src, &dst).map_err(|e| {
                anyhow!("copy {} -> {}: {}", src.display(), dst.display(), e)
            })?;
        }
    }
    Ok(())
}
