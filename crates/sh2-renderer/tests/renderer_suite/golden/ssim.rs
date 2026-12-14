//! Pure-Rust 8×8 windowed BT.601 luma + per-channel RGB SSIM comparison engine (`SH2-293`).
//!
//! Zero external math crates required. Computes both global mean SSIM and worst-tile SSIM
//! across 8×8 blocks so localized regressions (e.g. a broken mirror decal, missing HUD icon,
//! or Z-fighting patch) are caught even when the whole-frame average stays high.

/// Standard Wang et al. (2004) SSIM stability constants for 8-bit dynamic range (`L = 255.0`).
const K1: f64 = 0.01;
const K2: f64 = 0.03;
const L: f64 = 255.0;
const C1: f64 = (K1 * L) * (K1 * L);
const C2: f64 = (K2 * L) * (K2 * L);

/// Window edge size in pixels for tiled SSIM evaluation.
pub const SSIM_TILE_SIZE: u32 = 8;

/// Detailed result of comparing a golden RGBA8 image against an actual RGBA8 image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SsimReport {
    /// Mean BT.601 luminance SSIM across all 8×8 tiles.
    pub global_luma_ssim: f64,
    /// Mean `min(R, G, B)` SSIM across all 8×8 tiles.
    pub global_rgb_min_ssim: f64,
    /// Mean conservative combined SSIM (`min(luma, R, G, B)`) across all 8×8 tiles.
    pub global_ssim: f64,
    /// Worst (minimum) combined SSIM observed in any single 8×8 tile.
    pub min_tile_ssim: f64,
    /// Top-left pixel coordinates `(x, y)` of the worst-scoring 8×8 tile.
    pub worst_tile: (u32, u32),
    /// Maximum absolute per-channel difference (`0..=255`) across RGB channels.
    pub max_abs_channel_diff: u8,
    /// Mean absolute per-channel RGB difference across all pixels.
    pub mean_abs_diff: f64,
    /// Total number of 8×8 tiles evaluated.
    pub tile_count: usize,
}

#[inline]
fn bt601_luma(r: u8, g: u8, b: u8) -> f64 {
    0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b)
}

#[derive(Default)]
struct ChannelAccum {
    sum_x: f64,
    sum_y: f64,
    sum_xx: f64,
    sum_yy: f64,
    sum_xy: f64,
    count: usize,
}

impl ChannelAccum {
    #[inline]
    fn push(&mut self, x: f64, y: f64) {
        self.sum_x += x;
        self.sum_y += y;
        self.sum_xx += x * x;
        self.sum_yy += y * y;
        self.sum_xy += x * y;
        self.count += 1;
    }

    #[inline]
    fn ssim(&self) -> f64 {
        if self.count == 0 {
            return 1.0;
        }
        let n = self.count as f64;
        let mu_x = self.sum_x / n;
        let mu_y = self.sum_y / n;
        let var_x = (self.sum_xx / n - mu_x * mu_x).max(0.0);
        let var_y = (self.sum_yy / n - mu_y * mu_y).max(0.0);
        let cov_xy = self.sum_xy / n - mu_x * mu_y;

        let num = (2.0 * mu_x * mu_y + C1) * (2.0 * cov_xy + C2);
        let den = (mu_x * mu_x + mu_y * mu_y + C1) * (var_x + var_y + C2);
        if den <= 0.0 {
            1.0
        } else {
            (num / den).clamp(-1.0, 1.0)
        }
    }
}

