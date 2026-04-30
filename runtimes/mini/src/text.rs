// Lazy-loaded text engine: fontdue + a Latin-only Roboto subset (built at
// compile time via build.rs).
//
// Font resolution order at runtime:
//   1. <project_dir>/assets/font.ttf   (user-supplied — full font, any script)
//   2. <project_dir>/font.ttf          (alt convention)
//   3. embedded default                 (Latin subset, ~25 KB, ASCII printable
//                                        + en/em-dashes + smart quotes + arrows)
//
// Glyphs are rasterized lazily and cached by (codepoint, px).

use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use std::path::Path;
use tiny_skia::{Pixmap, PremultipliedColorU8};

/// Pre-subset Roboto (~37 KB) — Latin codepoints + a few common
/// punctuation/arrow code points, cmap preserved.
/// Generated once by `scripts/subset-roboto.mjs` using harfbuzz's hb-subset
/// (via the npm `subset-font` wrapper) and committed in repo so the build
/// has no Python or harfbuzz toolchain dependency.
///
/// Apps that need other scripts (CJK, Cyrillic, Arabic, etc.) supply their
/// own font.ttf at <project>/assets/font.ttf — the runtime prefers it.
const DEFAULT_FONT_BYTES: &[u8] = include_bytes!("../assets/Roboto-Regular-Latin.ttf");

pub struct TextEngine {
    font: Option<Font>,
    /// User-provided font bytes loaded from disk. None until `set_user_font` is called.
    user_font_bytes: Option<Vec<u8>>,
    /// glyph cache: (codepoint, px) -> (metrics, alpha bitmap)
    cache: HashMap<(u32, u32), CachedGlyph>,
}

struct CachedGlyph {
    width: usize,
    height: usize,
    xmin: i32,
    ymin: i32,
    advance: f32,
    bitmap: Vec<u8>,
}

impl TextEngine {
    pub fn new() -> Self {
        Self {
            font: None,
            user_font_bytes: None,
            cache: HashMap::new(),
        }
    }

    /// Try to load a user-supplied font from <project_dir>/assets/font.ttf
    /// (or <project_dir>/font.ttf). Falls back silently if neither exists.
    /// Should be called before `preload`.
    pub fn try_load_user_font(&mut self, project_dir: &Path) {
        let candidates = [
            project_dir.join("assets").join("font.ttf"),
            project_dir.join("font.ttf"),
        ];
        for path in &candidates {
            if path.exists() {
                if let Ok(bytes) = std::fs::read(path) {
                    self.user_font_bytes = Some(bytes);
                    return;
                }
            }
        }
    }

    /// Lazy-load the font on first call. Prefers user-supplied bytes if
    /// `try_load_user_font` succeeded; otherwise the embedded subset.
    fn font(&mut self) -> Option<&Font> {
        if self.font.is_none() {
            let bytes: &[u8] = self
                .user_font_bytes
                .as_deref()
                .unwrap_or(DEFAULT_FONT_BYTES);
            if let Ok(f) = Font::from_bytes(bytes, FontSettings::default()) {
                self.font = Some(f);
            }
        }
        self.font.as_ref()
    }

    /// Preload the font (so the cost is paid before first paint).
    pub fn preload(&mut self) {
        let _ = self.font();
    }

    pub fn measure(&mut self, text: &str, font_size: f32) -> (f32, f32) {
        let px = font_size;
        let font = match self.font() {
            Some(f) => f,
            None => {
                // Fallback approx
                return (text.chars().count() as f32 * font_size * 0.55, font_size * 1.3);
            }
        };
        let mut w = 0.0_f32;
        for ch in text.chars() {
            let metrics = font.metrics(ch, px);
            w += metrics.advance_width;
        }
        let line_metrics = font
            .horizontal_line_metrics(px)
            .map(|m| m.new_line_size)
            .unwrap_or(font_size * 1.3);
        (w, line_metrics)
    }

