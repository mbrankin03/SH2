//! Thin GPU asset cache & static world-transform driver for live campaign `Model_List`
//! (`Stage_Data::mdl_list`) 3D props (`SLUS_202.28` `ConnectCharaWorkAdminOut` `0x001cafe0`,
//! `ConnectCharaWorkAdminIn` `0x001cb8c0`, `shCharacterWorldScreenObjectSetNew` `0x00103450`).
//!
//! Consumes pure [`CampaignStagePropSpawn`] descriptors emitted by `sh2-core::campaign` without
//! duplicating any stage/flag domain logic inside `sh2-app` (`AGENTS.md` §1).

use std::collections::HashMap;

use crate::assets::{
    load_character_asset, CharacterAsset, CharacterTextureSource, PreparedCharacterTextureSlot,
};
use crate::async_loader::warm_cache::{WarmAssetLru, WarmCachePolicy};
use sh2_core::campaign::{build_prop_world_matrix, CampaignStagePropSpawn};
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::RenderContext;

/// Unique per-stage prop instance key `(chara_kind, instance_id)` for lightweight per-instance
/// bone buffers & transforms while heavy `.mdl` geometry and 4K/PBR textures are shared once per
/// `chara_kind` (`SH2-225`).
type PropInstanceKey = (u16, i16);

/// Lightweight per-instance transform state sharing geometry & 4K textures from `shared_assets`.
struct PropInstanceState {
    gpu_mesh: sh2_renderer::GpuSkeletalMesh,
    pose_scratch: Vec<[[f32; 4]; 4]>,
    skin_scratch: Vec<[[f32; 4]; 4]>,
}

/// Lazy-loaded GPU asset cache & static world-space transform driver for active `Model_List` props.
///
/// Shares parsed `.mdl` geometry buffers and 4K/PBR texture bind groups once per `chara_kind`
/// while allocating only lightweight per-instance bone uniform buffers via
/// [`sh2_renderer::GpuSkeletalMesh::clone_instance`] (`SH2-225`).
pub(crate) struct CampaignStagePropCache {
    /// Active stage prop spawns synchronized from `CampaignEffects::active_stage_props`.
    pub active_props: Vec<CampaignStagePropSpawn>,
    /// Shared `.mdl` GPU assets (vertex/index buffers + 4K/PBR textures) keyed by `chara_kind`.
    /// `None` caches a missing-file probe so absent optional assets are not re-probed every frame.
    shared_assets: HashMap<u16, Option<CharacterAsset>>,
    /// Byte-budgeted LRU warm cache retaining evicted `Model_List` props across transitions (`SH2-456`).
    warm_cache: WarmAssetLru<u16, CharacterAsset>,
    /// Per-instance lightweight `GpuSkeletalMesh` handles (independent bone buffers) + transforms.
    instances: HashMap<PropInstanceKey, PropInstanceState>,
}

