use super::*;
use sh2_debug::{BugReportCategory, BugReportTelemetry};

#[test]
fn renders_bug_reporter_modal_and_toast_cleanly() {
    let mut state = BugReporterModalState::new();
    let telemetry = BugReportTelemetry {
        stage_id: Some(12),
        stage_name: "South Vale East".to_string(),
        room_id: "ca12".to_string(),
        player_pos_mm: [1420.0, 0.0, -8310.0],
        player_yaw_deg: 215.0,
        camera_mode: "PS2 Rail".to_string(),
        camera_cam_slot: Some(14),
        fcl_env_zone: Some(2),
        fog_near_mm: 1800.0,
        fog_far_mm: 18500.0,
        fps: 60.0,
        ..BugReportTelemetry::default()
    };
    state.open(telemetry);
    state.set_screenshot_ready(1920, 1080);
    for ch in "Screen fog band cuts off behind parked van on Lindsey St".chars() {
        state.push_char(ch);
    }

    let (tw, th) = (320u32, 180u32);
    let mut thumb_rgba = vec![0u8; (tw * th * 4) as usize];
    for y in 0..th {
        for x in 0..tw {
            let idx = ((y * tw + x) * 4) as usize;
            let horizon = y < th / 2;
            let fog = ((y as f32 / th as f32) * 90.0) as u8;
            let road = !horizon && x > 95 && x < 225;
            let px = if horizon {
                [
                    110u8.saturating_add(fog / 2),
                    118u8.saturating_add(fog / 2),
                    124u8.saturating_add(fog / 2),
                    255,
                ]
            } else if road {
                [58, 62, 66, 255]
            } else {
                [44, 54, 46, 255]
            };
            thumb_rgba[idx..idx + 4].copy_from_slice(&px);
        }
    }

    let mut modal_ras = TextRasterizer::new(BUG_REPORTER_WIDTH, BUG_REPORTER_HEIGHT);
    draw_bug_reporter_modal_with_thumbnail(&state, Some((&thumb_rgba, tw, th)), &mut modal_ras);
    let non_zero_modal = modal_ras
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count();
    assert_eq!(non_zero_modal, BUG_REPORTER_WIDTH * BUG_REPORTER_HEIGHT);

    let mut toast_ras = TextRasterizer::new(BUG_TOAST_WIDTH, BUG_TOAST_HEIGHT);
    draw_bug_reporter_toast(
        "SAVED #1 [RENDERING]: note_20261203_170000 (+PNG)",
        &mut toast_ras,
    );
    let non_zero_toast = toast_ras
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count();
    assert_eq!(non_zero_toast, BUG_TOAST_WIDTH * BUG_TOAST_HEIGHT);

    if let Ok(out_dir) = std::env::var("SH2_PREVIEW_OUT") {
        let dir = std::path::Path::new(&out_dir);
        let _ = std::fs::create_dir_all(dir);
        let _ = image::save_buffer(
            dir.join("sh2_43_bug_reporter_modal.png"),
            &modal_ras.pixels,
            BUG_REPORTER_WIDTH as u32,
            BUG_REPORTER_HEIGHT as u32,
            image::ColorType::Rgba8,
        );
        let _ = image::save_buffer(
            dir.join("sh2_43_bug_reporter_toast.png"),
            &toast_ras.pixels,
            BUG_TOAST_WIDTH as u32,
            BUG_TOAST_HEIGHT as u32,
            image::ColorType::Rgba8,
        );
    }
}

#[test]
fn hit_test_maps_category_pills_and_note_cursor_positions() {
    let mut state = BugReporterModalState::new();
    state.open(BugReportTelemetry::default());
    for ch in "Hello world".chars() {
        state.push_char(ch);
    }

    // Click first category pill ("RENDERING")
    let hit_cat = hit_test_bug_reporter_modal(
        &state,
        (CAT_PILL_START_X + 10) as f32,
        (CAT_ROW_Y + 8) as f32,
    );
    assert_eq!(
        hit_cat,
        Some(BugReporterHitTarget::Category(BugReportCategory::Rendering))
    );

    // Click start of sentence (x = NOTE_TEXT_X) -> cursor index 0
    let hit_start = hit_test_bug_reporter_modal(&state, NOTE_TEXT_X as f32, NOTE_TEXT_Y as f32);
    assert_eq!(hit_start, Some(BugReporterHitTarget::NoteCursor(0)));

    // Click 5 characters in ("Hello| world") -> cursor index 5
    let hit_mid = hit_test_bug_reporter_modal(
        &state,
        (NOTE_TEXT_X + 5 * NOTE_CHAR_W) as f32,
        NOTE_TEXT_Y as f32,
    );
    assert_eq!(hit_mid, Some(BugReporterHitTarget::NoteCursor(5)));

    // Click far past end of short sentence -> clamps to note_buffer.len()
    let hit_end = hit_test_bug_reporter_modal(&state, 600.0, NOTE_TEXT_Y as f32);
    assert_eq!(hit_end, Some(BugReporterHitTarget::NoteCursor(11)));
}
