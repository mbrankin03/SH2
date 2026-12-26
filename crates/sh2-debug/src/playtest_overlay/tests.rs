use super::*;

fn sample_forest_snapshot() -> PlaytestOverlaySnapshot {
    PlaytestOverlaySnapshot {
        stage_id: Some(4),
        stage_name: "Forest Trail & Graveyard".to_string(),
        room_id: "ca12".to_string(),
        loaded_outdoor_tiles: vec![
            "ca10".to_string(),
            "ca11".to_string(),
            "ca12".to_string(),
            "ca13".to_string(),
        ],
        player_pos_mm: [-1234.5, 0.0, 5678.9],
        player_yaw_deg: 90.0,
        floor_material: SurfaceMaterial::Gravel,
        player_hp: 100.0,
        player_max_hp: 100.0,
        player_life_state: PlaytestPlayerLifeState::Alive,
        camera_eye_mm: [-1500.2, -1800.0, 6200.4],
        camera_mode: PlaytestCameraMode::Ps2Rail,
        cam_slot_index: Some(12),
        fcl_env_zone: Some(2),
        fog_near_mm: 19000.0,
        fog_far_mm: 33000.0,
        bgm_page: 4,
        bgm_track: Some("sound/adx/bgm_101.aix".to_string()),
        playing_ambient_se_ids: vec![0x3E80, 0x4268],
        frame_time_ms: 16.666_668,
        frame_phases_ms: PlaytestFramePhasesMs {
            sim_ms: 0.42,
            encode_3d_ms: 1.15,
            hud_ui_ms: 0.08,
            acquire_ms: 0.14,
            submit_present_ms: 0.25,
        },
        present_mode: "AutoNoVsync".to_string(),
        active_dev_assists: Vec::new(),
    }
}

#[test]
fn default_overlay_state_is_off_and_toggles_cleanly() {
    let mut state = PlaytestOverlayState::default();
    assert!(!state.is_enabled(), "Playtest overlay must default to OFF");

    assert!(state.toggle());
    assert!(state.is_enabled());

    assert!(!state.toggle());
    assert!(!state.is_enabled());

    state.set_enabled(true);
    assert!(state.is_enabled());
    state.set_enabled(false);
    assert!(!state.is_enabled());
}

#[test]
fn formats_full_forest_snapshot_with_all_required_fields() {
    let snap = sample_forest_snapshot();
    assert!((snap.fps() - 60.0).abs() < 0.1);

    let lines = snap.format_lines();
    assert_eq!(lines.len(), 9);
    assert!(lines[0].text.contains("PLAYTEST DEBUG [F3]"));
    assert!(lines[0].text.contains("FPS:  60.0 (16.7ms)"));
    assert_eq!(
        lines[1].text,
        "STG: Stage 4 (Forest Trail & Graveyard) | ROOM: ca12"
    );
    assert_eq!(lines[2].text, "TILES (4): ca10, ca11, ca12, ca13");
    assert_eq!(
        lines[3].text,
        format!(
            "PLR: (-1234.5, 0.0, 5678.9) mm | YAW: 90.0 deg | MAT: {}",
            SurfaceMaterial::Gravel.label()
        )
    );
    assert_eq!(lines[4].text, "HP: 100.0/100.0 (Fine | Alive)");
    assert_eq!(
        lines[5].text,
        "CAM: (-1500.2, -1800.0, 6200.4) | PS2 Rail | .cam #12"
    );
    assert_eq!(lines[6].text, "FOG: .fcl #2 | Near: 19000  Far: 33000 mm");
    assert_eq!(
        lines[7].text,
        "AUD: BGM p04 bgm_101.aix | SE: 0x3E80, 0x4268"
    );
    assert_eq!(
        lines[8].text,
        "PERF: sim 0.42 | 3D 1.15 | HUD 0.08 | acq 0.14 | pres 0.25 ms | AutoNoVsync"
    );

    // Verify all characters are printable ASCII (0x20..=0x7E)
    for line in &lines {
        assert!(
            line.text.chars().all(|c| (32..=126).contains(&(c as u32))),
            "Non-ASCII char in line: {}",
            line.text
        );
    }
}

