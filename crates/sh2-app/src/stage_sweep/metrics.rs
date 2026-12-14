//! Pure CPU visual, luminance, void, and spatial invariant types & evaluators for the
//! autonomous 214-room headless sweep (`SH2-290`).

use serde::{Deserialize, Serialize};

/// Headless sweep render width in pixels (`40 * 16 = 640`).
pub const SWEEP_WIDTH: u32 = 640;

/// Headless sweep render height in pixels (`22 * 16 = 352`).
pub const SWEEP_HEIGHT: u32 = 352;

/// Screen tile width and height in pixels (`16x16` grid -> `40x22 = 880` tiles).
pub const TILE_SIZE: u32 = 16;

/// Number of horizontal `16x16` tiles across [`SWEEP_WIDTH`].
pub const TILES_X: u32 = SWEEP_WIDTH / TILE_SIZE;

/// Number of vertical `16x16` tiles across [`SWEEP_HEIGHT`].
pub const TILES_Y: u32 = SWEEP_HEIGHT / TILE_SIZE;

/// Default number of consecutive frames rendered per room/mode during the micro-walk stimulus.
pub const SWEEP_FRAME_COUNT: usize = 16;

/// Inclusive pixel-space bounding rectangle used to mask dynamic player capsule silhouettes
/// from background flicker scoring.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenRect {
    pub min_x: u32,
    pub min_y: u32,
    pub max_x: u32,
    pub max_y: u32,
}

impl ScreenRect {
    /// Returns `true` if pixel `(x, y)` lies inside this rectangle.
    #[inline]
    #[must_use]
    pub const fn contains(&self, x: u32, y: u32) -> bool {
        x >= self.min_x && x <= self.max_x && y >= self.min_y && y <= self.max_y
    }
}

/// Typed anomaly categories detected by the visual & spatial sweep.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum AnomalyFlag {
    /// One or more `16x16` tiles exceeded the temporal sign-reversing oscillation threshold.
    FlickerOscillation,
    /// Frame `p95` BT.601 luminance fell below the pitch-black floor.
    PitchBlack,
    /// Frame `p5` BT.601 luminance exceeded the blown-out whiteout ceiling.
    BlownOut,
    /// Fraction of pixels matching the room clear color exceeded the void threshold.
    VoidClearColor,
    /// `|player_y - cld_floor_y|` exceeded the floor-snapping tolerance.
    FloorMismatch,
    /// Camera eye-ray intersected a non-`Thru` `.cld` wall (`clCheckHitEyeVectorWall` `0x00139b90`).
    CameraInsideWall,
    /// Camera or bone transform matrix contained `NaN` or `±inf`.
    NonFiniteMatrix,
    /// Retail `.map`, `.cld`, or texture asset failed to load.
    AssetLoadError,
}

/// Configurable thresholds for classifying visual and spatial anomalies.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct SweepThresholds {
    /// Maximum allowed per-tile sign-reversing oscillation score (`[0..510]`).
    pub max_tile_oscillation: f32,
    /// Minimum per-frame luma delta (out of 255) required to count as a non-quantization reversal.
    pub min_reversal_delta: f32,
    /// Minimum `p95` BT.601 luminance (out of 255) before flagging [`AnomalyFlag::PitchBlack`].
    pub min_p95_luma: f32,
    /// Maximum `p5` BT.601 luminance (out of 255) before flagging [`AnomalyFlag::BlownOut`].
    pub max_p5_luma: f32,
    /// Maximum fraction `[0.0, 1.0]` of clear-color pixels before flagging [`AnomalyFlag::VoidClearColor`].
    pub max_void_ratio: f32,
    /// Maximum allowed `|player_y - cld_floor_y|` in PS2 world millimeters.
    pub max_floor_delta_mm: f32,
    /// Per-channel RGB tolerance when matching the room clear color.
    pub clear_color_tolerance: u8,
}

impl Default for SweepThresholds {
    fn default() -> Self {
        Self {
            max_tile_oscillation: 28.0,
            min_reversal_delta: 4.0,
            min_p95_luma: 8.0,
            max_p5_luma: 245.0,
            max_void_ratio: 0.92,
            max_floor_delta_mm: 250.0,
            clear_color_tolerance: 3,
        }
    }
}

/// Per-frame BT.601 luminance percentile & clear-color void metrics.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct LuminanceStats {
    pub p5: f32,
    pub p50: f32,
    pub p95: f32,
    pub mean: f32,
    pub clear_void_ratio: f32,
}

