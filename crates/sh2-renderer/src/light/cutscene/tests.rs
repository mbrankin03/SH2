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
        },
    );

    assert_eq!(
        u.position[3], 1.0,
        "dark room with .dds spot uses Spot1Parallel2"
    );
    assert!(u.color_outer[3] > 0.0, "spot outer cosine must be positive");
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
    };

    // 1. With James's chest-bone flashlight active and gun_light = 0.75 (`sh2gfw_Set_JmsGunLight`):
    let u = build_cutscene_light_uniforms_with_extras(&mut pool, &input, Some(&jms_fl), 0.75);
    assert_eq!(
        u.position[3], 1.0,
        "dark room cutscene without .dds spot must activate Spot1Parallel2 with James's flashlight"
    );
    assert!((u.position[0] - jms_fl.position.x).abs() < 1e-3);
    assert!((u.color_outer[0] - 1.1).abs() < 1e-4);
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
