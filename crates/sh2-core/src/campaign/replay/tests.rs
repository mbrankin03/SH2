//! Unit tests for `.replay` codec, `mtime = 0` gzip determinism, and `compare_dumps` (`SH2-327`).

use glam::Vec3;
use sh2_assets::CldFile;

use super::*;
use crate::campaign::stage_entry::resolve_canonical_stage_entry_pose;
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;

#[test]
fn replay_recording_roundtrips_json_and_advances_deterministically() {
    let (pos, yaw) = resolve_canonical_stage_entry_pose(18); // Brookhaven Hospital 1F
    let mut rec = CampaignReplayRecorder::start("hospital_1f_walk", 18, pos, yaw);
    for _ in 0..30 {
        rec.push_frame(ReplayInputFrame {
            forward: 1.0,
            run: true,
            ..Default::default()
        });
    }
    let recording = rec.finish();
    let json = serde_json::to_string(&recording).expect("serialize replay");
    let decoded: ReplayRecording = serde_json::from_str(&json).expect("deserialize replay");

    let mut sim_a = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut sim_b = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let out_a = CampaignReplayRunner::run_input_trace(&decoded, &mut sim_a);
    let out_b = CampaignReplayRunner::run_input_trace(&decoded, &mut sim_b);

    assert_eq!(out_a, out_b, "Replay must be bit-for-bit deterministic");
    assert!(out_a.all_transforms_finite);
    assert_eq!(out_a.final_stage_id, 18);
    assert_eq!(out_a.ticks_executed, 30);
    assert!(out_a.rooms_loaded >= 1);
    let moved = (Vec3::from_array(out_a.final_pos_mm) - Vec3::from_array(pos)).length();
    assert!(
        moved > 100.0,
        "Authentic SimulationCore::tick() should advance James forward (moved={moved:.1} mm)"
    );
}

#[test]
fn waypoint_script_steers_via_simulation_tick_and_respects_cld_walls() {
    let (start, _) = resolve_canonical_stage_entry_pose(40); // Lakeview Hotel 1F
    let wp1 = [start[0] + 600.0, start[1], start[2]];
    let wp2 = [start[0] + 600.0, start[1], start[2] + 600.0];
    let script = vec![
        WaypointGoal {
            label: "Hotel Lobby East".to_string(),
            target_pos_mm: wp1,
            tolerance_mm: 120.0,
            press_action_on_arrival: false,
            max_ticks: 240,
            expected_stage_after: Some(40),
        },
        WaypointGoal {
            label: "Hotel Lobby North".to_string(),
            target_pos_mm: wp2,
            tolerance_mm: 120.0,
            press_action_on_arrival: true,
            max_ticks: 240,
            expected_stage_after: Some(40),
        },
    ];

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let outcome = CampaignReplayRunner::run_waypoint_script(40, Some(start), &script, &mut sim);
    assert_eq!(outcome.failure_reason, None);
    assert_eq!(outcome.waypoints_reached, 2);
    assert_eq!(outcome.final_stage_id, 40);

    // Verify .cld wall collision actually blocks a waypoint placed outside a synthetic room.
    let mut walled_sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let cld = CldFile::create_synthetic_room(2_000.0, 2_000.0, 2_500.0, 0.0, 0.0);
    walled_sim.collision = crate::collision::CollisionWorld::from_cld(&cld);
    let blocked_script = vec![WaypointGoal {
        label: "Beyond Room Wall".to_string(),
        target_pos_mm: [4_000.0, 0.0, 0.0],
        tolerance_mm: 100.0,
        press_action_on_arrival: false,
        max_ticks: 180,
        expected_stage_after: None,
    }];
    let blocked = CampaignReplayRunner::run_waypoint_script(
        40,
        Some([0.0, 0.0, 0.0]),
        &blocked_script,
        &mut walled_sim,
    );
    assert!(
        blocked.failure_reason.is_some(),
        "CLD wall must block waypoint replay from walking through solid walls"
    );
    assert!(
        blocked.final_pos_mm[0] < 1_500.0,
        "Player must stay bounded inside room wall, got x={}",
        blocked.final_pos_mm[0]
    );
}

#[test]
fn gzip_state_dump_sets_mtime_zero_and_roundtrips_byte_identically() {
    let dump = ReplayStateDump {
        schema_version: STATE_DUMP_SCHEMA_VERSION,
        route_name: "unit_gzip_test".to_string(),
        start_stage_id: 2,
        seed: 0x3270_0001,
        ticks: vec![TickStateSnapshot {
            tick: 0,
            stage_id: 2,
            room_id: "er01".to_string(),
            phase: "ActiveGameplay".to_string(),
            player_pos_mm: [1.0, 0.0, -2.0],
            player_yaw_rad: 0.5,
            player_hp: 100.0,
            floor_material: "Concrete".to_string(),
            camera_slot: Some(0),
            camera_eye_mm: [0.0, -1700.0, -3000.0],
            camera_target_mm: [0.0, -1700.0, 0.0],
            flashlight_on: false,
            radio_on: false,
            enemies: vec![],
            event_flags_set: vec![32, 33],
            inventory: vec![(20, 1), (21, 1)],
        }],
    };

    let gz_a = encode_dump_gzip(&dump).expect("encode gzip A");
    let gz_b = encode_dump_gzip(&dump).expect("encode gzip B");
    assert_eq!(gz_a, gz_b, "gzip encoding must be byte-identical");
    assert!(gz_a.len() >= 10, "gzip header must be at least 10 bytes");
    // RFC 1952 header: bytes 0..2 = magic 0x1f 0x8b, bytes 4..8 = MTIME (must be 0), byte 9 = OS (3).
    assert_eq!(&gz_a[0..2], &[0x1f, 0x8b]);
    assert_eq!(&gz_a[4..8], &[0, 0, 0, 0], "gzip mtime must be 0");
    assert_eq!(gz_a[9], 3, "gzip OS byte must be Unix (3)");

    let decoded = decode_dump_gzip(&gz_a).expect("decode gzip");
    assert_eq!(decoded, dump);
}

