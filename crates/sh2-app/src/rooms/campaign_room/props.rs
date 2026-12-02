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
use sh2_core::campaign::{prop_uses_world_screen_ry_pi, CampaignStagePropSpawn};
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::RenderContext;

/// Unique per-stage prop instance key `(chara_kind, instance_id)` for lightweight per-instance
/// bone buffers & transforms while heavy `.mdl` geometry and 4K/PBR textures are shared once per
/// `chara_kind` (`SH2-225`).
type PropInstanceKey = (u16, i16);

/// Lightweight per-instance transform state sharing geometry & 4K textures from `shared_assets`.
struct PropInstanceState {
    gpu_mesh: sh2_renderer::GpuSkeletalMesh,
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
            instances: HashMap::new(),
        }
    }

    /// Synchronizes active stage props from `sh2-core`, lazy-loading any newly required `chara_kind`
    /// `.mdl` asset once and evicting unused kinds/instances when leaving a stage or after a flag
    /// hides a prop (e.g. picking up the NG+ chainsaw `0x0746` sets `flag(38)`).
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

        // Evict per-instance handles and shared kind assets no longer referenced by the stage.
        self.instances.retain(|&(kind, instance_id), _| {
            self.active_props
                .iter()
                .any(|p| p.kind == kind && p.instance_id == instance_id)
        });
        self.shared_assets
            .retain(|&kind, _| self.active_props.iter().any(|p| p.kind == kind));

        let mut loaded_any = false;
        for prop in &self.active_props {
            if let std::collections::hash_map::Entry::Vacant(vac) =
                self.shared_assets.entry(prop.kind)
            {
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

            let inst_key = (prop.kind, prop.instance_id);
            if let std::collections::hash_map::Entry::Vacant(vac) = self.instances.entry(inst_key) {
                if let Some(Some(shared)) = self.shared_assets.get(&prop.kind) {
                    let gpu_mesh = shared
                        .gpu_mesh
                        .clone_instance(&ctx.device, &ctx.skeletal_pipeline.bone_bind_group_layout);
                    vac.insert(PropInstanceState {
                        gpu_mesh,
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

    /// Clears active props and evicts all resident prop GPU assets (e.g. returning to Title).
    pub fn clear(&mut self) {
        self.active_props.clear();
        self.instances.clear();
        self.shared_assets.clear();
    }

    /// Writes world-space bind-pose skinning matrices into each active prop's `skin_scratch`
    /// buffer using the exact PS2/PC `T(pos) * R(rot) * Ry(PI)` transform (`SLUS_202.28`
    /// `shCharacterWorldScreenObjectSetNew` `0x00103450`, `getRmat` `0x00103350`, `UpdateMatrix`
    /// `0x0011d200`; `sh2pc.exe` `FUN_00554ac0` `0x00554ac0`, `FUN_00554a60` `0x00554a60`).
    pub fn evaluate_transforms(&mut self) {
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
            inst.skin_scratch.clear();
            inst.skin_scratch.resize(bone_count, world_mat);
        }
    }

    /// Collects static-skinned GPU draw items for all currently active campaign stage props.
    pub fn collect_draw_items<'a>(&'a self, out: &mut Vec<sh2_renderer::SkeletalDrawItem<'a>>) {
        for prop in &self.active_props {
            if let (Some(Some(shared)), Some(inst)) = (
                self.shared_assets.get(&prop.kind),
                self.instances.get(&(prop.kind, prop.instance_id)),
            ) {
                if !inst.skin_scratch.is_empty() {
                    out.push((
                        &inst.gpu_mesh,
                        inst.skin_scratch.as_slice(),
                        Some(shared.texture_bind_groups.as_slice()),
                    ));
                }
            }
        }
    }
}

/// Builds the row-major 4x4 world matrix `T(pos) * Rx(rx) * Ry(ry) * Rz(rz) [* Ry(PI)]` for
/// campaign `Model_List` props, gating `Ry(PI)` via [`prop_uses_world_screen_ry_pi`].
///
/// Matches PS2 `SLUS_202.28` `Chacter/m3_sc.c:813-834` (`shCharacterSetHandler` `0x0011dca0`) &
/// `sh2pc.exe` `FUN_005380a0` (`0x005380a0`), which route `0x03xx`/`0x05xx` (`StayObjectFunction`
/// `0x00102eb0`), `0x07xx` (`WorldScreenItemFunction` `0x001030c0`), and `0x04xx` excluding
/// `{0x0421, 0x0443, 0x0444, 0x0460}` (`ObjectFunction` `0x00103f50`) through
/// `shCharacterWorldScreenObjectSetNew` (`0x00103450` / `sh2pc.exe` `FUN_00554ac0` `0x00554ac0`),
/// invoking `getRmat` (`0x00103350` / `FUN_00554a60` `0x00554a60`, loading `[0.0, 3.1415927
/// (0x40490fdb), 0.0]` from `0x002a7b50..0x002a7b58`) to bake `Ry(PI)` into every bone before
/// world `T(pos) * R(rot)` (`SCSetRot` `0x0011d400` + `UpdateMatrix` `0x0011d200` / `sh2pc.exe`
/// `FUN_00537a10` `0x00537a10` + `FUN_005374e0` `0x005374e0`). Excluded kinds (`0x0421`
/// `ObjectNIKFunction` `0x00221c50`, `0x0443`/`0x0444`/`0x0460` `RObjectFunction` `0x001042f0`,
/// `0x06xx` `ItemScreenItemFunction` `0x00102fd0`) receive `T(pos) * R(rot)` without `Ry(PI)`.
#[must_use]
pub(crate) fn build_prop_world_matrix(
    kind: u16,
    pos_mm: [f32; 3],
    rot_rad: [f32; 3],
) -> [[f32; 4]; 4] {
    let mut rot = glam::Mat4::from_euler(glam::EulerRot::XYZ, rot_rad[0], rot_rad[1], rot_rad[2]);
    if prop_uses_world_screen_ry_pi(kind) {
        rot *= glam::Mat4::from_rotation_y(std::f32::consts::PI);
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn transform_point(m: &[[f32; 4]; 4], p: [f32; 3]) -> glam::Vec3 {
        glam::Vec3::new(
            m[0][0] * p[0] + m[0][1] * p[1] + m[0][2] * p[2] + m[0][3],
            m[1][0] * p[0] + m[1][1] * p[1] + m[1][2] * p[2] + m[1][3],
            m[2][0] * p[0] + m[2][1] * p[1] + m[2][2] * p[2] + m[2][3],
        )
    }

    #[test]
    fn build_prop_world_matrix_identity_rot_bakes_model_local_ry_pi() {
        // Matches cb54 tunnel corpse (0x0525 b_dha.mdl) with zero ModelListEntry::rot.
        let pos = [47_681.957, 0.0, 50_945.906];
        let m = build_prop_world_matrix(0x0525, pos, [0.0, 0.0, 0.0]);

        let origin = transform_point(&m, [0.0, 0.0, 0.0]);
        assert!((origin - glam::Vec3::from_array(pos)).length() < 1e-3);

        // Model-local +Z -> world -Z, +X -> world -X, +Y -> world +Y.
        let plus_z = transform_point(&m, [0.0, 0.0, 100.0]) - origin;
        assert!((plus_z - glam::Vec3::new(0.0, 0.0, -100.0)).length() < 1e-4);

        let plus_x = transform_point(&m, [100.0, 0.0, 0.0]) - origin;
        assert!((plus_x - glam::Vec3::new(-100.0, 0.0, 0.0)).length() < 1e-4);

        let plus_y = transform_point(&m, [0.0, 100.0, 0.0]) - origin;
        assert!((plus_y - glam::Vec3::new(0.0, 100.0, 0.0)).length() < 1e-4);
    }

    #[test]
    fn build_prop_world_matrix_applies_ry_pi_in_model_local_space_before_world_rot() {
        let pos = [-34_398.34, -0.068_545, 38_713.68];
        let rot_rad = [0.35, -0.7, 0.25];
        let m = build_prop_world_matrix(0x030e, pos, rot_rad);

        let r_world =
            glam::Mat4::from_euler(glam::EulerRot::XYZ, rot_rad[0], rot_rad[1], rot_rad[2]);
        let r_pi = glam::Mat4::from_rotation_y(std::f32::consts::PI);
        let expected = glam::Mat4::from_translation(glam::Vec3::from_array(pos)) * r_world * r_pi;
        let wrong_order =
            glam::Mat4::from_translation(glam::Vec3::from_array(pos)) * r_pi * r_world;

        for v in [
            glam::Vec3::new(100.0, 0.0, 0.0),
            glam::Vec3::new(0.0, 100.0, 0.0),
            glam::Vec3::new(0.0, 0.0, 100.0),
            glam::Vec3::new(12.0, -45.0, 80.0),
        ] {
            let actual_pt = transform_point(&m, v.to_array());
            let expected_pt = expected.transform_point3(v);
            assert!(
                (actual_pt - expected_pt).length() < 1e-3,
                "Expected T(pos)*R(rot)*Ry(PI)*{v:?} = {expected_pt:?}, got {actual_pt:?}"
            );
        }

        // Verify right-multiplication vs left-multiplication is distinct under non-zero X/Z Euler angles.
        let probe = glam::Vec3::new(100.0, 100.0, 100.0);
        assert!(
            (expected.transform_point3(probe) - wrong_order.transform_point3(probe)).length() > 1.0
        );
    }

    #[test]
    fn build_prop_world_matrix_omits_ry_pi_for_excluded_handler_kinds() {
        let pos = [100.0, 200.0, 300.0];
        for excluded_kind in [0x0421, 0x0443, 0x0444, 0x0460, 0x0601] {
            let m = build_prop_world_matrix(excluded_kind, pos, [0.0, 0.0, 0.0]);
            let origin = transform_point(&m, [0.0, 0.0, 0.0]);
            let plus_z = transform_point(&m, [0.0, 0.0, 100.0]) - origin;
            assert!(
                (plus_z - glam::Vec3::new(0.0, 0.0, 100.0)).length() < 1e-4,
                "excluded kind {excluded_kind:#06x} must preserve +Z without Ry(PI)"
            );
        }
    }
}
