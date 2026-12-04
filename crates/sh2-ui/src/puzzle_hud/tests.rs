//! Deterministic rendering tests and Layer 4 visual proof generator for `sh2-ui::puzzle_hud` (`SH2-254`).

use sh2_core::events::stage_programs::ActivePuzzleHudSnapshot;
use sh2_core::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use crate::atlas_font::AtlasFont;
use crate::font::TextRasterizer;

use super::{draw_elevator_panel_hud, draw_puzzle_hud, gs_tint_to_rgba};

fn count_opaque_pixels(rast: &TextRasterizer) -> usize {
    rast.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count()
}

fn save_preview_png_if_requested(rast: &TextRasterizer, filename: &str) {
    if let Ok(dir) = std::env::var("SH2_PREVIEW_OUT") {
        let out_path = std::path::Path::new(&dir).join(filename);
        let mut img = image::RgbaImage::new(rast.width as u32, rast.height as u32);
        let bg = [18.0f32, 20.0, 24.0];
        for (idx, px) in rast.pixels.as_chunks::<4>().0.iter().enumerate() {
            let x = (idx % rast.width) as u32;
            let y = (idx / rast.width) as u32;
            let a = f32::from(px[3]) / 255.0;
            let r = (f32::from(px[0]) * a + bg[0] * (1.0 - a)).round() as u8;
            let g = (f32::from(px[1]) * a + bg[1] * (1.0 - a)).round() as u8;
            let b = (f32::from(px[2]) * a + bg[2] * (1.0 - a)).round() as u8;
            img.put_pixel(x, y, image::Rgba([r, g, b, 255]));
        }
        let _ = img.save(out_path);
    }
}

#[test]
fn gs_tint_to_rgba_matches_fun_004a2a50_palette() {
    // `FUN_004a2a50` (`0x004a2e29..0x004a2e78`): 0x80 = unity PS2 GS modulation.
    assert_eq!(gs_tint_to_rgba(0x0080_8080, 255), [255, 255, 255, 255]); // Gray
    assert_eq!(gs_tint_to_rgba(0x0060_6080, 255), [192, 192, 255, 255]); // Blue
    assert_eq!(gs_tint_to_rgba(0x0080_6060, 255), [255, 192, 192, 255]); // Red
    assert_eq!(gs_tint_to_rgba(0x0060_8060, 255), [192, 255, 192, 255]); // Green
}

#[test]
fn elevator_panel_hud_renders_distinct_cursor_tints_and_floor_movement() {
    let font = AtlasFont::shared(None);
    let mut panel_green =
        MultiFloorElevatorPanel::new(ElevatorKind::HotelEmployee, ElevatorFloor::Floor2, true);
    let panel_gray =
        MultiFloorElevatorPanel::new(ElevatorKind::HotelEmployee, ElevatorFloor::Floor2, false);

    let mut r_green = TextRasterizer::new(1280, 720);
    let mut r_gray = TextRasterizer::new(1280, 720);
    draw_elevator_panel_hud(&panel_green, font, &mut r_green);
    draw_elevator_panel_hud(&panel_gray, font, &mut r_gray);

    assert!(count_opaque_pixels(&r_green) > 20_000);
    assert_ne!(
        r_green.pixels, r_gray.pixels,
        "SH2:EE Green cursor tint must visually differ from Vanilla Gray tint"
    );

    panel_green.move_cursor(1);
    let mut r_moved = TextRasterizer::new(1280, 720);
    draw_elevator_panel_hud(&panel_green, font, &mut r_moved);
    assert_ne!(
        r_green.pixels, r_moved.pixels,
        "Moving elevator cursor must shift the highlighted floor row"
    );

    // Optional Layer 4 visual proof PNG export when `SH2_PREVIEW_OUT` is set.
    save_preview_png_if_requested(&r_green, "sh2_254_elevator_hud.png");
    let _ = panel_gray.cursor_index;
}

#[test]
fn puzzle_hud_renders_all_interactive_variants_deterministically() {
    let font = AtlasFont::shared(None);
    let variants = [
        ActivePuzzleHudSnapshot::Clock {
            hour: 9,
            minute: 10,
        },
        ActivePuzzleHudSnapshot::CoinDesk {
            cursor_slot: 2,
            selected_coin_id: 50,
            placed: [51, 0, 50, 0, 52],
        },
        ActivePuzzleHudSnapshot::SafeDial {
            dial_pos: 14,
            matched_steps: 2,
        },
        ActivePuzzleHudSnapshot::LouiseBox {
            wheel_mode: true,
            cursor: 1,
            keypad_digits: [7, 3, 3, 5],
            wheels: [4, 2, 8, 1],
            locks_open: [true, true, false, true],
        },
        ActivePuzzleHudSnapshot::HospitalKeypad {
            cursor: 4,
            digits: [7, 3, 3, 0],
        },
        ActivePuzzleHudSnapshot::QuizChest {
            row: 1,
            col: 0,
            answers: [3, 1, 0],
        },
        ActivePuzzleHudSnapshot::RoachKeypad {
            cursor: 6,
            entered_len: 2,
            lit_buttons: [1, 4, 7],
        },
        ActivePuzzleHudSnapshot::PrisonGallows {
            cursor: 1,
            mounted: [true, false, false],
        },
        ActivePuzzleHudSnapshot::LabyrinthCube {
            plane: 0,
            roll: 2,
            passage_open: true,
            maria_path_open: true,
        },
        ActivePuzzleHudSnapshot::Hangman {
            cursor: 3,
            pull_mode: true,
            pulled: [false, false, false, false, false, false],
        },
        ActivePuzzleHudSnapshot::MusicBox {
            cursor: 3,
            selected_item_id: 68,
            seats: [67, 69, 68],
        },
        ActivePuzzleHudSnapshot::BriefcaseDrums {
            cursor: 2,
            letters: *b"open",
            hint_word: Some("open"),
        },
        ActivePuzzleHudSnapshot::Room312Vcr {
            has_videotape: true,
        },
        ActivePuzzleHudSnapshot::BaldwinTombstone {
            cursor_board: 2,
            pending_rotation: 1,
            placed: [true, true, false],
        },
    ];

    for (idx, snap) in variants.iter().enumerate() {
        let mut rast = TextRasterizer::new(1280, 720);
        draw_puzzle_hud(snap, font, &mut rast);
        assert!(
            count_opaque_pixels(&rast) > 10_000,
            "Puzzle HUD variant #{idx} ({snap:?}) must draw visible overlay pixels"
        );
        if idx == 4 {
            save_preview_png_if_requested(&rast, "sh2_254_keypad_hud.png");
        }
    }
}
