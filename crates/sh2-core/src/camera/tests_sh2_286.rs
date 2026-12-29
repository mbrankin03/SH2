//! Deterministic parity tests for `SH2-286`:
//! - `vcSetAllNpcDeadTimer` (`SLUS_202.28` `0x001962a0`) + `vcSetNearestEnemyDataInVC_WORK`
//!   (`0x00196f20`) wired through `AiSubsystem` -> `SimulationCore` -> `Ps2CameraController`
//!   (`0x40` / `0x20` road selection across alive / `<= 1.5s` grace / `> 1.5s` expired).
//! - `crouch_rate` (`_VC_CAMERA_INTINFO::ev_cam_rate` `0x010f06d8` / `sh2pc.exe` `0x005190e0`)
//!   wired from `SimulationCore` (`ITEM_PICKUP_CROUCH_ANIM_ID` `0x4e21`) into `Ps2CameraController`.
//! - Bone-8 `vcMakeHeroHeadPos` (`SLUS_202.28` `0x0019e320`, `view/vc_util.c:239-309`).
//! - Vanilla PS2 4:3 defaults for `DramaDemoPlayer::new(..., false)`, `VideoOptions`, and
//!   `AspectRailConfig`.

use std::f32::consts::FRAC_PI_2;

use glam::{Mat4, Vec3};
use sh2_assets::formats::cam::{
    AreaSizeType, CamFile, RoadArea, RoadRecord, RoadType, VC_RD_USE_NEAR_ENEMY_F,
    VC_RD_USE_NO_ENEMY_F,
};
use sh2_assets::formats::demo::{DemoDdsFile, DemoDdsHeader};

use crate::cutscene::{CutsceneBorderMode, CutsceneWidescreenMode, AUTHORED_4X3_ASPECT};

use super::{
    vc_make_hero_head_pos, CameraMovementType, Ps2CameraController, CHARA_FALLBACK_HEAD_HEIGHT_MM,
    HERO_HEAD_BONE_INDEX,
};
use crate::ai::creatures::EnemySpecies;
use crate::ai::AiSubsystem;
use crate::animation::JamesStageClips;
use crate::config::{AppConfig, EnhancedPreset};
use crate::cutscene::{drama_demo_catalog_get, DramaDemoPlayer};
use crate::event_camera::{
    PlayerCameraSuppression, VC_DEAD_ENEMY_GRACE_SECS, VC_DEAD_ENEMY_TIMER_MAX_SECS,
};
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;
use crate::widescreen_rail::WidescreenClearanceMode;

fn make_enemy_test_cam() -> CamFile {
    let area = RoadArea {
        x0: -5000.0,
        z0: -5000.0,
        x1: 5000.0,
        z1: -5000.0,
        x2: -5000.0,
        z2: 5000.0,
        min_hy: -5000.0,
        max_hy: 5000.0,
    };
    let no_enemy_rec = RoadRecord {
        lim_sw: area,
        lim_rd: area,
        flags: VC_RD_USE_NO_ENEMY_F,
        rd_type: RoadType::Road,
        cam_mv_type: CameraMovementType::Chase,
        area_size_type: AreaSizeType::Small,
        ..RoadRecord::default()
    };
    let near_enemy_rec = RoadRecord {
        lim_sw: area,
        lim_rd: area,
        flags: VC_RD_USE_NEAR_ENEMY_F,
        rd_type: RoadType::Road,
        cam_mv_type: CameraMovementType::Chase,
        area_size_type: AreaSizeType::Small,
        ..RoadRecord::default()
    };
    CamFile {
        records: vec![no_enemy_rec, near_enemy_rec],
    }
}

