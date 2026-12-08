//! GPU quad builder for `Effect/ef_stage.c` GunFire & GunSmoke VFX (`SH2-268`).
//!
//! Ground-truth references (`SLUS_202.28`):
//! - `EFCTSetAlphaEnvironment` (`0x0013d710`, `Effect/ef_common.c`): binds texture entry `0`
//!   (`data/pic/effect/playable0.tbn2` via `_TextureInfomeation_Table[0]` at `0x00371424`) for both
//!   GunFire (`type 4`) and GunSmoke (`type 5`).
//! - `InitGunFireTexEnv` (`0x0013f880`) & `InitGunSmokeTexEnv` (`0x0013f8a0`): set `TexImage[t][2] = 1`
//!   -> PS2 GS `ALPHA_1 = 0x48` (`(Cs - 0) * As + Cd` = additive blend, matching
//!   [`super::BillboardFxPipeline::pipeline_additive`]).
//! - `SetGunFireSTValue` (`0x0013f5f0`) & `SetGunSmokeSTValue` (`0x0013f6a0`): 8x8 atlas grid
//!   (`0.125` UV step) in `playable0.tbn2`.

use glam::Vec3;
use sh2_core::effects::{
    GunFireEffect, GunFxSystem, GunSmokeEffect, GUN_FIRE_UV_RECT, GUN_FIRE_VANE_COUNT,
};

use super::{FxTextureSlot, GpuFxQuad};

/// Retail texture atlas path bound by `EFCTSetAlphaEnvironment` (`0x0013d710`) for GunFire & GunSmoke.
pub const GUN_FX_ATLAS_PATH: &str = "pic/effect/playable0.tbn2";

/// Fallback retail path in `sh2pc.exe` (`0x00692fb4`).
pub const GUN_FX_ATLAS_FALLBACK_PATH: &str = "etc/effect/playable0.tbn2";

/// [`FxTextureSlot`] used to bind `playable0.tbn2` in [`super::BillboardFxPipeline`].
pub const GUN_FX_TEXTURE_SLOT: FxTextureSlot = FxTextureSlot::Smoke;

/// PS2 GS `ALPHA_1` register value selected by `InitGunFireTexEnv` (`0x0013f880`) and
/// `InitGunSmokeTexEnv` (`0x0013f8a0`) via `EFCTSetAlphaEnvironment` (`0x0013d710` line 1031):
/// `0x48` = `A=0 (Cs), B=2 (0), C=0 (As), D=1 (Cd)` -> additive `Cs * As + Cd`.
pub const GUN_FX_PS2_GS_ALPHA_ADDITIVE: u64 = 0x48;

/// Normalizes PS2 0..128 GS vertex RGBA to `[0.0, 1.0]` linear color/alpha.
#[must_use]
#[inline]
pub fn gun_fx_gs_rgba_to_norm(rgba_gs: [u8; 4]) -> [f32; 4] {
    [
        (f32::from(rgba_gs[0]) / 128.0).clamp(0.0, 1.0),
        (f32::from(rgba_gs[1]) / 128.0).clamp(0.0, 1.0),
        (f32::from(rgba_gs[2]) / 128.0).clamp(0.0, 1.0),
        (f32::from(rgba_gs[3]) / 128.0).clamp(0.0, 1.0),
    ]
}

/// Converts a 12-vane [`GunFireEffect`] (`InitEffectObjectGunFire` `0x0013e140`) into 12 oriented
/// 3D [`GpuFxQuad`] instances (`pos_mode.w = 1.0`) for [`super::BillboardFxPipeline::pipeline_additive`].
///
/// Each vane quad (`v0, v1, v2, v3`) is reconstructed exactly:
/// - `center = origin + 0.25 * (v0 + v1 + v2 + v3)`
/// - `basis_x = 0.5 * (v1 - v0)` (maps `c.x = ±1` to `v0/v2` and `v1/v3`)
/// - `basis_y = 0.5 * (v2 - v0)` (maps `c.y = -1` to muzzle base `v0/v1`, `c.y = +1` to tip `v2/v3`)
/// - `uv_rect = GUN_FIRE_UV_RECT = [0.25, 0.875, 0.375, 0.75]` (`SetGunFireSTValue` `0x0013f5f0`)
pub fn append_gun_fire_quads(fire: &GunFireEffect, out: &mut Vec<GpuFxQuad>) {
    let color_alpha = gun_fx_gs_rgba_to_norm(fire.rgba_gs);
    out.reserve(GUN_FIRE_VANE_COUNT);
    for vane in &fire.vanes {
        let [v0, v1, v2, v3] = vane.local_verts;
        let center = fire.origin_mm + (v0 + v1 + v2 + v3) * 0.25;
        let basis_x = (v1 - v0) * 0.5;
        let basis_y = (v2 - v0) * 0.5;
        out.push(GpuFxQuad {
            pos_mode: [center.x, center.y, center.z, 1.0],
            basis_x: [basis_x.x, basis_x.y, basis_x.z, 0.0],
            basis_y: [basis_y.x, basis_y.y, basis_y.z, 0.0],
            uv_rect: GUN_FIRE_UV_RECT,
            color_alpha,
        });
    }
}

