// Lazy-loaded text engine: fontdue + a font-stack with per-glyph fallback.
//
// Font resolution at startup:
//   1. <project_dir>/assets/font.ttf  (registered as fonts[0] if present)
//   2. <project_dir>/font.ttf         (registered as fonts[0] if (1) absent)
//   3. embedded Roboto-Latin subset   (registered last as a coverage backstop)
//
// At runtime, apps can call the JS host import `__cm_load_font(path)` to
// PREPEND additional TTFs to the stack. The first font in the stack that
// has a glyph for a given codepoint wins. This lets an app pair (e.g.)
// Cascadia for braille/box-drawing with Hack Nerd for PUA icons without
// having to ship a single all-coverage TTF.
//
// Metrics (ascent / descent / line-height) come from the PRIMARY font
// (fonts[0]) for consistency — switching fonts mid-line on metrics
// would jitter baselines.
//
// Glyphs are rasterized lazily and cached by (codepoint, px, font_idx).

use fontdue::{Font, FontSettings};
use std::collections::HashMap;
use std::path::Path;
use tiny_skia::{Pixmap, PremultipliedColorU8};

/// Pre-subset Roboto (~37 KB) — Latin codepoints + a few common
/// punctuation/arrow code points, cmap preserved.
const DEFAULT_FONT_BYTES: &[u8] = include_bytes!("../assets/Roboto-Regular-Latin.ttf");

