//! Thin GPU asset cache & per-bone transform / skeletal animation driver for animated stage-placed
//! `.mdl` props (`stagemdl.c`: Hotel Lobby Music Box `0x0524` & Key `0x0747`, Labyrinth Rotating
//! Cube `0x0522`, Elevator Gate `0x0530`, Fan `0x0523`, Ropes `0x041c`, Cage `0x043a`, Hotel
//! Elevators `0x0556`/`0x0519`, Rooftop Bed/Frame `0x0517`, BFW Mansion `0x0572`/`0x0566`/`0x0567`,
//! Wood Side Old Man Coin `0x071f`, Maria Resting S3 `0x0106` with `0x0d49`).
//!
//! Consumes pure [`StageModelInstance`] descriptors emitted by `sh2-core::campaign` without
//! duplicating any stage/flag/puzzle domain logic inside `sh2-app` (`AGENTS.md` §1).

use std::collections::HashMap;

use crate::assets::{load_character_asset, CharacterAsset};
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_core::campaign::{build_prop_world_matrix, npc_anim_clip_for_id, CampaignNpcKind};
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::stagemdl::{stage_model_anim_clip, StageModelInstance, StageModelKind};
use sh2_renderer::RenderContext;

/// Lightweight per-instance bone buffer & skinning scratch state for an animated stage model.
struct StageModelGpuState {
    gpu_mesh: sh2_renderer::GpuSkeletalMesh,
    skin_scratch: Vec<[[f32; 4]; 4]>,
    /// Per-instance `(last_anim_id, elapsed_secs)` animation clock for skeletally animated stage
    /// models (e.g. Stage 20 Maria Resting Room S3 `0x0106`, `anim_id = 0x0d49`).
    anim_clock: Option<(u16, f32)>,
}

/// Lazy-loaded GPU asset cache & per-bone transform evaluator for active `stagemdl.c` instances.
pub(crate) struct CampaignStageModelCache {
    /// Active stage model descriptors synchronized from `CampaignEffects::active_stage_models`.
    pub active_models: Vec<StageModelInstance>,
    /// Shared `.mdl` (and optional `.anm`) GPU assets keyed by [`StageModelKind`].
    shared_assets: HashMap<StageModelKind, Option<CharacterAsset>>,
    /// Per-`(kind, instance_id)` lightweight `GpuSkeletalMesh` handles + skinning matrix buffers.
    instances: HashMap<(StageModelKind, u8), StageModelGpuState>,
}

impl CampaignStageModelCache {
    /// Creates an empty animated stage-model cache with no resident GPU assets.
    #[must_use]
    pub fn new() -> Self {
        Self {
            active_models: Vec::new(),
            shared_assets: HashMap::new(),
            instances: HashMap::new(),
        }
    }