/// Computes 8×8 tiled BT.601 luma and RGB min-SSIM between two tightly-packed RGBA8 buffers.
///
/// # Panics
/// Panics if `width == 0`, `height == 0`, or either buffer's byte length does not equal
/// `width * height * 4`.
#[must_use]
pub fn compute_ssim(width: u32, height: u32, golden_rgba: &[u8], actual_rgba: &[u8]) -> SsimReport {
    let expected_len = (width as usize) * (height as usize) * 4;
    assert!(
        width > 0 && height > 0,
        "SSIM image dimensions must be non-zero"
    );
    assert_eq!(
        golden_rgba.len(),
        expected_len,
        "golden RGBA buffer length mismatch"
    );
    assert_eq!(
        actual_rgba.len(),
        expected_len,
        "actual RGBA buffer length mismatch"
    );

    let mut max_abs_diff: u8 = 0;
    let mut sum_abs_diff: u64 = 0;
    for (g, a) in golden_rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(actual_rgba.as_chunks::<4>().0.iter())
    {
        for c in 0..3 {
            let d = g[c].abs_diff(a[c]);
            if d > max_abs_diff {
                max_abs_diff = d;
            }
            sum_abs_diff += u64::from(d);
        }
    }
    let mean_abs_diff = sum_abs_diff as f64 / ((width as usize) * (height as usize) * 3) as f64;

    let tiles_x = width.div_ceil(SSIM_TILE_SIZE);
    let tiles_y = height.div_ceil(SSIM_TILE_SIZE);
    let mut sum_luma_ssim = 0.0;
    let mut sum_rgb_min_ssim = 0.0;
    let mut sum_combined_ssim = 0.0;
    let mut min_tile_ssim = f64::INFINITY;
    let mut worst_tile = (0u32, 0u32);
    let mut tile_count = 0usize;

    for ty in 0..tiles_y {
        let y0 = ty * SSIM_TILE_SIZE;
        let y1 = (y0 + SSIM_TILE_SIZE).min(height);
        for tx in 0..tiles_x {
            let x0 = tx * SSIM_TILE_SIZE;
            let x1 = (x0 + SSIM_TILE_SIZE).min(width);

            let mut acc_y = ChannelAccum::default();
            let mut acc_r = ChannelAccum::default();
            let mut acc_g = ChannelAccum::default();
            let mut acc_b = ChannelAccum::default();

            for y in y0..y1 {
                let row_base = (y as usize) * (width as usize) * 4;
                for x in x0..x1 {
                    let idx = row_base + (x as usize) * 4;
                    let (gr, gg, gb) =
                        (golden_rgba[idx], golden_rgba[idx + 1], golden_rgba[idx + 2]);
                    let (ar, ag, ab) =
                        (actual_rgba[idx], actual_rgba[idx + 1], actual_rgba[idx + 2]);
                    acc_y.push(bt601_luma(gr, gg, gb), bt601_luma(ar, ag, ab));
                    acc_r.push(f64::from(gr), f64::from(ar));
                    acc_g.push(f64::from(gg), f64::from(ag));
                    acc_b.push(f64::from(gb), f64::from(ab));
                }
            }

            let luma_s = acc_y.ssim();
            let rgb_min_s = acc_r.ssim().min(acc_g.ssim()).min(acc_b.ssim());
            let combined_s = luma_s.min(rgb_min_s);

            sum_luma_ssim += luma_s;
            sum_rgb_min_ssim += rgb_min_s;
            sum_combined_ssim += combined_s;
            tile_count += 1;

            if combined_s < min_tile_ssim {
                min_tile_ssim = combined_s;
                worst_tile = (x0, y0);
            }
        }
    }

    let inv_tiles = 1.0 / (tile_count.max(1) as f64);
    SsimReport {
        global_luma_ssim: sum_luma_ssim * inv_tiles,
        global_rgb_min_ssim: sum_rgb_min_ssim * inv_tiles,
        global_ssim: sum_combined_ssim * inv_tiles,
        min_tile_ssim,
        worst_tile,
        max_abs_channel_diff: max_abs_diff,
        mean_abs_diff,
        tile_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient_image(w: u32, h: u32) -> Vec<u8> {
        let mut buf = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let idx = ((y * w + x) * 4) as usize;
                buf[idx] = ((x * 255) / w.max(1)) as u8;
                buf[idx + 1] = ((y * 255) / h.max(1)) as u8;
                buf[idx + 2] = (((x + y) * 127) / (w + h).max(1)) as u8;
                buf[idx + 3] = 255;
            }
        }
        buf
    }

    #[test]
    fn identical_images_score_exact_one() {
        let img = gradient_image(64, 48);
        let rep = compute_ssim(64, 48, &img, &img);
        assert!((rep.global_ssim - 1.0).abs() < 1e-12);
        assert!((rep.min_tile_ssim - 1.0).abs() < 1e-12);
        assert_eq!(rep.max_abs_channel_diff, 0);
        assert_eq!(rep.tile_count, 48);
    }

    #[test]
    fn localized_tile_corruption_drops_min_tile_ssim() {
        let golden = gradient_image(64, 64);
        let mut actual = golden.clone();
        // Corrupt a single 8x8 tile at (40, 24)
        for y in 24..32 {
            for x in 40..48 {
                let idx = ((y * 64 + x) * 4) as usize;
                actual[idx] = 255 - actual[idx];
                actual[idx + 1] = 255 - actual[idx + 1];
                actual[idx + 2] = 255 - actual[idx + 2];
            }
        }
        let rep = compute_ssim(64, 64, &golden, &actual);
        assert!(
            rep.global_ssim > 0.95,
            "63/64 tiles identical -> global SSIM stays high: {}",
            rep.global_ssim
        );
        assert!(
            rep.min_tile_ssim < 0.5,
            "corrupted tile must drop min_tile_ssim sharply: {}",
            rep.min_tile_ssim
        );
        assert_eq!(rep.worst_tile, (40, 24));
    }

    #[test]
    fn chroma_only_shift_caught_by_rgb_min_ssim() {
        let w = 16;
        let h = 16;
        let mut golden = vec![0u8; (w * h * 4) as usize];
        let mut actual = vec![0u8; (w * h * 4) as usize];
        for i in 0..(w * h) as usize {
            // Similar BT.601 luma (~114), wildly different chroma (pure green vs red+blue)
            golden[i * 4..i * 4 + 4].copy_from_slice(&[20, 180, 20, 255]);
            actual[i * 4..i * 4 + 4].copy_from_slice(&[250, 20, 240, 255]);
        }
        let rep = compute_ssim(w, h, &golden, &actual);
        assert!(
            rep.global_luma_ssim > 0.99,
            "luma is matched by design: {}",
            rep.global_luma_ssim
        );
        assert!(
            rep.global_rgb_min_ssim < 0.3,
            "RGB min-SSIM must catch chroma shift: {}",
            rep.global_rgb_min_ssim
        );
        assert!(rep.global_ssim < 0.3);
    }
}