pub struct TextEngine {
    /// Font stack — per-glyph fallback chain. Index 0 is the primary
    /// (also drives line metrics). Index N is the lowest-priority
    /// backstop. Embedded Roboto is always at the end.
    fonts: Vec<Font>,
    /// Bytes pending load (user-supplied via try_load_user_font); turned
    /// into fontdue::Font on first font lookup.
    pending_user_bytes: Vec<Vec<u8>>,
    /// True once the embedded default has been appended to `fonts`.
    default_loaded: bool,
    /// glyph cache: (codepoint, px, font_idx) -> (metrics, alpha bitmap)
    cache: HashMap<(u32, u32, u32), CachedGlyph>,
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
            fonts: Vec::new(),
            pending_user_bytes: Vec::new(),
            default_loaded: false,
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
                    self.pending_user_bytes.push(bytes);
                    return;
                }
            }
        }
    }

    /// Load a font from raw TTF/OTF bytes and APPEND to the stack.
    /// Returns true on success. Subsequent glyph lookups consider this
    /// font BEFORE the embedded default (but after any previously-added
    /// fonts).
    pub fn load_font_bytes(&mut self, bytes: Vec<u8>) -> bool {
        match Font::from_bytes(bytes.as_slice(), FontSettings::default()) {
            Ok(font) => {
                // Drop the embedded default temporarily so the new font
                // is inserted before it; we re-append below.
                let backstop = if self.default_loaded && !self.fonts.is_empty() {
                    Some(self.fonts.pop().unwrap())
                } else {
                    None
                };
                self.fonts.push(font);
                if let Some(d) = backstop {
                    self.fonts.push(d);
                }
                true
            }
            Err(_) => false,
        }
    }

    /// Load a font from a file path and append to the stack. Returns
    /// true on success.
    pub fn load_font_path(&mut self, path: &Path) -> bool {
        match std::fs::read(path) {
            Ok(bytes) => self.load_font_bytes(bytes),
            Err(_) => false,
        }
    }

    /// Ensure pending bytes / the embedded default are turned into
    /// fontdue::Fonts. Idempotent — safe to call before every operation.
    fn ensure_loaded(&mut self) {
        // 1. Promote any user-supplied bytes (from try_load_user_font)
        //    that haven't been turned into Fonts yet.
        let pending = std::mem::take(&mut self.pending_user_bytes);
        for bytes in pending {
            if let Ok(font) = Font::from_bytes(bytes.as_slice(), FontSettings::default()) {
                self.fonts.push(font);
            }
        }
        // 2. Append the embedded Roboto backstop exactly once.
        if !self.default_loaded {
            if let Ok(font) = Font::from_bytes(DEFAULT_FONT_BYTES, FontSettings::default()) {
                self.fonts.push(font);
            }
            self.default_loaded = true;
        }
    }

    /// Get the primary font (index 0). Used for line metrics so all
    /// glyphs on a line sit on the same baseline regardless of which
    /// fallback font supplies them.
    fn primary(&mut self) -> Option<&Font> {
        self.ensure_loaded();
        self.fonts.first()
    }

    /// Return the (font, font_idx) that has a glyph for `ch`. Falls back
    /// across the stack in priority order. If no font has it, returns
    /// the primary (so we at least rasterize SOMETHING — typically the
    /// .notdef glyph).
    fn font_for_char(&mut self, ch: char) -> Option<(&Font, u32)> {
        self.ensure_loaded();
        if self.fonts.is_empty() {
            return None;
        }
        for (i, font) in self.fonts.iter().enumerate() {
            if font.lookup_glyph_index(ch) != 0 {
                return Some((font, i as u32));
            }
        }
        Some((&self.fonts[0], 0))
    }

    /// Preload (so the cost is paid before first paint).
    pub fn preload(&mut self) {
        self.ensure_loaded();
    }

    /// (ascent, descent_abs) at the given size, or None before any font
    /// is loaded. Drives vertical-centering math for inputs.
    pub fn ascent_descent(&mut self, font_size: f32) -> Option<(f32, f32)> {
        let f = self.primary()?;
        let m = f.horizontal_line_metrics(font_size)?;
        Some((m.ascent, m.descent.abs()))
    }

    /// Full line-box height at this size (ascent + |descent| + line_gap).
    pub fn line_box(&mut self, font_size: f32) -> Option<f32> {
        let f = self.primary()?;
        let m = f.horizontal_line_metrics(font_size)?;
        Some(m.new_line_size)
    }

    pub fn measure(&mut self, text: &str, font_size: f32) -> (f32, f32) {
        self.measure_styled(text, font_size, 0.0)
    }

    pub fn measure_styled(
        &mut self,
        text: &str,
        font_size: f32,
        letter_spacing: f32,
    ) -> (f32, f32) {
        self.measure_styled_mono(text, font_size, letter_spacing, false)
    }

    pub fn measure_styled_mono(
        &mut self,
        text: &str,
        font_size: f32,
        letter_spacing: f32,
        is_mono: bool,
    ) -> (f32, f32) {
        let px = font_size;
        // Primary line-metric font.
        let _primary = match self.primary() {
            Some(f) => f,
            None => {
                return (text.chars().count() as f32 * font_size * 0.55, font_size * 1.3);
            }
        };
        let mono_advance = if is_mono {
            self.primary().map(|f| f.metrics('M', px).advance_width).unwrap_or(font_size * 0.6)
        } else {
            0.0
        };
        let mut w = 0.0_f32;
        let mut first = true;
        for ch in text.chars() {
            if !first {
                w += letter_spacing;
            }
            let adv = if is_mono {
                mono_advance
            } else {
                match self.font_for_char(ch) {
                    Some((f, _)) => f.metrics(ch, px).advance_width,
                    None => font_size * 0.55,
                }
            };
            w += adv;
            first = false;
        }
        let metric = self.primary()
            .and_then(|f| f.horizontal_line_metrics(px))
            .map(|m| m.new_line_size)
            .unwrap_or(font_size * 1.25);
        let intrinsic_h = metric.min(font_size * 1.25);
        (w, intrinsic_h)
    }

    pub fn resolve_line_height(&mut self, font_size: f32, prop: Option<f32>) -> f32 {
        if let Some(v) = prop {
            if v <= 4.0 {
                return font_size * v;
            }
            return v;
        }
        let px = font_size;
        match self.primary() {
            Some(f) => f.horizontal_line_metrics(px)
                .map(|m| m.new_line_size)
                .unwrap_or(font_size * 1.3),
            None => font_size * 1.3,
        }
    }

    pub fn longest_word_width(&mut self, text: &str, font_size: f32) -> f32 {
        let px = font_size;
        if self.primary().is_none() {
            return text.chars().count() as f32 * font_size * 0.55;
        }
        let mut max = 0.0_f32;
        for word in text.split_ascii_whitespace() {
            let mut w = 0.0_f32;
            for ch in word.chars() {
                let adv = match self.font_for_char(ch) {
                    Some((f, _)) => f.metrics(ch, px).advance_width,
                    None => font_size * 0.55,
                };
                w += adv;
            }
            if w > max {
                max = w;
            }
        }
        max
    }

    pub fn wrap_lines(&mut self, text: &str, font_size: f32, max_width: f32) -> Vec<String> {
        if text.is_empty() {
            return vec![String::new()];
        }
        let px = font_size;
        if self.primary().is_none() {
            return vec![text.to_string()];
        }
        let space_w = self
            .font_for_char(' ')
            .map(|(f, _)| f.metrics(' ', px).advance_width)
            .unwrap_or(font_size * 0.3);

        let mut lines: Vec<String> = Vec::new();
        for paragraph in text.split('\n') {
            let mut current = String::new();
            let mut current_w = 0.0_f32;
            for word in paragraph.split_ascii_whitespace() {
                let mut word_w = 0.0_f32;
                for ch in word.chars() {
                    let adv = match self.font_for_char(ch) {
                        Some((f, _)) => f.metrics(ch, px).advance_width,
                        None => font_size * 0.55,
                    };
                    word_w += adv;
                }
                let with_space = if current.is_empty() {
                    word_w
                } else {
                    word_w + space_w
                };
                if current_w + with_space <= max_width || current.is_empty() {
                    if !current.is_empty() {
                        current.push(' ');
                        current_w += space_w;
                    }
                    current.push_str(word);
                    current_w += word_w;
                } else {
                    lines.push(std::mem::take(&mut current));
                    current.push_str(word);
                    current_w = word_w;
                }
            }
            lines.push(current);
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }

    pub fn measure_wrapped(&mut self, text: &str, font_size: f32, max_width: f32) -> (f32, f32) {
        let (single_w, line_h) = self.measure(text, font_size);
        if single_w <= max_width || max_width <= 0.0 {
            return (single_w, line_h);
        }
        let lines = self.wrap_lines(text, font_size, max_width);
        let mut max_w = 0.0_f32;
        for line in &lines {
            let (w, _) = self.measure(line, font_size);
            if w > max_w {
                max_w = w;
            }
        }
        (max_w, line_h * lines.len() as f32)
    }

    pub fn draw_text_wrapped(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color_argb: u32,
        max_width: f32,
    ) {
        let (single_w, line_h) = self.measure(text, font_size);
        if single_w <= max_width || max_width <= 0.0 {
            self.draw_text(pixmap, text, x, y, font_size, color_argb, f32::NEG_INFINITY, f32::INFINITY);
            return;
        }
        let lines = self.wrap_lines(text, font_size, max_width);
        for (i, line) in lines.iter().enumerate() {
            let ly = y + (i as f32) * line_h;
            self.draw_text(pixmap, line, x, ly, font_size, color_argb, f32::NEG_INFINITY, f32::INFINITY);
        }
    }

    pub fn draw_text_wrapped_clipped(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color_argb: u32,
        max_width: f32,
        clip_top: f32,
        clip_bottom: f32,
    ) {
        self.draw_text_wrapped_clipped_styled(
            pixmap, text, x, y, font_size, color_argb, max_width, clip_top, clip_bottom,
            None, 0.0,
        );
    }

    pub fn draw_text_wrapped_clipped_styled(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color_argb: u32,
        max_width: f32,
        clip_top: f32,
        clip_bottom: f32,
        line_height_prop: Option<f32>,
        letter_spacing: f32,
    ) {
        self.draw_text_wrapped_clipped_styled_mono(
            pixmap, text, x, y, font_size, color_argb, max_width,
            clip_top, clip_bottom, line_height_prop, letter_spacing, false,
        );
    }

    pub fn draw_text_wrapped_clipped_styled_mono(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color_argb: u32,
        max_width: f32,
        clip_top: f32,
        clip_bottom: f32,
        line_height_prop: Option<f32>,
        letter_spacing: f32,
        is_mono: bool,
    ) {
        let (single_w, intrinsic_h) = self.measure_styled_mono(
            text, font_size, letter_spacing, is_mono,
        );
        let line_h = if line_height_prop.is_some() {
            self.resolve_line_height(font_size, line_height_prop)
        } else {
            intrinsic_h
        };
        let lines: Vec<String> = if single_w <= max_width || max_width <= 0.0 {
            vec![text.to_string()]
        } else {
            self.wrap_lines(text, font_size, max_width)
        };
        for (i, line) in lines.iter().enumerate() {
            let ly = y + (i as f32) * line_h;
            if ly + line_h < clip_top || ly > clip_bottom {
                continue;
            }
            self.draw_text_styled_mono(
                pixmap, line, x, ly, font_size, color_argb,
                clip_top, clip_bottom, letter_spacing, is_mono,
            );
        }
    }

    pub fn draw_text(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color_argb: u32,
        clip_top: f32,
        clip_bottom: f32,
    ) {
        self.draw_text_styled(pixmap, text, x, y, font_size, color_argb, clip_top, clip_bottom, 0.0);
    }

    pub fn draw_text_styled(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color_argb: u32,
        clip_top: f32,
        clip_bottom: f32,
        letter_spacing: f32,
    ) {
        self.draw_text_styled_mono(
            pixmap, text, x, y, font_size, color_argb,
            clip_top, clip_bottom, letter_spacing, false,
        );
    }

    pub fn draw_text_styled_mono(
        &mut self,
        pixmap: &mut Pixmap,
        text: &str,
        x: f32,
        y: f32,
        font_size: f32,
        color_argb: u32,
        clip_top: f32,
        clip_bottom: f32,
        letter_spacing: f32,
        is_mono: bool,
    ) {
        let px_int = (font_size.round() as u32).max(1);
        // Need at least one font.
        if self.primary().is_none() {
            return;
        }

        let a = ((color_argb >> 24) & 0xFF) as u8;
        let r = ((color_argb >> 16) & 0xFF) as u8;
        let g = ((color_argb >> 8) & 0xFF) as u8;
        let b = (color_argb & 0xFF) as u8;

        let ascent = self
            .primary()
            .and_then(|f| f.horizontal_line_metrics(font_size))
            .map(|m| m.ascent)
            .unwrap_or(font_size * 0.8);

        let pen_y = y + ascent;
        let mut pen_x = x;
        let mut first = true;
        // Mono advance — pin to primary's 'M'.
        let mono_advance = if is_mono {
            self.primary().map(|f| f.metrics('M', font_size).advance_width).unwrap_or(font_size * 0.6)
        } else {
            0.0
        };

        let pw = pixmap.width() as i32;
        let ph = pixmap.height() as i32;

        for ch in text.chars() {
            if !first {
                pen_x += letter_spacing;
            }
            first = false;
            // Choose the font that has this glyph.
            let (font_idx, advance) = {
                let res = self.font_for_char(ch);
                match res {
                    Some((f, idx)) => (idx, f.metrics(ch, font_size).advance_width),
                    None => continue,
                }
            };
            let cp = ch as u32;
            let key = (cp, px_int, font_idx);
            if !self.cache.contains_key(&key) {
                let f = &self.fonts[font_idx as usize];
                let (metrics, bitmap) = f.rasterize(ch, font_size);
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
            let glyph = match self.cache.get(&key) {
                Some(g) => g,
                None => continue,
            };

            let cell_offset = if is_mono {
                (mono_advance - glyph.advance) * 0.5
            } else {
                0.0
            };
            let gx = (pen_x + cell_offset + glyph.xmin as f32).round() as i32;
            let gy = (pen_y - glyph.ymin as f32 - glyph.height as f32).round() as i32;

            blit_glyph(
                pixmap, gx, gy, glyph.width, glyph.height, &glyph.bitmap, r, g, b, a, pw, ph,
                clip_top as i32,
                clip_bottom as i32,
            );

            pen_x += if is_mono { mono_advance } else { advance };
        }
    }

    pub fn family_is_mono(family: &str) -> bool {
        let lower = family.to_ascii_lowercase();
        lower.contains("mono")
            || lower.contains("courier")
            || lower.contains("consolas")
            || lower.contains("menlo")
            || lower.contains("jetbrains")
            || lower.contains("fira code")
            || lower.contains("source code")
            || lower.contains("ubuntu mono")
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
    clip_top: i32,
    clip_bottom: i32,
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
        if py < clip_top || py >= clip_bottom {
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
            let alpha = (cov as u32 * a as u32) / 255;
            if alpha == 0 {
                continue;
            }
            let idx = py as usize * pw_us + px as usize;
            let sr = (r as u32 * alpha) / 255;
            let sg = (g as u32 * alpha) / 255;
            let sb = (b as u32 * alpha) / 255;
            let sa = alpha;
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
            if let Some(p) = PremultipliedColorU8::from_rgba(nr as u8, ng as u8, nb as u8, na as u8)
            {
                pixels[idx] = p;
            }
        }
    }
}