#[test]
fn handles_indoor_empty_tiles_empty_se_negative_coords_and_missing_slots() {
    let snap = PlaytestOverlaySnapshot {
        stage_id: Some(2),
        stage_name: "Opening Restroom".to_string(),
        room_id: "er01".to_string(),
        loaded_outdoor_tiles: Vec::new(),
        player_pos_mm: [-200.0, -50.5, -1800.0],
        player_yaw_deg: -135.5,
        floor_material: SurfaceMaterial::Concrete,
        player_hp: 15.0,
        player_max_hp: 100.0,
        player_life_state: PlaytestPlayerLifeState::Alive,
        camera_eye_mm: [-420.0, -1450.0, -2950.0],
        camera_mode: PlaytestCameraMode::Cutscene,
        cam_slot_index: None,
        fcl_env_zone: None,
        fog_near_mm: 5000.0,
        fog_far_mm: 15000.0,
        bgm_page: 0,
        bgm_track: None,
        playing_ambient_se_ids: Vec::new(),
        frame_time_ms: 0.0,
        frame_phases_ms: PlaytestFramePhasesMs::default(),
        present_mode: String::new(),
        active_dev_assists: Vec::new(),
    };

    assert_eq!(snap.fps(), 0.0);
    let lines = snap.format_lines();
    assert_eq!(lines[2].text, "TILES: none (indoor)");
    assert!(lines[3].text.contains("(-200.0, -50.5, -1800.0) mm"));
    assert!(lines[3].text.contains("YAW: -135.5 deg"));
    assert!(lines[3].text.contains("MAT: Concrete"));
    assert_eq!(lines[4].text, "HP: 15.0/100.0 (Danger | Alive)");
    assert!(lines[5].text.contains("Cutscene | .cam None"));
    assert!(lines[6].text.contains("FOG: .fcl None"));
    assert_eq!(lines[7].text, "AUD: BGM p00 None | SE: None");
}

#[test]
fn truncates_excess_outdoor_tiles_and_se_ids_cleanly() {
    let mut snap = sample_forest_snapshot();
    snap.loaded_outdoor_tiles = (1..=9).map(|i| format!("ca{i:02}")).collect();
    snap.playing_ambient_se_ids = vec![0x3E80, 0x4268, 0x4269, 0x44C6, 0x465A, 0x4DB8, 0x9C86];
    snap.camera_mode = PlaytestCameraMode::OverTheShoulder { shoulder: "Right" };

    let lines = snap.format_lines();
    assert_eq!(
        lines[2].text,
        "TILES (9): ca01, ca02, ca03, ca04, ca05, ca06, +3"
    );
    assert!(lines[5].text.contains("OTS (Right)"));
    assert_eq!(
        lines[7].text,
        "AUD: BGM p04 bgm_101.aix | SE: 0x3E80, 0x4268, 0x4269, 0x44C6, 0x465A, +2"
    );
}

#[test]
fn handles_non_finite_frame_time_and_non_stage_test_room() {
    let mut snap = sample_forest_snapshot();
    snap.stage_id = None;
    snap.stage_name = "Synthetic Fog Runway".to_string();
    snap.room_id = String::new();
    snap.camera_mode = PlaytestCameraMode::FirstPerson;
    snap.frame_time_ms = f32::NAN;

    assert_eq!(snap.fps(), 0.0);
    let lines = snap.format_lines();
    assert!(lines[0].text.contains("FPS:   0.0 ( 0.0ms)"));
    assert_eq!(lines[1].text, "STG: Synthetic Fog Runway | ROOM: none");
    assert!(lines[5].text.contains("| FPS |"));
}

#[test]
fn formats_player_hp_tiers_and_death_states() {
    let mut snap = sample_forest_snapshot();
    snap.player_hp = 50.0;
    assert_eq!(snap.format_lines()[4].text, "HP: 50.0/100.0 (Fine | Alive)");

    snap.player_hp = 45.0;
    assert_eq!(
        snap.format_lines()[4].text,
        "HP: 45.0/100.0 (Caution | Alive)"
    );

    snap.player_hp = 25.0;
    assert_eq!(
        snap.format_lines()[4].text,
        "HP: 25.0/100.0 (Danger | Alive)"
    );

    snap.player_hp = f32::NAN;
    assert_eq!(snap.format_lines()[4].text, "HP: 0.0/100.0 (Dead | Alive)");

    snap.player_hp = 0.0;
    snap.player_life_state = PlaytestPlayerLifeState::Dying;
    assert_eq!(snap.format_lines()[4].text, "HP: 0.0/100.0 (Dead | Dying)");

    snap.player_life_state = PlaytestPlayerLifeState::Dead;
    assert_eq!(snap.format_lines()[4].text, "HP: 0.0/100.0 (Dead | Dead)");
}

#[test]
fn formats_active_dev_assists_line_only_when_non_empty() {
    let mut snap = sample_forest_snapshot();
    assert!(!snap
        .format_lines()
        .iter()
        .any(|l| l.text.starts_with("ASSISTS:")));

    snap.active_dev_assists = vec!["SKEL".to_string(), "FF:4x".to_string(), "OHK".to_string()];
    let lines = snap.format_lines();
    assert_eq!(lines.last().unwrap().text, "ASSISTS: [SKEL] [FF:4x] [OHK]");
}