/// Per-room temporal oscillation analysis over all `16x16` screen tiles.
#[derive(Debug, Clone)]
pub struct TileOscillationResult {
    /// Peak oscillation score across all `16x16` tiles (never diluted by whole-screen average).
    pub max_tile_score: f32,
    /// `(tile_x, tile_y)` coordinates of the worst `16x16` tile.
    pub max_tile_coords: (u32, u32),
    /// Number of `16x16` tiles exceeding `thresholds.max_tile_oscillation`.
    pub flagged_tile_count: usize,
    /// Frame index `t` (`2..N`) with the highest global oscillation energy.
    pub worst_frame_idx: usize,
    /// Flat per-tile scores (`tiles_x * tiles_y`).
    pub per_tile_scores: Vec<f32>,
    /// Per-pixel peak sign-reversing second-difference energy (`width * height`) for diff heatmaps.
    pub per_pixel_osc_map: Vec<f32>,
}

/// Spatial & mathematical invariants checked per room.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct SpatialInvariants {
    /// `|player_y - cld_floor_y|` in PS2 mm, or `None` when the room has no `.cld` floor.
    pub player_floor_delta_mm: Option<f32>,
    /// `true` if a non-`Thru` `.cld` wall lies between the camera eye and target
    /// (`clCheckHitEyeVectorWall` `0x00139b90`).
    pub camera_wall_occluded: bool,
    /// `true` iff every entry of the camera view-projection and bone matrices is finite.
    pub matrices_finite: bool,
}

/// Converts tightly-packed RGBA8 pixels to BT.601 luma (`0.299 R + 0.587 G + 0.114 B` in `[0, 255]`).
#[must_use]
pub fn rgba_to_luma_bt601(rgba: &[u8]) -> Vec<f32> {
    let mut out = Vec::with_capacity(rgba.len() / 4);
    for px in rgba.as_chunks::<4>().0 {
        let y = 0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2]);
        out.push(y);
    }
    out
}

/// Computes BT.601 `p5`/`p50`/`p95`/mean luminance and clear-color void pixel ratio in O(N).
#[must_use]
pub fn compute_luminance_and_void(
    rgba: &[u8],
    clear_rgb: [u8; 3],
    tolerance: u8,
) -> LuminanceStats {
    let chunks = rgba.as_chunks::<4>().0;
    let total = chunks.len();
    if total == 0 {
        return LuminanceStats::default();
    }

    let mut hist = [0u32; 256];
    let mut luma_sum = 0.0f64;
    let mut void_pixels = 0usize;

    for px in chunks {
        let y = 0.299 * f32::from(px[0]) + 0.587 * f32::from(px[1]) + 0.114 * f32::from(px[2]);
        let bin = (y.round().clamp(0.0, 255.0)) as usize;
        hist[bin] += 1;
        luma_sum += f64::from(y);

        if px[0].abs_diff(clear_rgb[0]) <= tolerance
            && px[1].abs_diff(clear_rgb[1]) <= tolerance
            && px[2].abs_diff(clear_rgb[2]) <= tolerance
        {
            void_pixels += 1;
        }
    }

    let percentile = |pct: f64| -> f32 {
        let target = ((total as f64) * pct).ceil() as u64;
        let mut acc = 0u64;
        for (bin, &count) in hist.iter().enumerate() {
            acc += u64::from(count);
            if acc >= target.max(1) {
                return bin as f32;
            }
        }
        255.0
    };

    LuminanceStats {
        p5: percentile(0.05),
        p50: percentile(0.50),
        p95: percentile(0.95),
        mean: (luma_sum / total as f64) as f32,
        clear_void_ratio: void_pixels as f32 / total as f32,
    }
}

/// Evaluates all anomaly flags for a single room/mode sweep from its luminance, oscillation,
/// and spatial invariant measurements.
#[must_use]
pub fn evaluate_anomalies(
    luma: &LuminanceStats,
    osc: &TileOscillationResult,
    spatial: &SpatialInvariants,
    thresholds: &SweepThresholds,
) -> Vec<AnomalyFlag> {
    let mut flags = Vec::new();
    if osc.max_tile_score > thresholds.max_tile_oscillation {
        flags.push(AnomalyFlag::FlickerOscillation);
    }
    if luma.p95 < thresholds.min_p95_luma {
        flags.push(AnomalyFlag::PitchBlack);
    }
    if luma.p5 > thresholds.max_p5_luma {
        flags.push(AnomalyFlag::BlownOut);
    }
    if luma.clear_void_ratio > thresholds.max_void_ratio {
        flags.push(AnomalyFlag::VoidClearColor);
    }
    if let Some(delta_mm) = spatial.player_floor_delta_mm {
        if delta_mm > thresholds.max_floor_delta_mm || !delta_mm.is_finite() {
            flags.push(AnomalyFlag::FloorMismatch);
        }
    }
    if spatial.camera_wall_occluded {
        flags.push(AnomalyFlag::CameraInsideWall);
    }
    if !spatial.matrices_finite {
        flags.push(AnomalyFlag::NonFiniteMatrix);
    }
    flags
}

/// Returns `true` iff every element of a 4×4 matrix is finite (`!NaN && !Inf`).
#[inline]
#[must_use]
pub fn mat4_is_finite(m: &glam::Mat4) -> bool {
    m.to_cols_array().iter().all(|v| v.is_finite())
}
