//! Unit tests for `sh2-debug::retail_bridge::diff` (`SH2-403`).

use sh2_core::config::{AppConfig, EnhancedPreset, FogQuality, GameplayCameraMode};

use crate::retail_bridge::packet::{
    MirroredActor, MirroredAudio, MirroredCamera, MirroredEffect2Instance, MirroredFog,
    MirroredInput, MirroredSe2dChannel, MirroredSe3dChannel, MirroredSnapshot,
    RETAIL_MIRROR_SCHEMA_VERSION,
};

use super::{
    compare_frame, parse_golden_trace_jsonl, retail_input_to_gamepad_snapshot,
    run_headless_trace_diff, strict_vanilla_parity_config, validate_vanilla_parity_config,
    GoldenTraceFile, GoldenTraceHeader, PortEnemyState, PortFrameState, TraceDiffError,
    TraceDiffTolerances, TraceEnvironmentInfo, TraceSubsystem,
};

fn sample_snapshot(frame_idx: u64, pos_mm: [f32; 3], yaw_rad: f32) -> MirroredSnapshot {
    MirroredSnapshot {
        frame_idx,
        elapsed_ms: frame_idx * 16,
        stage_id: 2,
        room_id: 0x01,
        event_index: 3,
        chapter_id: 0,
        transition_state: 0,
        action_difficulty: 1,
        riddle_difficulty: 1,
        cutscene_id: 0,
        cutscene_pos: 0.0,
        cutscene_timer: 0.0,
        flashlight_on: false,
        inventory_status: 0,
        player_is_dying: 0,
        player_analog_x: 0,
        player: Some(MirroredActor {
            index: 0,
            status: 1,
            kind: 0x0100,
            pos_mm,
            yaw_rad,
            hp: 100.0,
            pending_damage: 0.0,
            anim_clip_id: 0,
            anim_frame_abs: 0.0,
            anim_frame_rel: 0.0,
        }),
        actors: vec![],
        camera: MirroredCamera {
            eye_mm: [0.0, -1700.0, -3000.0],
            target_mm: [0.0, -1700.0, 0.0],
            angles_xy_rad: [0.0, 0.0],
            fov: 448.0,
        },
        fog: MirroredFog {
            near: 800.0,
            far: 18000.0,
            active_rgb: 0,
            base_rgb: 0,
            speed: 1.0,
        },
        audio: MirroredAudio {
            bgm_id: 0,
            se_3d_active_count: 0,
            se_3d_channels: vec![],
            se_2d_channels: vec![],
        },
        input: Some(MirroredInput::default()),
        effect2: vec![],
    }
}

fn sample_header(sh2ee_loaded: bool) -> GoldenTraceHeader {
    GoldenTraceHeader {
        record_type: "header".to_string(),
        schema_version: RETAIL_MIRROR_SCHEMA_VERSION,
        game_version: "V10".to_string(),
        binary_md5: "37caa31bdb473d9019be2491bd8dc914".to_string(),
        sample_hz: 60,
        environment: TraceEnvironmentInfo {
            pid: Some(4242),
            exe_path: "sh2pc.exe".to_string(),
            sh2ee_loaded,
            sh2ee_flags: Default::default(),
        },
    }
}

#[test]
fn vanilla_parity_guard_accepts_ps2_authentic_and_rejects_modern_overrides() {
    let valid = strict_vanilla_parity_config();
    assert!(validate_vanilla_parity_config(&valid).is_ok());

    let mut enhanced = AppConfig::default();
    enhanced.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    let err = validate_vanilla_parity_config(&enhanced).expect_err("must reject NativeEnhanced");
    match err {
        TraceDiffError::VanillaParityViolation(v) => {
            assert!(v.len() >= 4, "expected multiple violations, got {v:?}");
        }
        other => panic!("unexpected error: {other:?}"),
    }

    let mut single_override = strict_vanilla_parity_config();
    single_override.game.enable_foot_ik = true;
    single_override.game.enable_sh2ee_world_fixes = true;
    single_override.controls.default_camera_mode = GameplayCameraMode::OverTheShoulder;
    single_override.controls.widescreen_rail_clearance =
        sh2_core::widescreen_rail::WidescreenClearanceMode::DynamicAspectScaled;
    single_override.controls.combat_input_mode =
        sh2_core::config::CombatInputMode::NativeZeroLatency;
    single_override.video.fog_quality = FogQuality::ModernVolumetric;
    single_override.debug.instant_room_transitions = true;
    let err = validate_vanilla_parity_config(&single_override).expect_err("must reject overrides");
    match err {
        TraceDiffError::VanillaParityViolation(v) => assert_eq!(v.len(), 7),
        other => panic!("unexpected error: {other:?}"),
    }
}