    /// Synchronizes active animated stage models from `sh2-core`, lazy-loading any newly visible
    /// `.mdl` (and optional `.anm`) asset once and evicting unused kinds when leaving a stage.
    ///
    /// Returns `true` iff at least one `.mdl` synchronously loaded from disk.
    pub fn sync_active_models(
        &mut self,
        ctx: &RenderContext,
        models: &[StageModelInstance],
        quality: WorldTextureQuality,
    ) -> bool {
        if self.active_models != models {
            self.active_models.clear();
            self.active_models.extend_from_slice(models);
        }

        self.instances.retain(|&(kind, inst_id), _| {
            self.active_models
                .iter()
                .any(|m| m.kind == kind && m.instance_id == inst_id && m.visible)
        });
        self.shared_assets.retain(|&kind, _| {
            self.active_models
                .iter()
                .any(|m| m.kind == kind && m.visible)
        });

        let mut loaded_any = false;
        for model in &self.active_models {
            if !model.visible {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(vac) =
                self.shared_assets.entry(model.kind)
            {
                let data_prefixed = format!("data/{}", model.asset_rel_path);
                let anm_data_prefixed = model.anm_rel_path.map(|p| format!("data/{p}"));
                let anm_candidates: Vec<&str> = match (&anm_data_prefixed, model.anm_rel_path) {
                    (Some(prefixed), Some(raw)) => vec![prefixed.as_str(), raw],
                    _ => Vec::new(),
                };
                let loaded = load_character_asset(
                    ctx,
                    model.asset_rel_path,
                    &[data_prefixed.as_str(), model.asset_rel_path],
                    &anm_candidates,
                    quality,
                );
                if loaded.is_some() {
                    loaded_any = true;
                    tracing::info!(
                        "[Campaign StageModel] Loaded {:?} ({:#06x} {}, anm={:?})",
                        model.kind,
                        model.model_kind_id,
                        model.asset_rel_path,
                        model.anm_rel_path,
                    );
                }
                vac.insert(loaded);
            }

            let inst_key = (model.kind, model.instance_id);
            if let std::collections::hash_map::Entry::Vacant(vac) = self.instances.entry(inst_key) {
                if let Some(Some(shared)) = self.shared_assets.get(&model.kind) {
                    let gpu_mesh = shared
                        .gpu_mesh
                        .clone_instance(&ctx.device, &ctx.skeletal_pipeline.bone_bind_group_layout);
                    vac.insert(StageModelGpuState {
                        gpu_mesh,
                        skin_scratch: Vec::new(),
                        anim_clock: None,
                    });
                }
            }
        }
        loaded_any
    }

    /// Reloads active stage-model textures when `WorldTextureQuality` changes in Options.
    pub fn reload_textures_for_quality(
        &mut self,
        ctx: &RenderContext,
        quality: WorldTextureQuality,
    ) {
        for asset in self.shared_assets.values_mut().flatten() {
            asset.reload_textures_for_quality(ctx, quality);
        }
    }

    /// Clears active models and evicts all resident GPU assets (e.g. returning to Title).
    pub fn clear(&mut self) {
        self.active_models.clear();
        self.instances.clear();
        self.shared_assets.clear();
    }

    /// Evaluates world-space skinning matrices for each visible [`StageModelInstance`]:
    /// - When `model.anim_id` is `Some(anim_id)` and a matching `.anm` track is loaded (e.g.
    ///   Stage 20 Maria Resting Room S3 `0x0106`, `anim_id = 0x0d49`, `p_hhh_mar_anim[1]`),
    ///   samples the 1:1 `shAnimeInfo` clip instead of rendering a T-pose (`SH2-395`).
    /// - Otherwise applies every [`sh2_core::events::stagemdl::BoneTransformOverride`] onto its
    ///   target bone in row-major space.
    pub fn evaluate_transforms(&mut self, dt_sec: f32, is_paused: bool) {
        if self.active_models.is_empty() {
            return;
        }
        for model in &self.active_models {
            if !model.visible {
                continue;
            }
            let Some(Some(shared)) = self.shared_assets.get_mut(&model.kind) else {
                continue;
            };
            let Some(inst) = self.instances.get_mut(&(model.kind, model.instance_id)) else {
                continue;
            };
            let bone_count = shared.model.bone_count.max(1);
            let root_cols =
                build_prop_world_matrix(model.model_kind_id, model.position_mm, model.rotation_rad);

            if let Some(anim_id) = model.anim_id {
                let frame_count = shared.anm.frames.len();
                if frame_count > 0 {
                    let clip = stage_model_anim_clip(model.model_kind_id, anim_id)
                        .unwrap_or_else(|| npc_anim_clip_for_id(CampaignNpcKind::Maria, anim_id));
                    let elapsed_secs = match &mut inst.anim_clock {
                        Some((last_id, elapsed)) if *last_id == anim_id => {
                            if !is_paused && dt_sec > 0.0 {
                                *elapsed += dt_sec;
                            }
                            *elapsed
                        }
                        slot => {
                            let initial_secs = if clip.fps > 0.0 {
                                f32::from(model.anim_start_frame_offset) / clip.fps
                            } else {
                                0.0
                            };
                            *slot = Some((anim_id, initial_secs));
                            initial_secs
                        }
                    };
                    let (f0, f1, frac) = clip.sample_at(elapsed_secs, frame_count);
                    interpolate_frames_into(
                        &shared.anm.frames[f0],
                        &shared.anm.frames[f1],
                        frac,
                        &mut shared.frame_scratch_a,
                    );
                    evaluate_pose_into(
                        &shared.model.parents,
                        &shared.bind_locals,
                        &shared.frame_scratch_a,
                        &mut shared.pose_scratch,
                    );
                    compute_skin_matrices_with_inv_into(
                        &shared.pose_scratch,
                        &shared.model.inv_initial_matrices,
                        &mut inst.skin_scratch,
                    );
                    for m_skin in &mut inst.skin_scratch {
                        *m_skin = sh2_assets::formats::anm::mat4_mul(root_cols, *m_skin);
                    }
                    continue;
                }
            }

            inst.skin_scratch.clear();
            inst.skin_scratch.resize(bone_count, root_cols);

            for ov in &model.bone_overrides {
                let idx = usize::from(ov.bone_index);
                if idx < bone_count {
                    // `build_prop_world_matrix` & `skin_scratch` are ROW-MAJOR (`[row][col]` with
                    // translation in column 3, matching `props.rs` & `actors.rs`). Compose in
                    // row-major space so `translation_mm` shifts the bone's actual translation
                    // column rather than the transposed bottom row (`SH2-385`).
                    let (sx, cx) = ov.rotation_rad[0].sin_cos();
                    let (sy, cy) = ov.rotation_rad[1].sin_cos();
                    let (sz, cz) = ov.rotation_rad[2].sin_cos();
                    // YXZ Euler rotation matrix in row-major order + translation in column 3.
                    let local_mat: [[f32; 4]; 4] = [
                        [
                            cy * cz + sy * sx * sz,
                            -cy * sz + sy * sx * cz,
                            sy * cx,
                            ov.translation_mm[0],
                        ],
                        [cx * sz, cx * cz, -sx, ov.translation_mm[1]],
                        [
                            -sy * cz + cy * sx * sz,
                            sy * sz + cy * sx * cz,
                            cy * cx,
                            ov.translation_mm[2],
                        ],
                        [0.0, 0.0, 0.0, 1.0],
                    ];
                    // Compose around the bone's bind-pose pivot (`initial * local * inv_initial`)
                    // so rotational overrides (e.g. `cub.mdl` bone 1 head pitch, `org.mdl` lid &
                    // princess figurines) pivot at their joint center rather than the model origin.
                    let pivoted = if let (Some(&init_m), Some(&inv_m)) = (
                        shared.model.initial_matrices.get(idx),
                        shared.model.inv_initial_matrices.get(idx),
                    ) {
                        sh2_assets::formats::anm::mat4_mul(
                            sh2_assets::formats::anm::mat4_mul(init_m, local_mat),
                            inv_m,
                        )
                    } else {
                        local_mat
                    };
                    inst.skin_scratch[idx] = sh2_assets::formats::anm::mat4_mul(root_cols, pivoted);
                }
            }
        }
    }

    /// Collects GPU draw items for all currently visible animated stage models.
    pub fn collect_draw_items<'a>(
        &'a self,
        out: &mut impl Extend<sh2_renderer::SkeletalDrawItem<'a>>,
    ) {
        for model in &self.active_models {
            if !model.visible {
                continue;
            }
            if let (Some(Some(shared)), Some(inst)) = (
                self.shared_assets.get(&model.kind),
                self.instances.get(&(model.kind, model.instance_id)),
            ) {
                if !inst.skin_scratch.is_empty() {
                    out.extend(std::iter::once((
                        &inst.gpu_mesh,
                        inst.skin_scratch.as_slice(),
                        Some(shared.texture_bind_groups.as_slice()),
                    )));
                }
            }
        }
    }
}
