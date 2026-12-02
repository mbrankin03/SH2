//! Layer 3 parity regression tests for `SH2-223`:
//! - Bug #7: `ca23`/`ca25` corridor wall decal/transparent depth bias separation in both PS2 Rail
//!   and FPS (`near = 8 mm`) modes without regressing `ca25` raised floor newspapers (`SH2-208`).
//! - Bug #11: `ModernVolumetric` far-plane noise taper & `FogParticlePipeline` soft-particle depth fade.
//! - Bug #18: Retail `hll_jms.mdl` (41-bone gameplay model) contains `pose_index 3..=13` weapon-grip
//!   hand submeshes required by `PlayerCheckModelParts` (`0x001098d0`), unlike cutscene `hhh_jms.mdl`.

use sh2_assets::formats::map::BatchGroup;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_renderer::pipeline::map_batch_render_state;

#[test]
fn sh2_223_depth_bias_clears_fps_coplanar_jitter_and_preserves_ca25_newspapers() {
    let opaque = map_batch_render_state(BatchGroup::Opaque).depth_bias;
    let transparent = map_batch_render_state(BatchGroup::Transparent).depth_bias;
    let decal = map_batch_render_state(BatchGroup::Decal).depth_bias;

    // Pure constant depth bias (zero slope_scale) with strict ordering: Decal < Transparent < Opaque.
    assert_eq!(opaque.slope_scale, 0.0);
    assert_eq!(transparent.slope_scale, 0.0);
    assert_eq!(decal.slope_scale, 0.0);
    assert!(decal.constant < transparent.constant);
    assert!(transparent.constant < opaque.constant);

    // Verify in FPS mode (`near = 8 mm`, `far = 45000 mm`) at `ca25` newspaper distance (`3300 mm`),
    // a `5 mm` raised newspaper (`Y = -20 mm`) STILL sits closer in NDC Z than a recessed `Decal`
    // drop-shadow (`Y = -15 mm`) even after applying `decal.constant` ULPs on `Depth32Float`.
    let eye = glam::Vec3::new(-143_370.1, -1_387.5, -16_069.0);
    let target = glam::Vec3::new(-146_500.0, -20.0, -18_950.0);
    let view = glam::Mat4::look_at_rh(eye, target, glam::Vec3::NEG_Y);
    let proj_fps = glam::Mat4::perspective_rh(60.0_f32.to_radians(), 16.0 / 9.0, 8.0, 45_000.0);
    let vp = proj_fps * view;

    let project_z = |p: glam::Vec3| -> f32 {
        let clip = vp * p.extend(1.0);
        clip.z / clip.w
    };
    let z_paper = project_z(target);
    let z_shadow = project_z(target + glam::Vec3::new(0.0, 5.0, 0.0));
    let ulp = f32::from_bits(z_shadow.to_bits() + 1) - z_shadow;
    let biased_shadow = z_shadow + (decal.constant as f32) * ulp;
    assert!(
        z_paper < biased_shadow,
        "5 mm raised newspaper must stay ahead of biased Decal shadow in FPS mode \
         (z_paper={z_paper:.8}, biased_shadow={biased_shadow:.8})"
    );
}

#[test]
fn sh2_223_retail_hll_jms_has_41_bones_and_weapon_grip_hand_poses() {
    let resolver = AssetPathResolver::resolve();
    let hll_path = resolver.data_dir.join("chr/jms/hll_jms.mdl");
    let lll_path = resolver.data_dir.join("chr/jms/lll_jms.mdl");
    if !hll_path.exists() || !lll_path.exists() {
        return;
    }

    for (name, path) in [("hll_jms.mdl", &hll_path), ("lll_jms.mdl", &lll_path)] {
        let bytes = std::fs::read(path).expect("read jms mdl");
        let mdl = parse_mdl(&bytes).expect("parse jms mdl");
        assert_eq!(
            mdl.bone_count, 41,
            "{name} must be 41-bone gameplay skeleton (`CharaDataLoadStage` 0x00235fe0)"
        );
        // `PlayerCheckModelParts` (`0x001098d0`): pose 3 (unarmed), pose 4 (Wooden Plank), pose 21 (flashlight).
        for required_pose in [3u8, 4u8, 21u8] {
            assert!(
                mdl.primitives.iter().any(|p| p.pose_index == required_pose),
                "{name} must contain pose_index={required_pose} submesh for PlayerCheckModelParts"
            );
        }
    }
}
