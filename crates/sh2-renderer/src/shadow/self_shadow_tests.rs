use super::*;
use crate::shadow::shadow_env::JMS_SHADOW_ENV_DEFAULT;
use crate::shadow::volume::{DROP_SHADOW_FLOOR_BIAS_MM, PC_DROP_SHADOW_FLOOR_BIAS_MM};
use sh2_assets::formats::kg::{KgBoundingSphere, KgPart, KgStrip, KgStripGeometry};

fn simple_quad_kg1() -> KgFile {
    KgFile {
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
    }
}

#[test]
fn self_shadow_light_positions_match_slus_0018ce20_and_0018cfe0() {
    let root = glam::Mat4::IDENTITY.to_cols_array_2d();
    // Retail `JMS_SHADOW_ENV_DEFAULT` (`FUN_005ac920`): `bias = 100.0`, `height = 1500.0`, `scale = 1.0`.
    // `dist = 100.0 + (-900.0 + 654.0) * 1.0 = -146.0` -> `para.z = |-146.0| = 146.0`, `spot.z = 2000.0 - 146.0 = 1854.0`.
    let para = sh2shd_calc_light_position_for_self(0.0, &root, -900.0, &JMS_SHADOW_ENV_DEFAULT);
    assert!((para.x - 0.0).abs() < 1e-4);
    assert!((para.y - (-1500.0)).abs() < 1e-4);
    assert!((para.z - 146.0).abs() < 1e-4);
    assert_eq!(para.w, 0.0);

    let spot = sh2shd_calc_light_position_for_self_spot(
        0.0,
        &root,
        -900.0,
        &JMS_SHADOW_ENV_DEFAULT,
        Vec3::new(1000.0, 0.0, 2000.0),
    );
    assert!((spot.x - 1000.0).abs() < 1e-4);
    assert!((spot.y - (-1500.0)).abs() < 1e-4);
    assert!((spot.z - 1854.0).abs() < 1e-4);
    assert_eq!(spot.w, 1.0);

    let eq = sh2shd_calc_light_position_for_self(1500.0, &root, 600.0, &JMS_SHADOW_ENV_DEFAULT);
    assert!((eq.y - 0.1).abs() < 1e-6);
}

#[test]
fn self_shadow_mode_checks_and_point_light_camera_occlusion_match_slus() {
    assert!(check_self_para(1) && check_self_para(2) && check_self_para(3));
    assert!(!check_self_para(0) && !check_self_para(4));
    assert!(check_self_spot(6) && check_self_spot(7) && check_self_spot(8));
    assert!(!check_self_spot(5) && !check_self_spot(9));

    assert!(should_del_jms_upper_body_for_point_light(
        Vec3::ZERO,
        Vec3::new(0.0, 0.0, -1200.0),
        Vec3::new(0.0, 0.0, 2000.0),
    ));
    assert!(!should_del_jms_upper_body_for_point_light(
        Vec3::ZERO,
        Vec3::new(0.0, 0.0, -2200.0),
        Vec3::new(0.0, 0.0, 2000.0),
    ));
}

#[test]
fn shadow_control_main_and_drop_light_dir_match_slus_00176ac0_and_001a4eb0() {
    // `sh2gfw_ShadowControl_Main` (`0x00176ac0`): uses `Get_NowRoomShadowDense` (`+0x0E`: `i16`),
    // where `0` forces `drop_shadow_main` only (e.g. `ps189`/`ps193`), while `-1` and `2` enable stencil.
    assert!(!sh2gfw_use_stencil_shadow(false, 0));
    assert!(!sh2gfw_use_stencil_shadow(false, -1));
    assert!(!sh2gfw_use_stencil_shadow(true, 0));
    assert!(sh2gfw_use_stencil_shadow(true, -1));
    assert!(sh2gfw_use_stencil_shadow(true, 1));
    assert!(sh2gfw_use_stencil_shadow(true, 2));

    let default_dir = sh2shd_drop_shadow_light_dir(0);
    let expected_default = Vec3::new(-1_000.0, 10_000.0, -1_000.0).normalize();
    assert!((default_dir - expected_default).length() < 1e-6);

    let grave_dir = sh2shd_drop_shadow_light_dir(3);
    let expected_grave = Vec3::new(-2_000.0, 10_000.0, -2_000.0).normalize();
    assert!((grave_dir - expected_grave).length() < 1e-6);
    assert!((sh2shd_drop_shadow_light_dir(4) - expected_grave).length() < 1e-6);
}

