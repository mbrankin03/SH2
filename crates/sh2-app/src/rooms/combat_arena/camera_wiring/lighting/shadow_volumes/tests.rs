use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::{
    parse_kg1, parse_kg2, KgBoundingSphere, KgFile, KgPart, KgStrip, KgStripGeometry,
};
use sh2_renderer::shadow::{build_bg_kg2_shadow_volumes, BgShadowBuildInput, DEFAULT_DROP_ENV};

use super::casters::{
    append_character_caster, build_world_bone_matrices_col_major, is_secondary_caster_allowed,
    CasterFrameParams,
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
    let params_hp96 = CasterFrameParams {
        stage_id: 10,
        room_id: 0x96,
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
        view_pos_mm: Vec3::new(0.0, -1500.0, -218_000.0),
        light_pos_mm: Vec3::new(500.0, -2000.0, -219_000.0),
        spot_light_dir: Vec3::Z,
        drop_light_dir: Vec3::Y,
        drop_env: DEFAULT_DROP_ENV,
    };
    let (drop_enabled, bg_env, _) = evaluate_runtime_shadow_pass(
        &mut shadow_pass,
        Some(&kg),
        0x100,
        pos,
        0.0,
        0.0,
        Vec3::NEG_Y,
        false,
        &params_hp96,
    );
    assert!(drop_enabled);
    assert_eq!(bg_env.flag, 999);
    assert!(shadow_pass.shadow_off.is_map_obj_off(0x96, 8));
    assert!(!shadow_pass.stencil_verts_scratch.is_empty());
    assert!(!shadow_pass.drop_verts_scratch.is_empty());

    // Cutscene demo 0x0d (`sh2shd_demo_shadow_off` `0x0027fd60`): suppresses all parts of James `0x103`
    let params_demo_d = CasterFrameParams {
        stage_id: 9,
        room_id: 0x01,
        demo_id: 0x0d,
        demo_frame: 100.0,
        ..params_hp96
    };
    let _ = evaluate_runtime_shadow_pass(
        &mut shadow_pass,
        Some(&kg),
        0x103,
        pos,
        0.0,
        0.0,
        Vec3::NEG_Y,
        false,
        &params_demo_d,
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
    let params_early = CasterFrameParams {
        stage_id: 9,
        room_id: 0x2a,
        demo_id: 0,
        demo_frame: 0.0,
        angela_z_mm: 0.0,
        event_progress: 4,
        is_dark_room: true,
        use_stencil_shadow: true,
        draw_env: None,
        jms_spot_on: false,
        has_active_spotlight_cone: false,
        bg_spot_active: false,
        view_pos_mm: Vec3::new(0.0, -1500.0, 2000.0),
        light_pos_mm: Vec3::new(0.0, -2000.0, 500.0),
        spot_light_dir: Vec3::Z,
        drop_light_dir: Vec3::Y,
        drop_env: DEFAULT_DROP_ENV,
    };
    let (_, bg_early, _) = evaluate_runtime_shadow_pass(
        &mut shadow_pass,
        Some(&kg),
        0x100,
        pos,
        0.0,
        0.0,
        Vec3::NEG_Y,
        false,
        &params_early,
    );
    assert_eq!(bg_early.flag, 0x29a);
    assert!(
        shadow_pass
            .last_character_result
            .as_ref()
            .is_some_and(|r| r.all_parts_suppressed),
        "Stage 9 Room 0x2a with event_progress=4 and flashlight off must suppress James shadow"
    );

    // - `event_progress == 5` -> gate lifts (`bg_env.flag != 0x29a`, James casts shadow from
    //   `map_shadow_light_override(9, 0x2a, false)` mannequin flashlight!)
    let params_after = CasterFrameParams {
        event_progress: 5,
        ..params_early
    };
    let (_, bg_after, _) = evaluate_runtime_shadow_pass(
        &mut shadow_pass,
        Some(&kg),
        0x100,
        pos,
        0.0,
        0.0,
        Vec3::NEG_Y,
        false,
        &params_after,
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
            jms_x_mm: 0.0,
            jms_z_mm: 0.0,
            jms_yaw: 0.0,
            view_pos_mm: light_pos + Vec3::new(0.0, 0.0, 800.0),
            light_pos_mm: light_pos,
            light_dir: Vec3::new(0.0, 0.0, -1.0),
            spot_outer_cos: 0.707,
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
        is_dark_room: true,
        use_stencil_shadow: true,
        draw_env: None,
        jms_spot_on: true,
        has_active_spotlight_cone: true,
        bg_spot_active: false,
        view_pos_mm: Vec3::new(0.0, -1500.0, 2000.0),
        light_pos_mm: Vec3::new(300.0, -1800.0, 1200.0),
        spot_light_dir: Vec3::Z,
        drop_light_dir: Vec3::new(-0.1, 1.0, -0.1).normalize(),
        drop_env: DEFAULT_DROP_ENV,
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
        Vec3::NEG_Y,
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
        Vec3::NEG_Y,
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

#[test]
fn sh2_406_ps193_drop_only_hp37_flashlight_off_and_ru73_mry_yarinaoshi_a_wiring() {
    let kg = synthetic_james_kg1();
    let pose = identity_pose_64();
    let mut sp = RuntimeShadowPassState::default();

    // 1. `ps193` (`PS[17]`, `+0x09 = 1`, `+0x0E = 0`): `sh2gfw_use_stencil_shadow` MUST be `false`
    //    (drop shadow only, never `.kg2` / stencil volumes), and drop shadow still emits cleanly.
    let ps193_env = *sh2_core::lighting::lookup_draw_env("PS", 193).expect("ps193 DrawEnvData");
    assert_eq!(ps193_env.shadow_darkness, 1);
    assert_eq!(ps193_env.shadow_dense, 0);
    assert!(!sh2gfw_use_stencil_shadow(true, ps193_env.shadow_dense));

    let ps_pos = Vec3::new(-18_000.0, 0.0, 20_000.0);
    build_world_bone_matrices_col_major(ps_pos, 0.0, &pose, &mut sp.bone_matrices_scratch);
    let ps_params = CasterFrameParams {
        stage_id: 0xb,
        room_id: 0xc1,
        demo_id: 0,
        demo_frame: 0.0,
        angela_z_mm: 0.0,
        event_progress: 0,
        is_dark_room: true,
        use_stencil_shadow: sh2gfw_use_stencil_shadow(true, ps193_env.shadow_dense),
        draw_env: Some(ps193_env),
        jms_spot_on: false,
        has_active_spotlight_cone: false,
        bg_spot_active: false,
        view_pos_mm: ps_pos + Vec3::new(0.0, -1500.0, 1500.0),
        light_pos_mm: ps_pos + Vec3::new(0.0, -1200.0, 0.0),
        spot_light_dir: Vec3::Z,
        drop_light_dir: sh2shd_drop_shadow_light_dir(0),
        drop_env: DEFAULT_DROP_ENV,
    };
    let (drop_enabled, _, _) = evaluate_runtime_shadow_pass(
        &mut sp,
        Some(&kg),
        0x100,
        ps_pos,
        0.0,
        0.0,
        Vec3::NEG_Y,
        false,
        &ps_params,
    );
    assert!(drop_enabled);
    assert!(
        sp.stencil_verts_scratch.is_empty(),
        "ps193 must emit 0 stencil verts"
    );
    assert!(
        !sp.drop_verts_scratch.is_empty(),
        "ps193 must emit drop shadow verts"
    );

    // 2. `hp37` (dark room, `shadow_dense = -1`, flashlight OFF, 0 room point lights):
    //    James's `.kg1` MUST resolve to `type = 9` and emit ZERO stencil vertices.
    let hp37_env = *sh2_core::lighting::lookup_draw_env("HP", 37).expect("hp37 DrawEnvData");
    assert!(sh2gfw_use_stencil_shadow(true, hp37_env.shadow_dense));
    let hp_params = CasterFrameParams {
        stage_id: 10,
        room_id: 37,
        use_stencil_shadow: true,
        draw_env: Some(hp37_env),
        ..ps_params
    };
    let _ = evaluate_runtime_shadow_pass(
        &mut sp,
        Some(&kg),
        0x100,
        ps_pos,
        0.0,
        0.0,
        Vec3::NEG_Y,
        false,
        &hp_params,
    );
    assert!(
        sp.stencil_verts_scratch.is_empty(),
        "hp37 with flashlight OFF and no room shadow light must emit 0 stencil verts"
    );

    // 3. `ru73` `mry_yarinaoshi_a` (`demo_no = 88 = 0x58`): Mary suspended at `Y = -16800`
    //    must project her drop shadow onto `ground_y - 10.0 = -15995.0 - 10.0 = -16005.0`
    //    (PS2 `DROP_SHADOW_FLOOR_BIAS_MM` `0x001a4eb0`), NOT floating around her waist!
    let mary_pos = Vec3::new(0.0, -16_800.0, 0.0);
    build_world_bone_matrices_col_major(mary_pos, 0.0, &pose, &mut sp.bone_matrices_scratch);
    sp.drop_verts_scratch.clear();
    sp.stencil_verts_scratch.clear();
    let ru73_params = CasterFrameParams {
        stage_id: 0xd,
        room_id: 73,
        demo_id: 0x58,
        demo_frame: 120.0,
        angela_z_mm: 0.0,
        event_progress: 0,
        is_dark_room: false,
        use_stencil_shadow: false,
        draw_env: None,
        jms_spot_on: false,
        has_active_spotlight_cone: false,
        bg_spot_active: false,
        view_pos_mm: Vec3::new(0.0, -17_000.0, 2000.0),
        light_pos_mm: Vec3::ZERO,
        spot_light_dir: Vec3::Z,
        drop_light_dir: sh2shd_drop_shadow_light_dir(0x58),
        drop_env: DEFAULT_DROP_ENV,
    };
    let _ = append_character_caster(
        &kg,
        &sp.bone_matrices_scratch,
        0x109,
        0,
        mary_pos,
        -16_800.0, // bad waist-height floor sample that caused the halo before SH2-406
        Vec3::NEG_Y,
        &ru73_params,
        &mut sp.shadow_off,
        &mut sp.scratch,
        &mut sp.stencil_verts_scratch,
        &mut sp.drop_verts_scratch,
    );
    assert!(!sp.drop_verts_scratch.is_empty());
    for v in &sp.drop_verts_scratch {
        assert!(
            (v.position[1] - (-16_005.0)).abs() < 1e-3,
            "mry_yarinaoshi_a drop shadow must project to -16005.0 mm (PS2 10mm bias), got {}",
            v.position[1]
        );
    }
}

#[test]
fn gameplay_secondary_caster_allowlist_obeys_fun_005a7ac0() {
    let base = CasterFrameParams {
        stage_id: 0xb,
        room_id: 0xbd,
        demo_id: 0,
        demo_frame: 0.0,
        angela_z_mm: 0.0,
        event_progress: 0,
        is_dark_room: true,
        use_stencil_shadow: false,
        draw_env: None,
        jms_spot_on: false,
        has_active_spotlight_cone: false,
        bg_spot_active: false,
        view_pos_mm: Vec3::ZERO,
        light_pos_mm: Vec3::ZERO,
        spot_light_dir: Vec3::Z,
        drop_light_dir: sh2shd_drop_shadow_light_dir(0),
        drop_env: DEFAULT_DROP_ENV,
    };
    // Drop-shadow gameplay Meat Locker `(0xb, 0xbd)` and `(0xb, 0xc1)`:
    // allow only `0x101`, `0x205`, and `0x800..=0x80a` (`FUN_005a7ac0:2365-2392`).
    for room_id in [0xbd, 0xc1] {
        let p = CasterFrameParams { room_id, ..base };
        assert!(is_secondary_caster_allowed(&p, 0x0101));
        assert!(is_secondary_caster_allowed(&p, 0x0205));
        assert!(is_secondary_caster_allowed(&p, 0x0802));
        assert!(!is_secondary_caster_allowed(&p, 0x0105)); // companion Maria
        assert!(!is_secondary_caster_allowed(&p, 0x0200)); // Lying Figure
        assert!(!is_secondary_caster_allowed(&p, 0x042a)); // i_colt
        assert!(!is_secondary_caster_allowed(&p, 0x0429)); // b_d06
    }
    // Stencil mode bypasses the drop-shadow-only allowlist.
    let stencil = CasterFrameParams {
        use_stencil_shadow: true,
        ..base
    };
    assert!(is_secondary_caster_allowed(&stencil, 0x0105));
    assert!(is_secondary_caster_allowed(&stencil, 0x0200));
    assert!(is_secondary_caster_allowed(&stencil, 0x042a));
    // Other gameplay rooms allow secondary casters in drop mode.
    let other_room = CasterFrameParams {
        stage_id: 9,
        room_id: 0x54,
        ..base
    };
    assert!(is_secondary_caster_allowed(&other_room, 0x0107));
    assert!(is_secondary_caster_allowed(&other_room, 0x0105));
}
