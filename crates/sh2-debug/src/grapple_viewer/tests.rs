use super::*;

#[test]
fn test_grapple_catalog_integrity() {
    assert!(!GRAPPLE_CATALOG.is_empty());
    for entry in GRAPPLE_CATALOG {
        assert!(!entry.name.is_empty());
        assert!(entry.enemy_clip.fps > 0.0);
        assert!(entry.james_clip.fps > 0.0);
        assert!(entry.enemy_clip.start_frame <= entry.enemy_clip.end_frame);
        assert!(entry.james_clip.start_frame <= entry.james_clip.end_frame);
    }
}

#[test]
fn test_grapple_viewer_navigation_and_variants() {
    let mut viewer = GrappleViewerState::new();
    assert_eq!(viewer.selected_index, 0);
    assert_eq!(viewer.current_entry().creature_id, 6); // Flesh Lips

    viewer.next_entry();
    assert_eq!(viewer.selected_index, 1);
    assert_eq!(viewer.current_entry().creature_id, 9); // Mary Boss Phase 1

    viewer.cycle_enemy_clip();
    assert_ne!(viewer.alt_enemy_clip_idx, 0);

    let orig_idx = viewer.james_catalog_idx;
    viewer.cycle_james_clip();
    assert_ne!(viewer.james_catalog_idx, orig_idx);

    viewer.prev_entry();
    assert_eq!(viewer.selected_index, 0);
    assert_eq!(viewer.alt_enemy_clip_idx, 0);
}

#[test]
fn test_grapple_viewer_playback_and_elevation() {
    let mut viewer = GrappleViewerState::new();
    let initial_y = viewer.james_y_offset;

    viewer.adjust_james_elevation(-50.0);
    assert_eq!(viewer.james_y_offset, initial_y - 50.0);

    viewer.toggle_pause();
    assert!(viewer.is_paused);

    viewer.step_frame(true);
    assert!(viewer.james_time > 0.0);
    assert!(viewer.enemy_time > 0.0);

    viewer.adjust_speed(true);
    assert!(viewer.playback_speed > 1.0);

    viewer.adjust_speed(false);
    assert_eq!(viewer.playback_speed, 1.0);

    viewer.reset_for_current_entry();
    assert_eq!(viewer.james_y_offset, initial_y);
}

#[test]
fn test_stage_anm_source_selection_and_ranges() {
    let mut viewer = GrappleViewerState::new();
    // Encounter 0: Flesh Lips (Hospital 1FW Boss stage overlay: jms_stg_hospital_1fw_b.anm)
    assert_eq!(viewer.current_entry().creature_id, 6);
    assert_eq!(
        viewer.active_james_anm_source(),
        JamesAnmSource::HospitalStage
    );
    assert_eq!(viewer.active_james_clip().start_frame, 245);
    assert_eq!(viewer.active_james_clip().end_frame, 268);

    // Cycle through James clips within HospitalStage ANM file:
    // Next clip in HospitalStage is Initial Choke Grab Hit (230..=244)
    viewer.next_james_clip();
    assert_eq!(
        viewer.active_james_anm_source(),
        JamesAnmSource::HospitalStage
    );
    assert_eq!(viewer.active_james_clip().start_frame, 230);
    assert_eq!(viewer.active_james_clip().end_frame, 244);

    // Test cycle ANM source forward (next in all() after HospitalStage is HotelStage, then Basic)
    viewer.cycle_anm_source(true);
    assert_eq!(viewer.active_james_anm_source(), JamesAnmSource::HotelStage);
    viewer.cycle_anm_source(true);
    assert_eq!(viewer.active_james_anm_source(), JamesAnmSource::Basic);

    // Test free timeline scrub mode
    viewer.toggle_scrub_mode();
    assert!(viewer.is_free_scrubbing);
    let orig_f = viewer.scrub_start_frame;
    viewer.scrub_shift(15);
    assert_eq!(viewer.scrub_start_frame, orig_f + 15);
    viewer.scrub_adjust_window(10);
    assert_eq!(viewer.scrub_window_len, 35);
    viewer.toggle_scrub_mode();
    assert!(!viewer.is_free_scrubbing);

    // Encounter 1: Mary Final Boss (Phase 1: 272..=286 in jms_stg_end_recovery.anm)
    viewer.next_entry();
    assert_eq!(viewer.current_entry().creature_id, 9);
    assert_eq!(viewer.active_james_anm_source(), JamesAnmSource::HotelStage);
    assert_eq!(viewer.active_james_clip().start_frame, 272);
    assert_eq!(viewer.active_james_clip().end_frame, 286);

    // Encounter 2: Mary Final Boss (Phase 2: 218..=241 in jms_stg_end_recovery.anm)
    viewer.next_entry();
    assert_eq!(viewer.current_entry().creature_id, 9);
    assert_eq!(viewer.active_james_anm_source(), JamesAnmSource::HotelStage);
    assert_eq!(viewer.active_james_clip().start_frame, 218);
    assert_eq!(viewer.active_james_clip().end_frame, 241);

    // Encounter 3: Pyramid Head (Apartments Staircase ANM: 455..=478)
    viewer.next_entry();
    assert_eq!(viewer.current_entry().creature_id, 4);
    assert_eq!(viewer.active_james_anm_source(), JamesAnmSource::ApartStair);
    assert_eq!(viewer.active_james_clip().start_frame, 455);
    assert_eq!(viewer.active_james_clip().end_frame, 478);

    // Encounter 4: Abstract Daddy (Labyrinth East ANM: 313..=336)
    viewer.next_entry();
    assert_eq!(viewer.current_entry().creature_id, 5);
    assert_eq!(viewer.active_james_anm_source(), JamesAnmSource::LabyrinthE);
    assert_eq!(viewer.active_james_clip().start_frame, 313);
    assert_eq!(viewer.active_james_clip().end_frame, 336);
}