    pub fn draw_text(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color_argb: u32,
    ) {
        let px_int = (font_size.round() as u32).max(1);
        // We need to handle the `font` lazy-load and then borrow it across the loop.
        // Re-fetch via font() so the loading happens once.
        if self.font().is_none() {
            return;
        }

        let a = ((color_argb >> 24) & 0xFF) as u8;
        let r = ((color_argb >> 16) & 0xFF) as u8;
        let g = ((color_argb >> 8) & 0xFF) as u8;
        let b = (color_argb & 0xFF) as u8;

        // Baseline: top y + ascent
        let ascent = self
            .font
            .as_ref()
            .and_then(|f| f.horizontal_line_metrics(font_size))
            .map(|m| m.ascent)
            .unwrap_or(font_size * 0.8);

        let pen_y = y + ascent;
        let mut pen_x = x;

        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;

        for ch in text.chars() {
            let cp = ch as u32;
            let key = (cp, px_int);
            if !self.cache.contains_key(&key) {
                if let Some(font) = self.font.as_ref() {
                    let (metrics, bitmap) = font.rasterize(ch, font_size);
                    self.cache.insert(
                        key,
                        CachedGlyph {
                            width: metrics.width,
                            height: metrics.height,
                            xmin: metrics.xmin,
                            ymin: metrics.ymin,
                            advance: metrics.advance_width,
                            bitmap,
                        },
                    );
                }
            }
            let glyph = match self.cache.get(&key) {
                Some(g) => g,
                None => continue,
            };

            // Position the glyph bitmap at pen position.
            // metrics.xmin is left bearing relative to pen. metrics.ymin is the
            // baseline-relative descent of the bitmap top? fontdue convention:
            // ymin = the y position of the bottom of the bitmap relative to baseline,
            // measured upward. So the bitmap top is baseline - ymin - height.
            let gx = (pen_x + glyph.xmin as f32).round() as i32;
            let gy = (pen_y - glyph.ymin as f32 - glyph.height as f32).round() as i32;

            // Blit alpha bitmap onto pixmap, src-over with the pre-modulated color.
            blit_glyph(
                pixmap, gx, gy, glyph.width, glyph.height, &glyph.bitmap, r, g, b, a, pw, ph,
            );

            pen_x += glyph.advance;
        }
    }
}

#[inline]
fn blit_glyph(
    pixmap: &mut Pixmap,
    dx: i32,
    dy: i32,
    gw: usize,
    gh: usize,
    bitmap: &[u8],
    r: u8,
    g: u8,
    b: u8,
    a: u8,
    pw: i32,
    ph: i32,
) {
    if gw == 0 || gh == 0 {
        return;
    }
    let pixels = pixmap.pixels_mut();
    let pw_us = pw as usize;
    for row in 0..gh {
        let py = dy + row as i32;
        if py < 0 || py >= ph {
            continue;
        }
        for col in 0..gw {
            let px = dx + col as i32;
            if px < 0 || px >= pw {
                continue;
            }
            let cov = bitmap[row * gw + col];
            if cov == 0 {
                continue;
            }
            // Effective alpha = (cov / 255) * (a / 255)
            let alpha = (cov as u32 * a as u32) / 255;
            if alpha == 0 {
                continue;
            }
            let idx = py as usize * pw_us + px as usize;
            // src color premultiplied by alpha
            let sr = (r as u32 * alpha) / 255;
            let sg = (g as u32 * alpha) / 255;
            let sb = (b as u32 * alpha) / 255;
            let sa = alpha;
            // dst is already premultiplied
            let dst = pixels[idx];
            let dr = dst.red() as u32;
            let dg = dst.green() as u32;
            let db = dst.blue() as u32;
            let da = dst.alpha() as u32;
            let inv = 255 - sa;
            let nr = sr + (dr * inv) / 255;
            let ng = sg + (dg * inv) / 255;
            let nb = sb + (db * inv) / 255;
            let na = sa + (da * inv) / 255;
            // Build a new premultiplied pixel.
            if let Some(p) = PremultipliedColorU8::from_rgba(nr as u8, ng as u8, nb as u8, na as u8)
            {
                pixels[idx] = p;
            }
        }
    }
}