#[test]
fn parses_jsonl_golden_trace_and_rejects_invalid_schema() {
    let hdr = serde_json::to_string(&sample_header(false)).unwrap();
    let f0 = serde_json::json!({
        "record_type": "frame",
        "snapshot": sample_snapshot(0, [100.0, 0.0, 200.0], 0.25),
    });
    let text = format!("{hdr}\n{f0}\n");
    let parsed = parse_golden_trace_jsonl(&text).expect("valid trace");
    assert_eq!(parsed.header.sample_hz, 60);
    assert_eq!(parsed.frames.len(), 1);
    assert_eq!(parsed.frames[0].player.as_ref().unwrap().pos_mm[0], 100.0);

    let bad_ver = text.replace("\"schema_version\":1", "\"schema_version\":99");
    assert!(matches!(
        parse_golden_trace_jsonl(&bad_ver),
        Err(TraceDiffError::UnsupportedSchemaVersion(99))
    ));
}

#[test]
fn compare_frame_detects_all_subsystem_divergences_and_handles_angle_wrap() {
    let mut retail = sample_snapshot(12, [100.0, 0.0, 200.0], std::f32::consts::PI - 0.002);
    retail.actors.push(MirroredActor {
        index: 1,
        status: 0x05,
        kind: 0x0200,
        pos_mm: [500.0, 0.0, 500.0],
        yaw_rad: 0.0,
        hp: 320.0,
        pending_damage: 0.0,
        anim_clip_id: 0,
        anim_frame_abs: 0.0,
        anim_frame_rel: 0.0,
    });
    retail.audio.bgm_id = 47;
    retail.audio.se_2d_channels.push(MirroredSe2dChannel {
        slot: 0,
        se_id: 10001,
        timer_param: 1.0,
    });
    retail.audio.se_3d_channels.push(MirroredSe3dChannel {
        slot: 0,
        se_id: 20002,
        pos_mm: [0.0, 0.0, 0.0],
        volume_param: 1.0,
    });
    retail.effect2.push(MirroredEffect2Instance {
        class_id: 23,
        class_name: "Water_00".to_string(),
        handle: 1,
        pos_mm: [0.0, 0.0, 0.0],
        timer_s: 0.5,
    });

    // Matching state (with yaw wrapped across ±PI by only ~0.23 deg < 0.5 deg tol)
    let matching_port = PortFrameState {
        room_id: 0x01,
        player_pos_mm: [100.4, 0.0, 200.0],
        player_yaw_rad: -std::f32::consts::PI + 0.002,
        camera_eye_mm: [0.0, -1700.0, -3000.0],
        camera_target_mm: [0.0, -1700.0, 0.0],
        camera_fov_scr_z: 448.0,
        enemies: vec![PortEnemyState {
            kind: 0x0200,
            status: 0x05,
            hp: 320.05,
        }],
        bgm_id: 47,
        active_se_ids: vec![10001, 20002],
        active_effect2_class_ids: vec![23],
    };
    let tol = TraceDiffTolerances::default();
    let (divs, pos_err, yaw_err, cam_err) = compare_frame(&retail, &matching_port, &tol);
    assert!(divs.is_empty(), "expected zero divergences, got {divs:?}");
    assert!(pos_err < 0.5);
    assert!(yaw_err < 0.5);
    assert!(cam_err < 0.1);

    // Divergent state across every subsystem
    let divergent_port = PortFrameState {
        room_id: 0x02,
        player_pos_mm: [105.0, 0.0, 200.0],
        player_yaw_rad: 0.0,
        camera_eye_mm: [20.0, -1700.0, -3000.0],
        camera_target_mm: [0.0, -1700.0, 25.0],
        camera_fov_scr_z: 500.0,
        enemies: vec![PortEnemyState {
            kind: 0x0200,
            status: 0x09,
            hp: 300.0,
        }],
        bgm_id: 3,
        active_se_ids: vec![10001],
        active_effect2_class_ids: vec![],
    };
    let (divs, _, _, _) = compare_frame(&retail, &divergent_port, &tol);
    let subsystems: Vec<TraceSubsystem> = divs.iter().map(|d| d.subsystem).collect();
    for expected in [
        TraceSubsystem::RoomId,
        TraceSubsystem::Position,
        TraceSubsystem::Yaw,
        TraceSubsystem::CameraEye,
        TraceSubsystem::CameraTarget,
        TraceSubsystem::CameraFov,
        TraceSubsystem::EnemyState,
        TraceSubsystem::EnemyHp,
        TraceSubsystem::AudioBgm,
        TraceSubsystem::AudioSe,
        TraceSubsystem::Effect2,
    ] {
        assert!(
            subsystems.contains(&expected),
            "missing expected divergence {expected:?} in {subsystems:?}"
        );
    }
}

