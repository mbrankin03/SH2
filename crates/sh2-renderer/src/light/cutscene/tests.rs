use super::*;

#[test]
fn first_toilet_er01_with_zero_dds_lights_preserves_room_draw_env_lights() {
    let er01_env =
        sh2_core::lighting::lookup_draw_env("er", 1).expect("ER_DRAW_ENV_DATA room 1 must exist");
    let mut pool = CharacterLightPool::new();
    let u = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(er01_env),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.1,
            is_dark_room: false,
            cam_eye: Vec3::new(-19650.0, -1100.0, 18750.0),
            actor_pos: Vec3::new(-19500.0, -900.0, 18700.0),
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );

    assert!(
        (u.color_outer[0] - 0.5 * CHARACTER_POOL_LINEAR_SCALE).abs() < 1e-4,
        "er01 primary directional light must be preserved in first_toilet: {:?}",
        u.color_outer
    );
    assert_eq!(u.direction_inner[3], -1.0);
    assert_eq!(u.color_outer[3], -1.0);
    assert!(
        u.point_colors[0][3] > u.point_positions[0][3],
        "er01 overhead point light must be active in first_toilet"
    );
    assert!((u.point_positions[0][0] - (-19250.0)).abs() < 1e-2);
    assert!(
        (u.point_colors[0][1] - 2.0 * CHARACTER_POOL_LINEAR_SCALE).abs() < 1e-4,
        "er01 point light green channel must match gameplay scale"
    );
    assert!(
        u.reflection_color[3] > 0.0,
        "daytime reflection highlight must be active in er01 cutscene"
    );
}

#[test]
fn dds_directional_light_overrides_parallel_slot_1_while_keeping_room_slot_0() {
    let er01_env =
        sh2_core::lighting::lookup_draw_env("er", 1).expect("ER_DRAW_ENV_DATA room 1 must exist");
    let demo_dir = DemoLightState {
        kind: DemoLightKind::Directional,
        visible: true,
        position: [0.0, -1000.0, 0.0],
        color: [1.0, 0.8, 0.6],
        ..Default::default()
    };
    let mut pool = CharacterLightPool::new();
    let u = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(er01_env),
            demo_lights: &[demo_dir],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.1,
            is_dark_room: false,
            cam_eye: Vec3::new(-19650.0, -1100.0, 18750.0),
            actor_pos: Vec3::new(-19500.0, -900.0, 18700.0),
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );

    assert!((u.color_outer[0] - 0.5 * CHARACTER_POOL_LINEAR_SCALE).abs() < 1e-4);
    assert!(u.parallel_dirs[1][3] > 0.5);
    assert!((u.parallel_colors[1][0] - 1.0 * CHARACTER_POOL_LINEAR_SCALE).abs() < 1e-4);
    assert!((u.parallel_colors[1][1] - 0.8 * CHARACTER_POOL_LINEAR_SCALE).abs() < 1e-4);
}

#[test]
fn dds_point_and_spot_lights_apply_in_dark_room_cutscene() {
    let demo_spot = DemoLightState {
        kind: DemoLightKind::Spot,
        visible: true,
        position: [0.0, -1500.0, 1000.0],
        interest: [0.0, -1000.0, 0.0],
        color: [1.2, 1.0, 0.8],
        decay: [500.0, 6000.0],
        cone: [0.4, 0.7],
    };
    let demo_pt = DemoLightState {
        kind: DemoLightKind::Point,
        visible: true,
        position: [500.0, -1200.0, 0.0],
        color: [0.9, 0.9, 1.0],
        decay: [300.0, 4000.0],
        ..Default::default()
    };
    let mut pool = CharacterLightPool::new();
    let u = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: None,
            demo_lights: &[demo_pt, demo_spot],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 0.4,
            is_dark_room: true,
            cam_eye: Vec3::new(0.0, -1500.0, 2000.0),
            actor_pos: Vec3::new(0.0, -900.0, 0.0),
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
    );

    assert_eq!(
        u.position[3], 1.0,
        "dark room with .dds spot uses Spot1Parallel2"
    );
    // `build_cutscene_light_uniforms` defaults to `Ps2Authentic`: raw `SLUS_202.28` `cos(cone[0])`
    // (`0x0017d750` -> `0x0017ddd0:624`, `SH2-441`).
    assert!((u.direction_inner[3] - 1.0).abs() < 1e-6, "inner_cos = 1.0");
    assert!(
        (u.color_outer[3] - demo_spot.cone[0].cos()).abs() < 1e-6,
        "Ps2Authentic raw outer_cos mismatch: got {}, expected {}",
        u.color_outer[3],
        demo_spot.cone[0].cos()
    );
    // `EnhancedEdition` uses `sh2pc.exe` `FUN_0047a420` -> `FUN_005b3b00` (`retail_pc_spot_cone_cos`).
    let u_ee = build_cutscene_light_uniforms_with_profile(
        &mut pool,
        &CutsceneLightInput {
            draw_env: None,
            demo_lights: &[demo_spot, demo_pt],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.0,
            is_dark_room: true,
            cam_eye: Vec3::new(0.0, -1500.0, 2000.0),
            actor_pos: Vec3::new(0.0, -900.0, 0.0),
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
        None,
        0.0,
        sh2_core::config::LightingProfile::EnhancedEdition,
    );
    let (_, expected_outer_ee) = super::super::retail_pc_spot_cone_cos(demo_spot.cone[0].cos());
    assert!(
        (u_ee.color_outer[3] - expected_outer_ee).abs() < 1e-6,
        "EnhancedEdition outer_cos mismatch: got {}, expected {}",
        u_ee.color_outer[3],
        expected_outer_ee
    );
    assert_eq!(
        u.map_vertex_ambient_c22[3], 0.0,
        ".dds spot must use 0.25 BG primary scale"
    );
    assert!((u.color_outer[0] - 1.2 * CHARACTER_POOL_LINEAR_SCALE).abs() < 1e-4);
    assert!(
        u.point_colors[0][3] > u.point_positions[0][3],
        ".dds point light must populate extra_points[0]"
    );
    assert!((u.point_colors[0][2] - 1.0 * CHARACTER_POOL_LINEAR_SCALE).abs() < 1e-4);
}