#[test]
fn vc_set_all_npc_dead_timer_and_live_cam_road_switching() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.player_position = Vec3::new(0.0, 0.0, 0.0);
    sim.camera.cam_file = Some(make_enemy_test_cam());
    sim.camera.active_road_index = None;

    let mut ai = AiSubsystem::default();
    ai.spawn_enemy(
        EnemySpecies::LyingFigure,
        1,
        Vec3::new(1500.0, 0.0, 0.0),
        0.0,
    );

    // 1. Alive enemy within 7500 mm: dead timer stays 0.0, camera picks `VC_RD_USE_NEAR_ENEMY_F` (idx 1).
    ai.step_camera_dead_timers(0.5);
    assert_eq!(ai.enemies[0].camera_dead_timer_secs, 0.0);
    sim.sync_camera_enemies_from_ai(&ai, PlayerCameraSuppression::Active);
    assert!(sim.camera.nearest_enemy.is_some());
    sim.tick();
    assert_eq!(sim.camera.active_road_index, Some(1));

    // 2. Kill the enemy: for `dead_timer <= 1.5s`, enemy remains eligible (`vcSetNearestEnemyDataInVC_WORK`).
    if let crate::ai::ActiveEnemy::LyingFigure(ref mut scu) = ai.enemies[0].controller {
        scu.stats.health = 0.0;
        scu.state = crate::ai::creatures::lying_figure::ScuState::Dying;
    }
    assert!(ai.enemies[0].is_dead());

    ai.step_camera_dead_timers(VC_DEAD_ENEMY_GRACE_SECS);
    assert!((ai.enemies[0].camera_dead_timer_secs - 1.5).abs() < 1e-6);
    sim.sync_camera_enemies_from_ai(&ai, PlayerCameraSuppression::Active);
    assert!(
        sim.camera.nearest_enemy.is_some(),
        "dead enemy at exactly 1.5s must still hold NEAR_ENEMY framing"
    );
    sim.tick();
    assert_eq!(sim.camera.active_road_index, Some(1));

    // 3. Advance past 1.5s grace window: enemy drops out, camera switches to `VC_RD_USE_NO_ENEMY_F` (idx 0).
    ai.step_camera_dead_timers(0.05);
    assert!(ai.enemies[0].camera_dead_timer_secs > VC_DEAD_ENEMY_GRACE_SECS);
    sim.sync_camera_enemies_from_ai(&ai, PlayerCameraSuppression::Active);
    assert!(sim.camera.nearest_enemy.is_none());
    sim.tick();
    assert_eq!(sim.camera.active_road_index, Some(0));

    // 4. Timer clamps strictly at 10.0s (`0x41200000` in `vcSetAllNpcDeadTimer` `0x001962a0`).
    ai.step_camera_dead_timers(25.0);
    assert_eq!(
        ai.enemies[0].camera_dead_timer_secs,
        VC_DEAD_ENEMY_TIMER_MAX_SECS
    );

    // 5. Player suppression flag forces `nearest_enemy = None` even with alive enemy nearby.
    ai.spawn_enemy(EnemySpecies::Nurse, 2, Vec3::new(500.0, 0.0, 0.0), 0.0);
    sim.sync_camera_enemies_from_ai(&ai, PlayerCameraSuppression::SuppressedByDyingOrEvent);
    assert!(sim.camera.nearest_enemy.is_none());
}

#[test]
fn crouch_rate_wires_from_simulation_pickup_crouch_and_updates_vc_flag_0x100() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.player_position = Vec3::new(0.0, 0.0, 0.0);
    sim.camera.cam_file = Some(make_enemy_test_cam());

    // Standing: crouch_rate == 0.0, flags & 0x100 == 0, chara_bottom_y == 0.0.
    sim.tick();
    assert_eq!(sim.camera.crouch_rate, 0.0);
    assert_eq!(sim.camera.raw_state.flags & 0x100, 0);
    assert!((sim.camera.raw_state.chara_bottom_y - 0.0).abs() < 1e-5);

    // Crouch pickup (`0x4e21`): crouch_rate == 1.0, flags & 0x100 != 0, chara_bottom_y == -250.0.
    sim.start_event_anim(JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID);
    sim.tick();
    assert_eq!(sim.camera.crouch_rate, 1.0);
    assert_ne!(sim.camera.raw_state.flags & 0x100, 0);
    assert!((sim.camera.raw_state.chara_bottom_y - (-250.0)).abs() < 1e-5);

    // Clearing event anim returns to standing (`0.0`, flag cleared).
    sim.clear_event_anim();
    sim.tick();
    assert_eq!(sim.camera.crouch_rate, 0.0);
    assert_eq!(sim.camera.raw_state.flags & 0x100, 0);
    assert!((sim.camera.raw_state.chara_bottom_y - 0.0).abs() < 1e-5);
}