#[test]
fn test_grapple_bone_alignment() {
    use sh2_assets::formats::anm::{compute_bind_locals, evaluate_pose, parse_anm};
    use sh2_assets::formats::mdls::parse_mdl;
    use std::path::Path;

    let root = "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2";
    if !Path::new(root).exists() {
        return;
    }

    let load_pose = |mdl_rel: &str, anm_rel: &str, frame: usize| -> Vec<[[f32; 4]; 4]> {
        let mdl_bytes = std::fs::read(format!("{root}/{mdl_rel}")).unwrap();
        let model = parse_mdl(&mdl_bytes).unwrap();
        let bind_locals = compute_bind_locals(&model.parents, &model.initial_matrices);
        let anm_bytes = std::fs::read(format!("{root}/{anm_rel}")).unwrap();
        let anm = parse_anm(&anm_bytes, model.bone_count, &model.parents).unwrap();
        evaluate_pose(&model.parents, &bind_locals, &anm.frames[frame])
    };

    // Verify James neck/head in apart_stair f460 aligns with Flesh Lips feet (ike f95) at PS2_HUGGING_POS[0]
    let jms_stair = load_pose(
        "data/chr/jms/rlll_jms.mdl",
        "data/chr/jms/jms_stg_apart_stair.anm",
        460,
    );
    let jms_hosp = load_pose(
        "data/chr/jms/rlll_jms.mdl",
        "data/chr/jms/jms_stg_hospital_1fw_b.anm",
        250,
    );
    // Frame 460 of apart_stair and frame 250 of hospital_1fw_b are byte-identical (frame +5 of choke loop)
    assert!((jms_stair[8][1][3] - jms_hosp[8][1][3]).abs() < 1e-3);

    let ike_pose = load_pose("data/chr/ike/ike.mdl", "data/chr/ike/ike.anm", 95);
    let ike_foot_world_y = -1550.9032 + ike_pose[13][1][3];
    let jms_chin_y = jms_hosp[15][1][3];
    assert!(
        (ike_foot_world_y - jms_chin_y).abs() < 25.0,
        "Flesh Lips foot world Y ({}) must align with James neck/chin Y ({})",
        ike_foot_world_y,
        jms_chin_y
    );

    // Verify James root lift and Mary's overhead tentacle coil in Mary Boss choke loop (end_recovery f225 + bos f95)
    let jms_mary = load_pose(
        "data/chr/jms/rlll_jms.mdl",
        "data/chr/jms/jms_stg_end_recovery.anm",
        225,
    );
    assert!(
        (jms_mary[0][1][3] - (-602.3)).abs() < 2.0,
        "Mary Boss choke loop lifts James root to -602.3mm, got {}",
        jms_mary[0][1][3]
    );
    let bos_pose = load_pose("data/chr/bos/bos.mdl", "data/chr/bos/bos.anm", 95);
    let bos_tentacle_world_y = -1496.4872 + bos_pose[40][1][3];
    let jms_mary_throat_y = 0.5 * (jms_mary[8][1][3] + jms_mary[15][1][3]);
    assert!(
        (bos_tentacle_world_y - jms_mary_throat_y).abs() < 15.0,
        "Mary tentacle coil world Y ({}) must align with James throat Y ({})",
        bos_tentacle_world_y,
        jms_mary_throat_y
    );

    // Verify Pyramid Head palm Z and Y alignment at PS2_HUGGING_POS[1] = [43.5385, -93.4794, 353.9123]
    let red_pose = load_pose("data/chr/red/red.mdl", "data/chr/red/red.anm", 280);
    let red_palm_world_z = 353.9123 - red_pose[30][2][3];
    assert!(
        red_palm_world_z > 10.0 && red_palm_world_z < 25.0,
        "Pyramid Head palm world Z ({}) must rest flush in front of James throat without clipping",
        red_palm_world_z
    );

    // Verify James forward torso/head lean in Abstract Daddy smother hold (labyrinth_e f320)
    let jms_pap = load_pose(
        "data/chr/jms/rlll_jms.mdl",
        "data/chr/jms/jms_stg_labyrinth_e.anm",
        320,
    );
    let pap_pose = load_pose("data/chr/pap/pap.mdl", "data/chr/pap/pap.anm", 80);
    let pap_arm_world_z = 328.0524 - pap_pose[27][2][3];
    let jms_head_z = jms_pap[8][2][3];
    assert!(
        (pap_arm_world_z - jms_head_z).abs() < 20.0,
        "Abstract Daddy enveloping arm Z ({}) must align with James head Z ({})",
        pap_arm_world_z,
        jms_head_z
    );
}
