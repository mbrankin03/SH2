//! Unit tests for Real-Time 6-DOF Photo Mode & `.dds` Cutscene Director Inspector (`SH2-89`).

use glam::Vec3;
use sh2_assets::formats::demo::{
    CutsceneWidescreenMode, DemoCameraOp, DemoDdsFile, DemoDdsHeader, DemoFrameRecord,
    AUTHORED_4X3_ASPECT, STANDARD_16X9_ASPECT, SUPER_ULTRAWIDE_32X9_ASPECT, ULTRAWIDE_21X9_ASPECT,
};
use sh2_core::cutscene::{DramaDemoPlayer, DRAMA_DEMO_CATALOG};

use super::*;

fn synthetic_demo_player(total_frames: u32) -> DramaDemoPlayer {
    let header = DemoDdsHeader {
        version_a: 0.61,
        version_b: 0.61,
        total_frames,
        total_objects: 2,
        point_light_count: 0,
        spot_light_count: 0,
        inf_light_count: 0,
        character_names: vec!["hhh_jms_pos".to_string()],
    };
    let mut records = Vec::new();
    for frame in 0..total_frames {
        records.push(DemoFrameRecord {
            frame: frame as u16,
            is_cut: frame == 0,
            trigger_animations: false,
            flag_14: false,
            camera_ops: vec![
                DemoCameraOp::Position {
                    values: [frame as f32 * 10.0, -1400.0, 2000.0],
                    is_raw: true,
                },
                DemoCameraOp::Interest {
                    values: [0.0, -1200.0, 0.0],
                    is_raw: true,
                },
                DemoCameraOp::Plane(448.0),
            ],
            light_ops: Vec::new(),
            char_ops: Vec::new(),
        });
    }
    let script = DemoDdsFile {
        header,
        records,
        animation_trigger_frames: Vec::new(),
    };
    let mut info = DRAMA_DEMO_CATALOG[0];
    info.offset_x = 0.0;
    info.offset_z = 0.0;
    DramaDemoPlayer::new_with_widescreen(
        info,
        script,
        STANDARD_16X9_ASPECT,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull,
    )
}

#[test]
fn focal_length_to_fov_y_and_inverse_exact() {
    // 18mm ultra-wide: 2 * atan(24 / 36) = 2 * atan(2/3) ≈ 67.380135°
    let fov_18 = fov_y_from_focal_mm(18.0);
    let expected_18 = 2.0 * (24.0_f32 / 36.0).atan();
    assert!((fov_18 - expected_18).abs() < 1e-6);
    assert!((focal_mm_from_fov_y(fov_18) - 18.0).abs() < 1e-4);

    // 50mm standard: 2 * atan(24 / 100) ≈ 26.991466°
    let fov_50 = fov_y_from_focal_mm(50.0);
    let expected_50 = 2.0 * (24.0_f32 / 100.0).atan();
    assert!((fov_50 - expected_50).abs() < 1e-6);
    assert!((focal_mm_from_fov_y(fov_50) - 50.0).abs() < 1e-4);

    // 135mm telephoto: 2 * atan(24 / 270) ≈ 10.159°
    let fov_135 = fov_y_from_focal_mm(135.0);
    let expected_135 = 2.0 * (24.0_f32 / 270.0).atan();
    assert!((fov_135 - expected_135).abs() < 1e-6);
    assert!((focal_mm_from_fov_y(fov_135) - 135.0).abs() < 1e-4);

    // Clamping outside [18, 135]
    assert_eq!(fov_y_from_focal_mm(5.0), fov_18);
    assert_eq!(fov_y_from_focal_mm(300.0), fov_135);
}

