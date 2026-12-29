use super::*;
use crate::shadow::volume::PC_DROP_SHADOW_FLOOR_BIAS_MM;
use glam::Vec3;
use sh2_core::lighting::lookup_draw_env;

#[test]
fn cutscene_drop_shadow_override_matches_sh2pc_005adbc0_mry_yarinaoshi_a_and_all_cases() {
    let base_dir = Vec3::new(-1_000.0, 10_000.0, -1_000.0).normalize();

    // `case 0x58` (`88` = `mry_yarinaoshi_a` in `ru73`), `0x5e` (`94`), `0x60` (`96`):
    // forces `ground_y = -15995.0` and straight-down `(0, 1, 0)` so `target_y = -16011.0`.
    for demo_id in [0x58u32, 0x5e, 0x60] {
        let ov = resolve_cutscene_drop_shadow_override(
            demo_id, 0x109, -17_000.0, 50.0, -17_000.0, base_dir,
        );
        assert_eq!(ov.ground_y_mm, -15_995.0);
        assert_eq!(ov.light_dir, Vec3::Y);
        assert_eq!(ov.ground_y_mm - PC_DROP_SHADOW_FLOOR_BIAS_MM, -16_011.0);
    }

    // `case 3`: Angela (`0x107`) vs James (`0x103`) before and after frame 2500.0
    let c3_agl_early = resolve_cutscene_drop_shadow_override(3, 0x107, 0.0, 1000.0, 0.0, base_dir);
    assert_eq!(c3_agl_early.ground_y_mm, 2500.0);
    assert!(
        (c3_agl_early.light_dir - Vec3::new(-2000.0, 10_000.0, -2000.0).normalize()).length()
            < 1e-6
    );

    let c3_agl_late = resolve_cutscene_drop_shadow_override(3, 0x107, 0.0, 2600.0, 0.0, base_dir);
    assert_eq!(c3_agl_late.ground_y_mm, 2520.0);

    let c3_jms_late = resolve_cutscene_drop_shadow_override(3, 0x103, 0.0, 2600.0, 0.0, base_dir);
    assert_eq!(c3_jms_late.ground_y_mm, 2490.0);

    // `case 4`: Angela (`2480.0`) & James (`2450.0`)
    assert_eq!(
        resolve_cutscene_drop_shadow_override(4, 0x107, 0.0, 0.0, 0.0, base_dir).ground_y_mm,
        2480.0
    );
    assert_eq!(
        resolve_cutscene_drop_shadow_override(4, 0x103, 0.0, 0.0, 0.0, base_dir).ground_y_mm,
        2450.0
    );

    // `case 0x15 | 0x16`: Maria (`0x106`) -> `2990.0`
    assert_eq!(
        resolve_cutscene_drop_shadow_override(0x15, 0x106, 0.0, 0.0, 123.0, base_dir).ground_y_mm,
        2990.0
    );
    assert_eq!(
        resolve_cutscene_drop_shadow_override(0x16, 0x103, 0.0, 0.0, 123.0, base_dir).ground_y_mm,
        123.0
    );

    // `case 0x48..=0x4b`: straight-down `(0, 1, 0)`
    for d in 0x48..=0x4b {
        assert_eq!(
            resolve_cutscene_drop_shadow_override(d, 0x103, 0.0, 0.0, 50.0, base_dir).light_dir,
            Vec3::Y
        );
    }

    // `case 0x5a`: `0x104` adds `+320.0`, others add `+520.0`
    let c5a_ang = resolve_cutscene_drop_shadow_override(0x5a, 0x104, -1000.0, 0.0, 0.0, base_dir);
    assert_eq!(c5a_ang.ground_y_mm, -680.0);
    assert_eq!(c5a_ang.light_dir, Vec3::Y);
    let c5a_other = resolve_cutscene_drop_shadow_override(0x5a, 0x103, -1000.0, 0.0, 0.0, base_dir);
    assert_eq!(c5a_other.ground_y_mm, -480.0);

    // `case 0x5b`: `0x109` -> `-16295.0`, straight-down
    let c5b = resolve_cutscene_drop_shadow_override(0x5b, 0x109, 0.0, 0.0, 0.0, base_dir);
    assert_eq!(c5b.ground_y_mm, -16_295.0);
    assert_eq!(c5b.light_dir, Vec3::Y);

    // `case 0x5c`: `3009.0`, `(0, 10000, -1000)`
    let c5c = resolve_cutscene_drop_shadow_override(0x5c, 0x106, 0.0, 0.0, 0.0, base_dir);
    assert_eq!(c5c.ground_y_mm, 3009.0);
    assert!((c5c.light_dir - Vec3::new(0.0, 10_000.0, -1_000.0).normalize()).length() < 1e-6);

    // `case 0x69`: `2005.0`, straight-down
    let c69 = resolve_cutscene_drop_shadow_override(0x69, 0x103, 0.0, 0.0, 0.0, base_dir);
    assert_eq!(c69.ground_y_mm, 2005.0);
    assert_eq!(c69.light_dir, Vec3::Y);
}