#[test]
fn vc_make_hero_head_pos_matches_slus_0019e320_exact_vectors() {
    // 1. Identity bone-8 matrix at world origin:
    //    rotate(0, -50, 0) + (0, 0, 0) + (0, -150, 0) = (0, -200, 0).
    let p_id = vc_make_hero_head_pos(Mat4::IDENTITY);
    assert!((p_id - Vec3::new(0.0, -200.0, 0.0)).length() < 1e-5);

    // 2. Pure translation at (1000, -1400, 2500):
    //    rotate(0, -50, 0) + (1000, -1400, 2500) + (0, -150, 0) = (1000, -1600, 2500).
    let m_tr = Mat4::from_translation(Vec3::new(1000.0, -1400.0, 2500.0));
    let p_tr = vc_make_hero_head_pos(m_tr);
    assert!((p_tr - Vec3::new(1000.0, -1600.0, 2500.0)).length() < 1e-5);

    // 3. +90° Z rotation at (100, -1000, 200):
    //    rot_z(+pi/2) * (0, -50, 0) = (+50, 0, 0)
    //    + (100, -1000, 200) + (0, -150, 0) = (150, -1150, 200).
    let m_rz =
        Mat4::from_translation(Vec3::new(100.0, -1000.0, 200.0)) * Mat4::from_rotation_z(FRAC_PI_2);
    let p_rz = vc_make_hero_head_pos(m_rz);
    assert!((p_rz - Vec3::new(150.0, -1150.0, 200.0)).length() < 1e-4);

    // 4. +90° X rotation at (0, -1200, 0):
    //    rot_x(+pi/2) * (0, -50, 0) = (0, 0, -50)
    //    + (0, -1200, 0) + (0, -150, 0) = (0, -1350, -50).
    let m_rx =
        Mat4::from_translation(Vec3::new(0.0, -1200.0, 0.0)) * Mat4::from_rotation_x(FRAC_PI_2);
    let p_rx = vc_make_hero_head_pos(m_rx);
    assert!((p_rx - Vec3::new(0.0, -1350.0, -50.0)).length() < 1e-4);
}