#[test]
fn free_fly_and_orbit_camera_6dof_and_roll() {
    let eye = Vec3::new(0.0, -1500.0, -2000.0);
    let target = Vec3::new(0.0, -1500.0, 0.0);
    let mut cam = PhotoCamera::from_active_camera(eye, target, 0.0, fov_y_from_focal_mm(35.0));

    assert_eq!(cam.mode, PhotoCameraMode::FreeFly);
    assert!(
        !cam.clamp_to_room_bounds,
        "room bounds clamp must default to OFF"
    );
    assert!((cam.eye - eye).length() < 1e-3);
    assert!((cam.forward() - Vec3::Z).length() < 1e-4);
    assert!((cam.up() - Vec3::new(0.0, -1.0, 0.0)).length() < 1e-4);

    // Roll +90 deg rotates base_up (0, -1, 0) around +Z to (+1, 0, 0)
    cam.adjust_roll_deg(90.0);
    assert!((cam.roll_deg - 90.0).abs() < 1e-4);
    assert!((cam.up() - Vec3::new(1.0, 0.0, 0.0)).length() < 1e-4);
    // Clamped to ±90 deg
    cam.adjust_roll_deg(45.0);
    assert!((cam.roll_deg - 90.0).abs() < 1e-4);
    cam.reset_roll();
    assert_eq!(cam.roll_deg, 0.0);

    // Switch to Orbit mode and yaw by 90 deg: eye revolves around orbit_target at constant radius
    cam.toggle_mode();
    assert_eq!(cam.mode, PhotoCameraMode::Orbit);
    let pivot = cam.orbit_target;
    let radius = (cam.eye - pivot).length();
    cam.apply_look_delta(std::f32::consts::FRAC_PI_2, 0.0, None);
    assert!(((cam.eye - pivot).length() - radius).abs() < 1e-2);
    assert!((cam.eye.x - (-radius)).abs() < 1.0);
}

#[test]
fn optional_room_aabb_clamp_off_by_default_and_clamps_when_enabled() {
    let bounds = RoomBoundsAabb::new(
        Vec3::new(-1000.0, -3000.0, -1000.0),
        Vec3::new(1000.0, 0.0, 1000.0),
    );
    let mut cam = PhotoCamera::from_active_camera(
        Vec3::new(0.0, -1500.0, 0.0),
        Vec3::new(0.0, -1500.0, 1000.0),
        0.0,
        fov_y_from_focal_mm(35.0),
    );
    assert!(!cam.clamp_to_room_bounds);

    // Unrestricted free-fly flies outside room bounds when clamp is OFF
    cam.apply_move(1.0, 0.0, 0.0, 2.0, 1.0, Some(bounds));
    assert!(cam.eye.z > 1000.0);

    // Enabling clamp restricts camera position inside room AABB
    cam.clamp_to_room_bounds = true;
    cam.apply_bounds(Some(bounds));
    assert!((cam.eye.z - 1000.0).abs() < 1e-3);

    cam.apply_move(1.0, 0.0, 0.0, 2.0, 1.0, Some(bounds));
    assert!(cam.eye.z <= 1000.0 + 1e-3);
}

#[test]
fn atmosphere_overrides_restore_cleanly_on_exit() {
    let mut pm = PhotoModeState::default();
    pm.enter(
        Vec3::new(0.0, -1500.0, -1000.0),
        Vec3::new(0.0, -1500.0, 0.0),
        0.0,
        fov_y_from_focal_mm(28.0),
        None,
    );
    assert!(pm.active);
    assert!(!pm.in_cutscene);

    pm.overrides.adjust_fog_density(1.2);
    pm.overrides.cycle_fog_color_preset(true);
    pm.overrides
        .place_detached_flashlight(Vec3::new(100.0, -1200.0, 200.0), Vec3::Z);
    pm.overrides.adjust_grain_pct(-40, 100);
    pm.overrides.adjust_vignette(0.5);
    pm.overrides.hide_hud = true;

    assert!((pm.overrides.fog_density_scale - 2.2).abs() < 1e-4);
    assert!(pm.overrides.fog_color_override.is_some());
    assert!(pm.overrides.flashlight_detached);
    assert_eq!(pm.overrides.grain_intensity_pct, Some(60));
    assert!((pm.overrides.vignette_strength - 0.5).abs() < 1e-4);

    // Exit restores all overrides back to strict defaults
    pm.exit();
    assert!(!pm.active);
    assert_eq!(pm.overrides, PhotoAtmosphereOverrides::default());
    assert_eq!(pm.overrides.vignette_strength, 0.0);
    assert!(!pm.overrides.hide_hud);
}

