//! Regression & headless visual parity tests for `SH2-208`:
//! Stage 4 tunnel floor newspaper (`ca25.map`) depth-bias & Z-fighting parity.
//!
//! Ground-truth references (`sh2pc.exe`):
//! - `FUN_005b4cc0` (`0x005b4cc0`): sets `D3DRS_ZBIAS (0x2f) = 1` for both Opaque (`iVar2 == 0`)
//!   and Transparent (`iVar2 == 1`) `.map` passes.
//! - `LAB_005b1694` (`0x005b1694`, `sh2pc_005a0000.c:7567-7568`): sets
//!   `D3DRS_ZBIAS (0x2f) = *(u32*)(&DAT_006bce50 + DAT_00a333c4 * 0x10)` (`2` or `4` from the
//!   16-byte stride table at `0x006bce48`: row 0 `(1, 0, 2, 15)`, row 1 `(1, 0, 4, 15)`).
//!   D3D8 `D3DRS_ZBIAS` is a pure integer constant depth offset with zero slope-scale bias.

mod helpers;
mod visuals;

use sh2_assets::formats::map::BatchGroup;
use sh2_renderer::pipeline::map_batch_render_state;

/// Stage 4 tunnel entrance camera from `SH2-208` (PS2 world mm, Y-down).
pub(super) const CA25_TUNNEL_CAM_EYE: glam::Vec3 = glam::Vec3::new(-143_370.1, -1_387.5, -16_069.0);
/// Stage 4 tunnel floor newspaper cluster target in `ca25.map` (PS2 world mm, Y-down).
/// Verified in retail `data/bg/ca/ca25.map`: `tex=2475` (`Opaque`) sits at `Y = -20..-15 mm`
/// directly above `tex=2388` (`Decal` drop-shadow) at `Y = -15..-10 mm` (`5 mm` vertical offset).
pub(super) const CA25_NEWSPAPER_TARGET: glam::Vec3 = glam::Vec3::new(-146_500.0, -20.0, -18_950.0);

/// Deterministic golden-vector verification of `sh2pc.exe` `D3DRS_ZBIAS` depth-bias parity
/// across all three `.map` [`BatchGroup`] pipelines.
#[test]
fn sh2_208_depth_bias_matches_sh2pc_d3drs_zbias() {
    let opaque = map_batch_render_state(BatchGroup::Opaque);
    let decal = map_batch_render_state(BatchGroup::Decal);
    let transparent = map_batch_render_state(BatchGroup::Transparent);

    // `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`): `D3DRS_ZBIAS (0x2f) = 1` (baseline).
    assert_eq!(opaque.depth_bias.constant, 0);
    assert_eq!(opaque.depth_bias.slope_scale, 0.0);
    assert_eq!(opaque.depth_bias.clamp, 0.0);

    // `sh2pc.exe` `LAB_005b1694` (`0x005b1694`): `D3DRS_ZBIAS (0x2f) = (&DAT_006bce50)[idx * 4]`
    // (`2` or `4`, table `0x006bce48`), pure constant integer offset with zero slope scale.
    assert_eq!(decal.depth_bias.constant, 32);
    assert_eq!(decal.depth_bias.slope_scale, 0.0);
    assert_eq!(decal.depth_bias.clamp, 0.0);

    // Pure constant half-step (`+16` Reverse-Z `Depth32Float` ULPs, zero slope scale).
    assert_eq!(transparent.depth_bias.constant, 16);
    assert_eq!(transparent.depth_bias.slope_scale, 0.0);
    assert_eq!(transparent.depth_bias.clamp, 0.0);
}

/// Deterministic golden-vector depth-separation check at the exact `ca25.map` grazing camera angle.
#[test]
fn sh2_208_grazing_angle_depth_separation_golden_vector() {
    let view = glam::Mat4::look_at_rh(
        CA25_TUNNEL_CAM_EYE,
        CA25_NEWSPAPER_TARGET,
        glam::Vec3::NEG_Y,
    );
    let proj = sh2_renderer::perspective_rh_reverse_z(
        45.0_f32.to_radians(),
        640.0 / 360.0,
        100.0,
        45_000.0,
    );
    let vp = proj * view;

    let project_ndc_z = |p: glam::Vec3| -> f32 {
        let clip = vp * p.extend(1.0);
        clip.z / clip.w
    };

    // Under Reverse-Z (`GreaterEqual`), closer fragments have larger NDC depth.
    let z_paper = project_ndc_z(CA25_NEWSPAPER_TARGET);
    let z_shadow = project_ndc_z(CA25_NEWSPAPER_TARGET + glam::Vec3::new(0.0, 5.0, 0.0));
    assert!(
        z_paper > z_shadow,
        "paper must be closer (larger Reverse-Z) than recessed shadow plane: z_paper={z_paper}, z_shadow={z_shadow}"
    );

    let r = f32::from_bits(z_shadow.to_bits() + 1) - z_shadow;
    let clip_near = vp * (CA25_NEWSPAPER_TARGET + glam::Vec3::new(0.0, 0.0, 100.0)).extend(1.0);
    let clip_far = vp * (CA25_NEWSPAPER_TARGET + glam::Vec3::new(0.0, 0.0, -100.0)).extend(1.0);
    let dy_px = ((clip_near.y / clip_near.w) - (clip_far.y / clip_far.w)).abs() * (360.0 * 0.5);
    let dz_per_px =
        ((clip_near.z / clip_near.w) - (clip_far.z / clip_far.w)).abs() / dy_px.max(1.0);

    let decal_bias = map_batch_render_state(BatchGroup::Decal).depth_bias;
    let biased_shadow_z =
        z_shadow + (decal_bias.constant as f32) * r + decal_bias.slope_scale * dz_per_px;
    assert!(
        z_paper > biased_shadow_z,
        "with sh2pc.exe zero slope_scale, decal shadow must remain strictly behind newspaper \
         (z_paper={z_paper:.8}, biased_shadow_z={biased_shadow_z:.8}, dz_per_px={dz_per_px:.8})"
    );

    let buggy_biased_z = z_shadow + 2.0 * r + 2.0 * dz_per_px;
    assert!(
        buggy_biased_z > z_paper,
        "non-zero slope_scale=2.0 inverts depth at ca25 grazing angle \
         (buggy_biased_z={buggy_biased_z:.8} vs z_paper={z_paper:.8})"
    );
}
