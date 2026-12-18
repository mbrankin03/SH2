//! Unit tests for [`ReproQueue`] (`SH2-378`).

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use sh2_core::config::AppConfig;
use sh2_core::modern_camera::{GameplayCameraMode, OtsShoulderSide};

use crate::bug_reporter::{BugReportCategory, BugReportKind};
use crate::repro_queue::{
    parse_repro_camera_mode, ReproQueue, ReproQueueError, REPRO_TELEMETRY_FILENAME,
};

static TEMP_DIR_SEQ: AtomicU64 = AtomicU64::new(0);

fn make_temp_dir(label: &str) -> PathBuf {
    let seq = TEMP_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "sh2_repro_queue_test_{}_{}_{}",
        std::process::id(),
        label,
        seq
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp test dir");
    dir
}

/// Real-schema `SH2-43` `telemetry.json` fixture matching `/reports/2026-12-18/`.
fn sample_real_schema_json(
    report_id: &str,
    timestamp_utc: &str,
    stage_id: u16,
    room_id: &str,
    note: &str,
    camera_mode: &str,
) -> String {
    let mut cfg = AppConfig::default();
    cfg.video.hdr_output = true;
    cfg.controls.ots_shoulder = OtsShoulderSide::Left;
    let options_json = serde_json::to_string(&cfg).expect("serialize AppConfig");
    format!(
        r#"{{
  "report_id": "{report_id}",
  "timestamp_utc": "{timestamp_utc}",
  "kind": "playtest_note",
  "category": "rendering",
  "note": "{note}",
  "stage_id": {stage_id},
  "stage_name": "Apartments Lobby & Stairwells",
  "room_id": "{room_id}",
  "loaded_tiles": [],
  "player_pos_mm": [-60152.35, -2410.0, -19304.838],
  "player_yaw_deg": 145.38255,
  "floor_material": "Concrete",
  "player_hp": 82.0,
  "player_max_hp": 100.0,
  "player_life_state": "Alive",
  "active_anim_index": 1,
  "active_anim_frame": 2.875,
  "camera_mode": "{camera_mode}",
  "camera_eye_mm": [-59300.0, -4030.3652, -19900.0],
  "camera_cam_slot": 7,
  "fcl_env_zone": null,
  "fog_near_mm": 3000.0,
  "fog_far_mm": 8000.0,
  "bgm_page": 12,
  "bgm_track": "apart/bgm_125.aix",
  "playing_se_ids": [],
  "active_cutscene": null,
  "active_test_room": "ObservationDeck",
  "in_game_active": true,
  "fps": 239.99,
  "frame_time_ms": 4.16,
  "present_mode": "AutoVsync",
  "gpu_adapter": "NVIDIA GeForce RTX 4080",
  "gpu_driver": "NVIDIA",
  "gpu_driver_info": "620.85.02",
  "wgpu_backend": "Vulkan",
  "os": "linux",
  "arch": "x86_64",
  "window_size": [3840, 2160],
  "options": {options_json},
  "panic_message": null,
  "panic_location": null
}}"#
    )
}

