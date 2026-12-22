use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::{
    parse_kg1, parse_kg2, KgBoundingSphere, KgFile, KgPart, KgStrip, KgStripGeometry,
};
use sh2_renderer::shadow::{build_bg_kg2_shadow_volumes, BgShadowBuildInput};

use super::casters::{
    append_character_caster, build_world_bone_matrices_col_major, CasterFrameParams,
};
use super::kg2_cache::{resolve_kg2_rel_path, Kg2RoomCache};
use super::*;

fn synthetic_james_kg1() -> KgFile {
    let quad = |part_id: u16| KgPart {
        bone_or_object_id: part_id,
        bounding_sphere: KgBoundingSphere::default(),
        world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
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
    };
    KgFile {
        header_flags: 0,
        header_type: 0,
        parts: vec![quad(0x00), quad(0x28)],
    }
}

fn identity_pose_64() -> Vec<[[f32; 4]; 4]> {
    vec![
        [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        64
    ]
}

#[test]
fn runtime_shadow_pass_applies_bg_env_and_shadow_off_rules() {
    let mut shadow_pass = RuntimeShadowPassState::default();
    let kg = synthetic_james_kg1();
    let pos = Vec3::new(0.0, 0.0, -220_000.0);
    let identity_pose = identity_pose_64();
    build_world_bone_matrices_col_major(
        pos,
        0.0,
        &identity_pose,
        &mut shadow_pass.bone_matrices_scratch,
    );

    // Stage 10 (Hospital), Room 0x96 with jms_z > -222_800.0:
    // - `sh2shd_get_shadow_env_bg` sets `flag = 999`
    // - `sh2shd_shadow_off` suppresses static object 8 in room 0x96
    let (drop_enabled, bg_env) = evaluate_runtime_shadow_pass(
        &mut shadow_pass,
        Some(&kg),
        0x100,
        10,
        0x96,
        0,
        0.0,
        0.0,
        0,
        true,
        true,
        pos,
        0.0,
        Vec3::new(0.0, -1500.0, -218_000.0),
        Vec3::new(500.0, -2000.0, -219_000.0),
        Vec3::Y,
    );
    assert!(drop_enabled);
    assert_eq!(bg_env.flag, 999);
    assert!(shadow_pass.shadow_off.is_map_obj_off(0x96, 8));
    assert!(!shadow_pass.stencil_verts_scratch.is_empty());
    assert!(!shadow_pass.drop_verts_scratch.is_empty());

    // Cutscene demo 0x0d (`sh2shd_demo_shadow_off` `0x0027fd60`): suppresses all parts of James `0x103`
    let _ = evaluate_runtime_shadow_pass(
        &mut shadow_pass,
        Some(&kg),
        0x103,
        9,
        0x01,
        0x0d,
        100.0,
        0.0,
        0,
        true,
        true,
        pos,
        0.0,
        Vec3::new(0.0, -1500.0, -218_000.0),
        Vec3::new(500.0, -2000.0, -219_000.0),
        Vec3::Y,
    );
    let res = shadow_pass
        .last_character_result
        .as_ref()
        .expect("character result");
    assert!(res.all_parts_suppressed);
    assert!(shadow_pass.stencil_verts_scratch.is_empty());
    assert!(shadow_pass.drop_verts_scratch.is_empty());
}

#[test]
fn sh2_397_event_progress_propagates_to_ap_room_2a_shadow_env_and_jms_gate() {
    let mut shadow_pass = RuntimeShadowPassState::default();
    let kg = synthetic_james_kg1();
    let pos = Vec3::ZERO;
    let identity_pose = identity_pose_64();
    build_world_bone_matrices_col_major(
        pos,
        0.0,
        &identity_pose,
        &mut shadow_pass.bone_matrices_scratch,
    );

    // Stage 9 (Apartments), Room 0x2a, flashlight OFF (`jms_spot_on = false`):
    // - `event_progress < 5` -> `bg_env.flag == 0x29a` and James `shadow_type = 9` (all suppressed)
    let (_, bg_early) = evaluate_runtime_shadow_pass(
        &mut shadow_pass,
        Some(&kg),
        0x100,
        9,
        0x2a,
        0,
        0.0,
        0.0,
        4,
        false,
        false,
        pos,
        0.0,
        Vec3::new(0.0, -1500.0, 2000.0),
        Vec3::new(0.0, -2000.0, 500.0),
        Vec3::Y,
    );
    assert_eq!(bg_early.flag, 0x29a);
    assert!(
        shadow_pass
            .last_character_result
            .as_ref()
            .is_some_and(|r| r.all_parts_suppressed),
        "Stage 9 Room 0x2a with event_progress=4 and flashlight off must suppress James shadow"
    );

    // - `event_progress == 5` -> gate lifts (`bg_env.flag != 0x29a`, James casts shadow)
    let (_, bg_after) = evaluate_runtime_shadow_pass(
        &mut shadow_pass,
        Some(&kg),
        0x100,
        9,
        0x2a,
        0,
        0.0,
        0.0,
        5,
        false,
        false,
        pos,
        0.0,
        Vec3::new(0.0, -1500.0, 2000.0),
        Vec3::new(0.0, -2000.0, 500.0),
        Vec3::Y,
    );
    assert_ne!(bg_after.flag, 0x29a);
    assert!(
        shadow_pass
            .last_character_result
            .as_ref()
            .is_some_and(|r| !r.all_parts_suppressed),
        "Stage 9 Room 0x2a with event_progress=5 must allow James shadow"
    );
}

#[test]
fn sh2_397_kg2_path_resolution_and_retail_ap06_rr01_extrusion() {
    assert_eq!(
        resolve_kg2_rel_path("ap06").as_deref(),
        Some("data/bg/ap/ap06.kg2")
    );
    assert_eq!(
        resolve_kg2_rel_path("CB54").as_deref(),
        Some("data/bg/cb/cb54.kg2")
    );
    assert_eq!(resolve_kg2_rel_path("x"), None);

    let root = sh2_assets::AssetPathResolver::resolve().game_root;
    let ap06_path = root.join("data/bg/ap/ap06.kg2");
    if !ap06_path.exists() {
        return;
    }
    let mut cache = Kg2RoomCache::with_roots(vec![root.clone()]);
    assert!(cache.has_root(&root));
    cache.ensure_loaded(&["ap06".to_string(), "rr01".to_string()]);
    let ap06 = cache.get("ap06").expect("retail ap06.kg2 loaded");
    let raw_bytes = std::fs::read(&ap06_path).expect("read ap06.kg2");
    let direct = parse_kg2(&raw_bytes).expect("parse ap06.kg2");
    assert_eq!(ap06.parts.len(), direct.parts.len());

    let mut scratch = ShadowVolumeScratch::default();
    let mut out = Vec::new();
    let shadow_off = ShadowOffWork::default();
    let first_part = &ap06.parts[0];
    let light_pos = Vec3::new(
        first_part.world_matrix[3][0] + 400.0,
        first_part.world_matrix[3][1] - 1500.0,
        first_part.world_matrix[3][2] + 400.0,
    );
    let res = build_bg_kg2_shadow_volumes(
        &BgShadowBuildInput {
            kg2_maps: &[ap06],
            stage_id: 9,
            room_id: 0x06,
            drama_demo_number: 0,
            demo_frame: 0.0,
            event_progress: 0,
            jms_spot_on: true,
            is_spotlight: true,
            jms_z_mm: 0.0,
            view_pos_mm: light_pos + Vec3::new(0.0, 0.0, 800.0),
            light_pos_mm: light_pos,
            light_dir: Vec3::new(0.0, 0.0, -1.0),
        },
        &shadow_off,
        &mut scratch,
        &mut out,
    );
    assert_eq!(res.maps_processed, 1);
    assert!(res.parts_extruded > 0);
    assert!(!out.is_empty());
}

#[test]
fn sh2_397_multi_caster_enemy_and_npc_kg1_append_vertices() {
    let root = sh2_assets::AssetPathResolver::resolve().game_root;
    let scu_path = root.join("data/chr/scu/scu.kg1");
    let agl_path = root.join("data/chr/agl/agl.kg1");
    if !scu_path.exists() || !agl_path.exists() {
        return;
    }
    let scu_kg1 = parse_kg1(&std::fs::read(scu_path).unwrap()).expect("parse scu.kg1");
    let agl_kg1 = parse_kg1(&std::fs::read(agl_path).unwrap()).expect("parse agl.kg1");

    let mut sp = RuntimeShadowPassState::default();
    let pose = identity_pose_64();
    let params = CasterFrameParams {
        stage_id: 9,
        room_id: 0x06,
        demo_id: 0,
        demo_frame: 0.0,
        angela_z_mm: 0.0,
        event_progress: 0,
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        view_pos_mm: Vec3::new(0.0, -1500.0, 2000.0),
        light_pos_mm: Vec3::new(300.0, -1800.0, 1200.0),
        drop_light_dir: Vec3::new(-0.1, 1.0, -0.1).normalize(),
    };

    build_world_bone_matrices_col_major(
        Vec3::new(500.0, 0.0, 0.0),
        0.0,
        &pose,
        &mut sp.bone_matrices_scratch,
    );
    let _ = append_character_caster(
        &scu_kg1,
        &sp.bone_matrices_scratch,
        0x0200,
        0,
        Vec3::new(500.0, 0.0, 0.0),
        0.0,
        &params,
        &mut sp.shadow_off,
        &mut sp.scratch,
        &mut sp.stencil_verts_scratch,
        &mut sp.drop_verts_scratch,
    );
    let after_scu_stencil = sp.stencil_verts_scratch.len();
    let after_scu_drop = sp.drop_verts_scratch.len();
    assert!(after_scu_stencil > 0, "scu.kg1 must emit stencil vertices");
    assert!(after_scu_drop > 0, "scu.kg1 must emit drop-shadow vertices");

    build_world_bone_matrices_col_major(
        Vec3::new(-500.0, 0.0, 0.0),
        0.0,
        &pose,
        &mut sp.bone_matrices_scratch,
    );
    let _ = append_character_caster(
        &agl_kg1,
        &sp.bone_matrices_scratch,
        0x0107,
        0,
        Vec3::new(-500.0, 0.0, 0.0),
        0.0,
        &params,
        &mut sp.shadow_off,
        &mut sp.scratch,
        &mut sp.stencil_verts_scratch,
        &mut sp.drop_verts_scratch,
    );
    assert!(
        sp.stencil_verts_scratch.len() > after_scu_stencil,
        "agl.kg1 must append additional stencil vertices"
    );
    assert!(
        sp.drop_verts_scratch.len() > after_scu_drop,
        "agl.kg1 must append additional drop-shadow vertices"
    );
}

#[test]
fn sh2ee_room312_and_attic_shadow_suppression_respects_vanilla_gate() {
    assert!(!should_suppress_sh2ee_room_shadow(
        "hp161", 0xA2, 0, 0.0, -1450.0, false
    ));
    assert!(!should_suppress_sh2ee_room_shadow(
        "ma08", 0xC7, 0, 0.0, -1450.0, false
    ));
    assert!(should_suppress_sh2ee_room_shadow(
        "hp161", 0xA2, 0, 0.0, 0.0, true
    ));
    assert!(should_suppress_sh2ee_room_shadow(
        "rr91", 0xA2, 0, 0.0, 0.0, true
    ));
    assert!(should_suppress_sh2ee_room_shadow(
        "ma08", 0xC7, 0, 0.0, -1450.0, true
    ));
    assert!(!should_suppress_sh2ee_room_shadow(
        "ma08", 0xC7, 0, 0.0, -1200.0, true
    ));
    assert!(!should_suppress_sh2ee_room_shadow(
        "er01", 0x01, 0, 0.0, -1450.0, true
    ));

    // `DisableShadowCutscene.cpp` (`SH2-285`): gated on `sh2ee_shadow_fixes_enabled && demo_id > 0`
    assert!(!should_suppress_sh2ee_room_shadow(
        "ca01", 0x03, 0x03, 0.0, 0.0, false
    ));
    assert!(should_suppress_sh2ee_room_shadow(
        "ca01", 0x03, 0x03, 0.0, 0.0, true
    ));
    assert!(should_suppress_sh2ee_room_shadow(
        "ap18",
        0x13,
        0x0E,
        -20_133.998,
        0.0,
        true
    ));
    assert!(!should_suppress_sh2ee_room_shadow(
        "ap18", 0x13, 0x0E, 0.0, 0.0, true
    ));
}
