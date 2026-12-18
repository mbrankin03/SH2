//! Gliding-enemy invariant detector for `--enemy-sweep` (`SH2-382`).
//!
//! Flags any locomotion clip or state where root displacement over `N` frames exceeds
//! `min_root_displacement_mm` while the evaluated skeletal bone matrices remain static
//! (`max_bone_delta < min_bone_matrix_delta`), catching gliding-character regressions such as
//! `SH2-373`.

use serde::{Deserialize, Serialize};
use sh2_assets::formats::anm::{evaluate_pose, AnimationFile};
use sh2_assets::formats::mdls::ModelFile;
use sh2_core::animation::AnimationClip;

/// Thresholds governing the gliding-enemy invariant check.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub struct GlidingCheckConfig {
    /// Minimum cumulative root displacement (in PS2 world mm) over the sampled frames before
    /// a clip is considered to be translating across the floor.
    pub min_root_displacement_mm: f32,
    /// Minimum per-bone Frobenius matrix delta required across consecutive sampled frames to
    /// prove the skeleton is articulating rather than frozen in a static pose.
    pub min_bone_matrix_delta: f32,
    /// Number of evenly-spaced frames to sample across a clip (default: `8`).
    pub sample_steps: usize,
}

impl Default for GlidingCheckConfig {
    fn default() -> Self {
        Self {
            min_root_displacement_mm: 25.0,
            min_bone_matrix_delta: 0.02,
            sample_steps: 8,
        }
    }
}

/// Measured skeletal articulation and root-displacement metrics for one enemy clip.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct GlidingCheckResult {
    /// Cumulative root displacement (PS2 world mm) over the evaluated clip span.
    pub total_root_displacement_mm: f32,
    /// Maximum Frobenius norm difference between consecutive sampled poses across all bones.
    pub max_bone_delta: f32,
    /// Mean Frobenius norm difference across consecutive sampled pose pairs.
    pub mean_bone_delta: f32,
    /// Number of pose frames sampled.
    pub frames_evaluated: usize,
    /// `true` when root displacement exceeds threshold while skeletal bone matrices remain static.
    pub is_gliding: bool,
}

/// Computes the max single-bone Frobenius norm difference between two skeletal pose arrays.
#[must_use]
pub fn pose_max_bone_delta(a: &[[[f32; 4]; 4]], b: &[[[f32; 4]; 4]]) -> f32 {
    let n = a.len().min(b.len());
    let mut max_delta = 0.0_f32;
    for bone in 0..n {
        let mut sum_sq = 0.0_f32;
        for r in 0..4 {
            for c in 0..4 {
                let d = a[bone][r][c] - b[bone][r][c];
                sum_sq += d * d;
            }
        }
        max_delta = max_delta.max(sum_sq.sqrt());
    }
    max_delta
}

/// Evaluates the gliding-enemy invariant directly on a sequence of evaluated bone-matrix poses.
///
/// Flags `is_gliding = true` if `total_root_displacement_mm > config.min_root_displacement_mm`
/// while `max_bone_delta < config.min_bone_matrix_delta` (or fewer than 2 poses were supplied).
#[must_use]
pub fn evaluate_gliding_from_poses(
    poses: &[Vec<[[f32; 4]; 4]>],
    frame_span: usize,
    root_motion_mm_per_frame: f32,
    config: &GlidingCheckConfig,
) -> GlidingCheckResult {
    let total_root_displacement_mm = (frame_span.max(1) as f32) * root_motion_mm_per_frame.abs();
    if poses.len() < 2 {
        return GlidingCheckResult {
            total_root_displacement_mm,
            max_bone_delta: 0.0,
            mean_bone_delta: 0.0,
            frames_evaluated: poses.len(),
            is_gliding: total_root_displacement_mm > config.min_root_displacement_mm,
        };
    }

    let mut max_bone_delta = 0.0_f32;
    let mut delta_sum = 0.0_f32;
    let pairs = poses.len() - 1;
    for i in 0..pairs {
        let d = pose_max_bone_delta(&poses[i], &poses[i + 1]);
        max_bone_delta = max_bone_delta.max(d);
        delta_sum += d;
    }
    let mean_bone_delta = delta_sum / (pairs as f32);
    let is_gliding = total_root_displacement_mm > config.min_root_displacement_mm
        && max_bone_delta < config.min_bone_matrix_delta;

    GlidingCheckResult {
        total_root_displacement_mm,
        max_bone_delta,
        mean_bone_delta,
        frames_evaluated: poses.len(),
        is_gliding,
    }
}

