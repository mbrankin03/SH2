//! Unit and headless PNG visual verification tests for the Ending Tracker HUD (`SH2-74`).

use std::path::PathBuf;

use sh2_core::config::EndingTrackerMode;
use sh2_core::endings::{
    build_ending_breakdown, ClearEndKind, EndingPointTracker, PlayingInfo, PredictedEnding,
    FLAG_BLUE_GEM_HOSPITAL_GARDEN, FLAG_BLUE_GEM_TOLUCA_DOCK, FLAG_HOSPITAL_ROOF_DIARY,
    FLAG_HOSPITAL_S3_MARIA_SECOND_CHECK, FLAG_MARIA_WRONG_DIRECTION,
    FLAG_NEELYS_BAR_SECOND_MESSAGE, FLAG_SPAWN_BLUE_GEM, FLAG_SPAWN_DOG_KEY, ITEM_BLUE_GEM,
    ITEM_BOOK_LOST_MEMORIES, ITEM_DOG_KEY, ITEM_OBSIDIAN_GOBLET, ITEM_WHITE_CHRISM,
};
use sh2_core::events::EventFlags;

use super::{draw_ending_tracker, draw_ending_tracker_at, measure_ending_tracker};
use crate::font::TextRasterizer;

fn sample_rich_breakdown() -> sh2_core::endings::EndingPredictionBreakdown {
    let tracker = EndingPointTracker {
        low_hp_weighted_secs: 142.5,  // > 60s (+1 W), climbing toward 240s
        overheal_ratio_sum: 2.35,     // > 2.0 (+1 L)
        maria_close_secs: 645.0,      // > 600s (+1 M)
        maria_far_secs: 110.0,        // < 300s
        maria_bump_count: 2,          // < 3 (+1 M)
        mary_item_examine_count: 1,   // < 2
        angelas_knife_examined: true, // Flag 630 (+1 W)
        ..Default::default()
    };

    let playing = PlayingInfo {
        clear_end_kind: ClearEndKind(ClearEndKind::LEAVE), // +1 M, +1 W bias
        battle_level: 2, // Normal (Maria HP scale 80.0 -> 50% = 40.0)
        jms_damage_total: 250.0,
        mar_damage_by_enemy: 4.0, // 1.6% < 3% (+1 M)
        mar_damage_by_jms: 8.0,   // > 0 (-1 M)
        ..Default::default()
    };

    let mut flags = EventFlags::new();
    flags.set(FLAG_HOSPITAL_ROOF_DIARY, true);
    flags.set(FLAG_NEELYS_BAR_SECOND_MESSAGE, true);
    flags.set(FLAG_HOSPITAL_S3_MARIA_SECOND_CHECK, true);
    flags.set(FLAG_MARIA_WRONG_DIRECTION, true);
    flags.set(FLAG_SPAWN_DOG_KEY, true);
    flags.set(FLAG_SPAWN_BLUE_GEM, true);
    flags.set(FLAG_BLUE_GEM_HOSPITAL_GARDEN, true);
    flags.set(FLAG_BLUE_GEM_TOLUCA_DOCK, true);

    let items = [
        ITEM_WHITE_CHRISM,
        ITEM_BOOK_LOST_MEMORIES,
        ITEM_OBSIDIAN_GOBLET,
        ITEM_DOG_KEY,
        ITEM_BLUE_GEM,
    ];
    build_ending_breakdown(&tracker, &playing, &flags, &items)
}

#[test]
fn off_mode_draws_nothing() {
    let breakdown = sample_rich_breakdown();
    assert_eq!(
        measure_ending_tracker(&breakdown, EndingTrackerMode::Off, 1),
        (0, 0)
    );
    let mut r = TextRasterizer::new(640, 360);
    let rect = draw_ending_tracker(&breakdown, EndingTrackerMode::Off, &mut r);
    assert_eq!(rect.width, 0);
    assert_eq!(rect.height, 0);
}