#[test]
fn retail_input_conversion_matches_sh2pc_axis_polarity_and_quick_turn_edge() {
    let input = MirroredInput {
        stick_x: 85,
        stick_y: -100, // negative = forward in sh2pc.exe
        run_held: true,
        strafe_left: true,
        strafe_right: true,
        ..MirroredInput::default()
    };
    let snap = retail_input_to_gamepad_snapshot(&input, None);
    assert!((snap.raw_left_stick_x - 1.0).abs() < 1e-5);
    assert!((snap.raw_left_stick_y - 1.0).abs() < 1e-5);
    assert!(snap.guard_held);
    assert!(snap.quick_turn_pressed);

    // Holding both strafe buttons on the next frame must not re-fire quick_turn_pressed
    let snap2 = retail_input_to_gamepad_snapshot(&input, Some(&input));
    assert!(!snap2.quick_turn_pressed);
}

#[test]
fn headless_trace_diff_fails_fast_on_modern_config_and_pinpoints_first_divergence() {
    let trace = GoldenTraceFile {
        header: sample_header(false),
        frames: vec![
            sample_snapshot(0, [0.0, 0.0, 0.0], 0.0),
            sample_snapshot(1, [0.0, 0.0, 0.0], 0.0),
            sample_snapshot(2, [50.0, 0.0, 0.0], 0.0), // injected 50 mm jump on frame 2
        ],
    };

    // Fail-fast on non-vanilla config
    let mut bad_cfg = strict_vanilla_parity_config();
    bad_cfg.video.volumetric_light = true;
    assert!(matches!(
        run_headless_trace_diff(
            &trace,
            "test.jsonl",
            &bad_cfg,
            &TraceDiffTolerances::default()
        ),
        Err(TraceDiffError::VanillaParityViolation(_))
    ));

    // Strict vanilla config runs and pinpoints exact frame #2 position divergence
    let cfg = strict_vanilla_parity_config();
    let tol = TraceDiffTolerances {
        check_camera: false,
        check_room_id: false,
        ..TraceDiffTolerances::default()
    };
    let report = run_headless_trace_diff(&trace, "test.jsonl", &cfg, &tol).expect("replay ok");
    assert!(!report.passed);
    assert_eq!(report.frames_replayed, 3);
    let first = report.first_divergence.expect("first divergence");
    assert_eq!(first.frame_idx, 2);
    assert_eq!(first.subsystem, TraceSubsystem::Position);
    assert!(report.max_pos_err_mm >= 49.0);
}

