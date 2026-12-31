use super::*;
use crate::light::character_pool::{
    populate_common_character_lights, CharacterLightFrameContext, CharacterSpotSnapshot,
};
use crate::light::{CharacterLightPool, SpotlightUniforms};

#[test]
fn sh2_446_other_light_slot0_and_0516_parallel_match_slus_00130710() {
    let ap30 = sh2_core::lighting::lookup_draw_env("AP", 30).expect("AP 30");
    let bg = ap30.bg_spotlight.expect("ap30 BG spotlight");
    let bg_snap = CharacterSpotSnapshot {
        position: glam::Vec3::from_array(bg.position),
        direction: glam::Vec3::from_array(bg.direction).normalize_or(glam::Vec3::Z),
        color: glam::Vec3::from_array(bg.color),
        inner_cos: sh2_core::lighting::PS2_FLASHLIGHT_INNER_COS,
        outer_cos: bg.cos_outer,
        near_mm: bg.near_dist,
        far_mm: bg.far_dist,
    };
    let mut pool = CharacterLightPool::new();
    populate_common_character_lights(&mut pool, Some(ap30), true, glam::Vec3::Z, &[], &[]);
    pool.frame_ctx = CharacterLightFrameContext {
        active: true,
        bg_spot: Some(bg_snap),
        has_flashlight: false,
        fake_spot_num: 0,
        ..Default::default()
    };

    let base = SpotlightUniforms {
        char_global_ambient: [0.2, 0.2, 0.2, 1.0],
        ..Default::default()
    };
    let mut scratch = pool.clone();

    // 1. In `ap30` (`fake_spot_num == 0 >= 0`), `Programed_Light_Set` (`0x0028eaf0:465-481`)
    //    forces `DAT_0037b512 = 1`, so `sh2gfw_set_OtherLIGHT` (`0x00130710:797-852`) /
    //    `FUN_00508a40` delivers `bg_spot` to Slot 0 for ALL non-James actors (including `0x0516`),
    //    while `0x0516` (`!has_flashlight`) uniquely sets Slot 1 to `ITEM_0516_PARALLEL_DIR`.
    let u_0516 = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::new(-20_000.0, 0.0, 20_000.0),
        true,
        false,
        CharacterLightActorKind::UncollectedFlashlightProp,
        false,
        0.0,
        false,
    );
    assert_eq!(u_0516.position[3], 1.0);
    assert!((u_0516.color_outer[0] - 7.0).abs() < 1e-4);
    assert!((u_0516.parallel_dirs[0][1] - (-0.1788)).abs() < 1e-3);
    assert!((u_0516.parallel_dirs[0][2] - (-0.9839)).abs() < 1e-3);
    assert!((u_0516.parallel_colors[0][0] - 1.0).abs() < 1e-4);

    // 2. When `Check_NowSpotFakeOrJms() < 0` (`fake_spot_num == -1`) and no demo spot is active,
    //    `sh2gfw_set_OtherLIGHT` (`0x00130710:844-846`) calls `LightDelete(0)` for ALL `Other` /
    //    `OtherOther` actors uniformly (both `0x0516` and generic `Other`).
    pool.frame_ctx.fake_spot_num = -1;
    for kind in [
        CharacterLightActorKind::UncollectedFlashlightProp,
        CharacterLightActorKind::Other,
    ] {
        let u = apply_character_light_pool_for_actor(
            base,
            &pool,
            &mut scratch,
            glam::Vec3::new(-20_000.0, 0.0, 20_000.0),
            true,
            false,
            kind,
            false,
            0.0,
            false,
        );
        assert_eq!(
            u.position[3], 0.0,
            "{kind:?} must delete Slot 0 when fake_spot_num < 0 and no demo spot"
        );
        assert_eq!(u.color_outer[0], 0.0);
    }

    // 3. When `fake_spot_num < 0` but `demo_spot` is active, both fall back to `demo_spot`.
    let demo = CharacterSpotSnapshot {
        position: glam::Vec3::new(0.0, -500.0, 0.0),
        direction: glam::Vec3::Z,
        color: glam::Vec3::splat(3.5),
        inner_cos: 1.0,
        outer_cos: 0.7,
        near_mm: 500.0,
        far_mm: 4000.0,
    };
    pool.frame_ctx.demo_spot = Some(demo);
    let u_demo = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::new(-20_000.0, 0.0, 20_000.0),
        true,
        false,
        CharacterLightActorKind::Other,
        false,
        0.0,
        false,
    );
    assert_eq!(u_demo.position[3], 1.0);
    assert!((u_demo.color_outer[0] - 3.5).abs() < 1e-4);

    // 4. After flashlight pickup (`has_flashlight == true`), `0x0516` (`mne.mdl`) receives James's pocket flashlight normally.
    pool.frame_ctx.has_flashlight = true;
    pool.frame_ctx.bg_spot = None;
    pool.frame_ctx.demo_spot = None;
    pool.frame_ctx.james_flashlight = Some(CharacterSpotSnapshot {
        position: glam::Vec3::new(-20_409.0, -700.0, 20_662.0),
        direction: glam::Vec3::new(0.45, 0.0, -0.89).normalize(),
        color: glam::Vec3::splat(7.0),
        inner_cos: sh2_core::lighting::PS2_FLASHLIGHT_INNER_COS,
        outer_cos: bg.cos_outer,
        near_mm: 1500.0,
        far_mm: 6000.0,
    });
    pool.frame_ctx.fake_spot_num = 0;
    let u_0516_after = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::new(-20_000.0, 0.0, 20_000.0),
        true,
        false,
        CharacterLightActorKind::UncollectedFlashlightProp,
        false,
        0.0,
        false,
    );
    assert_eq!(u_0516_after.position[3], 1.0);
    assert!((u_0516_after.color_outer[0] - 7.0).abs() < 1e-4);
}
