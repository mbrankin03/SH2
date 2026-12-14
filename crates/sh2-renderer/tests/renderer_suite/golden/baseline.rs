//! Golden baseline storage, `UPDATE_GOLDEN=1` refresh, and tiered SSIM assertions (`SH2-293`).
//!
//! Baselines live in `$SH2_GOLDEN_DIR` (default `<workspace>/tests/golden_baselines/`, gitignored
//! so retail-asset renders are never committed to public git). Failure diffs are written to
//! `<workspace>/target/golden_diffs/<scene_id>_diff.png`.

use std::path::{Path, PathBuf};

use super::diff_image::save_three_panel_diff_png;
use super::ssim::{compute_ssim, SsimReport};

/// Tolerance tier matched to the determinism of the rendering backend.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoldenTier {
    /// Deterministic pure-CPU rasterization (`sh2-ui`): global & min-tile `>= 0.9999`.
    CpuUi,
    /// Software 3D rasterizer (Mesa Lavapipe / WARP): global `>= 0.995`, min-tile `>= 0.980`.
    Software3d,
    /// Discrete/integrated hardware GPU: global `>= 0.985`, min-tile `>= 0.940`.
    HardwareGpu,
}

impl GoldenTier {
    /// Minimum acceptable global combined SSIM for this tier.
    #[must_use]
    pub const fn min_global_ssim(self) -> f64 {
        match self {
            Self::CpuUi => 0.9999,
            Self::Software3d => 0.995,
            Self::HardwareGpu => 0.985,
        }
    }

    /// Minimum acceptable worst 8×8 tile SSIM for this tier.
    #[must_use]
    pub const fn min_tile_ssim(self) -> f64 {
        match self {
            Self::CpuUi => 0.9999,
            Self::Software3d => 0.980,
            Self::HardwareGpu => 0.940,
        }
    }
}

/// Outcome returned by [`assert_golden_rgba`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GoldenOutcome {
    /// `UPDATE_GOLDEN=1` was set and the baseline PNG was written/refreshed.
    Updated,
    /// Baseline matched within the requested [`GoldenTier`] tolerances.
    Matched(SsimReport),
    /// Baseline file did not exist and neither `UPDATE_GOLDEN=1` nor `SH2_GOLDEN_STRICT=1` was set.
    SkippedMissingBaseline,
}

fn env_flag_enabled(name: &str) -> bool {
    std::env::var(name).ok().is_some_and(|v| {
        let t = v.trim();
        t == "1" || t.eq_ignore_ascii_case("true") || t.eq_ignore_ascii_case("yes")
    })
}

/// Returns `true` when `SH2_GOLDEN_STRICT=1` is active (missing baselines, retail assets, or
/// headless GPU adapters must fail loudly rather than skipping silently).
#[must_use]
pub fn is_strict_mode() -> bool {
    env_flag_enabled("SH2_GOLDEN_STRICT")
}

/// Walks upward from `CARGO_MANIFEST_DIR` (or cwd) to locate the Cargo workspace root.
#[must_use]
pub fn workspace_root() -> PathBuf {
    let start = std::env::var_os("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_else(|| PathBuf::from("."));
    let mut cur = start.as_path();
    loop {
        let cargo_toml = cur.join("Cargo.toml");
        if let Ok(text) = std::fs::read_to_string(&cargo_toml) {
            if text.contains("[workspace]") {
                return cur.to_path_buf();
            }
        }
        match cur.parent() {
            Some(parent) => cur = parent,
            None => return start,
        }
    }
}

/// Resolves the golden baseline directory (`$SH2_GOLDEN_DIR` or `<workspace>/tests/golden_baselines`).
#[must_use]
pub fn golden_baseline_dir() -> PathBuf {
    if let Ok(raw) = std::env::var("SH2_GOLDEN_DIR") {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return PathBuf::from(trimmed);
        }
    }
    workspace_root().join("tests").join("golden_baselines")
}

/// Resolves the failure diff output directory (`<workspace>/target/golden_diffs`).
#[must_use]
pub fn golden_diff_dir() -> PathBuf {
    workspace_root().join("target").join("golden_diffs")
}