#[test]
fn gameplay_drop_shadow_override_matches_sh2pc_005ab660() {
    let base_dir = Vec3::new(-1_000.0, 10_000.0, -1_000.0).normalize();

    // Stage 1, Rooms 10..=14, Angela (`0x107`)
    assert_eq!(
        resolve_gameplay_drop_shadow_override(1, 12, 0x107, 2500.0, 0.0, base_dir).ground_y_mm,
        2290.0
    );
    assert_eq!(
        resolve_gameplay_drop_shadow_override(1, 12, 0x107, 1500.0, 0.0, base_dir).ground_y_mm,
        2480.0
    );

    // Stage 3, Room 7 -> `2990.0`
    assert_eq!(
        resolve_gameplay_drop_shadow_override(3, 7, 0x100, 0.0, 0.0, base_dir).ground_y_mm,
        2990.0
    );

    // Stage 0xb, Rooms `0xbd` (`ps189`) & `0xc1` (`ps193`): straight-down drop shadow
    assert_eq!(
        resolve_gameplay_drop_shadow_override(0xb, 0xbd, 0x100, 0.0, 0.0, base_dir).light_dir,
        Vec3::Y
    );
    assert_eq!(
        resolve_gameplay_drop_shadow_override(0xb, 0xc1, 0x205, 0.0, 0.0, base_dir).light_dir,
        Vec3::Y
    );
}

