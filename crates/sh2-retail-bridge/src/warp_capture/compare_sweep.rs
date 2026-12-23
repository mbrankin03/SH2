//! Offline PNG visual comparator matching retail warp-capture references against
//! `sh2-app --visual-sweep-all-rooms` (`reports/sweep`) frames (`SH2-403`).

use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use serde::{Deserialize, Serialize};

use crate::{BridgeError, Result};

/// Tile size matching `sh2-app::stage_sweep::TILE_SIZE` (`16×16` pixels).
pub const COMPARE_TILE_SIZE: u32 = 16;

/// Quantitative luminance and pixel-difference metrics between two aligned PNG frames.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImageDiffMetrics {
    /// Width compared in pixels.
    pub width: u32,
    /// Height compared in pixels.
    pub height: u32,
    /// Mean absolute BT.601 luma difference in `[0.0, 255.0]`.
    pub luma_mae: f32,
    /// Root-mean-square BT.601 luma error in `[0.0, 255.0]`.
    pub luma_rmse: f32,
    /// Peak Signal-to-Noise Ratio in decibels (`99.0` capped for identical frames).
    pub psnr_db: f32,
    /// Worst `16×16` tile mean absolute luma difference in `[0.0, 255.0]`.
    pub max_tile_luma_delta: f32,
}

/// Per-room comparison record between a retail reference PNG and a `reports/sweep` PNG.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SweepImageDiffEntry {
    /// Target identifier (e.g. `"er01"`, `"ob01"`).
    pub target_id: String,
    /// Retail reference PNG path.
    pub retail_png: String,
    /// Matched `reports/sweep` PNG path.
    pub sweep_png: String,
    /// Computed luminance & tile-delta metrics.
    pub metrics: ImageDiffMetrics,
}

/// Aggregate comparison report across all matched retail-vs-sweep PNG pairs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SweepComparisonReport {
    /// Retail reference directory.
    pub retail_dir: String,
    /// `sh2-app --visual-sweep-all-rooms` output directory.
    pub sweep_dir: String,
    /// Mean of `luma_mae` across all matched rooms.
    pub mean_luma_mae: f32,
    /// Lowest (worst) PSNR observed across all matched rooms.
    pub min_psnr_db: f32,
    /// Per-room comparison entries sorted by `target_id`.
    pub entries: Vec<SweepImageDiffEntry>,
}

/// Compute BT.601 luma MAE, RMSE, PSNR, and worst `16×16` tile delta between two PNG files.
///
/// If the images have different dimensions, `sweep_path` is resized with bilinear filtering to
/// match `retail_path`'s dimensions before computing metrics.
pub fn compare_png_pair(retail_path: &Path, sweep_path: &Path) -> Result<ImageDiffMetrics> {
    let retail_img = image::open(retail_path)
        .map_err(|err| BridgeError::InvalidArgs(format!("open {}: {err}", retail_path.display())))?
        .to_rgb8();
    let sweep_raw = image::open(sweep_path)
        .map_err(|err| BridgeError::InvalidArgs(format!("open {}: {err}", sweep_path.display())))?
        .to_rgb8();

    let (w, h) = retail_img.dimensions();
    if w == 0 || h == 0 {
        return Err(BridgeError::InvalidArgs("empty image dimensions".into()));
    }
    let sweep_img = if sweep_raw.dimensions() == (w, h) {
        sweep_raw
    } else {
        image::imageops::resize(&sweep_raw, w, h, FilterType::Triangle)
    };

    let mut abs_sum = 0.0f64;
    let mut sq_sum = 0.0f64;
    let mut luma_diffs = vec![0.0f32; (w as usize) * (h as usize)];

    for (idx, (rp, sp)) in retail_img.pixels().zip(sweep_img.pixels()).enumerate() {
        let rl = rgb_to_luma_bt601(rp[0], rp[1], rp[2]);
        let sl = rgb_to_luma_bt601(sp[0], sp[1], sp[2]);
        let d = (rl - sl).abs();
        luma_diffs[idx] = d;
        abs_sum += f64::from(d);
        sq_sum += f64::from(d) * f64::from(d);
    }

    let n = (w as f64) * (h as f64);
    let mae = (abs_sum / n) as f32;
    let mse = sq_sum / n;
    let rmse = mse.sqrt() as f32;
    let psnr_db = if mse <= 1e-9 {
        99.0
    } else {
        (10.0 * ((255.0f64 * 255.0) / mse).log10()) as f32
    };

    let mut max_tile_luma_delta = 0.0f32;
    let tiles_x = w.div_ceil(COMPARE_TILE_SIZE);
    let tiles_y = h.div_ceil(COMPARE_TILE_SIZE);
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let x0 = tx * COMPARE_TILE_SIZE;
            let y0 = ty * COMPARE_TILE_SIZE;
            let x1 = (x0 + COMPARE_TILE_SIZE).min(w);
            let y1 = (y0 + COMPARE_TILE_SIZE).min(h);
            let mut tile_sum = 0.0f32;
            let mut count = 0u32;
            for y in y0..y1 {
                for x in x0..x1 {
                    tile_sum += luma_diffs[(y * w + x) as usize];
                    count += 1;
                }
            }
            if count > 0 {
                max_tile_luma_delta = max_tile_luma_delta.max(tile_sum / (count as f32));
            }
        }
    }

    Ok(ImageDiffMetrics {
        width: w,
        height: h,
        luma_mae: mae,
        luma_rmse: rmse,
        psnr_db,
        max_tile_luma_delta,
    })
}

/// Compare every `<target_id>_retail.png` in `retail_dir` against matching PNGs in `sweep_dir`
/// (`<target_id>_vanilla.png`, `<target_id>_vanilla_strip.png`, or `<target_id>.png`).
pub fn compare_retail_against_sweep_dir(
    retail_dir: &Path,
    sweep_dir: &Path,
) -> Result<SweepComparisonReport> {
    let mut retail_files: Vec<(String, PathBuf)> = Vec::new();
    for entry in std::fs::read_dir(retail_dir)? {
        let path = entry?.path();
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if let Some(target_id) = name.strip_suffix("_retail.png") {
            retail_files.push((target_id.to_string(), path));
        }
    }
    retail_files.sort_by(|a, b| a.0.cmp(&b.0));

    let mut entries = Vec::new();
    for (target_id, retail_path) in retail_files {
        let candidates = [
            sweep_dir.join(format!("{target_id}_vanilla.png")),
            sweep_dir.join(format!("{target_id}.png")),
            sweep_dir.join(format!("{target_id}_enhanced.png")),
        ];
        let Some(sweep_path) = candidates.into_iter().find(|p| p.is_file()) else {
            continue;
        };
        let metrics = compare_png_pair(&retail_path, &sweep_path)?;
        entries.push(SweepImageDiffEntry {
            target_id,
            retail_png: retail_path.display().to_string(),
            sweep_png: sweep_path.display().to_string(),
            metrics,
        });
    }

    let mean_luma_mae = if entries.is_empty() {
        0.0
    } else {
        entries.iter().map(|e| e.metrics.luma_mae).sum::<f32>() / (entries.len() as f32)
    };
    let min_psnr_db = entries
        .iter()
        .map(|e| e.metrics.psnr_db)
        .fold(99.0f32, f32::min);

    Ok(SweepComparisonReport {
        retail_dir: retail_dir.display().to_string(),
        sweep_dir: sweep_dir.display().to_string(),
        mean_luma_mae,
        min_psnr_db,
        entries,
    })
}

#[inline]
fn rgb_to_luma_bt601(r: u8, g: u8, b: u8) -> f32 {
    0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)
}