/// Converts a [`GunSmokeEffect`] (`InitEffectObjectGunSmoke` `0x0013e2c0`) into a camera-facing
/// rolled [`GpuFxQuad`] (`pos_mode.w = 1.0`) for [`super::BillboardFxPipeline::pipeline_additive`].
#[must_use]
pub fn gun_smoke_to_quad(smoke: &GunSmokeEffect, cam_right: Vec3, cam_up: Vec3) -> GpuFxQuad {
    let right = cam_right.normalize_or(Vec3::X);
    let up = cam_up.normalize_or(Vec3::NEG_Y);
    let (sin_r, cos_r) = smoke.rot_z_rad.sin_cos();
    let rot_right = right * cos_r + up * sin_r;
    let rot_up = -right * sin_r + up * cos_r;
    let bx = rot_right * (smoke.width_mm * 0.5);
    let by = rot_up * (smoke.height_mm * 0.5);
    GpuFxQuad {
        pos_mode: [smoke.pos_mm.x, smoke.pos_mm.y, smoke.pos_mm.z, 1.0],
        basis_x: [bx.x, bx.y, bx.z, 0.0],
        basis_y: [by.x, by.y, by.z, 0.0],
        uv_rect: smoke.uv_rect,
        color_alpha: gun_fx_gs_rgba_to_norm(smoke.rgba_gs),
    }
}

/// Appends all active GunFire & GunSmoke quads from `sys` into `additive_out` (for upload to
/// [`GUN_FX_TEXTURE_SLOT`] in [`super::BillboardFxPipeline`]).
pub fn append_gun_fx_quads(
    sys: &GunFxSystem,
    cam_right: Vec3,
    cam_up: Vec3,
    additive_out: &mut Vec<GpuFxQuad>,
) {
    for fire in &sys.flashes {
        append_gun_fire_quads(fire, additive_out);
    }
    for smoke in &sys.smokes {
        if smoke.rgba_gs[3] > 0 {
            additive_out.push(gun_smoke_to_quad(smoke, cam_right, cam_up));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::effects::{FxRng, GunFxWeaponKind, GUN_SMOKE_LAYER_COUNT};

    #[test]
    fn gun_fire_quads_reconstruct_exact_12_vane_corners_and_uvs() {
        let mut rng = FxRng::new(77);
        let mut sys = GunFxSystem::default();
        let origin = Vec3::new(1000.0, -1200.0, 2000.0);
        sys.spawn_gun_fire(
            origin,
            Vec3::Z,
            GunFxWeaponKind::Handgun,
            false,
            false,
            &mut rng,
        );

        let mut quads = Vec::new();
        append_gun_fire_quads(&sys.flashes[0], &mut quads);
        assert_eq!(quads.len(), 12);

        for (vane, q) in sys.flashes[0].vanes.iter().zip(&quads) {
            let center = Vec3::new(q.pos_mode[0], q.pos_mode[1], q.pos_mode[2]);
            let bx = Vec3::new(q.basis_x[0], q.basis_x[1], q.basis_x[2]);
            let by = Vec3::new(q.basis_y[0], q.basis_y[1], q.basis_y[2]);
            assert!(((center - bx - by) - (origin + vane.local_verts[0])).length() < 1e-3);
            assert!(((center + bx - by) - (origin + vane.local_verts[1])).length() < 1e-3);
            assert!(((center - bx + by) - (origin + vane.local_verts[2])).length() < 1e-3);
            assert!(((center + bx + by) - (origin + vane.local_verts[3])).length() < 1e-3);
            assert_eq!(q.uv_rect, [0.25, 0.875, 0.375, 0.75]);
            assert!((q.color_alpha[3] - (0x26 as f32 / 128.0)).abs() < 1e-5);
        }
    }

    #[test]
    fn gun_fx_system_emits_12_fire_plus_3_smoke_additive_quads() {
        let mut rng = FxRng::new(101);
        let mut sys = GunFxSystem::default();
        sys.spawn_gunshot(
            Vec3::ZERO,
            Vec3::NEG_Z,
            GunFxWeaponKind::Shotgun,
            true,
            false,
            &mut rng,
        );
        let mut quads = Vec::new();
        append_gun_fx_quads(&sys, Vec3::X, Vec3::NEG_Y, &mut quads);
        assert_eq!(quads.len(), GUN_FIRE_VANE_COUNT + GUN_SMOKE_LAYER_COUNT);
    }
}