fn save_rgba_png(path: &Path, width: u32, height: u32, rgba: &[u8]) {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("create golden directory");
    }
    image::save_buffer(path, rgba, width, height, image::ColorType::Rgba8)
        .unwrap_or_else(|e| panic!("failed to save PNG {}: {e}", path.display()));
}

/// Compares `actual_rgba` against the golden baseline for `scene_id` under `tier`.
///
/// - When `UPDATE_GOLDEN=1`, writes `<baseline_dir>/<scene_id>.png` and returns
///   [`GoldenOutcome::Updated`].
/// - When the baseline does not exist and `SH2_GOLDEN_STRICT=1` is NOT set, logs a note and
///   returns [`GoldenOutcome::SkippedMissingBaseline`].
/// - When `SH2_GOLDEN_STRICT=1` and the baseline is missing, panics.
/// - When SSIM falls below `tier` thresholds, saves a 3-panel diff PNG to
///   `target/golden_diffs/<scene_id>_diff.png` and panics with diagnostics.
pub fn assert_golden_rgba(
    scene_id: &str,
    width: u32,
    height: u32,
    actual_rgba: &[u8],
    tier: GoldenTier,
) -> GoldenOutcome {
    if let Ok(export_dir) = std::env::var("SH2_GOLDEN_EXPORT_ACTUAL_DIR") {
        let trimmed = export_dir.trim();
        if !trimmed.is_empty() {
            save_rgba_png(
                &PathBuf::from(trimmed).join(format!("{scene_id}.png")),
                width,
                height,
                actual_rgba,
            );
        }
    }

    let baseline_path = golden_baseline_dir().join(format!("{scene_id}.png"));
    if env_flag_enabled("UPDATE_GOLDEN") {
        save_rgba_png(&baseline_path, width, height, actual_rgba);
        return GoldenOutcome::Updated;
    }

    if !baseline_path.is_file() {
        if is_strict_mode() {
            panic!(
                "SH2_GOLDEN_STRICT=1: missing golden baseline for `{scene_id}` at {}. \
                 Run with UPDATE_GOLDEN=1 to generate baselines.",
                baseline_path.display()
            );
        }
        eprintln!(
            "[golden] skipping `{scene_id}`: baseline not found at {} (set UPDATE_GOLDEN=1 to generate)",
            baseline_path.display()
        );
        return GoldenOutcome::SkippedMissingBaseline;
    }

    let golden_img = image::open(&baseline_path)
        .unwrap_or_else(|e| {
            panic!(
                "failed to read golden baseline {}: {e}",
                baseline_path.display()
            )
        })
        .to_rgba8();
    assert_eq!(
        (golden_img.width(), golden_img.height()),
        (width, height),
        "golden baseline `{scene_id}` dimension mismatch: golden={}x{}, actual={}x{}",
        golden_img.width(),
        golden_img.height(),
        width,
        height
    );

    let report = compute_ssim(width, height, golden_img.as_raw(), actual_rgba);
    let min_global = tier.min_global_ssim();
    let min_tile = tier.min_tile_ssim();

    if report.global_ssim < min_global || report.min_tile_ssim < min_tile {
        let diff_path = golden_diff_dir().join(format!("{scene_id}_diff.png"));
        let _ = save_three_panel_diff_png(
            &diff_path,
            width,
            height,
            golden_img.as_raw(),
            actual_rgba,
            &report,
        );
        panic!(
            "Golden SSIM regression for `{scene_id}` ({tier:?}): \
             global_ssim={:.6} (min {:.4}), min_tile_ssim={:.6} (min {:.4}) at tile {:?}, \
             luma={:.6}, rgb_min={:.6}, max_abs_diff={}, mean_abs_diff={:.3}. \
             3-panel diff saved to {}",
            report.global_ssim,
            min_global,
            report.min_tile_ssim,
            min_tile,
            report.worst_tile,
            report.global_luma_ssim,
            report.global_rgb_min_ssim,
            report.max_abs_channel_diff,
            report.mean_abs_diff,
            diff_path.display()
        );
    }

    GoldenOutcome::Matched(report)
}