#[test]
fn minimal_and_detailed_are_high_contrast_over_black_and_white() {
    let breakdown = sample_rich_breakdown();
    // L=5, M=7, W=7; Leave seen (`0x01`), Maria unseen -> Maria wins tie (`0x00576693`).
    assert_eq!(breakdown.predicted_ending, PredictedEnding::Maria);

    for mode in [EndingTrackerMode::Minimal, EndingTrackerMode::Detailed] {
        for (label, bg) in [
            ("black", [0u8, 0, 0, 255]),
            ("white", [255u8, 255, 255, 255]),
        ] {
            let mut r = TextRasterizer::new(1280, 720);
            r.fill_rect(0, 0, 1280, 720, bg);
            let rect = draw_ending_tracker(&breakdown, mode, &mut r);
            assert!(rect.width > 160, "{mode:?}/{label}: width {}", rect.width);
            assert!(rect.height > 30, "{mode:?}/{label}: height {}", rect.height);
            assert!(rect.x + rect.width <= 1280);
            assert!(rect.y + rect.height <= 720);

            let mut bright_px = 0usize;
            let mut dark_px = 0usize;
            for py in rect.y..rect.y + rect.height {
                for px in rect.x..rect.x + rect.width {
                    let o = (py * r.width + px) * 4;
                    let lum = (u32::from(r.pixels[o])
                        + u32::from(r.pixels[o + 1])
                        + u32::from(r.pixels[o + 2]))
                        / 3;
                    if lum >= 135 {
                        bright_px += 1;
                    } else if lum <= 70 {
                        dark_px += 1;
                    }
                }
            }
            assert!(
                bright_px > 200,
                "{mode:?}/{label}: expected legible bright pixels, got {bright_px}"
            );
            assert!(
                dark_px > 1000,
                "{mode:?}/{label}: expected dark backdrop contrast, got {dark_px}"
            );
        }
    }
}

#[test]
fn clips_safely_on_tiny_buffers_without_panicking() {
    let breakdown = sample_rich_breakdown();
    let mut tiny = TextRasterizer::new(40, 24);
    let rect = draw_ending_tracker_at(&breakdown, EndingTrackerMode::Detailed, 0, 0, 1, &mut tiny);
    assert!(rect.width <= 40);
    assert!(rect.height <= 24);

    let mut zero = TextRasterizer::new(0, 0);
    let zrect = draw_ending_tracker(&breakdown, EndingTrackerMode::Minimal, &mut zero);
    assert_eq!(zrect.width, 0);
    assert_eq!(zrect.height, 0);
}

#[test]
fn render_ending_tracker_visual_proof_pngs_when_requested() {
    let Ok(out_dir) = std::env::var("SH2_ENDING_TRACKER_PROOF_DIR") else {
        return;
    };
    let out_dir = PathBuf::from(out_dir);
    std::fs::create_dir_all(&out_dir).expect("create proof dir");

    let breakdown = sample_rich_breakdown();

    for (mode, filename) in [
        (EndingTrackerMode::Minimal, "sh2_74_minimal.png"),
        (EndingTrackerMode::Detailed, "sh2_74_detailed.png"),
    ] {
        // Render over a simulated Silent Hill 2 foggy dusk gradient backdrop (1280x720)
        // so both dark-room and bright-fog contrast are clearly verifiable.
        let (w, h) = (1280usize, 720usize);
        let mut r = TextRasterizer::new(w, h);
        for py in 0..h {
            let t = py as f32 / h as f32;
            let base = (120.0 * (1.0 - t) + 18.0 * t) as u8;
            let row_col = [base, base.saturating_add(4), base.saturating_add(8), 255];
            r.fill_rect(0, py, w, 1, row_col);
        }
        let rect = draw_ending_tracker(&breakdown, mode, &mut r);
        assert!(rect.width > 0 && rect.height > 0);

        let path = out_dir.join(filename);
        image::save_buffer(
            &path,
            &r.pixels,
            w as u32,
            h as u32,
            image::ColorType::Rgba8,
        )
        .expect("save visual proof PNG");
    }
}