#[test]
fn loads_single_bundle_directory_and_formats_banner() {
    let root = make_temp_dir("single_bundle");
    let bundle = root.join("note_20261218_001203_memo_screen");
    fs::create_dir_all(&bundle).unwrap();
    fs::write(
        bundle.join(REPRO_TELEMETRY_FILENAME),
        sample_real_schema_json(
            "note_20261218_001203_memo_screen",
            "2026-12-18T00:12:03Z",
            12,
            "ap10",
            "memo screen isn't rendering this full screen",
            "PS2 Rail",
        ),
    )
    .unwrap();

    let queue = ReproQueue::load(&bundle).expect("load single bundle");
    assert_eq!(queue.len(), 1);
    assert!(!queue.is_empty());
    assert_eq!(queue.current_index(), 0);

    let entry = queue.current();
    assert_eq!(entry.stage_id, Some(12));
    assert_eq!(entry.room_id, "ap10");
    assert_eq!(entry.kind, BugReportKind::PlaytestNote);
    assert_eq!(entry.category, BugReportCategory::Rendering);
    assert!((entry.player_pos_mm[0] - (-60152.35)).abs() < 1e-2);
    assert!((entry.player_yaw_deg - 145.38255).abs() < 1e-3);
    assert_eq!(entry.camera_mode, GameplayCameraMode::ClassicPs2Rail);
    assert!(entry.options.is_some());
    assert!(entry.options.as_ref().unwrap().video.hdr_output);
    assert_eq!(
        queue.banner_line(),
        "[1/1] STG 12 (ap10) — memo screen isn't rendering this full screen"
    );

    // Loading the telemetry.json file path directly also works.
    let direct = ReproQueue::load(bundle.join(REPRO_TELEMETRY_FILENAME))
        .expect("load direct telemetry.json");
    assert_eq!(direct.len(), 1);
    assert_eq!(direct.current().room_id, "ap10");

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn loads_session_directory_sorted_chronologically_and_wraps_navigation() {
    let session = make_temp_dir("session_dir");
    // Non-bundle artifacts must be ignored gracefully.
    fs::write(session.join("playtest_notes.md"), "# Notes\n").unwrap();
    fs::create_dir_all(session.join("empty_subdir")).unwrap();

    // Deliberately name folders out of chronological order to prove timestamp_utc sorting.
    let b_late = session.join("a_note_late");
    let b_early = session.join("z_note_early");
    let b_mid = session.join("m_crash_mid");
    for d in [&b_late, &b_early, &b_mid] {
        fs::create_dir_all(d).unwrap();
    }

    fs::write(
        b_late.join(REPRO_TELEMETRY_FILENAME),
        sample_real_schema_json(
            "note_late",
            "2026-12-18T00:26:49Z",
            9,
            "ap104",
            "soft lock leaving PH room",
            "OTS (Left)",
        ),
    )
    .unwrap();
    fs::write(
        b_early.join(REPRO_TELEMETRY_FILENAME),
        sample_real_schema_json(
            "note_early",
            "2026-12-18T00:12:03Z",
            12,
            "ap10",
            "memo screen",
            "PS2 Rail",
        ),
    )
    .unwrap();
    fs::write(
        b_mid.join(REPRO_TELEMETRY_FILENAME),
        r#"{
  "report_id": "crash_mid",
  "timestamp_utc": "2026-12-18T00:16:04Z",
  "kind": "crash",
  "category": "crash",
  "note": "",
  "stage_id": 7,
  "room_id": "ap30",
  "camera_mode": "FPS",
  "panic_message": "index out of bounds"
}"#,
    )
    .unwrap();

    let mut queue = ReproQueue::load(&session).expect("load session dir");
    assert_eq!(queue.len(), 3);
    assert_eq!(queue.current().report_id, "note_early");
    assert_eq!(queue.banner_line(), "[1/3] STG 12 (ap10) — memo screen");

    // Step forward -> crash_mid -> note_late -> wraps to note_early
    let e2 = queue.next();
    assert_eq!(e2.report_id, "crash_mid");
    assert_eq!(e2.kind, BugReportKind::Crash);
    assert_eq!(e2.camera_mode, GameplayCameraMode::FirstPerson);
    assert_eq!(
        queue.banner_line(),
        "[2/3] STG 7 (ap30) — index out of bounds"
    );

    let e3 = queue.next();
    assert_eq!(e3.report_id, "note_late");
    assert_eq!(e3.camera_mode, GameplayCameraMode::OverTheShoulder);
    assert_eq!(e3.ots_shoulder, Some(OtsShoulderSide::Left));
    assert_eq!(
        queue.banner_line(),
        "[3/3] STG 9 (ap104) — soft lock leaving PH room"
    );

    assert_eq!(queue.next().report_id, "note_early");
    assert_eq!(queue.current_index(), 0);

    // Step backward from 0 wraps to last entry (index 2).
    assert_eq!(queue.prev().report_id, "note_late");
    assert_eq!(queue.current_index(), 2);

    // Jump in-bounds & out-of-bounds.
    assert_eq!(
        queue.jump(1).map(|e| e.report_id.as_str()),
        Some("crash_mid")
    );
    assert_eq!(queue.current_index(), 1);
    assert!(queue.jump(99).is_none());
    assert_eq!(queue.current_index(), 1);

    let _ = fs::remove_dir_all(&session);
}