#[test]
fn flashlight_suppression_blocks_demo_spot_while_preserving_draw_env_and_dds_lights() {
    let bw01_env = sh2_core::lighting::lookup_draw_env("bw", 1)
        .expect("BW_DRAW_ENV_DATA room 1 (`0x00363820`) must exist");
    let demo_spot = DemoLightState {
        kind: DemoLightKind::Spot,
        visible: true,
        position: [0.0, -1500.0, 1000.0],
        interest: [0.0, -1000.0, 0.0],
        color: [1.2, 1.0, 0.8],
        decay: [500.0, 6000.0],
        cone: [0.4, 0.7],
    };
    let demo_pt = DemoLightState {
        kind: DemoLightKind::Point,
        visible: true,
        position: [500.0, -1200.0, 0.0],
        color: [0.9, 0.9, 1.0],
        decay: [300.0, 4000.0],
        ..Default::default()
    };
    let mut pool = CharacterLightPool::new();
    let u = build_cutscene_light_uniforms(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(bw01_env),
            demo_lights: &[demo_pt, demo_spot],
            ambient_tint: [1.0, 1.0, 1.0, sh2_core::CLOSET_DARKENED_AMBIENT_SCALE],
            base_amb_scale: 1.0,
            is_dark_room: true,
            cam_eye: Vec3::ZERO,
            actor_pos: Vec3::ZERO,
            flashlight_suppressed: true,
            dark_trim: 0.0,
        },
    );
    assert_eq!(u.position[3], 0.0);
    assert!((u.ambient_tint[3] - sh2_core::CLOSET_DARKENED_AMBIENT_SCALE).abs() < 1e-6);
    assert!(
        u.map_ambient_c19[0] > 0.0 || u.map_ambient_c19[1] > 0.0 || u.map_ambient_c19[2] > 0.0,
        "set_draw_env_constants must still populate map_ambient_c19 when flashlight_suppressed=true"
    );
    assert!(
        u.point_colors[0][3] > u.point_positions[0][3],
        ".dds point light must remain active when flashlight_suppressed=true"
    );
}

