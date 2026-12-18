//! Thin GPU asset cache & per-bone transform driver for animated stage-placed `.mdl` props
//! (`stagemdl.c`: Hotel Lobby Music Box `0x0524`, Labyrinth Rotating Cube `0x0522`, Labyrinth
//! Elevator Gate `0x0530`, Wood Side Old Man Coin `0x071f`, Maria Resting S3 `0x0106`).
//!
//! Consumes pure [`StageModelInstance`] descriptors emitted by `sh2-core::campaign` without
//! duplicating any stage/flag/puzzle domain logic inside `sh2-app` (`AGENTS.md` §1).

use std::collections::HashMap;

use crate::assets::{load_character_asset, CharacterAsset};
use sh2_core::campaign::build_prop_world_matrix;
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::stagemdl::{StageModelInstance, StageModelKind};
use sh2_renderer::RenderContext;

/// Lightweight per-instance bone buffer & skinning scratch state for an animated stage model.
struct StageModelGpuState {
    gpu_mesh: sh2_renderer::GpuSkeletalMesh,
    skin_scratch: Vec<[[f32; 4]; 4]>,
}

/// Lazy-loaded GPU asset cache & per-bone transform evaluator for active `stagemdl.c` instances.
pub(crate) struct CampaignStageModelCache {
    /// Active stage model descriptors synchronized from `CampaignEffects::active_stage_models`.
    pub active_models: Vec<StageModelInstance>,
    /// Shared `.mdl` GPU assets keyed by [`StageModelKind`].
    shared_assets: HashMap<StageModelKind, Option<CharacterAsset>>,
    /// Per-kind lightweight `GpuSkeletalMesh` handles + skinning matrix buffers.
    instances: HashMap<StageModelKind, StageModelGpuState>,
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
    /// `.mdl` asset once and evicting unused kinds when leaving a stage.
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

        self.instances.retain(|&kind, _| {
            self.active_models
                .iter()
                .any(|m| m.kind == kind && m.visible)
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
                let loaded = load_character_asset(
                    ctx,
                    model.asset_rel_path,
                    &[data_prefixed.as_str(), model.asset_rel_path],
                    &[],
                    quality,
                );
                if loaded.is_some() {
                    loaded_any = true;
                    tracing::info!(
                        "[Campaign StageModel] Loaded {:?} ({:#06x} {})",
                        model.kind,
                        model.model_kind_id,
                        model.asset_rel_path,
                    );
                }
                vac.insert(loaded);
            }

            if let std::collections::hash_map::Entry::Vacant(vac) = self.instances.entry(model.kind)
            {
                if let Some(Some(shared)) = self.shared_assets.get(&model.kind) {
                    let gpu_mesh = shared
                        .gpu_mesh
                        .clone_instance(&ctx.device, &ctx.skeletal_pipeline.bone_bind_group_layout);
                    vac.insert(StageModelGpuState {
                        gpu_mesh,
                        skin_scratch: Vec::new(),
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

    /// Evaluates world-space skinning matrices for each visible [`StageModelInstance`],
    /// applying every [`sh2_core::events::stagemdl::BoneTransformOverride`] onto its target bone.
    pub fn evaluate_transforms(&mut self) {
        if self.active_models.is_empty() {
            return;
        }
        for model in &self.active_models {
            if !model.visible {
                continue;
            }
            let Some(Some(shared)) = self.shared_assets.get(&model.kind) else {
                continue;
            };
            let Some(inst) = self.instances.get_mut(&model.kind) else {
                continue;
            };
            let bone_count = shared.model.bone_count.max(1);
            let root_cols =
                build_prop_world_matrix(model.model_kind_id, model.position_mm, model.rotation_rad);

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
                    inst.skin_scratch[idx] =
                        sh2_assets::formats::anm::mat4_mul(root_cols, local_mat);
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
                self.instances.get(&model.kind),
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