#[test]
fn resolve_character_shadow_light_suppresses_hp37_flashlight_off_and_preserves_ru25_point_light() {
    // 1. `hp37` (dark room, flashlight OFF, 0 room point lights, no forced light) -> `type = 9`
    let hp37_env = lookup_draw_env("HP", 37).expect("hp37 DrawEnvData");
    assert_eq!(hp37_env.point_light_count, 0);
    assert_eq!(hp37_env.shadow_force_light, 0);
    let hp37_jms = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 10,
        room_id: 37,
        chara_id: 0x100,
        chara_pos_mm: Vec3::ZERO,
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(hp37_env),
        jms_spot_on: false,
        has_active_spotlight_cone: false,
        bg_spot_active: false,
        spot_light_pos_mm: Vec3::new(100.0, -1200.0, 200.0),
    });
    assert_eq!(
        hp37_jms.caller_shadow_type, 9,
        "hp37 with flashlight OFF and 0 room point lights must suppress James stencil shadow"
    );

    // 2. `ru25` (dark room, flashlight OFF, `pt[0]` at `(-20000, -4000, 22000)`, `far=6500`):
    //    Pyramid Head inside `far * 1.2 = 7800` mm casts `type = 5` from `pt[0]`.
    let ru25_env = lookup_draw_env("RU", 25).expect("ru25 DrawEnvData");
    let ru25_ph = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 13,
        room_id: 25,
        chara_id: 0x208,
        chara_pos_mm: Vec3::new(-20_000.0, 0.0, 20_000.0),
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(ru25_env),
        jms_spot_on: false,
        has_active_spotlight_cone: false,
        bg_spot_active: false,
        spot_light_pos_mm: Vec3::ZERO,
    });
    assert_eq!(ru25_ph.caller_shadow_type, 5);
    assert!((ru25_ph.light_pos_mm - Vec3::new(-20_000.0, -4_000.0, 22_000.0)).length() < 1e-3);

    // 3. `rr71` (`+0x0C = 0x0101` forced directional light `dir[0] = [0, 0.6, 0.8]`) -> `type = 4`
    let rr71_env = lookup_draw_env("RR", 71).expect("rr71 DrawEnvData");
    let rr71_res = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 12,
        room_id: 71,
        chara_id: 0x100,
        chara_pos_mm: Vec3::ZERO,
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(rr71_env),
        jms_spot_on: false,
        has_active_spotlight_cone: false,
        bg_spot_active: false,
        spot_light_pos_mm: Vec3::ZERO,
    });
    assert_eq!(rr71_res.caller_shadow_type, 4);
    let pdir = rr71_res
        .parallel_light_dir
        .expect("rr71 forced parallel dir");
    assert!((pdir - Vec3::new(0.0, 0.6, 0.8).normalize()).length() < 1e-4);

    // 4. `bw01` (`+0x0C = 0x0400` ignore James flashlight) -> ignores `jms_spot_on = true`
    let bw01_env = lookup_draw_env("BW", 1).expect("bw01 DrawEnvData");
    let bw01_res = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 7,
        room_id: 1,
        chara_id: 0x100,
        chara_pos_mm: Vec3::ZERO,
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(bw01_env),
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        bg_spot_active: false,
        spot_light_pos_mm: Vec3::new(0.0, -1200.0, 0.0),
    });
    assert_eq!(
        bw01_res.caller_shadow_type, 9,
        "bw01 +0x0C=0x0400 must ignore James's flashlight for stencil shadows"
    );

    // 5. `hp37` with flashlight ON: James -> `type = 3` (Draw_Jms_Shadow), Nurse -> `type = 0`
    let hp37_jms_on = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 10,
        room_id: 37,
        chara_id: 0x100,
        chara_pos_mm: Vec3::ZERO,
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(hp37_env),
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        bg_spot_active: false,
        spot_light_pos_mm: Vec3::new(100.0, -1200.0, 200.0),
    });
    assert_eq!(hp37_jms_on.caller_shadow_type, 3);

    let hp37_nse_on = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 10,
        room_id: 37,
        chara_id: 0x203,
        chara_pos_mm: Vec3::new(0.0, 0.0, 1500.0),
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(hp37_env),
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        bg_spot_active: false,
        spot_light_pos_mm: Vec3::new(100.0, -1200.0, 200.0),
    });
    assert_eq!(hp37_nse_on.caller_shadow_type, 0);
    assert_eq!(hp37_nse_on.light_pos_mm, Vec3::new(100.0, -1200.0, 200.0));
}