#[test]
fn director_inspector_frame_step_and_scrub_on_dds_player() {
    let mut player = synthetic_demo_player(60);
    let mut pm = PhotoModeState::default();
    pm.enter(
        player.camera.eye,
        player.camera.interest,
        player.camera.roll_radians,
        player.camera.fov_y_radians,
        Some(&player),
    );
    assert!(pm.in_cutscene);
    assert!(pm.director.cutscene_paused);
    assert!(pm.director.show_overlay);
    assert_eq!(pm.director.safe_frame_guide, SafeFrameGuide::Aspect4x3);
    assert_eq!(pm.director.actors.len(), 1);
    assert_eq!(pm.director.actors[0].actor_name, "hhh_jms_pos");

    // Step +1 frame at 30 Hz
    pm.director.request_step(1);
    assert!(pm.director.apply_pending_to_player(&mut player, true));
    assert!((player.scene_frame - 1.0).abs() < 1e-4);
    assert!((pm.director.scene_frame - 1.0).abs() < 1e-4);

    // Step +1 again -> frame 2, then -1 -> frame 1
    pm.director.request_step(1);
    pm.director.apply_pending_to_player(&mut player, true);
    assert!((player.scene_frame - 2.0).abs() < 1e-4);
    pm.director.request_step(-1);
    pm.director.apply_pending_to_player(&mut player, true);
    assert!((player.scene_frame - 1.0).abs() < 1e-4);

    // Scrub to 50% of max_scene_frame (59 * 0.5 = 29.5 -> rounded to 30)
    pm.director.request_scrub_fraction(0.5);
    pm.director.apply_pending_to_player(&mut player, true);
    assert!((player.scene_frame - 30.0).abs() < 1e-4);
    assert!((pm.director.authored_camera.unwrap().eye.x - 300.0).abs() < 1e-3);
}

#[test]
fn safe_frame_guides_compute_exact_aspect_rects() {
    // 4:3 inside 16:9 -> width = (4/3)/(16/9) = 0.75, margins = 0.125 each side
    let r43_in_169 = compute_aspect_rect(STANDARD_16X9_ASPECT, AUTHORED_4X3_ASPECT, "4:3", true);
    assert!((r43_in_169.x0 - 0.125).abs() < 1e-5);
    assert!((r43_in_169.x1 - 0.875).abs() < 1e-5);
    assert_eq!(r43_in_169.y0, 0.0);
    assert_eq!(r43_in_169.y1, 1.0);

    // 21:9 inside 16:9 -> letterboxed vertically: height = (16/9)/(64/27) = 0.75, margins = 0.125
    let r219_in_169 =
        compute_aspect_rect(STANDARD_16X9_ASPECT, ULTRAWIDE_21X9_ASPECT, "21:9", false);
    assert_eq!(r219_in_169.x0, 0.0);
    assert_eq!(r219_in_169.x1, 1.0);
    assert!((r219_in_169.y0 - 0.125).abs() < 1e-5);
    assert!((r219_in_169.y1 - 0.875).abs() < 1e-5);

    // 32:9 inside 16:9 -> height = 0.5, margins = 0.25
    let r329_in_169 = compute_aspect_rect(
        STANDARD_16X9_ASPECT,
        SUPER_ULTRAWIDE_32X9_ASPECT,
        "32:9",
        false,
    );
    assert!((r329_in_169.y0 - 0.25).abs() < 1e-5);
    assert!((r329_in_169.y1 - 0.75).abs() < 1e-5);

    // All guides returns 4 rects
    let all = compute_safe_frame_rects(ULTRAWIDE_21X9_ASPECT, SafeFrameGuide::All);
    assert_eq!(all.len(), 4);
    assert!(compute_safe_frame_rects(STANDARD_16X9_ASPECT, SafeFrameGuide::Off).is_empty());
}