#[test]
fn digital_dpad_uses_walk_ramp_and_analog_stick_uses_instant_speed() {
    use sh2_core::scenario::ScenarioKind;
    use sh2_core::SimulationCore;

    // Digital D-pad forward (`DAT_01fb806a == 0`): 2.5 m/s^2 ramp (verified 5.34 mm on live sh2pc.exe)
    let mut sim_digital = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim_digital.input.config.stick_deadzone = 0.0;
    sim_digital.snap_player_transform(glam::Vec3::ZERO, 0.0);
    let dpad_in = MirroredInput {
        dpad_up: true,
        ..MirroredInput::default()
    };
    sim_digital
        .input
        .set_host_gamepad_state(retail_input_to_gamepad_snapshot(&dpad_in, None));
    sim_digital.tick();
    assert!(sim_digital.input.state.is_digital_input);
    let digital_step = sim_digital.scenario.player_position.length();
    assert!(
        (digital_step - 5.347).abs() < 0.05,
        "digital walk tick 1 should match retail sh2pc.exe (~5.35 mm), got {digital_step:.3} mm"
    );

    // Pure analog stick forward (`DAT_01fb806a == 1`): instant 1.5 m/s -> 12.5 mm on tick 1
    let mut sim_analog = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim_analog.input.config.stick_deadzone = 0.0;
    sim_analog.snap_player_transform(glam::Vec3::ZERO, 0.0);
    let analog_in = MirroredInput {
        stick_y: -100,
        ..MirroredInput::default()
    };
    sim_analog
        .input
        .set_host_gamepad_state(retail_input_to_gamepad_snapshot(&analog_in, None));
    sim_analog.tick();
    assert!(!sim_analog.input.state.is_digital_input);
    let analog_step = sim_analog.scenario.player_position.length();
    assert!(
        (analog_step - 12.5).abs() < 0.25,
        "analog walk tick 1 should be ~12.5 mm, got {analog_step:.3} mm"
    );
}

#[test]
fn resolve_trace_room_cld_path_never_duplicates_bg_prefix() {
    assert_eq!(
        super::replay::resolve_trace_room_cld_path("er01"),
        "bg/er/er01.cld"
    );
    assert_eq!(
        super::replay::resolve_trace_room_cld_path("ob01"),
        "bg/ob/ob01.cld"
    );
    assert_eq!(
        super::replay::resolve_trace_room_cld_path("ma01"),
        "bg2/ma/ma01.cld"
    );
}

#[test]
fn headless_trace_diff_handles_inter_stage_and_intra_stage_room_transitions() {
    let mut f0 = sample_snapshot(0, [-2000.0, 0.0, 12000.0], 0.0);
    f0.stage_id = 2; // Restroom (`er01`, room_id 0x06)
    f0.room_id = 0x06;

    let mut f1 = sample_snapshot(1, [-2500.0, 0.0, 2000.0], 0.0);
    f1.stage_id = 3; // Inter-stage transition -> Observation Deck (`ob01`, room_id 0x05)
    f1.room_id = 0x05;

    let mut f2 = sample_snapshot(2, [-1800.0, 0.0, 1500.0], 0.5);
    f2.stage_id = 3; // Intra-stage room change (`room_id` change on same stage)
    f2.room_id = 0x06;

    let trace = GoldenTraceFile {
        header: sample_header(false),
        frames: vec![f0, f1, f2],
    };
    let mut tol = TraceDiffTolerances::simulation_core_headless();
    tol.check_room_id = false;
    tol.check_camera = false;
    let report = run_headless_trace_diff(
        &trace,
        "multi_stage_transition_test",
        &strict_vanilla_parity_config(),
        &tol,
    )
    .expect("multi-stage trace diff must succeed");
    assert_eq!(report.frames_replayed, 3);
    assert!(
        report.max_pos_err_mm < 1.0,
        "transitioned frames should snap cleanly to entry_pos, got max_pos_err_mm={}",
        report.max_pos_err_mm
    );
}