#[test]
fn sh2_445_james_with_flashlight_on_preserves_room_point_light_and_never_uses_chest_pocket() {
    use crate::shadow::self_shadow::{
        build_character_shadow_volumes_with_options, CharacterShadowBuildInput,
        DropShadowBuildOptions,
    };
    use crate::shadow::shadow_off::ShadowOffWork;
    use crate::shadow::volume::{ShadowVolumeScratch, PC_DROP_SHADOW_FLOOR_BIAS_MM};
    use sh2_assets::formats::kg::{KgBoundingSphere, KgFile, KgPart, KgStrip, KgStripGeometry};

    let chest_pocket = Vec3::new(-19_535.0, -1100.0, 20_289.0);

    // 1. `ru25` (`RU[5]`, `pt[0] = (-20000, -4000, 22000), far = 6500`) with flashlight ON:
    //    must preserve `pt[0]` (NOT chest pocket!) matching `LightDelete(0)` (`0x00130050:572`).
    let ru25_env = lookup_draw_env("RU", 25).expect("ru25 DrawEnvData");
    let ru25_jms = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 0xd,
        room_id: 0x19,
        chara_id: 0x100,
        chara_pos_mm: Vec3::new(-19_535.0, -25.0, 20_289.0),
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(ru25_env),
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        bg_spot_active: false,
        spot_light_pos_mm: chest_pocket,
    });
    assert_eq!(ru25_jms.caller_shadow_type, 3);
    assert!(ru25_jms.has_valid_point_light);
    assert_eq!(ru25_jms.point_light_far_mm, Some(6_500.0));
    assert!((ru25_jms.light_pos_mm - Vec3::new(-20_000.0, -4_000.0, 22_000.0)).length() < 1e-3);

    // 2. `ps01` (`PS[0]`, `pt[0] = (-20597.15, -1600, 21388.4), far = 2000`) with flashlight ON:
    //    must preserve `pt[0]` so `FUN_005ac920` switching James to mode 5 extrudes from `pt[0]`.
    let ps01_env = lookup_draw_env("PS", 1).expect("ps01 DrawEnvData");
    let ps01_chest = Vec3::new(-20_978.0, -1100.0, 21_937.0);
    let ps01_jms = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 0xb,
        room_id: 0x01,
        chara_id: 0x100,
        chara_pos_mm: Vec3::new(-20_978.0, 0.0, 21_937.0),
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(ps01_env),
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        bg_spot_active: false,
        spot_light_pos_mm: ps01_chest,
    });
    assert_eq!(ps01_jms.caller_shadow_type, 3);
    assert!(ps01_jms.has_valid_point_light);
    assert_eq!(ps01_jms.point_light_far_mm, Some(2_000.0));
    assert!((ps01_jms.light_pos_mm - Vec3::new(-20_597.15, -1_600.0, 21_388.4)).length() < 1e-1);

    // 3. `hp37` (0 room point lights) with flashlight ON: `light_pos_mm == ZERO` &
    //    `has_valid_point_light == false`; forcing mode 5 in `builder.rs` suppresses to type `9`.
    let hp37_env = lookup_draw_env("HP", 37).expect("hp37 DrawEnvData");
    let hp37_jms = resolve_character_shadow_light(&CharacterShadowLightInput {
        stage_id: 10,
        room_id: 37,
        chara_id: 0x100,
        chara_pos_mm: Vec3::ZERO,
        demo_id: 0,
        use_stencil_shadow: true,
        draw_env: Some(hp37_env),
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        bg_spot_active: false,
        spot_light_pos_mm: chest_pocket,
    });
    assert_eq!(hp37_jms.caller_shadow_type, 3);
    assert!(!hp37_jms.has_valid_point_light);
    assert_eq!(hp37_jms.light_pos_mm, Vec3::ZERO);

    let kg = KgFile {
        header_flags: 0,
        header_type: 0,
        parts: vec![KgPart {
            bone_or_object_id: 0,
            bounding_sphere: KgBoundingSphere::default(),
            world_matrix: glam::Mat4::IDENTITY.to_cols_array_2d(),
            strips: vec![KgStrip {
                vertex_count: 4,
                strip_type: 4,
                bounding_sphere: KgBoundingSphere::default(),
                geometry: KgStripGeometry::PlanarPolygon {
                    normal: [0.0, -1.0, 0.0],
                    vertices: vec![
                        [-100, -500, -100],
                        [100, -500, -100],
                        [100, -500, 100],
                        [-100, -500, 100],
                    ],
                },
            }],
        }],
    };
    let mut shadow_off = ShadowOffWork::default();
    let mut scratch = ShadowVolumeScratch::default();
    let mut stencil_out = Vec::new();
    let mut drop_out = Vec::new();
    let res = build_character_shadow_volumes_with_options(
        &CharacterShadowBuildInput {
            kg: &kg,
            bone_matrices: &[glam::Mat4::IDENTITY.to_cols_array_2d()],
            chara_id: 0x100,
            sub_id: 0,
            stage_id: 0xd,
            room_id: 0x19, // `FUN_005ad010` forces mode 5 without overriding position
            caller_shadow_type: 3,
            drama_demo_number: 0,
            event_progress: 0,
            jms_spot_on: true,
            chara_pos_mm: Vec3::ZERO,
            ground_y_mm: 0.0,
            view_pos_mm: Vec3::new(0.0, -1500.0, 2000.0),
            light_pos_mm: Vec3::ZERO,
            parallel_light_dir: None,
            drop_light_dir: Vec3::Y,
            drop_floor_bias_mm: PC_DROP_SHADOW_FLOOR_BIAS_MM,
        },
        None,
        DropShadowBuildOptions {
            has_valid_point_light: false,
            ..Default::default()
        },
        &mut shadow_off,
        &mut scratch,
        &mut stencil_out,
        &mut drop_out,
    );
    assert_eq!(res.effective_shadow_type, 9);
    assert!(res.all_parts_suppressed);
    assert!(stencil_out.is_empty());
}
