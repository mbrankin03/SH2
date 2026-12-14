//! Pure CPU `16x16`-tile temporal oscillation & 2D camera-rotation reprojection analysis
//! (`SH2-290`).

use super::metrics::{ScreenRect, SweepThresholds, TileOscillationResult, TILE_SIZE};

/// Bilinearly samples `(fx, fy)` from a `width x height` luma buffer, clamping to bounds.
#[inline]
fn sample_luma_2d(frame: &[f32], width: u32, height: u32, fx: f32, fy: f32) -> f32 {
    let max_x = (width - 1) as f32;
    let max_y = (height - 1) as f32;
    let cx = fx.clamp(0.0, max_x);
    let cy = fy.clamp(0.0, max_y);
    let x0 = cx.floor() as u32;
    let y0 = cy.floor() as u32;
    let x1 = (x0 + 1).min(width - 1);
    let y1 = (y0 + 1).min(height - 1);
    let tx = cx - x0 as f32;
    let ty = cy - y0 as f32;
    let row0 = (y0 * width) as usize;
    let row1 = (y1 * width) as usize;
    let a = frame[row0 + x0 as usize];
    let b = frame[row0 + x1 as usize];
    let c = frame[row1 + x0 as usize];
    let d = frame[row1 + x1 as usize];
    let top = a + (b - a) * tx;
    let bot = c + (d - c) * tx;
    top + (bot - top) * ty
}

/// Applies a separable 3×3 box low-pass filter to suppress 1-pixel subpixel texture-aliasing
/// phase ringing during camera pan while preserving 3px+ Z-fighting strips and `16x16` dropouts.
fn box_blur_3x3(src: &[f32], width: u32, height: u32) -> Vec<f32> {
    let w = width as usize;
    let h = height as usize;
    let mut tmp = vec![0.0f32; w * h];
    let mut dst = vec![0.0f32; w * h];
    for y in 0..h {
        let row = y * w;
        for x in 0..w {
            let xm = x.saturating_sub(1);
            let xp = (x + 1).min(w - 1);
            tmp[row + x] = (src[row + xm] + src[row + x] + src[row + xp]) * (1.0 / 3.0);
        }
    }
    for y in 0..h {
        let ym = y.saturating_sub(1) * w;
        let yc = y * w;
        let yp = (y + 1).min(h - 1) * w;
        for x in 0..w {
            dst[yc + x] = (tmp[ym + x] + tmp[yc + x] + tmp[yp + x]) * (1.0 / 3.0);
        }
    }
    dst
}

/// Optional pure-rotation 2D reprojection context mapping a pixel `(x, y)` in frame `t` back to
/// its corresponding screen coordinates in frame `t - 1` (`prev1`) and `t - 2` (`prev2`).
#[derive(Debug, Clone, Copy)]
pub struct RotationReprojection {
    /// `proj * rot_prev1 * rot_curr^-1 * inv_proj` (constant across fixed-step yaw pan).
    pub clip_curr_to_prev1: glam::Mat4,
    /// `proj * rot_prev2 * rot_curr^-1 * inv_proj`.
    pub clip_curr_to_prev2: glam::Mat4,
}

impl RotationReprojection {
    /// Builds a pure-rotation reprojection between consecutive frames given `proj`, `inv_proj`,
    /// and the camera view matrices `view_t0`, `view_t1`, `view_t2` (translation stripped so
    /// reprojection is a pure 2D homography invariant to depth).
    #[must_use]
    pub fn from_views(
        proj: glam::Mat4,
        inv_proj: glam::Mat4,
        view_t0: glam::Mat4,
        view_t1: glam::Mat4,
        view_t2: glam::Mat4,
    ) -> Self {
        let strip_t = |v: glam::Mat4| -> glam::Mat4 {
            let mut m = v;
            m.w_axis = glam::Vec4::W;
            m
        };
        let r0 = strip_t(view_t0);
        let r1 = strip_t(view_t1);
        let r2_inv = strip_t(view_t2).inverse();
        Self {
            clip_curr_to_prev1: proj * (r1 * r2_inv) * inv_proj,
            clip_curr_to_prev2: proj * (r0 * r2_inv) * inv_proj,
        }
    }