#[test]
fn director_voice_sync_computes_exact_seek_and_stop_actions() {
    // Cutscene without voice.afs stream
    assert_eq!(
        compute_director_voice_sync(0, 0, 120.0),
        DirectorVoiceSync::NoVoiceStream
    );

    // `first_toilet` (`stream_no = 60117`, `stream_start = 246`): before stream_start stops voice
    assert_eq!(
        compute_director_voice_sync(60117, 246, 0.0),
        DirectorVoiceSync::StopBeforeStreamStart
    );
    assert_eq!(
        compute_director_voice_sync(60117, 246, 245.5),
        DirectorVoiceSync::StopBeforeStreamStart
    );

    // Exactly at stream_start -> 0.0 s
    assert_eq!(
        compute_director_voice_sync(60117, 246, 246.0),
        DirectorVoiceSync::SeekToSeconds(0.0)
    );

    // 90 frames past stream_start at 30 Hz -> 3.0 s
    match compute_director_voice_sync(60117, 246, 336.0) {
        DirectorVoiceSync::SeekToSeconds(secs) => assert!((secs - 3.0).abs() < 1e-6),
        other => panic!("expected SeekToSeconds(3.0), got {other:?}"),
    }

    // `piano_lau_b` (`stream_no = 60105`, `stream_start = 0`, `stream_seek_frames = 212`):
    // scene frame 0 seeks to `212 / 30.0` s; frame 90 seeks to `302 / 30.0` s.
    match compute_director_voice_sync_with_seek(60105, 0, 212, 0.0) {
        DirectorVoiceSync::SeekToSeconds(secs) => assert!((secs - 212.0 / 30.0).abs() < 1e-6),
        other => panic!("expected SeekToSeconds(212/30), got {other:?}"),
    }
    match compute_director_voice_sync_with_seek(60105, 0, 212, 90.0) {
        DirectorVoiceSync::SeekToSeconds(secs) => assert!((secs - 302.0 / 30.0).abs() < 1e-6),
        other => panic!("expected SeekToSeconds(302/30), got {other:?}"),
    }
}

#[test]
fn director_voice_resync_pending_survives_photo_mode_exit_until_consumed() {
    let mut player = synthetic_demo_player(400);
    player.info.stream_no = 60117;
    player.info.stream_start = 246;

    let mut pm = PhotoModeState::default();
    pm.enter(
        player.camera.eye,
        player.camera.interest,
        player.camera.roll_radians,
        player.camera.fov_y_radians,
        Some(&player),
    );
    assert!(!pm.director.voice_resync_pending);
    assert_eq!(pm.director.take_pending_voice_sync(&player), None);

    // Scrub to frame 306 (60 frames past stream_start -> 2.0 s)
    pm.director.pending_action = Some(DirectorAction::SeekFrame(306.0));
    assert!(pm.director.apply_pending_to_player(&mut player, true));
    assert!(pm.director.voice_resync_pending);

    // Exiting Photo Mode must preserve `voice_resync_pending` for the resuming cutscene tick
    pm.exit();
    assert!(pm.director.voice_resync_pending);

    match pm.director.take_pending_voice_sync(&player) {
        Some(DirectorVoiceSync::SeekToSeconds(secs)) => assert!((secs - 2.0).abs() < 1e-6),
        other => panic!("expected SeekToSeconds(2.0), got {other:?}"),
    }
    assert!(!pm.director.voice_resync_pending);
    assert_eq!(pm.director.take_pending_voice_sync(&player), None);
}