#[test]
fn ps2_camera_and_sim_use_bone8_head_pos_when_present_and_fallback_when_absent() {
    let mut cam = Ps2CameraController::new();
    cam.cam_file = Some(make_enemy_test_cam());
    let player_pos = Vec3::new(300.0, 0.0, 400.0);

    // Without bone-8 matrix: falls back to `player_pos.y - CHARA_FALLBACK_HEAD_HEIGHT_MM` (-950).
    cam.tick(player_pos, 0.0, 0.0, 0.0);
    assert!((cam.raw_state.chara_head_pos[0] - 300.0).abs() < 1e-5);
    assert!((cam.raw_state.chara_head_pos[1] - (-CHARA_FALLBACK_HEAD_HEIGHT_MM)).abs() < 1e-5);
    assert!((cam.raw_state.chara_head_pos[2] - 400.0).abs() < 1e-5);

    // With bone-8 matrix fed via `SimulationCore::set_player_skeleton_pose` (row-major `[[f32; 4]; 4]`):
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.player_position = Vec3::new(1000.0, 0.0, 2000.0);
    sim.scenario.player_yaw = 0.0;
    sim.camera.cam_file = Some(make_enemy_test_cam());

    let mut pose = vec![
        [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        HERO_HEAD_BONE_INDEX + 1
    ];
    // Place bone 8 at model-space (10, -1550, 20) in row-major format.
    pose[HERO_HEAD_BONE_INDEX] = [
        [1.0, 0.0, 0.0, 10.0],
        [0.0, 1.0, 0.0, -1550.0],
        [0.0, 0.0, 1.0, 20.0],
        [0.0, 0.0, 0.0, 1.0],
    ];
    sim.set_player_skeleton_pose(Some(&pose));
    sim.tick();

    // Expected: (1000+10, -1550 - 50 - 150, 2000+20) = (1010, -1750, 2020).
    let hp = sim.camera.raw_state.chara_head_pos;
    assert!((hp[0] - 1010.0).abs() < 1e-4, "head X: {}", hp[0]);
    assert!((hp[1] - (-1750.0)).abs() < 1e-4, "head Y: {}", hp[1]);
    assert!((hp[2] - 2020.0).abs() < 1e-4, "head Z: {}", hp[2]);
}

#[test]
fn vanilla_ps2_defaults_strictly_4x3_for_cutscenes_and_aspect_rail() {
    let cfg = AppConfig::default();
    assert_eq!(
        cfg.video.cutscene_widescreen_mode,
        CutsceneWidescreenMode::Pillarbox4x3
    );
    assert_eq!(cfg.video.cutscene_border_mode, CutsceneBorderMode::Enabled);
    assert_eq!(
        cfg.controls.widescreen_rail_clearance,
        WidescreenClearanceMode::Authentic4x3Crt
    );

    let mut ps2_cfg = AppConfig::default();
    ps2_cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert_eq!(
        ps2_cfg.video.cutscene_widescreen_mode,
        CutsceneWidescreenMode::UltrawideHorPlusSmartCull
    );
    ps2_cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(
        ps2_cfg.video.cutscene_widescreen_mode,
        CutsceneWidescreenMode::Pillarbox4x3
    );
    assert_eq!(
        ps2_cfg.video.cutscene_border_mode,
        CutsceneBorderMode::Enabled
    );
    assert_eq!(
        ps2_cfg.controls.widescreen_rail_clearance,
        WidescreenClearanceMode::Authentic4x3Crt
    );

    let info = *drama_demo_catalog_get(0).expect("catalog entry 0");
    let script = DemoDdsFile {
        header: DemoDdsHeader {
            version_a: 0.61,
            version_b: 0.61,
            total_frames: 60,
            total_objects: 0,
            point_light_count: 0,
            spot_light_count: 0,
            inf_light_count: 0,
            character_names: Vec::new(),
        },
        records: Vec::new(),
        animation_trigger_frames: Vec::new(),
    };
    let player = DramaDemoPlayer::new(info, script, false);
    assert_eq!(player.widescreen_mode, CutsceneWidescreenMode::Pillarbox4x3);
    assert!((player.viewport_aspect - AUTHORED_4X3_ASPECT).abs() < 1e-6);
    assert_eq!(player.border_mode, CutsceneBorderMode::Enabled);
    assert!(!player.letterbox_bars_hidden());
}

#[test]
fn detect_enhanced_preset_tracks_cutscene_and_rail_modes() {
    let mut cfg = AppConfig::default();
    cfg.apply_enhanced_preset(EnhancedPreset::Ps2Authentic);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Ps2Authentic);
    cfg.video.cutscene_border_mode = CutsceneBorderMode::Auto;
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Custom);

    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Sh2ee);
    cfg.video.cutscene_widescreen_mode = CutsceneWidescreenMode::Pillarbox4x3;
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Custom);
    cfg.apply_enhanced_preset(EnhancedPreset::Sh2ee);
    cfg.video.cutscene_border_mode = CutsceneBorderMode::Enabled;
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Custom);

    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::NativeEnhanced);
    cfg.video.cutscene_widescreen_mode = CutsceneWidescreenMode::Sh2eeZoom16x9;
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Custom);
    cfg.apply_enhanced_preset(EnhancedPreset::NativeEnhanced);
    cfg.video.cutscene_border_mode = CutsceneBorderMode::Enabled;
    assert_eq!(cfg.detect_enhanced_preset(), EnhancedPreset::Custom);
}