    #[inline]
    fn map_pixel(m: &glam::Mat4, x: u32, y: u32, width: u32, height: u32) -> Option<(f32, f32)> {
        let ndc_x = ((x as f32 + 0.5) / width as f32) * 2.0 - 1.0;
        let ndc_y = 1.0 - ((y as f32 + 0.5) / height as f32) * 2.0;
        let clip = *m * glam::Vec4::new(ndc_x, ndc_y, 0.5, 1.0);
        if clip.w.abs() < 1e-6 {
            return None;
        }
        let px = ((clip.x / clip.w) * 0.5 + 0.5) * width as f32 - 0.5;
        let py = (0.5 - (clip.y / clip.w) * 0.5) * height as f32 - 0.5;
        if px >= 1.0
            && px <= (width.saturating_sub(2)) as f32
            && py >= 1.0
            && py <= (height.saturating_sub(2)) as f32
        {
            Some((px, py))
        } else {
            None
        }
    }
}

/// Computes per-`16x16`-tile temporal oscillation across `luma_frames` (`N >= 3`) with optional
/// exact 2D camera-rotation reprojection (`reproj`).
#[must_use]
pub fn compute_tile_oscillation_with_reprojection(
    luma_frames: &[Vec<f32>],
    width: u32,
    height: u32,
    reproj: Option<RotationReprojection>,
    player_mask: Option<ScreenRect>,
    thresholds: &SweepThresholds,
) -> TileOscillationResult {
    let npix = (width as usize) * (height as usize);
    let tiles_x = width.div_ceil(TILE_SIZE);
    let tiles_y = height.div_ceil(TILE_SIZE);
    let ntiles = (tiles_x as usize) * (tiles_y as usize);

    if luma_frames.len() < 3 || npix == 0 {
        return TileOscillationResult {
            max_tile_score: 0.0,
            max_tile_coords: (0, 0),
            flagged_tile_count: 0,
            worst_frame_idx: 0,
            per_tile_scores: vec![0.0; ntiles],
            per_pixel_osc_map: vec![0.0; npix],
        };
    }

    let smoothed: Vec<Vec<f32>> = if reproj.is_some() {
        luma_frames
            .iter()
            .map(|f| box_blur_3x3(f, width, height))
            .collect()
    } else {
        Vec::new()
    };
    let frames_ref: &[Vec<f32>] = if reproj.is_some() {
        &smoothed
    } else {
        luma_frames
    };

    let reproj_coords: Vec<Option<(f32, f32, f32, f32)>> = if let Some(rp) = reproj {
        let mut coords = Vec::with_capacity(npix);
        for y in 0..height {
            for x in 0..width {
                let c =
                    RotationReprojection::map_pixel(&rp.clip_curr_to_prev1, x, y, width, height)
                        .zip(RotationReprojection::map_pixel(
                            &rp.clip_curr_to_prev2,
                            x,
                            y,
                            width,
                            height,
                        ))
                        .map(|((x1, y1), (x2, y2))| (x1, y1, x2, y2));
                coords.push(c);
            }
        }
        coords
    } else {
        Vec::new()
    };

    let mut peak_osc = vec![0.0f32; npix];
    let mut frame_osc = vec![0.0f32; npix];
    let mut rev_count = vec![0u16; npix];
    let mut tile_max_mean_osc = vec![0.0f32; ntiles];
    let mut worst_frame_idx = 2usize;
    let mut worst_frame_energy = 0.0f64;
    let min_rev = thresholds.min_reversal_delta;

    for t in 2..frames_ref.len() {
        let f0 = &frames_ref[t - 2];
        let f1 = &frames_ref[t - 1];
        let f2 = &frames_ref[t];
        if f0.len() != npix || f1.len() != npix || f2.len() != npix {
            continue;
        }
        frame_osc.fill(0.0);
        let mut frame_energy = 0.0f64;
        if reproj.is_none() {
            for i in 0..npix {
                let d_prev = f1[i] - f0[i];
                let d_curr = f2[i] - f1[i];
                if d_prev * d_curr < 0.0 && d_prev.abs().min(d_curr.abs()) >= min_rev {
                    let accel = (d_curr - d_prev).abs();
                    frame_osc[i] = accel;
                    if accel > peak_osc[i] {
                        peak_osc[i] = accel;
                    }
                    rev_count[i] = rev_count[i].saturating_add(1);
                    frame_energy += f64::from(accel);
                }
            }
        } else {
            for (i, coord) in reproj_coords.iter().enumerate() {
                let Some((x1, y1, x2, y2)) = *coord else {
                    continue;
                };
                let v0 = sample_luma_2d(f0, width, height, x2, y2);
                let v1 = sample_luma_2d(f1, width, height, x1, y1);
                let v2 = f2[i];
                let d_prev = v1 - v0;
                let d_curr = v2 - v1;
                if d_prev * d_curr < 0.0 && d_prev.abs().min(d_curr.abs()) >= min_rev {
                    let accel = (d_curr - d_prev).abs();
                    frame_osc[i] = accel;
                    if accel > peak_osc[i] {
                        peak_osc[i] = accel;
                    }
                    rev_count[i] = rev_count[i].saturating_add(1);
                    frame_energy += f64::from(accel);
                }
            }
        }

        // Evaluate per-tile simultaneous oscillation energy on frame `t`.
        for ty in 0..tiles_y {
            let y0 = ty * TILE_SIZE;
            let y1 = (y0 + TILE_SIZE).min(height);
            for tx in 0..tiles_x {
                let x0 = tx * TILE_SIZE;
                let x1 = (x0 + TILE_SIZE).min(width);
                let mut sum = 0.0f32;
                let mut unmasked = 0u32;
                for y in y0..y1 {
                    let row_off = (y * width) as usize;
                    for x in x0..x1 {
                        let idx = row_off + x as usize;
                        if reproj.is_some() && reproj_coords[idx].is_none() {
                            continue;
                        }
                        if let Some(ref mask) = player_mask {
                            if mask.contains(x, y) {
                                continue;
                            }
                        }
                        unmasked += 1;
                        sum += frame_osc[idx];
                    }
                }
                if unmasked > 0 {
                    let mean_t = sum / unmasked as f32;
                    let tidx = (ty * tiles_x + tx) as usize;
                    if mean_t > tile_max_mean_osc[tidx] {
                        tile_max_mean_osc[tidx] = mean_t;
                    }
                }
            }
        }

        if frame_energy > worst_frame_energy {
            worst_frame_energy = frame_energy;
            worst_frame_idx = t;
        }
    }

    let max_possible_reversals = (frames_ref.len() - 2) as f32;
    let mut per_tile_scores = vec![0.0f32; ntiles];
    let mut max_tile_score = 0.0f32;
    let mut max_tile_coords = (0u32, 0u32);
    let mut flagged_tile_count = 0usize;

    for ty in 0..tiles_y {
        let y0 = ty * TILE_SIZE;
        let y1 = (y0 + TILE_SIZE).min(height);
        for tx in 0..tiles_x {
            let x0 = tx * TILE_SIZE;
            let x1 = (x0 + TILE_SIZE).min(width);
            let mut active_rev_sum = 0u32;
            let mut active_pixels = 0u32;

            for y in y0..y1 {
                let row_off = (y * width) as usize;
                for x in x0..x1 {
                    let idx = row_off + x as usize;
                    if reproj.is_some() && reproj_coords[idx].is_none() {
                        continue;
                    }
                    if let Some(ref mask) = player_mask {
                        if mask.contains(x, y) {
                            continue;
                        }
                    }
                    if peak_osc[idx] > 0.0 {
                        active_rev_sum += u32::from(rev_count[idx]);
                        active_pixels += 1;
                    }
                }
            }

            let tile_idx = (ty * tiles_x + tx) as usize;
            let mean_osc = tile_max_mean_osc[tile_idx];
            let score = if mean_osc > 0.0 && active_pixels > 0 {
                let rev_density =
                    (active_rev_sum as f32 / active_pixels as f32) / max_possible_reversals;
                mean_osc * (1.0 + rev_density)
            } else {
                0.0
            };

            per_tile_scores[tile_idx] = score;
            if score > max_tile_score {
                max_tile_score = score;
                max_tile_coords = (tx, ty);
            }
            if score > thresholds.max_tile_oscillation {
                flagged_tile_count += 1;
            }
        }
    }

    TileOscillationResult {
        max_tile_score,
        max_tile_coords,
        flagged_tile_count,
        worst_frame_idx,
        per_tile_scores,
        per_pixel_osc_map: peak_osc,
    }
}

/// Computes per-`16x16`-tile temporal oscillation without reprojection.
#[must_use]
pub fn compute_tile_oscillation(
    luma_frames: &[Vec<f32>],
    width: u32,
    height: u32,
    player_mask: Option<ScreenRect>,
    thresholds: &SweepThresholds,
) -> TileOscillationResult {
    compute_tile_oscillation_with_reprojection(
        luma_frames,
        width,
        height,
        None,
        player_mask,
        thresholds,
    )
}
