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
use sh2_core::campaign::CampaignStagePropSpawn;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::RenderContext;

/// Unique per-stage prop instance key `(chara_kind, instance_id)` so multiple instances of the
/// same `.mdl` (e.g. parked cars `0x0300` IDs `0, 1, 2` in Town East) each own an independent
/// [`sh2_renderer::GpuSkeletalMesh`] bone-matrix uniform buffer.
type PropInstanceKey = (u16, i16);

/// Lazy-loaded GPU asset cache & static world-space transform driver for active `Model_List` props.
pub(crate) struct CampaignStagePropCache {
    /// Active stage prop spawns synchronized from `CampaignEffects::active_stage_props`.
    pub active_props: Vec<CampaignStagePropSpawn>,
    /// Lazy-loaded `.mdl` GPU assets keyed by `(chara_kind, instance_id)`.
    /// `None` caches a missing-file probe so absent optional assets are not re-probed every frame.
    assets: HashMap<PropInstanceKey, Option<CharacterAsset>>,
}

impl CampaignStagePropCache {
    /// Creates an empty campaign stage-prop cache with no resident GPU assets.
    #[must_use]
    pub fn new() -> Self {
        Self {
            active_props: Vec::new(),
            assets: HashMap::new(),
        }
    }

    /// Synchronizes active stage props from `sh2-core`, lazy-loading any newly required `.mdl`
    /// asset and evicting unused props when leaving a stage or after a flag hides a prop
    /// (e.g. picking up the NG+ chainsaw `0x0746` sets `flag(38)`).
    ///
    /// Returns `true` iff at least one `Entry::Vacant` synchronously loaded a prop `.mdl` asset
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

        // Evict prop assets no longer referenced by the active stage/flag state.
        self.assets.retain(|&(kind, instance_id), _| {
            self.active_props
                .iter()
                .any(|p| p.kind == kind && p.instance_id == instance_id)
        });

        let mut loaded_any = false;
        for prop in &self.active_props {
            let key = (prop.kind, prop.instance_id);
            match self.assets.entry(key) {
                std::collections::hash_map::Entry::Occupied(mut occ) => {
                    if let Some(asset) = occ.get_mut() {
                        asset.reload_textures_for_quality(ctx, quality);
                    }
                }
                std::collections::hash_map::Entry::Vacant(vac) => {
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
                            "[Campaign Prop] Loaded kind={:#06x} id={} ({}) at {:?} rot={:?}",
                            prop.kind,
                            prop.instance_id,
                            prop.mdl_rel_path,
                            prop.position_mm,
                            prop.rotation_rad,
                        );
                    }
                    vac.insert(loaded);
                }
            }
        }
        loaded_any
    }

    #[cfg(test)]
    pub(crate) fn resident_asset_count(&self) -> usize {
        self.assets.len()
    }

    /// Reloads active stage-prop textures when `WorldTextureQuality` changes in Options (`SH2-181`).
    pub fn reload_textures_for_quality(
        &mut self,
        ctx: &RenderContext,
        quality: WorldTextureQuality,
    ) {
        for asset in self.assets.values_mut().flatten() {
            asset.reload_textures_for_quality(ctx, quality);
        }
    }

    /// Snapshots resident stage-prop texture sources needing reload for `quality` (`SH2-219`).
    pub fn loaded_texture_sources_needing_quality(
        &self,
        quality: WorldTextureQuality,
    ) -> Vec<((u16, i16), &'static str, CharacterTextureSource)> {
        self.assets
            .iter()
            .filter_map(|(&key, opt)| {
                let asset = opt.as_ref()?;
                if asset.loaded_texture_quality != quality {
                    asset
                        .texture_source
                        .as_ref()
                        .map(|src| (key, asset.name, src.clone()))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Applies CPU-prepared texture slots to a resident stage prop on the main thread (`SH2-219`).
    pub fn apply_prepared_texture_reload(
        &mut self,
        ctx: &RenderContext,
        key: (u16, i16),
        quality: WorldTextureQuality,
        slots: &[PreparedCharacterTextureSlot],
    ) {
        if let Some(Some(asset)) = self.assets.get_mut(&key) {
            asset.apply_prepared_textures(ctx, quality, slots);
        }
    }

    /// Clears active props and evicts all resident prop GPU assets (e.g. returning to Title).
    pub fn clear(&mut self) {
        self.active_props.clear();
        self.assets.clear();
    }

    /// Writes world-space bind-pose skinning matrices into each active prop's `skin_scratch`
    /// buffer using the exact PS2 `shRotMatrixZ` -> `shRotMatrixY` -> `shRotMatrixX` Euler order
    /// (`SLUS_202.28` `Chacter/item_screen_obj.c:187-189`, `shCharacterWorldScreenObjectSetNew`
    /// `0x00103450`).
    pub fn evaluate_transforms(&mut self) {
        if self.active_props.is_empty() {
            return;
        }
        for prop in &self.active_props {
            let Some(Some(asset)) = self.assets.get_mut(&(prop.kind, prop.instance_id)) else {
                continue;
            };
            let bone_count = asset.model.bone_count.max(1);
            let world_mat = build_prop_world_matrix(prop.position_mm, prop.rotation_rad);
            asset.skin_scratch.clear();
            asset.skin_scratch.resize(bone_count, world_mat);
        }
    }

    /// Collects static-skinned GPU draw items for all currently active campaign stage props.
    pub fn collect_draw_items<'a>(&'a self, out: &mut Vec<sh2_renderer::SkeletalDrawItem<'a>>) {
        for prop in &self.active_props {
            if let Some(Some(asset)) = self.assets.get(&(prop.kind, prop.instance_id)) {
                if !asset.skin_scratch.is_empty() {
                    out.push((
                        &asset.gpu_mesh,
                        asset.skin_scratch.as_slice(),
                        Some(asset.texture_bind_groups.as_slice()),
                    ));
                }
            }
        }
    }
}

/// Builds the row-major 4x4 world matrix `T(pos) * Rx(rx) * Ry(ry) * Rz(rz)` matching PS2
/// `SLUS_202.28` `getRmat` (`Chacter/item_screen_obj.c:187-189`: `shRotMatrixZ`, `shRotMatrixY`,
/// `shRotMatrixX`) and `shCharacterWorldScreenObjectSetNew` (`0x00103450`).
#[must_use]
pub(crate) fn build_prop_world_matrix(pos_mm: [f32; 3], rot_rad: [f32; 3]) -> [[f32; 4]; 4] {
    let rot = glam::Mat4::from_euler(glam::EulerRot::XYZ, rot_rad[0], rot_rad[1], rot_rad[2]);
    let m = glam::Mat4::from_translation(glam::Vec3::from_array(pos_mm)) * rot;
    let c = m.to_cols_array_2d();
    // Convert column-major `glam::Mat4` to row-major `[[f32; 4]; 4]` expected by `GpuSkeletalMesh`.
    [
        [c[0][0], c[1][0], c[2][0], c[3][0]],
        [c[0][1], c[1][1], c[2][1], c[3][1]],
        [c[0][2], c[1][2], c[2][2], c[3][2]],
        [c[0][3], c[1][3], c[2][3], c[3][3]],
    ]
}