/// Samples `clip` from retail `.mdl` + `.anm` and runs [`evaluate_gliding_from_poses`].
#[must_use]
pub fn check_clip_gliding(
    model: &ModelFile,
    bind_locals: &[[[f32; 4]; 4]],
    anm: &AnimationFile,
    clip: AnimationClip,
    root_motion_mm_per_frame: f32,
    config: &GlidingCheckConfig,
) -> GlidingCheckResult {
    if anm.frames.is_empty() {
        return evaluate_gliding_from_poses(&[], 0, root_motion_mm_per_frame, config);
    }
    let last_valid = anm.frames.len() - 1;
    let start = (clip.start_frame as usize).min(last_valid);
    let end = (clip.end_frame as usize).min(last_valid).max(start);
    let frame_span = (end - start) + 1;
    let steps = config.sample_steps.max(2).min(frame_span.max(2));

    let mut poses = Vec::with_capacity(steps);
    for s in 0..steps {
        let t = (s as f32) / ((steps - 1).max(1) as f32);
        let fi = start + ((t * (end - start) as f32).round() as usize);
        let pose = evaluate_pose(&model.parents, bind_locals, &anm.frames[fi.min(last_valid)]);
        poses.push(pose);
    }

    evaluate_gliding_from_poses(&poses, frame_span, root_motion_mm_per_frame, config)
}

#[cfg(test)]
mod tests {
    use super::{evaluate_gliding_from_poses, GlidingCheckConfig};

    fn identity_pose(bones: usize) -> Vec<[[f32; 4]; 4]> {
        vec![
            [
                [1.0, 0.0, 0.0, 0.0],
                [0.0, 1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0, 0.0],
                [0.0, 0.0, 0.0, 1.0],
            ];
            bones
        ]
    }

    #[test]
    fn flags_gliding_when_root_moves_with_static_bones() {
        let poses = vec![identity_pose(12); 6];
        let res = evaluate_gliding_from_poses(&poses, 30, 12.5, &GlidingCheckConfig::default());
        assert!(
            res.is_gliding,
            "static bones + root displacement must flag gliding"
        );
        assert!(res.total_root_displacement_mm > 300.0);
        assert_eq!(res.max_bone_delta, 0.0);
    }

    #[test]
    fn passes_when_bones_articulate_during_locomotion() {
        let mut poses = vec![identity_pose(12); 6];
        for (idx, p) in poses.iter_mut().enumerate() {
            let angle = (idx as f32) * 0.25;
            p[4][0][0] = angle.cos();
            p[4][0][1] = -angle.sin();
            p[4][1][0] = angle.sin();
            p[4][1][1] = angle.cos();
            p[4][2][3] = (idx as f32) * 18.0;
        }
        let res = evaluate_gliding_from_poses(&poses, 30, 12.5, &GlidingCheckConfig::default());
        assert!(!res.is_gliding, "articulating locomotion clip must pass");
        assert!(res.max_bone_delta > 1.0);
    }

    #[test]
    fn does_not_flag_stationary_idle_or_dead_pose() {
        let poses = vec![identity_pose(12); 6];
        let res = evaluate_gliding_from_poses(&poses, 15, 0.0, &GlidingCheckConfig::default());
        assert!(
            !res.is_gliding,
            "zero root displacement must not flag gliding"
        );
    }
}
