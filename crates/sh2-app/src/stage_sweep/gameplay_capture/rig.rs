//! Skeletal rig loading and verified `AnimationClip` pose sampling for `--headless-gameplay`.

use std::path::Path;
use std::sync::Arc;

use glam::Vec3;
use sh2_assets::formats::anm::{
    compute_bind_locals, compute_skin_matrices_with_inv, evaluate_pose, parse_anm, AnimationFile,
};
use sh2_assets::formats::mdls::{parse_mdl, ModelFile};
use sh2_core::ai::creatures::anim::{LyingFigureAnimClips, MannequinAnimClips, NurseAnimClips};
use sh2_core::animation::{AnimationClip, JamesBasicClips};
use sh2_core::campaign::replay::EnemyTickSnapshot;
use sh2_renderer::skeletal::GpuSkeletalMesh;
use sh2_renderer::RenderContext;

use crate::stage_sweep::enemy_sweep::render::compile_enemy_gpu_mesh;

/// Offline QA capture displacement threshold (PS2 mm per 30 Hz frame) above which James plays
/// [`JamesBasicClips::WALK`] instead of [`JamesBasicClips::IDLE`].
pub(super) const CAPTURE_WALK_STEP_MM: f32 = 2.5;

/// Offline QA capture displacement threshold (PS2 mm per 30 Hz frame) above which James plays
/// [`JamesBasicClips::RUN1`] instead of [`JamesBasicClips::WALK`].
pub(super) const CAPTURE_RUN_STEP_MM: f32 = 45.0;

/// GPU-uploaded skeletal character/enemy rig with validated non-empty `.anm` frame storage.
pub(super) struct LoadedRig {
    model: ModelFile,
    anm: AnimationFile,
    bind: Vec<[[f32; 4]; 4]>,
    pub(super) gpu: GpuSkeletalMesh,
    pub(super) tex: Vec<Arc<wgpu::BindGroup>>,
}

impl LoadedRig {
    /// Parses a retail `.mdl` and `.anm` pair, validates that `.anm` contains at least one frame,
    /// and uploads the skeletal mesh + textures onto `ctx`.
    pub(super) fn load(
        ctx: &RenderContext,
        data_dir: &Path,
        mdl_rel: &str,
        anm_rel: &str,
    ) -> Result<Self, String> {
        let model = parse_mdl(
            &std::fs::read(data_dir.join(mdl_rel))
                .map_err(|e| format!("Failed to read {mdl_rel}: {e}"))?,
        )
        .map_err(|e| format!("parse_mdl({mdl_rel}) failed: {e}"))?;
        let anm = parse_anm(
            &std::fs::read(data_dir.join(anm_rel))
                .map_err(|e| format!("Failed to read {anm_rel}: {e}"))?,
            model.bone_count,
            &model.parents,
        )
        .map_err(|e| format!("parse_anm({anm_rel}) failed: {e}"))?;
        if anm.frames.is_empty() {
            return Err(format!("parse_anm({anm_rel}) returned 0 animation frames"));
        }
        let bind = compute_bind_locals(&model.parents, &model.initial_matrices);
        let (gpu, tex) = compile_enemy_gpu_mesh(ctx, &model);
        Ok(Self {
            model,
            anm,
            bind,
            gpu,
            tex,
        })
    }

    /// Evaluates world-space skinning matrices for `clip` at 30 Hz `frame_num` placed at `pos`
    /// (PS2 world mm) and `yaw` (radians). Safely clamps out-of-range frame indices.
    pub(super) fn skin_for_clip(
        &self,
        clip: AnimationClip,
        frame_num: usize,
        pos: Vec3,
        yaw: f32,
    ) -> Vec<[[f32; 4]; 4]> {
        let fi = sample_clip_frame(clip, frame_num, self.anm.frames.len());
        let Some(frame) = self.anm.frames.get(fi).or_else(|| self.anm.frames.first()) else {
            return Vec::new();
        };
        let pose = evaluate_pose(&self.model.parents, &self.bind, frame);
        let mut skin = compute_skin_matrices_with_inv(&pose, &self.model.inv_initial_matrices);
        let (s, c) = yaw.sin_cos();
        let w = [
            [c, 0.0, s, pos.x],
            [0.0, 1.0, 0.0, pos.y],
            [-s, 0.0, c, pos.z],
            [0.0, 0.0, 0.0, 1.0],
        ];
        for m in &mut skin {
            let orig = *m;
            for r in 0..4 {
                for col in 0..4 {
                    m[r][col] = w[r][0] * orig[0][col]
                        + w[r][1] * orig[1][col]
                        + w[r][2] * orig[2][col]
                        + w[r][3] * orig[3][col];
                }
            }
        }
        skin
    }
}

