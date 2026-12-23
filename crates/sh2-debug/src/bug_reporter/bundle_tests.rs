use super::*;

#[test]
fn write_bundle_creates_all_files_and_appends_session_markdown() {
    let tmp = std::env::temp_dir().join(format!("sh2_bug_report_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);

    let mut options = sh2_core::config::AppConfig::default();
    options.video.fog_quality = sh2_core::config::FogQuality::ClassicPs2;
    options.video.texture_quality = sh2_core::config::WorldTextureQuality::OriginalPs2;
    let telemetry = BugReportTelemetry {
        report_id: "note_20261203_170000".to_string(),
        timestamp_utc: "2026-12-03T17:00:00Z".to_string(),
        kind: BugReportKind::PlaytestNote,
        category: BugReportCategory::Rendering,
        note: "Fog cuts off behind van in ca12".to_string(),
        stage_id: Some(12),
        stage_name: "South Vale East".to_string(),
        room_id: "ca12".to_string(),
        player_pos_mm: [1234.0, 0.0, -5678.0],
        player_yaw_deg: 90.0,
        fps: 60.0,
        frame_time_ms: 16.6,
        gpu_adapter: "Adreno (TM) 740".to_string(),
        gpu_driver: "turnip".to_string(),
        gpu_driver_info: "Mesa 25.0.0-devel".to_string(),
        wgpu_backend: "Vulkan".to_string(),
        options,
        ..BugReportTelemetry::default()
    };

    let fake_png = b"\x89PNG\r\n\x1a\nfake";
    let logs = vec!["[INFO] entered ca12".to_string(), "[WARN] test".to_string()];

    let saved1 = write_bug_report_bundle(&tmp, &telemetry, &logs, Some(fake_png))
        .expect("first bundle write should succeed");
    assert_eq!(
        saved1.report_id,
        "note_20261203_170000_fog_cuts_off_behind_van_in_ca12"
    );
    assert!(saved1.telemetry_path.exists());
    assert!(saved1.logs_path.exists());
    assert!(saved1.note_path.exists());
    assert!(saved1.screenshot_path.as_ref().is_some_and(|p| p.exists()));
    assert!(saved1.session_log_path.exists());

    let note_txt = fs::read_to_string(&saved1.note_path).expect("read note.txt");
    assert!(
        note_txt.contains("Adreno (TM) 740 (Vulkan) [turnip / Mesa 25.0.0-devel]"),
        "note.txt should surface GPU driver & driver_info for quick triage: {note_txt}"
    );

    // Same report_id collision in the same second should auto-suffix `_01`.
    let saved2 = write_bug_report_bundle(&tmp, &telemetry, &logs, None)
        .expect("second bundle write should succeed with unique suffix");
    assert_eq!(
        saved2.report_id,
        "note_20261203_170000_fog_cuts_off_behind_van_in_ca12_01"
    );
    assert!(saved2.screenshot_path.is_none());

    let md = fs::read_to_string(&saved1.session_log_path).expect("read session md");
    assert!(md.contains("Fog cuts off behind van in ca12"));
    assert!(md.contains("note_20261203_170000_fog_cuts_off_behind_van_in_ca12/screenshot.png"));
    assert!(md.contains("note_20261203_170000_fog_cuts_off_behind_van_in_ca12_01/telemetry.json"));

    let parsed: BugReportTelemetry = serde_json::from_str(
        &fs::read_to_string(&saved1.telemetry_path).expect("read telemetry json"),
    )
    .expect("telemetry.json must deserialize cleanly");
    assert_eq!(parsed.room_id, "ca12");
    assert_eq!(parsed.stage_id, Some(12));
    assert_eq!(parsed.gpu_driver, "turnip");
    assert_eq!(parsed.gpu_driver_info, "Mesa 25.0.0-devel");
    assert_eq!(
        parsed.options.video.fog_quality,
        sh2_core::config::FogQuality::ClassicPs2
    );
    assert_eq!(
        parsed.options.video.texture_quality,
        sh2_core::config::WorldTextureQuality::OriginalPs2
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn malformed_and_non_ascii_timestamp_falls_back_safely_without_traversal() {
    let tmp = std::env::temp_dir().join(format!("sh2_bug_report_bad_ts_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);

    for bad_ts in ["../../evil/path", "éééééééééééé", "2026/12/03", "short"] {
        let telemetry = BugReportTelemetry {
            report_id: "note_bad_ts".to_string(),
            timestamp_utc: bad_ts.to_string(),
            ..BugReportTelemetry::default()
        };
        let saved = write_bug_report_bundle(&tmp, &telemetry, &[], None)
            .expect("malformed timestamp should fall back to current UTC date");
        assert!(saved.bundle_dir.starts_with(&tmp));
        assert!(saved.telemetry_path.exists());
    }

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn write_crash_report_bundle_persists_panic_payload_and_location() {
    let tmp = std::env::temp_dir().join(format!("sh2_crash_report_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);

    let saved = write_crash_report_bundle(
        &tmp,
        "simulated index out of bounds",
        Some("crates/sh2-core/src/lib.rs:42:9"),
    )
    .expect("crash report bundle should write cleanly");

    assert!(saved.report_id.starts_with("crash_"));
    assert!(saved.telemetry_path.exists());
    assert!(saved.logs_path.exists());
    assert!(saved.note_path.exists());
    assert!(saved.screenshot_path.is_none());

    let parsed: BugReportTelemetry = serde_json::from_str(
        &fs::read_to_string(&saved.telemetry_path).expect("read crash telemetry"),
    )
    .expect("crash telemetry must deserialize");
    assert_eq!(parsed.kind, BugReportKind::Crash);
    assert_eq!(parsed.category, BugReportCategory::Crash);
    assert_eq!(
        parsed.panic_message.as_deref(),
        Some("simulated index out of bounds")
    );
    assert_eq!(
        parsed.panic_location.as_deref(),
        Some("crates/sh2-core/src/lib.rs:42:9")
    );

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn slugify_note_key_sanitizes_punctuation_traversal_and_caps_length() {
    assert_eq!(
        slugify_note_key("Fog cuts off behind van!"),
        "fog_cuts_off_behind_van"
    );
    assert_eq!(slugify_note_key("   "), "");
    assert_eq!(slugify_note_key("../../etc/passwd"), "etc_passwd");
    let long = slugify_note_key(
        "This is a very long playtest note describing a complex rendering artifact near Neely's Bar",
    );
    assert!(long.len() <= MAX_NOTE_SLUG_LEN);
    assert!(!long.ends_with('_'));
}

#[test]
fn write_bundle_saves_jpeg_bytes_as_screenshot_jpg() {
    let tmp = std::env::temp_dir().join(format!("sh2_bug_report_jpg_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);

    let telemetry = BugReportTelemetry {
        report_id: "note_20261203_182000".to_string(),
        timestamp_utc: "2026-12-03T18:20:00Z".to_string(),
        note: "JPEG test".to_string(),
        ..BugReportTelemetry::default()
    };
    let fake_jpg = b"\xFF\xD8\xFF\xE0fakejpeg";
    let saved = write_bug_report_bundle(&tmp, &telemetry, &[], Some(fake_jpg))
        .expect("jpeg bundle write should succeed");
    let shot = saved.screenshot_path.expect("screenshot path expected");
    assert_eq!(
        shot.file_name().and_then(|n| n.to_str()),
        Some("screenshot.jpg")
    );
    assert!(shot.exists());
    let md = fs::read_to_string(&saved.session_log_path).expect("read md");
    assert!(md.contains("screenshot.jpg"));

    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn format_note_txt_handles_empty_and_partial_gpu_driver_fields() {
    let mut telemetry = BugReportTelemetry {
        gpu_adapter: "RTX 4080".to_string(),
        wgpu_backend: "Vulkan".to_string(),
        ..BugReportTelemetry::default()
    };
    let note_empty = format_note_txt(&telemetry, None);
    assert!(note_empty.contains("RTX 4080 (Vulkan)\n"));
    assert!(!note_empty.contains("RTX 4080 (Vulkan) ["));

    telemetry.gpu_driver = "NVIDIA".to_string();
    let note_driver_only = format_note_txt(&telemetry, None);
    assert!(note_driver_only.contains("RTX 4080 (Vulkan) [NVIDIA]\n"));

    telemetry.gpu_driver_info = "570.124".to_string();
    let note_both = format_note_txt(&telemetry, None);
    assert!(note_both.contains("RTX 4080 (Vulkan) [NVIDIA / 570.124]\n"));
}

#[test]
fn write_bundle_writes_retail_snapshot_json_when_parity_active() {
    use crate::retail_bridge::{
        MirrorDeltaMetrics, MirroredAudio, MirroredCamera, MirroredFog, MirroredSnapshot,
        RetailMirrorPacket, RetailParityBundleData, RETAIL_MIRROR_SCHEMA_VERSION,
    };

    let tmp = std::env::temp_dir().join(format!("sh2_parity_bundle_test_{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);

    let parity = RetailParityBundleData {
        visual_mode: "VANILLA PS2 PARITY (1:1)".to_string(),
        camera_source: "RETAIL CAMERA".to_string(),
        deltas: MirrorDeltaMetrics {
            delta_pos_mm: 0.5,
            delta_cam_eye_mm: 1.2,
            delta_fov_deg: 0.0,
            delta_fog_near_mm: 0.0,
            delta_fog_far_mm: 0.0,
        },
        retail_packet: RetailMirrorPacket {
            schema_version: RETAIL_MIRROR_SCHEMA_VERSION,
            game_version: "V10".to_string(),
            sh2ee_loaded: false,
            snapshot: MirroredSnapshot {
                frame_idx: 42,
                elapsed_ms: 700,
                stage_id: 1,
                room_id: 1,
                event_index: 4,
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
                player_analog_x: 128,
                player: None,
                actors: vec![],
                camera: MirroredCamera {
                    eye_mm: [0.0, -1500.0, 2000.0],
                    target_mm: [0.0, -1200.0, 0.0],
                    angles_xy_rad: [0.0, 0.0],
                    fov: 448.0,
                },
                fog: MirroredFog {
                    near: 800.0,
                    far: 18000.0,
                    active_rgb: 0x0080_8080,
                    base_rgb: 0x0080_8080,
                    speed: 1.0,
                },
                audio: MirroredAudio {
                    bgm_id: 0,
                    se_3d_active_count: 0,
                    se_3d_channels: vec![],
                    se_2d_channels: vec![],
                },
                input: None,
                effect2: vec![],
            },
        },
    };

    let telemetry = BugReportTelemetry {
        report_id: "note_20261223_120000".to_string(),
        timestamp_utc: "2026-12-23T12:00:00Z".to_string(),
        retail_parity: Some(parity.clone()),
        ..BugReportTelemetry::default()
    };

    let saved = write_bug_report_bundle(&tmp, &telemetry, &[], None).expect("write parity bundle");
    let retail_path = saved.bundle_dir.join("retail_snapshot.json");
    assert!(retail_path.is_file(), "retail_snapshot.json must exist");
    let parsed: RetailParityBundleData =
        serde_json::from_str(&fs::read_to_string(&retail_path).expect("read retail_snapshot.json"))
            .expect("parse retail_snapshot.json");
    assert_eq!(parsed, parity);

    let _ = fs::remove_dir_all(&tmp);
}
