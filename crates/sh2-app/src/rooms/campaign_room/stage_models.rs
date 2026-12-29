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
use crate::async_loader::warm_cache::{WarmAssetLru, WarmCachePolicy};
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_core::campaign::{
    build_prop_world_matrix, npc_anim_clip_for_id, prop_uses_world_screen_ry_pi, CampaignNpcKind,
};
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::stagemdl::{stage_model_anim_clip, StageModelInstance, StageModelKind};
use sh2_renderer::RenderContext;

#[cfg(test)]
#[path = "stage_models_tests.rs"]
mod stage_models_tests;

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
    /// Byte-budgeted LRU warm cache retaining evicted animated stage models (`SH2-456`).
    warm_cache: WarmAssetLru<StageModelKind, CharacterAsset>,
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
            warm_cache: WarmAssetLru::default_desktop(),
            instances: HashMap::new(),
        }
    }

    /// Updates warm-cache policy and byte budget, purging stale-policy entries immediately (`SH2-456`).
    pub fn set_warm_policy_and_budget(
        &mut self,
        quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
        budget_bytes: usize,
    ) -> bool {
        let policy = WarmCachePolicy::new(quality, enable_sh2ee_world_fixes);
        self.warm_cache.set_policy_and_budget(policy, budget_bytes)
    }

    /// Returns `true` if `kind` is active or warm-cached at the current policy (`SH2-456`).
    #[must_use]
    pub fn has_loaded_or_warm(&self, kind: StageModelKind) -> bool {
        self.shared_assets.contains_key(&kind) || self.warm_cache.contains_key(&kind)
    }

    /// Inserts an asynchronously pre-uploaded stage model into active `shared_assets` so frame 1
    /// hits resident GPU memory even under a tight low-RAM warm budget (`SH2-456`). Any asset
    /// unused on frame 1 is subsequently moved into `warm_cache` by `sync_active_models`.
    pub fn insert_active_preloaded_asset(&mut self, kind: StageModelKind, asset: CharacterAsset) {
        self.shared_assets.insert(kind, Some(asset));
    }

    /// Inserts an asynchronously pre-uploaded stage model into warm storage (`SH2-456`).
    pub fn insert_warm_asset(&mut self, kind: StageModelKind, asset: CharacterAsset) {
        let bytes = asset.estimated_vram_bytes;
        self.warm_cache.insert(kind, asset, bytes, false);
    }

    #[inline]
    #[must_use]
    pub fn warm_lru_bytes(&self) -> usize {
        self.warm_cache.lru_bytes()
    }

    #[inline]
    #[must_use]
    pub fn oldest_warm_seq(&self) -> Option<u64> {
        self.warm_cache.oldest_unpinned_seq()
    }

    pub fn evict_oldest_warm(&mut self) -> bool {
        self.warm_cache.evict_oldest_unpinned()
    }

    /// Synchronizes active animated stage models from `sh2-core`, promoting warm-cached entries or
    /// lazy-loading any newly visible `.mdl` (and optional `.anm`) asset once and moving unused
    /// kinds into the bounded warm cache when leaving a stage.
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

        if self.warm_cache.policy().quality != quality {
            let fixes = self.warm_cache.policy().enable_sh2ee_world_fixes;
            let budget = self.warm_cache.budget_bytes();
            self.warm_cache
                .set_policy_and_budget(WarmCachePolicy::new(quality, fixes), budget);
        }

        self.instances.retain(|&(kind, inst_id), _| {
            self.active_models
                .iter()
                .any(|m| m.kind == kind && m.instance_id == inst_id && m.visible)
        });
        let evicted_kinds: Vec<StageModelKind> = self
            .shared_assets
            .keys()
            .copied()
            .filter(|&kind| {
                !self
                    .active_models
                    .iter()
                    .any(|m| m.kind == kind && m.visible)
            })
            .collect();
        for kind in evicted_kinds {
            if let Some(Some(asset)) = self.shared_assets.remove(&kind) {
                if asset.loaded_texture_quality == quality {
                    self.insert_warm_asset(kind, asset);
                }
            }
        }

        let mut loaded_any = false;
        for model in &self.active_models {
            if !model.visible {
                continue;
            }
            if let std::collections::hash_map::Entry::Vacant(vac) =
                self.shared_assets.entry(model.kind)
            {
                if let Some(warm_asset) = self.warm_cache.take(&model.kind) {
                    vac.insert(Some(warm_asset));
                } else {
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

    /// Clears active models and evicts all resident + warm-cached GPU assets (Title / Options).
    pub fn clear(&mut self) {
        self.active_models.clear();
        self.instances.clear();
        self.shared_assets.clear();
        self.warm_cache.clear();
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

            // For bone-overridden props, build `world_mat` without `Ry(PI)` and apply `Ry(PI)`
            // inside `compose_stage_model_bone_override` (`T(trans) * Ry(PI) * init * R(rot) * inv`),
            // matching `sh2pc.exe` `FUN_00554ac0 + FUN_00538fe0` (`SH2-413`).
            let apply_ry_pi = prop_uses_world_screen_ry_pi(model.model_kind_id);
            let world_no_ry =
                build_prop_world_matrix(0x0421, model.position_mm, model.rotation_rad);
            inst.skin_scratch.clear();
            inst.skin_scratch.resize(bone_count, root_cols);

            for ov in &model.bone_overrides {
                let idx = usize::from(ov.bone_index);
                if idx < bone_count {
                    let model_mat = compose_stage_model_bone_override(
                        shared.model.initial_matrices.get(idx).copied(),
                        shared.model.inv_initial_matrices.get(idx).copied(),
                        ov.rotation_rad,
                        ov.translation_mm,
                        apply_ry_pi,
                    );
                    inst.skin_scratch[idx] =
                        sh2_assets::formats::anm::mat4_mul(world_no_ry, model_mat);
                }
            }
        }
    }

    /// Collects GPU draw items for all currently visible animated stage models.
    pub fn collect_draw_items<'a>(
        &'a self,
        out: &mut impl Extend<sh2_renderer::SkeletalDrawItem<'a>>,
    ) {
        self.collect_draw_items_matching(out, |_| true);
    }

    /// Collects GPU draw items for visible animated stage models whose `model_kind_id` matches `predicate`.
    pub fn collect_draw_items_matching<'a>(
        &'a self,
        out: &mut impl Extend<sh2_renderer::SkeletalDrawItem<'a>>,
        predicate: impl Fn(u16) -> bool,
    ) {
        for model in &self.active_models {
            if !model.visible || !predicate(model.model_kind_id) {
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

/// Composes a row-major bone override skin matrix `T(translation_mm) [* Ry(PI)] * init_m * R(rotation_rad) * inv_m`
/// for animated stage models (`cub.mdl`, `org.mdl`, `cda.mdl`, `b_ell.mdl`, `evj.mdl`, `evk.mdl`).
///
/// Rotational overrides pivot around the bone's bind joint (`init_m * R * inv_m`), then
/// `Ry(PI)` (when `apply_ry_pi` is true per `prop_uses_world_screen_ry_pi`) is baked onto the
/// bone matrix matching `sh2pc.exe` `FUN_00554a60` + `FUN_00554ac0` (`0x00554b10..0x00554b25`),
/// and finally translational overrides (`translation_mm`) are left-multiplied in post-`Ry(PI)`
/// object space matching `FUN_00538fe0` + `FUN_0054fd50` (`SH2-408`, `SH2-413`).
#[must_use]
pub fn compose_stage_model_bone_override(
    init_m: Option<[[f32; 4]; 4]>,
    inv_m: Option<[[f32; 4]; 4]>,
    rotation_rad: [f32; 3],
    translation_mm: [f32; 3],
    apply_ry_pi: bool,
) -> [[f32; 4]; 4] {
    let (sx, cx) = rotation_rad[0].sin_cos();
    let (sy, cy) = rotation_rad[1].sin_cos();
    let (sz, cz) = rotation_rad[2].sin_cos();
    // Pure YXZ Euler rotation in row-major order (zero translation so rotation pivots around bind joint).
    let rot_mat: [[f32; 4]; 4] = [
        [
            cy * cz + sy * sx * sz,
            -cy * sz + sy * sx * cz,
            sy * cx,
            0.0,
        ],
        [cx * sz, cx * cz, -sx, 0.0],
        [
            -sy * cz + cy * sx * sz,
            sy * sz + cy * sx * cz,
            cy * cx,
            0.0,
        ],
        [0.0, 0.0, 0.0, 1.0],
    ];
    let rot_pivoted = match (init_m, inv_m) {
        (Some(init), Some(inv)) => sh2_assets::formats::anm::mat4_mul(
            sh2_assets::formats::anm::mat4_mul(init, rot_mat),
            inv,
        ),
        _ => rot_mat,
    };
    let with_ry_pi = if apply_ry_pi {
        let ry_pi: [[f32; 4]; 4] = [
            [-1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, -1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        sh2_assets::formats::anm::mat4_mul(ry_pi, rot_pivoted)
    } else {
        rot_pivoted
    };
    let trans_mat: [[f32; 4]; 4] = [
        [1.0, 0.0, 0.0, translation_mm[0]],
        [0.0, 1.0, 0.0, translation_mm[1]],
        [0.0, 0.0, 1.0, translation_mm[2]],
        [0.0, 0.0, 0.0, 1.0],
    ];
    sh2_assets::formats::anm::mat4_mul(trans_mat, with_ry_pi)
}