#[test]
fn type_9_and_unbacked_type_4_never_extrude_stencil_while_drop_shadow_remains_available() {
    let kg = simple_quad_kg1();
    let mats = [glam::Mat4::IDENTITY.to_cols_array_2d(); 4];
    let mut shadow_off = ShadowOffWork::default();
    let mut scratch = ShadowVolumeScratch::default();
    let mut stencil_out = Vec::new();
    let mut drop_out = Vec::new();

    // `caller_shadow_type = 9` (no active shadow light): stencil MUST be empty, while drop shadow
    // still flattens for `drop_shadow_main` rooms like `ps193` (when `!shadow_off`).
    let input_9 = CharacterShadowBuildInput {
        kg: &kg,
        bone_matrices: &mats,
        chara_id: 0x100,
        sub_id: 0,
        stage_id: 0xb,
        room_id: 0xc1,
        caller_shadow_type: 9,
        drama_demo_number: 0,
        event_progress: 0,
        jms_spot_on: false,
        chara_pos_mm: Vec3::ZERO,
        ground_y_mm: 0.0,
        view_pos_mm: Vec3::new(0.0, -1500.0, 2000.0),
        light_pos_mm: Vec3::new(50.0, -1200.0, 50.0),
        parallel_light_dir: None,
        drop_light_dir: Vec3::Y,
        drop_floor_bias_mm: PC_DROP_SHADOW_FLOOR_BIAS_MM,
    };
    let res9 = build_character_shadow_volumes(
        &input_9,
        &mut shadow_off,
        &mut scratch,
        &mut stencil_out,
        &mut drop_out,
    );
    assert!(res9.all_parts_suppressed);
    assert!(
        stencil_out.is_empty(),
        "type=9 must never emit stencil verts"
    );
    assert!(
        !drop_out.is_empty(),
        "ps193 drop_shadow_main must still emit drop verts when not shadow_off"
    );

    // `caller_shadow_type = 4` WITHOUT `parallel_light_dir`: MUST NOT extrude from `light_pos_mm`!
    stencil_out.clear();
    drop_out.clear();
    let input_4_none = CharacterShadowBuildInput {
        caller_shadow_type: 4,
        parallel_light_dir: None,
        ..input_9
    };
    let res4_none = build_character_shadow_volumes(
        &input_4_none,
        &mut shadow_off,
        &mut scratch,
        &mut stencil_out,
        &mut drop_out,
    );
    assert!(res4_none.all_parts_suppressed);
    assert!(
        stencil_out.is_empty(),
        "type=4 without parallel_light_dir must never fall back to spot light_pos_mm"
    );

    // `caller_shadow_type = 4` WITH `parallel_light_dir`: computes virtual light at `-dir * 10000`
    stencil_out.clear();
    let dir = Vec3::new(0.0, 0.6, 0.8).normalize();
    let input_4_dir = CharacterShadowBuildInput {
        caller_shadow_type: 4,
        parallel_light_dir: Some(dir),
        ..input_9
    };
    let res4_dir = build_character_shadow_volumes(
        &input_4_dir,
        &mut shadow_off,
        &mut scratch,
        &mut stencil_out,
        &mut drop_out,
    );
    assert!(!res4_dir.all_parts_suppressed);
    assert!((res4_dir.effective_light_pos_mm - (-dir * 10_000.0)).length() < 1e-2);
    assert!(!stencil_out.is_empty());
}