impl CampaignStagePropCache {
    /// Creates an empty campaign stage-prop cache with no resident GPU assets.
    #[must_use]
    pub fn new() -> Self {
        Self {
            active_props: Vec::new(),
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
    pub fn has_loaded_or_warm(&self, kind: u16) -> bool {
        self.shared_assets.contains_key(&kind) || self.warm_cache.contains_key(&kind)
    }

    /// Inserts an asynchronously pre-uploaded prop into active `shared_assets` so frame 1 hits
    /// resident GPU memory even under a tight low-RAM warm budget (`SH2-456`). Any asset unused on
    /// frame 1 is subsequently moved into `warm_cache` by `sync_active_props`.
    pub fn insert_active_preloaded_asset(&mut self, kind: u16, asset: CharacterAsset) {
        self.shared_assets.insert(kind, Some(asset));
    }

    /// Inserts an asynchronously pre-uploaded prop asset into warm storage (`SH2-456`).
    pub fn insert_warm_asset(&mut self, kind: u16, asset: CharacterAsset) {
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

    /// Synchronizes active stage props from `sh2-core`, promoting warm-cached entries or
    /// lazy-loading any newly required `chara_kind` `.mdl` asset once and moving unused kinds into
    /// the bounded warm cache when leaving a stage or after a flag hides a prop (e.g. picking up
    /// the NG+ chainsaw `0x0746` sets `flag(38)`).
    ///
    /// Returns `true` iff at least one `chara_kind` synchronously loaded a prop `.mdl` asset
    /// from disk so the caller can reset `last_frame` (`shSetDFZero`, `SLUS_202.28` `0x00220220`).
    pub fn sync_active_props(
        &mut self,
        ctx: &RenderContext,
        spawns: &[CampaignStagePropSpawn],
        quality: WorldTextureQuality,
    ) -> bool {
        if self.active_props != spawns {
            self.active_props.clear();
            self.active_props.extend_from_slice(spawns);
        }

        if self.warm_cache.policy().quality != quality {
            let fixes = self.warm_cache.policy().enable_sh2ee_world_fixes;
            let budget = self.warm_cache.budget_bytes();
            self.warm_cache
                .set_policy_and_budget(WarmCachePolicy::new(quality, fixes), budget);
        }

        // Move unused shared kind assets into the bounded warm LRU instead of immediate drop.
        self.instances.retain(|&(kind, instance_id), _| {
            self.active_props
                .iter()
                .any(|p| p.kind == kind && p.instance_id == instance_id)
        });
        let evicted_kinds: Vec<u16> = self
            .shared_assets
            .keys()
            .copied()
            .filter(|&kind| !self.active_props.iter().any(|p| p.kind == kind))
            .collect();
        for kind in evicted_kinds {
            if let Some(Some(asset)) = self.shared_assets.remove(&kind) {
                if asset.loaded_texture_quality == quality {
                    self.insert_warm_asset(kind, asset);
                }
            }
        }

        let mut loaded_any = false;
        for prop in &self.active_props {
            if let std::collections::hash_map::Entry::Vacant(vac) =
                self.shared_assets.entry(prop.kind)
            {
                if let Some(warm_asset) = self.warm_cache.take(&prop.kind) {
                    vac.insert(Some(warm_asset));
                } else {
                    let loaded = load_character_asset(
                        ctx,
                        prop.mdl_rel_path,
                        &[prop.mdl_rel_path],
                        &[],
                        quality,
                    );
                    if loaded.is_some() {
                        loaded_any = true;
                        tracing::info!(
                            "[Campaign Prop] Loaded shared kind={:#06x} ({})",
                            prop.kind,
                            prop.mdl_rel_path,
                        );
                    }
                    vac.insert(loaded);
                }
            }

            let inst_key = (prop.kind, prop.instance_id);
            if let std::collections::hash_map::Entry::Vacant(vac) = self.instances.entry(inst_key) {
                if let Some(Some(shared)) = self.shared_assets.get(&prop.kind) {
                    let gpu_mesh = shared
                        .gpu_mesh
                        .clone_instance(&ctx.device, &ctx.skeletal_pipeline.bone_bind_group_layout);
                    vac.insert(PropInstanceState {
                        gpu_mesh,
                        pose_scratch: Vec::new(),
                        skin_scratch: Vec::new(),
                    });
                }
            }
        }
        loaded_any
    }

    /// Number of unique shared `chara_kind` assets resident in VRAM (deduplicated across instances).
    #[cfg(test)]
    pub(crate) fn resident_asset_count(&self) -> usize {
        self.shared_assets.len()
    }

    /// Number of active per-instance lightweight bone-buffer handles resident.
    #[cfg(test)]
    pub(crate) fn resident_instance_count(&self) -> usize {
        self.instances.len()
    }

    /// Reloads active stage-prop textures when `WorldTextureQuality` changes in Options (`SH2-181`).
    pub fn reload_textures_for_quality(
        &mut self,
        ctx: &RenderContext,
        quality: WorldTextureQuality,
    ) {
        for asset in self.shared_assets.values_mut().flatten() {
            asset.reload_textures_for_quality(ctx, quality);
        }
    }

    /// Snapshots resident stage-prop texture sources needing reload for `quality` (`SH2-219`, `SH2-225`).
    pub fn loaded_texture_sources_needing_quality(
        &self,
        quality: WorldTextureQuality,
    ) -> Vec<(u16, &'static str, CharacterTextureSource)> {
        self.shared_assets
            .iter()
            .filter_map(|(&kind, opt)| {
                let asset = opt.as_ref()?;
                if asset.loaded_texture_quality != quality {
                    asset
                        .texture_source
                        .as_ref()
                        .map(|src| (kind, asset.name, src.clone()))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Applies CPU-prepared texture slots to a resident shared stage prop on the main thread (`SH2-219`, `SH2-225`).
    pub fn apply_prepared_texture_reload(
        &mut self,
        ctx: &RenderContext,
        kind: u16,
        quality: WorldTextureQuality,
        slots: &[PreparedCharacterTextureSlot],
    ) {
        if let Some(Some(asset)) = self.shared_assets.get_mut(&kind) {
            asset.apply_prepared_textures(ctx, quality, slots);
        }
    }

    /// Clears active props and evicts all resident + warm-cached prop GPU assets (Title / Options).
    pub fn clear(&mut self) {
        self.active_props.clear();
        self.instances.clear();
        self.shared_assets.clear();
        self.warm_cache.clear();
    }

    /// Writes world-space bind-pose skinning matrices into each active prop's `skin_scratch`
    /// buffer using the exact PS2/PC `T(pos) * R(rot) * Ry(PI)` transform (`SLUS_202.28`
    /// `shCharacterWorldScreenObjectSetNew` `0x00103450`, `getRmat` `0x00103350`, `UpdateMatrix`
    /// `0x0011d200`; `sh2pc.exe` `FUN_00554ac0` `0x00554ac0`, `FUN_00554a60` `0x00554a60`).
    #[cfg(test)]
    pub fn evaluate_transforms(&mut self) {
        self.evaluate_transforms_with_clock(None);
    }

    /// Evaluates world-space skinning matrices for all active stage props, additionally driving
    /// Room 208 (`ap42`) grandfather clock `b_clo.mdl` (`0x0422`) `bone[2]` (minute hand) and
    /// `bone[3]` (hour hand) Z-axis rotations from `PZ_CLOCK` (`sh2pc.exe` `0x0059bd25..0x0059be2b`).
    pub fn evaluate_transforms_with_clock(&mut self, clock_bone_z_angles: Option<[f32; 2]>) {
        if self.active_props.is_empty() {
            return;
        }
        for prop in &self.active_props {
            let Some(Some(shared)) = self.shared_assets.get(&prop.kind) else {
                continue;
            };
            let Some(inst) = self.instances.get_mut(&(prop.kind, prop.instance_id)) else {
                continue;
            };
            let bone_count = shared.model.bone_count.max(1);
            let world_mat = build_prop_world_matrix(prop.kind, prop.position_mm, prop.rotation_rad);
            if prop.kind == 0x0422 && bone_count >= 4 {
                if let Some([min_z, hour_z]) = clock_bone_z_angles {
                    use sh2_assets::formats::anm::{compute_skin_matrices_with_inv_into, mat4_mul};
                    let rz_mat4 = |angle: f32| -> [[f32; 4]; 4] {
                        let (s, c) = angle.sin_cos();
                        [
                            [c, -s, 0.0, 0.0],
                            [s, c, 0.0, 0.0],
                            [0.0, 0.0, 1.0, 0.0],
                            [0.0, 0.0, 0.0, 1.0],
                        ]
                    };
                    let apply_local_rz = |mut loc: [[f32; 4]; 4], angle: f32| -> [[f32; 4]; 4] {
                        let (tx, ty, tz) = (loc[0][3], loc[1][3], loc[2][3]);
                        loc[0][3] = 0.0;
                        loc[1][3] = 0.0;
                        loc[2][3] = 0.0;
                        loc = mat4_mul(rz_mat4(angle), loc);
                        loc[0][3] = tx;
                        loc[1][3] = ty;
                        loc[2][3] = tz;
                        loc
                    };
                    // Match `sh2pc.exe` `0x00538fe0` -> `0x0054fd50` -> `0x00419781`:
                    // `D3DXMatrixMultiply(out, bind_local, mat_rot)` in D3D row-vector convention
                    // transposes to `T(pos) * Rz(angle) * R_bind` in column-vector convention,
                    // keeping `bone[2]`'s tilted rest matrix strictly inside the clock-face plane.
                    let n = shared.model.parents.len().min(shared.bind_locals.len());
                    inst.pose_scratch.clear();
                    for i in 0..n {
                        let mut loc = shared.bind_locals[i];
                        if i == 2 {
                            loc = apply_local_rz(loc, min_z);
                        } else if i == 3 {
                            loc = apply_local_rz(loc, hour_z);
                        }
                        let p = shared.model.parents[i];
                        if p == 255 || (p as usize) >= n {
                            inst.pose_scratch.push(loc);
                        } else {
                            inst.pose_scratch
                                .push(mat4_mul(inst.pose_scratch[p as usize], loc));
                        }
                    }
                    compute_skin_matrices_with_inv_into(
                        &inst.pose_scratch,
                        &shared.model.inv_initial_matrices,
                        &mut inst.skin_scratch,
                    );
                    for skin in &mut inst.skin_scratch {
                        *skin = mat4_mul(world_mat, *skin);
                    }
                    continue;
                }
            }
            inst.skin_scratch.clear();
            inst.skin_scratch.resize(bone_count, world_mat);
        }
    }

    /// Collects static-skinned GPU draw items for all currently active campaign stage props.
    pub fn collect_draw_items<'a>(
        &'a self,
        out: &mut impl Extend<sh2_renderer::SkeletalDrawItem<'a>>,
    ) {
        self.collect_draw_items_excluding(out, |_| false);
    }

    /// Collects static-skinned GPU draw items for active campaign stage props whose `chara_kind`
    /// is not excluded by `is_excluded` (used during in-engine `.dds` cutscenes such as
    /// `DramaDemo #26` `bp_edi_2` so static `Model_List` props like `piz.mdl` `0x055c` at
    /// `ACT1_BOWLING_MODEL_LIST[0]` `sh2pc.exe` `0x008daaf0` remain visible without duplicating
    /// actors already animated by the `.dds` script).
    pub fn collect_draw_items_excluding<'a>(
        &'a self,
        out: &mut impl Extend<sh2_renderer::SkeletalDrawItem<'a>>,
        mut is_excluded: impl FnMut(u16) -> bool,
    ) {
        for prop in &self.active_props {
            if is_excluded(prop.kind) {
                continue;
            }
            if let (Some(Some(shared)), Some(inst)) = (
                self.shared_assets.get(&prop.kind),
                self.instances.get(&(prop.kind, prop.instance_id)),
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