#[test]
fn compare_dumps_pinpoints_exact_tick_and_field_for_pos_flags_inventory_and_enemies() {
    let base_tick = |tick: u64| TickStateSnapshot {
        tick,
        stage_id: 18,
        room_id: "hp01".to_string(),
        phase: "ActiveGameplay".to_string(),
        player_pos_mm: [100.0, 0.0, 200.0],
        player_yaw_rad: 0.0,
        player_hp: 100.0,
        floor_material: "Tile".to_string(),
        camera_slot: Some(2),
        camera_eye_mm: [0.0, -1700.0, -3000.0],
        camera_target_mm: [0.0, -1700.0, 0.0],
        flashlight_on: true,
        radio_on: true,
        enemies: vec![EnemyTickSnapshot {
            id: 1,
            species: "Nurse".to_string(),
            hp: 400.0,
            endurance: 100.0,
            pos_mm: [0.0, 0.0, 1600.0],
            yaw_rad: std::f32::consts::PI,
            is_dead: false,
            is_sleeping: false,
            is_grappling: false,
            state_tag: "Idle".to_string(),
        }],
        event_flags_set: vec![10, 20],
        inventory: vec![(3, 1), (13, 30)],
    };

    let baseline = ReplayStateDump {
        schema_version: STATE_DUMP_SCHEMA_VERSION,
        route_name: "diff_test".to_string(),
        start_stage_id: 18,
        seed: 1,
        ticks: vec![base_tick(0), base_tick(1), base_tick(2)],
    };

    assert!(compare_dumps(&baseline, &baseline).is_identical());

    let mut flag_mut = baseline.clone();
    flag_mut.ticks[2].event_flags_set.push(42);
    let flag_rep = compare_dumps(&baseline, &flag_mut);
    let div = flag_rep.first_divergence.expect("expected flag divergence");
    assert_eq!(div.tick, 2);
    assert_eq!(div.field, "event_flags[42]");
    assert_eq!(div.baseline_value, "false");
    assert_eq!(div.candidate_value, "true");

    let mut enemy_mut = baseline.clone();
    enemy_mut.ticks[1].enemies[0].hp = 350.0;
    let enemy_rep = compare_dumps(&baseline, &enemy_mut);
    let div = enemy_rep
        .first_divergence
        .expect("expected enemy hp divergence");
    assert_eq!(div.tick, 1);
    assert_eq!(div.field, "enemies[0].hp");

    let mut inv_mut = baseline.clone();
    inv_mut.ticks[1].inventory = vec![(3, 1), (13, 29)];
    let inv_rep = compare_dumps(&baseline, &inv_mut);
    let div = inv_rep
        .first_divergence
        .expect("expected inventory divergence");
    assert_eq!(div.tick, 1);
    assert_eq!(div.field, "inventory[item_id=13]");
}

#[test]
fn snapshot_finiteness_checks_camera_target_and_enemy_fields_and_rejects_future_format_version() {
    let mut snap = TickStateSnapshot {
        tick: 0,
        stage_id: 18,
        room_id: "hp01".to_string(),
        phase: "ActiveGameplay".to_string(),
        player_pos_mm: [0.0, 0.0, 0.0],
        player_yaw_rad: 0.0,
        player_hp: 100.0,
        floor_material: "Tile".to_string(),
        camera_slot: Some(0),
        camera_eye_mm: [0.0, -1700.0, -3000.0],
        camera_target_mm: [0.0, -1700.0, 0.0],
        flashlight_on: false,
        radio_on: false,
        enemies: vec![EnemyTickSnapshot {
            id: 1,
            species: "Nurse".to_string(),
            hp: 400.0,
            endurance: 100.0,
            pos_mm: [0.0, 0.0, 1600.0],
            yaw_rad: std::f32::consts::PI,
            is_dead: false,
            is_sleeping: false,
            is_grappling: false,
            state_tag: "Idle".to_string(),
        }],
        event_flags_set: vec![],
        inventory: vec![],
    };
    assert!(snap.all_floats_finite());

    snap.camera_target_mm[1] = f32::NAN;
    assert!(!snap.all_floats_finite());
    snap.camera_target_mm[1] = -1700.0;
    assert!(snap.all_floats_finite());

    snap.enemies[0].hp = f32::INFINITY;
    assert!(!snap.all_floats_finite());

    // Reject unknown future format_version on load_from_file.
    let tmp =
        std::env::temp_dir().join(format!("sh2_327_future_ver_{}.replay", std::process::id()));
    let mut future_rec = find_built_in_route("er01_restroom_explore")
        .expect("built-in route")
        .recording;
    future_rec.format_version = REPLAY_FORMAT_VERSION + 1;
    future_rec.save_to_file(&tmp).expect("write future replay");
    let err = ReplayRecording::load_from_file(&tmp).expect_err("must reject future format_version");
    assert!(
        matches!(err, ReplayError::InvalidSpec(_)),
        "expected InvalidSpec, got {err:?}"
    );
    let _ = std::fs::remove_file(&tmp);
}