/// Maps a 30 Hz capture `frame_num` onto an absolute `.anm` frame index within `clip`, scaling
/// playback speed by `clip.fps / 30.0` (`SLUS_202.28` `2048 = 30.0 fps`) and clamping to
/// `0..total_frames`.
pub(super) fn sample_clip_frame(
    clip: AnimationClip,
    frame_num: usize,
    total_frames: usize,
) -> usize {
    if total_frames == 0 {
        return 0;
    }
    let start = (clip.start_frame as usize).min(total_frames - 1);
    let end = (clip.end_frame as usize).clamp(start, total_frames - 1);
    let span = (end - start) + 1;
    let scaled_step = ((frame_num as f32) * (clip.fps / 30.0).max(0.05)).floor() as usize;
    let offset = if clip.looping {
        scaled_step % span
    } else {
        scaled_step.min(span - 1)
    };
    start + offset
}

/// Selects the verified `SLUS_202.28` `pjames_anim` locomotion clip for James from per-frame
/// horizontal displacement.
pub(super) fn select_james_clip(step_mm: f32) -> AnimationClip {
    if step_mm >= CAPTURE_RUN_STEP_MM {
        JamesBasicClips::RUN1
    } else if step_mm >= CAPTURE_WALK_STEP_MM {
        JamesBasicClips::WALK
    } else {
        JamesBasicClips::IDLE
    }
}

/// Maps a replay enemy species string to its retail `.mdl` and `.anm` relative asset paths.
pub(super) fn enemy_asset_paths(species: &str) -> Option<(&'static str, &'static str)> {
    match species {
        "Nurse" => Some(("chr/nse/nse.mdl", "chr/nse/nse.anm")),
        "LyingFigure" => Some(("chr/scu/scu.mdl", "chr/scu/scu.anm")),
        "Mannequin" => Some(("chr/mkn/mkn.mdl", "chr/mkn/mkn.anm")),
        _ => None,
    }
}

/// Selects the verified `SLUS_202.28` enemy animation clip matching `enemy.species`, `is_dead`,
/// and `state_tag`.
pub(super) fn select_enemy_clip(enemy: &EnemyTickSnapshot) -> AnimationClip {
    match enemy.species.as_str() {
        "Nurse" => {
            if enemy.is_dead {
                NurseAnimClips::DEAD
            } else {
                match enemy.state_tag.as_str() {
                    "Attack" => NurseAnimClips::PIPE_SWING,
                    "Damage" | "Stagger" => NurseAnimClips::FLINCH,
                    "Wander" | "Chase" => NurseAnimClips::TWITCH_WALK,
                    _ => NurseAnimClips::STAND,
                }
            }
        }
        "LyingFigure" => {
            if enemy.is_dead {
                LyingFigureAnimClips::DEAD
            } else {
                match enemy.state_tag.as_str() {
                    "Attack" => LyingFigureAnimClips::ACID_SPRAY,
                    "Damage" | "Stagger" => LyingFigureAnimClips::FLINCH,
                    "Wander" | "Chase" => LyingFigureAnimClips::WALK,
                    _ => LyingFigureAnimClips::STAND,
                }
            }
        }
        "Mannequin" => {
            if enemy.is_dead {
                MannequinAnimClips::DEAD
            } else {
                match enemy.state_tag.as_str() {
                    "Attack" => MannequinAnimClips::ARM_SWING,
                    "Damage" | "Stagger" => MannequinAnimClips::FLINCH,
                    "Wander" | "Chase" => MannequinAnimClips::WALK,
                    _ => MannequinAnimClips::STAY,
                }
            }
        }
        _ => NurseAnimClips::STAND,
    }
}