#[test]
fn sh2_355_dark_room_cutscene_uses_james_chest_flashlight_when_no_dds_spot_and_applies_gun_light() {
    let ap18_env = sh2_core::lighting::lookup_draw_env("ap", 18)
        .expect("AP_DRAW_ENV_DATA room 18 (`ap18`) must exist");
    let jms_fl = CutsceneJamesFlashlight {
        position: Vec3::new(-21_350.0, -1_250.0, -101_400.0),
        direction: Vec3::new(0.0, 0.0, 1.0),
        color_rgb: [1.1, 1.05, 0.95],
        inner_cos: sh2_core::lighting::PS2_FLASHLIGHT_INNER_COS,
        outer_cos: ap18_env.flashlight_outer_rad.cos(),
        near_mm: crate::light::PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
        far_mm: crate::light::PS2_DEFAULT_FLASHLIGHT_FAR_MM,
    };
    let mut pool = CharacterLightPool::new();
    let input = CutsceneLightInput {
        draw_env: Some(ap18_env),
        demo_lights: &[], // `sankaku.dds` has `spot_light_count == 0`
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        base_amb_scale: 1.0,
        is_dark_room: true,
        cam_eye: Vec3::new(-21_350.0, -1_250.0, -101_500.0),
        actor_pos: Vec3::new(-21_350.0, 0.0, -101_400.0),
        flashlight_suppressed: false,
        dark_trim: 0.0,
    };

    // 1. With James's chest-bone flashlight active and gun_light = 0.75 (`sh2gfw_Set_JmsGunLight`):
    let u = build_cutscene_light_uniforms_with_extras(&mut pool, &input, Some(&jms_fl), 0.75);
    assert_eq!(
        u.position[3], 1.0,
        "dark room cutscene without .dds spot must activate Spot1Parallel2 with James's flashlight"
    );
    assert!((u.position[0] - jms_fl.position.x).abs() < 1e-3);
    assert!((u.color_outer[0] - 1.1).abs() < 1e-4);
    assert_eq!(
        u.map_vertex_ambient_c22[3], 1.0,
        "James pocket flashlight is pre-scaled 2x"
    );
    assert!(
        (u.gun_and_dark_trim[0] - 0.75 * crate::light::GUN_LIGHT_NORMALIZED_AMBIENT_MULTIPLIER)
            .abs()
            < 1e-5,
        "gun_light must propagate into cutscene SpotlightUniforms"
    );

    // 2. When `flashlight_suppressed == true` (`ClosetCutscene.cpp:164` cam_x == -22256.61133):
    let suppressed_input = CutsceneLightInput {
        flashlight_suppressed: true,
        ..input
    };
    let u_sup =
        build_cutscene_light_uniforms_with_extras(&mut pool, &suppressed_input, Some(&jms_fl), 0.0);
    assert_eq!(
        u_sup.position[3], 0.0,
        "suppressed flashlight must fall back to Parallel3"
    );
}

#[test]
fn sh2_407_ap84_para_num_suppresses_dir2_and_ru73_fake_point_and_c19_c22_wire_cleanly() {
    // 1. `ap84` (`AP_DrawEnvData[10]`): `para_num == 1` (`+0x04`) suppresses `dir[2]` (`[1.4; 3]`).
    let ap84 = sh2_core::lighting::lookup_draw_env("AP", 84).expect("AP[10] ap84");
    assert_eq!(ap84.para_num, 1);
    let mut pool = CharacterLightPool::new();
    let u_ap84 = build_cutscene_light_uniforms_with_profile(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(ap84),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: Vec3::new(60_750.0, -557.0, -98_771.0),
            actor_pos: Vec3::new(60_448.0, -31.0, -99_636.0),
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
        None,
        0.0,
        sh2_core::config::LightingProfile::EnhancedEdition,
    );
    assert_eq!(
        u_ap84.parallel_dirs[2][3], 0.0,
        "ap84 para_num == 1 must disable parallel slot 2"
    );
    assert_eq!(u_ap84.parallel_colors[2], [0.0; 4]);

    // 2. `ru73` (`RU[15]`) `stage_end_recovery` `PreDraw` `c19..c22` + `+0x06` fake point light.
    let mut ru73 = *sh2_core::lighting::lookup_draw_env("RU", 73).expect("RU[15] ru73");
    let mut hook_state = sh2_core::lighting::stage_draw_hooks::StageDrawHookState::default();
    let predraw = sh2_core::lighting::stage_draw_hooks::evaluate_stage_predraw_hooks(
        &mut hook_state,
        &sh2_core::lighting::stage_draw_hooks::StagePreDrawInput {
            packed_map_id: sh2_core::lighting::stage_draw_hooks::MAP_ID_RU73,
            cam_pos_mm: [61_275.0, -16_813.0, 56_321.0],
            ..Default::default()
        },
    );
    predraw.apply_to_draw_env(&mut ru73);
    // Place actor inside `RU[15]` fake point light range (`(60000, 600, 60000)`, `4000..8000` mm).
    let u_ru73 = build_cutscene_light_uniforms_with_profile(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(&ru73),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.0,
            is_dark_room: false,
            cam_eye: Vec3::new(60_000.0, -2_000.0, 58_000.0),
            actor_pos: Vec3::new(60_000.0, -1_400.0, 60_000.0),
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
        None,
        0.0,
        sh2_core::config::LightingProfile::EnhancedEdition,
    );
    assert!((u_ru73.map_ambient_c19[0] - 0.55 * 4.0 * 0.125).abs() < 1e-5);
    assert!((u_ru73.map_base_color_c20[0] - 22.4 * 0.0625).abs() < 1e-5);
    assert!((u_ru73.map_base_ambient_c21[0] - 0.8 * 0.0625).abs() < 1e-5);
    assert!((u_ru73.map_vertex_ambient_c22[0] - f32::from_bits(0x3eb6_db6e) * 0.25).abs() < 1e-5);
    // `sh2gfw_LightSet_ForBG` (`0x0017daf0:493-495`): BG `.map` `SpotlightUniforms::parallel_colors`
    // must NOT contain character-only `fake_point_lights` (`[0.4, 0.42, 0.46]` on `RU[15]`).
    assert!(
        (u_ru73.parallel_colors[1][0] - 0.4).abs() > 1e-2
            && (u_ru73.parallel_colors[1][2] - 0.46).abs() > 1e-2,
        "ru73 BG SpotlightUniforms must not leak character-only fake_point_lights: {:?}",
        u_ru73.parallel_colors[1]
    );

    // 3. `ps189` (`PS[16]`, Eddie freezer 1): `fpt[0]` `[0.8, 2.0, 1.6]` (`100_000..150_000`)
    //    must stay character-only and NEVER leak into BG `.map` `SpotlightUniforms::parallel_colors`.
    let ps189 = sh2_core::lighting::lookup_draw_env("PS", 189).expect("PS[16] ps189");
    assert_eq!(ps189.fake_point_light_count, 1);
    let u_ps189 = build_cutscene_light_uniforms_with_profile(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(ps189),
            demo_lights: &[],
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.0,
            is_dark_room: true,
            cam_eye: Vec3::new(0.0, -1_200.0, 0.0),
            actor_pos: Vec3::ZERO,
            flashlight_suppressed: false,
            dark_trim: 0.0,
        },
        None,
        0.0,
        sh2_core::config::LightingProfile::Ps2Authentic,
    );
    for (slot, color) in u_ps189.parallel_colors.iter().enumerate() {
        assert!(
            color[1] < 1.9,
            "ps189 BG SpotlightUniforms slot {slot} must not leak PS[16] fake_point [0.8, 2.0, 1.6]: {color:?}"
        );
    }
}