#[test]
fn handles_partial_telemetry_defensively_and_rejects_malformed_or_missing() {
    let root = make_temp_dir("defensive");

    // Missing path -> PathNotFound
    let missing = root.join("does_not_exist");
    assert!(matches!(
        ReproQueue::load(&missing),
        Err(ReproQueueError::PathNotFound { .. })
    ));

    // Empty dir -> EmptyQueue
    let empty = root.join("empty");
    fs::create_dir_all(&empty).unwrap();
    assert!(matches!(
        ReproQueue::load(&empty),
        Err(ReproQueueError::EmptyQueue { .. })
    ));

    // Partial/minimal JSON (including an incomplete legacy `options` block) loads cleanly
    // with safe defaults and `options == None`.
    let partial_dir = root.join("note_partial_bundle");
    fs::create_dir_all(&partial_dir).unwrap();
    fs::write(
        partial_dir.join(REPRO_TELEMETRY_FILENAME),
        r#"{"stage_id": 4, "options": {"video": {"hdr_output": true}}}"#,
    )
    .unwrap();
    let q = ReproQueue::load(&partial_dir).expect("partial JSON should load");
    let e = q.current();
    assert_eq!(e.report_id, "note_partial_bundle");
    assert_eq!(e.stage_id, Some(4));
    assert_eq!(e.room_id, "");
    assert_eq!(e.player_pos_mm, [0.0, 0.0, 0.0]);
    assert_eq!(e.camera_mode, GameplayCameraMode::ClassicPs2Rail);
    assert!(e.options.is_none());
    assert_eq!(q.banner_line(), "[1/1] STG 4 — note_partial_bundle");

    // Malformed JSON -> InvalidTelemetry
    let bad_dir = root.join("note_bad_json");
    fs::create_dir_all(&bad_dir).unwrap();
    fs::write(bad_dir.join(REPRO_TELEMETRY_FILENAME), "{ not valid json").unwrap();
    assert!(matches!(
        ReproQueue::load(&bad_dir),
        Err(ReproQueueError::InvalidTelemetry { .. })
    ));

    let _ = fs::remove_dir_all(&root);
}

#[test]
fn parses_camera_modes_and_formats_ascii_hud_lines() {
    assert_eq!(
        parse_repro_camera_mode("PS2 Rail"),
        (GameplayCameraMode::ClassicPs2Rail, None)
    );
    assert_eq!(
        parse_repro_camera_mode("FPS"),
        (GameplayCameraMode::FirstPerson, None)
    );
    assert_eq!(
        parse_repro_camera_mode("OTS (Right)"),
        (
            GameplayCameraMode::OverTheShoulder,
            Some(OtsShoulderSide::Right)
        )
    );
    assert_eq!(
        parse_repro_camera_mode("OTS (Left)"),
        (
            GameplayCameraMode::OverTheShoulder,
            Some(OtsShoulderSide::Left)
        )
    );
    assert_eq!(
        parse_repro_camera_mode("Cutscene"),
        (GameplayCameraMode::ClassicPs2Rail, None)
    );

    let root = make_temp_dir("hud_lines");
    let bundle = root.join("note_long");
    fs::create_dir_all(&bundle).unwrap();
    fs::write(
        bundle.join(REPRO_TELEMETRY_FILENAME),
        sample_real_schema_json(
            "note_long",
            "2026-12-18T00:20:17Z",
            7,
            "ap34",
            "james is trying to track the moths — super long note that should truncate cleanly",
            "FPS",
        ),
    )
    .unwrap();
    let q = ReproQueue::load(&bundle).unwrap();
    let lines = q.hud_banner_lines(40);
    assert_eq!(lines[0], "REPRO [1/1] STG 7 (ap34) [RENDERING]");
    assert!(lines[1].len() <= 40);
    assert!(lines[1].ends_with("..."));
    assert!(lines[1].is_ascii());
    assert!(lines[2].contains("PgUp/PgDn"));

    // Non-ASCII characters in room_id must also be sanitized to printable ASCII in the header.
    let non_ascii_bundle = root.join("note_non_ascii_room");
    fs::create_dir_all(&non_ascii_bundle).unwrap();
    fs::write(
        non_ascii_bundle.join(REPRO_TELEMETRY_FILENAME),
        sample_real_schema_json(
            "note_non_ascii_room",
            "2026-12-18T00:21:00Z",
            7,
            "ap34—é",
            "header sanitize check",
            "PS2 Rail",
        ),
    )
    .unwrap();
    let q_ascii = ReproQueue::load(&non_ascii_bundle).unwrap();
    let ascii_lines = q_ascii.hud_banner_lines(40);
    assert!(ascii_lines[0].is_ascii());
    assert_eq!(ascii_lines[0], "REPRO [1/1] STG 7 (ap34-?) [RENDERING]");

    let _ = fs::remove_dir_all(&root);
}
