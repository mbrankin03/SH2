//! 3-panel `[Golden | Actual | 4x Amplified Diff]` failure image generator (`SH2-293`).

use std::path::Path;

use super::ssim::{SsimReport, SSIM_TILE_SIZE};

/// Width of the vertical separator bar between panels in pixels.
pub const PANEL_GAP_PX: u32 = 2;

/// Amplification multiplier applied to per-channel absolute RGB differences in panel 3.
pub const DIFF_AMPLIFICATION: u16 = 4;

/// Builds a 3-panel RGBA8 comparison strip `[Golden | Actual | 4x Amplified Diff]`.
///
/// When `report.min_tile_ssim < 0.9999`, draws a 1 px red highlight border around
/// `report.worst_tile` in the diff panel so regressions are immediately visible.
#[must_use]
pub fn build_three_panel_diff_rgba(
    width: u32,
    height: u32,
    golden_rgba: &[u8],
    actual_rgba: &[u8],
    report: &SsimReport,
) -> (u32, u32, Vec<u8>) {
    let out_w = width * 3 + PANEL_GAP_PX * 2;
    let out_h = height;
    let mut out = vec![0u8; (out_w as usize) * (out_h as usize) * 4];
    let gap_color = [48u8, 48, 56, 255];

    let x_actual = width + PANEL_GAP_PX;
    let x_diff = width * 2 + PANEL_GAP_PX * 2;

    for y in 0..height {
        let src_row = (y as usize) * (width as usize) * 4;
        let dst_row = (y as usize) * (out_w as usize) * 4;

        // Panel 1: Golden
        out[dst_row..dst_row + (width as usize) * 4]
            .copy_from_slice(&golden_rgba[src_row..src_row + (width as usize) * 4]);

        // Gap 1
        for gx in 0..PANEL_GAP_PX {
            let dst = dst_row + ((width + gx) as usize) * 4;
            out[dst..dst + 4].copy_from_slice(&gap_color);
        }

        // Panel 2: Actual
        let act_dst = dst_row + (x_actual as usize) * 4;
        out[act_dst..act_dst + (width as usize) * 4]
            .copy_from_slice(&actual_rgba[src_row..src_row + (width as usize) * 4]);

        // Gap 2
        for gx in 0..PANEL_GAP_PX {
            let dst = dst_row + ((width * 2 + PANEL_GAP_PX + gx) as usize) * 4;
            out[dst..dst + 4].copy_from_slice(&gap_color);
        }

        // Panel 3: 4x Amplified Diff
        for x in 0..width {
            let s = src_row + (x as usize) * 4;
            let d = dst_row + ((x_diff + x) as usize) * 4;
            for c in 0..3 {
                let diff = u16::from(golden_rgba[s + c].abs_diff(actual_rgba[s + c]));
                out[d + c] = (diff * DIFF_AMPLIFICATION).min(255) as u8;
            }
            out[d + 3] = 255;
        }
    }

    if report.min_tile_ssim < 0.9999 {
        let (wx, wy) = report.worst_tile;
        let x0 = wx.saturating_sub(1);
        let y0 = wy.saturating_sub(1);
        let x1 = (wx + SSIM_TILE_SIZE).min(width.saturating_sub(1));
        let y1 = (wy + SSIM_TILE_SIZE).min(height.saturating_sub(1));
        let highlight = [255u8, 48, 48, 255];

        for x in x0..=x1 {
            for &y in &[y0, y1] {
                let d = ((y as usize) * (out_w as usize) + (x_diff + x) as usize) * 4;
                out[d..d + 4].copy_from_slice(&highlight);
            }
        }
        for y in y0..=y1 {
            for &x in &[x0, x1] {
                let d = ((y as usize) * (out_w as usize) + (x_diff + x) as usize) * 4;
                out[d..d + 4].copy_from_slice(&highlight);
            }
        }
    }

    (out_w, out_h, out)
}

/// Renders and saves a 3-panel `[Golden | Actual | 4x Amplified Diff]` PNG to `path`.
pub fn save_three_panel_diff_png(
    path: &Path,
    width: u32,
    height: u32,
    golden_rgba: &[u8],
    actual_rgba: &[u8],
    report: &SsimReport,
) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let (out_w, out_h, out_rgba) =
        build_three_panel_diff_rgba(width, height, golden_rgba, actual_rgba, report);
    image::save_buffer(path, &out_rgba, out_w, out_h, image::ColorType::Rgba8)
        .map_err(std::io::Error::other)
}

#[cfg(test)]
mod tests {
    use super::super::ssim::compute_ssim;
    use super::*;

    #[test]
    fn three_panel_diff_layout_and_amplification() {
        let (w, h) = (32u32, 24u32);
        let mut golden = vec![0u8; (w * h * 4) as usize];
        for y in 0..h {
            for x in 0..w {
                let i = ((y * w + x) * 4) as usize;
                golden[i] = 40;
                golden[i + 1] = 80;
                golden[i + 2] = 120;
                golden[i + 3] = 255;
            }
        }
        let mut actual = golden.clone();
        // Shift a 8x8 tile at (8, 8) by +20 in red -> 4x amplified diff = 80
        for y in 8..16 {
            for x in 8..16 {
                let i = ((y * w + x) * 4) as usize;
                actual[i] = 60;
            }
        }
        let rep = compute_ssim(w, h, &golden, &actual);
        let (ow, oh, buf) = build_three_panel_diff_rgba(w, h, &golden, &actual, &rep);
        assert_eq!(ow, w * 3 + PANEL_GAP_PX * 2);
        assert_eq!(oh, h);

        let x_diff = w * 2 + PANEL_GAP_PX * 2;
        let interior = ((12 * ow + (x_diff + 12)) * 4) as usize;
        assert_eq!(buf[interior], 80);
        assert_eq!(buf[interior + 1], 0);
        assert_eq!(buf[interior + 2], 0);
        assert_eq!(buf[interior + 3], 255);

        if let Ok(sample_path) = std::env::var("SH2_GOLDEN_SAMPLE_DIFF_OUT") {
            save_three_panel_diff_png(Path::new(&sample_path), w, h, &golden, &actual, &rep)
                .expect("save sample diff");
        }
    }
}