#[test]
fn cutscene_demo10_self_spot_uses_slus_001a3020_hardcoded_light_pos() {
    let empty_kg = KgFile {
        header_flags: 0,
        header_type: 0,
        parts: Vec::new(),
    };
    let mut shadow_off = ShadowOffWork::default();
    let mut scratch = ShadowVolumeScratch::default();
    let mut stencil_out = Vec::new();
    let mut drop_out = Vec::new();
    // Retail PC `FUN_005acd60:5892` sets demo 10 `shadow_type = 9` (prototype `SLUS_202.28` used `6`).
    let retail_demo10 = super::super::shadow_env::sh2shd_get_demo_jms_shadow_env(10, 0.0, 0.0);
    assert_eq!(retail_demo10.shadow_type, 9);
    let self_spot_env = super::super::shadow_env::JmsShadowEnv {
        shadow_type: 6,
        ..retail_demo10
    };
    let input = CharacterShadowBuildInput {
        kg: &empty_kg,
        bone_matrices: &[],
        chara_id: 0x103,
        sub_id: 0,
        stage_id: 9,
        room_id: 1,
        caller_shadow_type: 6,
        drama_demo_number: 10,
        event_progress: 0,
        jms_spot_on: true,
        chara_pos_mm: Vec3::ZERO,
        ground_y_mm: 0.0,
        view_pos_mm: Vec3::ZERO,
        light_pos_mm: Vec3::ZERO,
        parallel_light_dir: None,
        drop_light_dir: sh2shd_drop_shadow_light_dir(10),
        drop_floor_bias_mm: DROP_SHADOW_FLOOR_BIAS_MM,
    };
    let res = build_character_shadow_volumes_with_demo_env(
        &input,
        Some(self_spot_env),
        &mut shadow_off,
        &mut scratch,
        &mut stencil_out,
        &mut drop_out,
    );
    assert_eq!(res.effective_shadow_type, 6);
    assert!((res.extrude_dist_mm - 6000.0).abs() < 1e-4);
    assert!((res.effective_light_pos_mm - DEMO_10_SELF_SPOT_LIGHT_POS_MM).length() < 1e-3);
}

#[test]
fn renew_shadow_man_light_adjustments_match_slus_001a3020_and_fun_005a69f0() {
    use super::super::drop_override::apply_renew_shadow_man_light_adjustments;

    // 1. Spotlight (`type == 0`): camera-angle Y-lift (`-angle * 400`), `<250 mm` pullback, `1.5x` clamp.
    let mut light_pos = Vec3::new(0.0, -1000.0, 100.0);
    let mut extrude = 4000.0;
    apply_renew_shadow_man_light_adjustments(
        0,
        0x200,
        9,
        1,
        0,
        Vec3::ZERO,
        Vec3::new(0.0, -1000.0, 1100.0), // cam at +Z -> diff_xz = +Z, dot with +Z = 1.0 > 0.5
        Vec3::Z,
        None,
        &mut light_pos,
        &mut extrude,
    );
    assert!((light_pos.y - (-1400.0)).abs() < 1e-3);
    assert!((light_pos.z - 250.0).abs() < 1e-3); // pulled back from 100 to 250 mm
    assert!((extrude - 1500.0).abs() < 1e-3); // cam_to_light_dist (1000) * 1.5

    // 2. Point light (`type == 5`): `far * 1.2` extrusion & `-dist * 0.3` Y-lift (exempting `ap30` & stage `0x10`).
    let mut pt_pos = Vec3::new(0.0, -2000.0, 0.0);
    let mut pt_extrude = 4000.0;
    apply_renew_shadow_man_light_adjustments(
        5,
        0x200,
        9,
        1,
        0,
        Vec3::new(0.0, 0.0, 0.0),
        Vec3::ZERO,
        Vec3::Z,
        Some(5000.0),
        &mut pt_pos,
        &mut pt_extrude,
    );
    assert!((pt_extrude - 6000.0).abs() < 1e-3); // 5000 * 1.2
    assert!((pt_pos.y - (-2600.0)).abs() < 1e-3); // -2000 - 2000 * 0.3

    // `ap30` (`stage == 9 && room == 0x1e`) is exempt from point-light Y-lift (`FUN_005a69f0:1940`).
    let mut ap30_pos = Vec3::new(0.0, -2000.0, 0.0);
    let mut ap30_extrude = 2000.0;
    apply_renew_shadow_man_light_adjustments(
        5,
        0x100,
        9,
        0x1e,
        0,
        Vec3::ZERO,
        Vec3::ZERO,
        Vec3::Z,
        Some(3000.0),
        &mut ap30_pos,
        &mut ap30_extrude,
    );
    assert!((ap30_pos.y - (-2000.0)).abs() < 1e-3);
    assert!((ap30_extrude - 3600.0).abs() < 1e-3);
}