#[test]
fn headless_trace_diff_skips_staggered_loading_frames_and_resyncs_on_ev4() {
    let mut f0 = sample_snapshot(0, [2545.0, 685.0, -61.0], 0.0);
    f0.stage_id = 3;
    f0.room_id = 2;
    f0.event_index = 4;

    // Staggered `sh2pc.exe` loading frames (`EV_STAGE_INIT=1`..`EV_FADE_IN=3`):
    // stage flips before pos teleports +103 m and room_id flips.
    let mut f1 = sample_snapshot(1, [2567.0, 685.0, -43.0], 0.0);
    f1.stage_id = 4;
    f1.room_id = 2;
    f1.event_index = 1;

    let mut f2 = sample_snapshot(2, [25434.0, -13616.0, -99554.0], 0.0);
    f2.stage_id = 4;
    f2.room_id = 2;
    f2.event_index = 1;

    let mut f3 = sample_snapshot(3, [25434.0, -13563.0, -99554.0], 0.0);
    f3.stage_id = 4;
    f3.room_id = 3;
    f3.event_index = 3;

    // Settled gameplay resumes (`EV_IN_GAME=4`)
    let mut f4 = sample_snapshot(4, [25434.0, -13563.0, -99554.0], 0.0);
    f4.stage_id = 4;
    f4.room_id = 3;
    f4.event_index = 4;

    let trace = GoldenTraceFile {
        header: sample_header(false),
        frames: vec![f0, f1, f2, f3, f4],
    };
    let mut tol = TraceDiffTolerances::simulation_core_headless();
    tol.check_room_id = false;
    tol.check_camera = false;
    let report = run_headless_trace_diff(
        &trace,
        "staggered_ev1_to_ev4_test",
        &strict_vanilla_parity_config(),
        &tol,
    )
    .expect("staggered loading transition must succeed");
    assert!(
        report.passed,
        "staggered ev=1..3 loading frames must not trigger false position divergence: {:?}",
        report.first_divergence
    );
    assert!(report.max_pos_err_mm < 1.0);
}

fn build_ob01_idle_trace(eye_dx: f32) -> GoldenTraceFile {
    let pos = [19_349.363_f32, -69.841, -564.964];
    let yaw = -2.459_293_4_f32;
    let frames = (0..20)
        .map(|i| {
            let mut f = sample_snapshot(6573 + i, pos, yaw);
            f.stage_id = 3;
            f.room_id = 2;
            f.event_index = 4;
            f.camera.eye_mm = [pos[0] + eye_dx, -4_570.0, -16_552.0];
            f.camera.target_mm = [pos[0] + eye_dx, -4_236.462_4, -14_580.008];
            f.camera.fov = 0.0;
            f
        })
        .collect();
    GoldenTraceFile {
        header: sample_header(false),
        frames,
    }
}

#[test]
fn frame0_deadband_seed_holds_eye_across_20_idle_ticks() {
    if !sh2_assets::AssetPathResolver::resolve()
        .data_dir
        .join("bg/ob/ob01.cam")
        .exists()
    {
        return;
    }
    let mut tol = TraceDiffTolerances::simulation_core_headless();
    tol.check_room_id = false;
    // Inside `vcRenewalCamData` (`0x0019c840` / `0x0051c100`) 50.0 mm deadband: holds < 0.01 mm.
    let report = run_headless_trace_diff(
        &build_ob01_idle_trace(50.0),
        "ob01_deadband_50mm",
        &strict_vanilla_parity_config(),
        &tol,
    )
    .expect("in-deadband replay must succeed");
    assert!(
        report.max_cam_eye_err_mm < 0.01,
        "expected seeded deadband eye to hold < 0.01 mm over 20 idle ticks, got {:.4} mm",
        report.max_cam_eye_err_mm
    );
}

#[test]
fn frame0_offset_beyond_deadband_still_triggers_camera_eye_divergence() {
    if !sh2_assets::AssetPathResolver::resolve()
        .data_dir
        .join("bg/ob/ob01.cam")
        .exists()
    {
        return;
    }
    let mut tol = TraceDiffTolerances::simulation_core_headless();
    tol.check_room_id = false;
    // Beyond deadband (`51.0 mm` > `50.013 mm` stall radius at x=19399): must NOT be masked.
    let report = run_headless_trace_diff(
        &build_ob01_idle_trace(51.0),
        "ob01_beyond_deadband",
        &strict_vanilla_parity_config(),
        &tol,
    )
    .expect("beyond-deadband replay must succeed");
    let first = report
        .first_divergence
        .expect("beyond-deadband offset must diverge on Frame 0");
    assert_eq!(first.frame_idx, 6573);
    assert_eq!(first.subsystem, TraceSubsystem::CameraEye);
    assert!(
        first.delta.unwrap_or(0.0) >= 50.9,
        "expected unmasked Frame-0 CameraEye delta ~51.0 mm, got {:?}",
        first.delta
    );
}