#[test]
fn sh2_412_ru25_red_taiketsu_dds_cone_scale_and_dark_trim_0_75_match_sh2pc() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let dds_path = resolver.data_dir.join("demo/red_taiketsu/red_taiketsu.dds");
    if !dds_path.exists() {
        eprintln!("[SH2-412] Skipping red_taiketsu.dds test: retail asset absent");
        return;
    }
    let bytes = std::fs::read(&dds_path).expect("read red_taiketsu.dds");
    let dds = sh2_assets::formats::demo::parse_demo_dds(&bytes).expect("parse red_taiketsu.dds");
    let mut eval = sh2_assets::formats::demo::DemoDdsEvaluator::new(dds);
    let (kf, _) = eval.sample_at(60.0, 0.0, 0.0);
    let spot = kf
        .lights
        .iter()
        .find(|l| l.kind == sh2_assets::formats::demo::DemoLightKind::Spot && l.visible)
        .expect("red_taiketsu.dds must have a visible Spot light at frame 60");

    let ru25 = sh2_core::lighting::lookup_draw_env("RU", 25).expect("RU[?] ru25 DrawEnvData");
    assert!((ru25.ambient[0] - 0.25).abs() < 1e-5);
    let mut pool = CharacterLightPool::new();
    let u = build_cutscene_light_uniforms_with_profile(
        &mut pool,
        &CutsceneLightInput {
            draw_env: Some(ru25),
            demo_lights: &kf.lights,
            ambient_tint: [1.0, 1.0, 1.0, 1.0],
            base_amb_scale: 1.0,
            is_dark_room: true,
            cam_eye: Vec3::new(-19_002.338, -622.19073, 23_180.207),
            actor_pos: Vec3::new(-20_000.0, -25.0, 25_200.0),
            flashlight_suppressed: false,
            dark_trim: 0.75,
        },
        None,
        0.0,
        sh2_core::config::LightingProfile::EnhancedEdition,
    );

    let expected_outer = ((std::f32::consts::FRAC_PI_2 - spot.cone[0].cos()).max(0.0) * 0.5).cos();
    assert!((u.direction_inner[3] - 1.0).abs() < 1e-6);
    assert!(
        (u.color_outer[3] - expected_outer).abs() < 1e-6,
        "red_taiketsu.dds frame 60 outer_cos={} != expected {expected_outer} (cone={:?})",
        u.color_outer[3],
        spot.cone
    );
    // `.dds` spot is NOT pre-scaled 2x -> `geometry.wgsl` applies `0.25` (`oD0 = 0.5x`).
    assert_eq!(u.map_vertex_ambient_c22[3], 0.0);
    // `FUN_0047a090` (`0x0047a090`) with `ambient = 0.25`, `dark_trim = 0.75`:
    // `c19 = (0.25 * 4.0 + 2.0 * 0.75 * 0.25) * 0.125 = 0.171875`.
    assert!(
        (u.map_ambient_c19[0] - 0.171_875).abs() < 1e-6,
        "ru25 c19 = {} != 0.171875",
        u.map_ambient_c19[0]
    );
    assert!((u.gun_and_dark_trim[1] - 0.75).abs() < 1e-6);
}
