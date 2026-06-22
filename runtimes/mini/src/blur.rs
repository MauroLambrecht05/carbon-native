// Separable Gaussian blur for the box-shadow rasterizer.
//
// CSS `box-shadow: ... <blur> ...` specifies the blur radius in CSS px.
// The standard interpretation maps that to a Gaussian standard
// deviation σ ≈ blur_radius / 2. We build the 1D kernel up to ±3σ
// (covers >99.7% of the curve), apply horizontally into a scratch
// buffer, then vertically back into the pixmap. Separable Gaussian
// gives true rotational symmetry — better than the previous 3-pass
// box-blur approximation at the same cost-class, and identical to
// what browsers / Skia do.
//
// Complexity: O(w*h*k) where k = 6σ+1 ≈ 3*radius+1. For typical UI
// shadow radii (4–16 px), the per-shadow cost is well under a
// millisecond on a 200×60 box.

use tiny_skia::Pixmap;

/// In-place Gaussian blur. `radius` is the CSS-style blur radius.
/// The actual filter σ ≈ radius / 2. Radius 0 = no-op.
pub fn box_blur(pixmap: &mut Pixmap, radius: u32) {
    if radius == 0 { return; }
    gaussian_blur(pixmap, radius as f32 * 0.5);
}

pub fn gaussian_blur(pixmap: &mut Pixmap, sigma: f32) {
    if sigma < 0.4 { return; }
    let w = pixmap.width() as usize;
    let h = pixmap.height() as usize;
    if w == 0 || h == 0 { return; }

    // ±3σ covers 99.7% of the curve — anything beyond contributes <0.3%.
    let r = (sigma * 3.0).ceil().max(1.0) as usize;
    let kernel = build_kernel(sigma, r);

    let mut temp = vec![0u8; w * h * 4];
    let src = pixmap.data_mut();
    blur_h(src, &mut temp, w, h, r, &kernel);
    blur_v(&temp, src, w, h, r, &kernel);
}

fn build_kernel(sigma: f32, r: usize) -> Vec<f32> {
    let size = 2 * r + 1;
    let mut k = vec![0.0f32; size];
    let two_sigma_sq = 2.0 * sigma * sigma;
    let mut sum = 0.0;
    for i in 0..size {
        let x = (i as f32) - (r as f32);
        let w = (-(x * x) / two_sigma_sq).exp();
        k[i] = w;
        sum += w;
    }
    // Normalize so the kernel preserves overall pixmap energy.
    for v in &mut k { *v /= sum; }
    k
}

fn blur_h(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize, kernel: &[f32]) {
    let kernel_len = kernel.len();
    for y in 0..h {
        let row = y * w * 4;
        for x in 0..w {
            let mut rc = 0.0f32;
            let mut gc = 0.0f32;
            let mut bc = 0.0f32;
            let mut ac = 0.0f32;
            for k in 0..kernel_len {
                let kx = (x as i32 + k as i32 - r as i32).clamp(0, w as i32 - 1) as usize;
                let p = row + kx * 4;
                let weight = kernel[k];
                rc += src[p] as f32 * weight;
                gc += src[p + 1] as f32 * weight;
                bc += src[p + 2] as f32 * weight;
                ac += src[p + 3] as f32 * weight;
            }
            let dp = row + x * 4;
            dst[dp]     = rc.round().clamp(0.0, 255.0) as u8;
            dst[dp + 1] = gc.round().clamp(0.0, 255.0) as u8;
            dst[dp + 2] = bc.round().clamp(0.0, 255.0) as u8;
            dst[dp + 3] = ac.round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn blur_v(src: &[u8], dst: &mut [u8], w: usize, h: usize, r: usize, kernel: &[f32]) {
    let stride = w * 4;
    let kernel_len = kernel.len();
    for x in 0..w {
        let col = x * 4;
        for y in 0..h {
            let mut rc = 0.0f32;
            let mut gc = 0.0f32;
            let mut bc = 0.0f32;
            let mut ac = 0.0f32;
            for k in 0..kernel_len {
                let ky = (y as i32 + k as i32 - r as i32).clamp(0, h as i32 - 1) as usize;
                let p = ky * stride + col;
                let weight = kernel[k];
                rc += src[p] as f32 * weight;
                gc += src[p + 1] as f32 * weight;
                bc += src[p + 2] as f32 * weight;
                ac += src[p + 3] as f32 * weight;
            }
            let dp = y * stride + col;
            dst[dp]     = rc.round().clamp(0.0, 255.0) as u8;
            dst[dp + 1] = gc.round().clamp(0.0, 255.0) as u8;
            dst[dp + 2] = bc.round().clamp(0.0, 255.0) as u8;
            dst[dp + 3] = ac.round().clamp(0.0, 255.0) as u8;
        }
    }
}
