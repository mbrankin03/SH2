//! Deterministic unit tests for `SH2-444` gameplay held-weapon (`0x800..=0x80a`) stencil
//! extrusion (`sh2pc.exe` `FUN_005a69f0:1892-1908, 2033-2044`), `DAT_01dbbd00` light-position
//! inheritance, and `build_weapon_world_bone_matrices_col_major`.

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::{KgBoundingSphere, KgFile, KgPart, KgStrip, KgStripGeometry};
use sh2_renderer::shadow::{
    ShadowOffWork, ShadowVolumeScratch, ShadowVolumeVertex, DEFAULT_DROP_ENV,
};

use super::casters::{
    append_character_caster_with_parent, build_weapon_world_bone_matrices_col_major,
    CasterFrameParams, InheritedJmsShadow,
};

fn synthetic_weapon_kg1() -> KgFile {
    KgFile {
        header_flags: 0,
        header_type: 1,
        parts: vec![KgPart {
            bone_or_object_id: 0,
            bounding_sphere: KgBoundingSphere::default(),
            world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
            strips: vec![KgStrip {
                vertex_count: 4,
                strip_type: 4,
                bounding_sphere: KgBoundingSphere::default(),
                geometry: KgStripGeometry::PlanarPolygon {
                    normal: [0.0, -1.0, 0.0],
                    vertices: vec![
                        [-100, -50, -100],
                        [100, -50, -100],
                        [100, -50, 100],
                        [-100, -50, 100],
                    ],
                },
            }],
        }],
    }
}

fn base_frame_params(stage_id: i16, room_id: i16) -> CasterFrameParams {
    CasterFrameParams {
        stage_id,
        room_id,
        demo_id: 0,
        demo_frame: 0.0,
        angela_z_mm: 0.0,
        event_progress: 0,
        is_dark_room: true,
        use_stencil_shadow: true,
        draw_env: None,
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        bg_spot_active: false,
        view_pos_mm: Vec3::new(0.0, -1500.0, -2000.0),
        light_pos_mm: Vec3::new(0.0, -1200.0, 0.0),
        spot_light_dir: Vec3::Z,
        spot_outer_cos: std::f32::consts::FRAC_1_SQRT_2,
        use_pc_drop_bias: true,
        cull_behind_hemisphere_force_draw: false,
        drop_light_dir: Vec3::new(-0.1, 1.0, -0.1).normalize(),
        drop_env: DEFAULT_DROP_ENV,
    }
}

#[test]
fn held_weapon_inherits_james_self_spot_dat_01dbbd00_and_extrudes_6000mm() {
    let kg = synthetic_weapon_kg1();
    let wp_pos = Vec3::new(1000.0, -900.0, 2000.0);
    let bone_mats = vec![Mat4::from_translation(wp_pos).to_cols_array_2d()];
    let inherited_light = Vec3::new(1200.0, -2400.0, 2600.0);
    let parent_jms = InheritedJmsShadow {
        ground_y_mm: 0.0,
        ground_normal: Vec3::NEG_Y,
        light_dir: Vec3::new(-0.1, 1.0, -0.1).normalize(),
        alpha_scale: 1.0,
        height_range: Some((-700.0, 0.0)),
        stencil_shadow_type: 6, // self-spot (`6..=8`, `FUN_005a69f0:1892-1910`)
        stencil_light_pos_mm: inherited_light,
        stencil_point_light_far_mm: None,
        stencil_has_valid_point_light: true,
    };

    let mut shadow_off = ShadowOffWork::default();
    let mut scratch = ShadowVolumeScratch::default();
    let mut stencil_out: Vec<ShadowVolumeVertex> = Vec::new();
    let mut drop_out: Vec<ShadowVolumeVertex> = Vec::new();

    let (res, _) = append_character_caster_with_parent(
        &kg,
        &bone_mats,
        0x801, // Handgun (`wp_handgun`)
        0,
        wp_pos,
        0.0,
        Vec3::NEG_Y,
        Some(parent_jms),
        &base_frame_params(0xb, 0x0f),
        &mut shadow_off,
        &mut scratch,
        &mut stencil_out,
        &mut drop_out,
    );

    assert_eq!(res.effective_shadow_type, 6);
    assert_eq!(res.effective_light_pos_mm, inherited_light);
    assert_eq!(res.extrude_dist_mm, 6000.0);
    assert!(!res.all_parts_suppressed);
    assert!(
        !stencil_out.is_empty(),
        "held weapon 0x801 must emit stencil shadow volume vertices in self-spot mode"
    );
}

#[test]
fn held_weapon_self_parallel_emits_for_types_1_and_3_and_suppresses_type_2() {
    let kg = synthetic_weapon_kg1();
    let wp_pos = Vec3::new(500.0, -800.0, 500.0);
    let bone_mats = vec![Mat4::from_translation(wp_pos).to_cols_array_2d()];
    let inherited_light = Vec3::new(900.0, -2000.0, 900.0);

    for (shadow_type, expect_stencil) in [(1, true), (2, false), (3, true)] {
        let parent_jms = InheritedJmsShadow {
            ground_y_mm: 0.0,
            ground_normal: Vec3::NEG_Y,
            light_dir: Vec3::new(-0.1, 1.0, -0.1).normalize(),
            alpha_scale: 1.0,
            height_range: Some((-700.0, 0.0)),
            stencil_shadow_type: shadow_type,
            stencil_light_pos_mm: inherited_light,
            stencil_point_light_far_mm: None,
            stencil_has_valid_point_light: true,
        };
        let mut shadow_off = ShadowOffWork::default();
        let mut scratch = ShadowVolumeScratch::default();
        let mut stencil_out = Vec::new();
        let mut drop_out = Vec::new();

        let (res, _) = append_character_caster_with_parent(
            &kg,
            &bone_mats,
            0x805, // Steel pipe (`wp_pipe`)
            0,
            wp_pos,
            0.0,
            Vec3::NEG_Y,
            Some(parent_jms),
            &base_frame_params(9, 0x01),
            &mut shadow_off,
            &mut scratch,
            &mut stencil_out,
            &mut drop_out,
        );

        assert_eq!(res.effective_shadow_type, shadow_type);
        assert_eq!(res.effective_light_pos_mm, inherited_light);
        assert_eq!(
            !stencil_out.is_empty(),
            expect_stencil,
            "weapon self-parallel stencil mismatch for shadow_type={shadow_type}"
        );
    }
}

#[test]
fn build_weapon_world_bone_matrices_recovers_world_from_skin_and_initial() {
    let world = Mat4::from_translation(Vec3::new(123.0, -456.0, 789.0));
    let init = Mat4::from_translation(Vec3::new(10.0, 20.0, 30.0));
    let inv_init = init.inverse();
    let skin_row = (world * inv_init).transpose().to_cols_array_2d();
    let init_row = init.transpose().to_cols_array_2d();

    let mut out = Vec::new();
    build_weapon_world_bone_matrices_col_major(&[skin_row], &[init_row], &mut out);
    assert_eq!(out.len(), 1);
    let recovered = Mat4::from_cols_array_2d(&out[0]);
    assert!((recovered.w_axis - world.w_axis).length() < 1e-3);
}
