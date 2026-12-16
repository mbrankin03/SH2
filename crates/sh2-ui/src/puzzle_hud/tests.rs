//! Deterministic golden-vector, retail-asset, and Layer 4 visual proof tests for
//! `sh2-ui::puzzle_hud` (`SH2-350`).

use std::path::PathBuf;

use sh2_core::events::stage_programs::ActivePuzzleHudSnapshot;
use sh2_core::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use crate::font::TextRasterizer;

use super::{
    draw_elevator_panel_hud, draw_puzzle_hud, elevator_cursor_ps2_pos, gs_tint_to_rgba,
    puzzle_cursor_spec, CutawayCursorRect, BRIEFCASE_DRUM_CENTERS, CARSOL_TEX_PATH,
    COIN_DESK_CENTERS, HOSPITAL_ELEVATOR_BTN_CENTERS, HOSPITAL_KEYPAD_CENTERS,
    HOTEL_ELEVATOR_BTN_CENTERS, LOUISE_BOX_KEYPAD_CENTERS, LOUISE_BOX_WHEEL_CENTERS,
    PS2_GS_TINT_GRAY, PS2_GS_TINT_GREEN, QUIZ_CHEST_CENTERS, ROACH_KEYPAD_CENTERS,
};

fn count_opaque_pixels(rast: &TextRasterizer) -> usize {
    rast.pixels
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|px| px[3] > 0)
        .count()
}

fn synthetic_carsol_sheet() -> (Vec<u8>, usize, usize) {
    let w = 256usize;
    let h = 128usize;
    let mut rgba = vec![0u8; w * h * 4];
    // Populate the exact `CARSOL_POINTER_UV` region (`x = 96..144, y = 64..128`) with a visible
    // neutral-gray pointer triangle so tinting & placement tests run without disk assets.
    for y in 64..128 {
        let dy = y - 64;
        for x in 96..144 {
            let dx = x - 96;
            if dx <= dy && dx < 36 {
                let ofs = (y * w + x) * 4;
                rgba[ofs] = 200;
                rgba[ofs + 1] = 200;
                rgba[ofs + 2] = 200;
                rgba[ofs + 3] = 255;
            }
        }
    }
    (rgba, w, h)
}

fn retail_game_root() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ];
    candidates
        .into_iter()
        .find(|p| p.join("data/pic/etc/carsol.tex").is_file())
}

fn save_preview_png_if_requested(rast: &TextRasterizer, filename: &str) {
    if let Ok(dir) = std::env::var("SH2_PREVIEW_OUT") {
        let _ = std::fs::create_dir_all(&dir);
        let out_path = std::path::Path::new(&dir).join(filename);
        let mut img = image::RgbaImage::new(rast.width as u32, rast.height as u32);
        for (idx, px) in rast.pixels.as_chunks::<4>().0.iter().enumerate() {
            let x = (idx % rast.width) as u32;
            let y = (idx / rast.width) as u32;
            img.put_pixel(x, y, image::Rgba([px[0], px[1], px[2], 255]));
        }
        img.save(&out_path).expect("save visual proof PNG");
    }
}

#[test]
fn gs_tint_to_rgba_matches_fun_004a2a50_palette() {
    // `FUN_004a2a50` (`0x004a2e29..0x004a2e78`): `0x80` = unity PS2 GS modulation.
    assert_eq!(gs_tint_to_rgba(0x0080_8080, 255), [255, 255, 255, 255]); // Gray
    assert_eq!(gs_tint_to_rgba(0x0060_6080, 255), [192, 192, 255, 255]); // Blue
    assert_eq!(gs_tint_to_rgba(0x0080_6060, 255), [255, 192, 192, 255]); // Red
    assert_eq!(gs_tint_to_rgba(0x0060_8060, 255), [192, 255, 192, 255]); // Green
}

#[test]
fn cutaway_cursor_rect_maps_ps2_bounds_for_1280x720() {
    let rect = CutawayCursorRect::for_ps2_4x3_viewport(1280, 720);
    // 4:3 pillarbox inside 1280x720: active canvas is x=[160..1120], y=[0..720].
    let (lx, ty) = rect.map_ps2_point(-256.0, -192.0);
    let (rx, by) = rect.map_ps2_point(256.0, 192.0);
    assert!((lx - 160.0).abs() < 1e-3);
    assert!((ty - 0.0).abs() < 1e-3);
    assert!((rx - 1120.0).abs() < 1e-3);
    assert!((by - 720.0).abs() < 1e-3);
}

#[test]
fn elevator_cursor_positions_match_sh2pc_button_tables() {
    let mut hsp =
        MultiFloorElevatorPanel::new(ElevatorKind::HospitalNormal, ElevatorFloor::Floor3, false);
    // Available floors: [Roof, Floor3, Floor2, Floor1]. `hsp/p_h_elevator.tex` has [3, 2, 1, <|>],
    // so `Roof` (index 0) points to the topmost floor button `3` rather than `<|>` Door Open.
    assert_eq!(
        elevator_cursor_ps2_pos(&hsp),
        HOSPITAL_ELEVATOR_BTN_CENTERS[0]
    );
    hsp.move_cursor(1); // Floor3
    assert_eq!(
        elevator_cursor_ps2_pos(&hsp),
        HOSPITAL_ELEVATOR_BTN_CENTERS[0]
    );
    hsp.move_cursor(1); // Floor2
    assert_eq!(
        elevator_cursor_ps2_pos(&hsp),
        HOSPITAL_ELEVATOR_BTN_CENTERS[1]
    );
    hsp.move_cursor(1); // Floor1
    assert_eq!(
        elevator_cursor_ps2_pos(&hsp),
        HOSPITAL_ELEVATOR_BTN_CENTERS[2]
    );

    let mut hsp_ow = MultiFloorElevatorPanel::new(
        ElevatorKind::HospitalOtherworld,
        ElevatorFloor::Floor3,
        false,
    );
    // Available floors: [Floor3, Floor2, Floor1, Basement1].
    assert_eq!(
        elevator_cursor_ps2_pos(&hsp_ow),
        HOSPITAL_ELEVATOR_BTN_CENTERS[0]
    );
    hsp_ow.move_cursor(3); // Basement1 -> `<|>` Door Open (index 3)
    assert_eq!(
        elevator_cursor_ps2_pos(&hsp_ow),
        HOSPITAL_ELEVATOR_BTN_CENTERS[3]
    );

    let mut htl =
        MultiFloorElevatorPanel::new(ElevatorKind::HotelEmployee, ElevatorFloor::Floor2, true);
    // Available floors: [Floor3, Floor2, Floor1, Basement1]
    assert_eq!(elevator_cursor_ps2_pos(&htl), HOTEL_ELEVATOR_BTN_CENTERS[0]);
    htl.move_cursor(1); // Floor2
    assert_eq!(elevator_cursor_ps2_pos(&htl), HOTEL_ELEVATOR_BTN_CENTERS[1]);
    htl.move_cursor(1); // Floor1
    assert_eq!(elevator_cursor_ps2_pos(&htl), HOTEL_ELEVATOR_BTN_CENTERS[2]);
    htl.move_cursor(1); // Basement1
    assert_eq!(elevator_cursor_ps2_pos(&htl), HOTEL_ELEVATOR_BTN_CENTERS[3]);
}

#[test]
fn elevator_panel_hud_renders_carsol_tints_and_cursor_movement_without_placeholders() {
    let (carsol_rgba, cw, ch) = synthetic_carsol_sheet();
    let carsol = Some((carsol_rgba.as_slice(), cw, ch));

    let mut panel_green =
        MultiFloorElevatorPanel::new(ElevatorKind::HotelEmployee, ElevatorFloor::Floor2, true);
    let panel_gray =
        MultiFloorElevatorPanel::new(ElevatorKind::HotelEmployee, ElevatorFloor::Floor2, false);

    let mut r_green = TextRasterizer::new(1280, 720);
    let mut r_gray = TextRasterizer::new(1280, 720);
    draw_elevator_panel_hud(&panel_green, carsol, None, &mut r_green);
    draw_elevator_panel_hud(&panel_gray, carsol, None, &mut r_gray);

    let green_px = count_opaque_pixels(&r_green);
    // Authentic `24x32` PS2 cursor scaled to 1280x720 (`45x60` = 2,700 px max), never a huge
    // >20,000 px procedural dark-slate box!
    assert!(
        (400..=3_000).contains(&green_px),
        "expected compact carsol.tex pointer pixel count, got {green_px}"
    );
    assert_ne!(
        r_green.pixels, r_gray.pixels,
        "SH2:EE Green cursor tint must visually differ from Vanilla Gray tint"
    );

    panel_green.move_cursor(1);
    let mut r_moved = TextRasterizer::new(1280, 720);
    draw_elevator_panel_hud(&panel_green, carsol, None, &mut r_moved);
    assert_ne!(
        r_green.pixels, r_moved.pixels,
        "Moving elevator cursor must shift the carsol.tex pointer to the next floor button"
    );

    // Without carsol.tex loaded, draw nothing (zero procedural fallback rectangles).
    let mut r_none = TextRasterizer::new(1280, 720);
    draw_elevator_panel_hud(&panel_green, None, None, &mut r_none);
    assert_eq!(count_opaque_pixels(&r_none), 0);
}

#[test]
fn puzzle_cursor_specs_match_sh2pc_tables_and_omit_non_cursor_puzzles() {
    assert_eq!(
        puzzle_cursor_spec(&ActivePuzzleHudSnapshot::CoinDesk {
            cursor_slot: 2,
            selected_coin_id: 50,
            placed: [0; 5],
        }),
        Some((COIN_DESK_CENTERS[2], PS2_GS_TINT_GRAY))
    );
    assert_eq!(
        puzzle_cursor_spec(&ActivePuzzleHudSnapshot::HospitalKeypad {
            cursor: 4,
            digits: [7, 3, 3, 0],
        }),
        Some((HOSPITAL_KEYPAD_CENTERS[4], PS2_GS_TINT_GREEN))
    );
    assert_eq!(
        puzzle_cursor_spec(&ActivePuzzleHudSnapshot::RoachKeypad {
            cursor: 6,
            entered_len: 2,
            lit_buttons: [1, 4, 7],
        }),
        Some((ROACH_KEYPAD_CENTERS[6], PS2_GS_TINT_GRAY))
    );
    assert_eq!(
        puzzle_cursor_spec(&ActivePuzzleHudSnapshot::LouiseBox {
            wheel_mode: false,
            cursor: 8,
            keypad_digits: [0; 4],
            wheels: [1; 4],
            locks_open: [false; 4],
        }),
        Some((LOUISE_BOX_KEYPAD_CENTERS[8], PS2_GS_TINT_GRAY))
    );
    assert_eq!(
        puzzle_cursor_spec(&ActivePuzzleHudSnapshot::LouiseBox {
            wheel_mode: true,
            cursor: 1,
            keypad_digits: [0; 4],
            wheels: [4, 2, 8, 1],
            locks_open: [false; 4],
        }),
        Some((LOUISE_BOX_WHEEL_CENTERS[1], PS2_GS_TINT_GRAY))
    );
    assert_eq!(
        puzzle_cursor_spec(&ActivePuzzleHudSnapshot::QuizChest {
            row: 1,
            col: 2,
            answers: [3, 1, 0],
        }),
        Some((QUIZ_CHEST_CENTERS[5], PS2_GS_TINT_GRAY))
    );
    assert_eq!(
        puzzle_cursor_spec(&ActivePuzzleHudSnapshot::BriefcaseDrums {
            cursor: 3,
            letters: *b"open",
            hint_word: Some("open"),
        }),
        Some((BRIEFCASE_DRUM_CENTERS[3], PS2_GS_TINT_GRAY))
    );

    // Retail `sh2pc.exe` draws NO `FUN_004a2a50` cursor on these 7 puzzles.
    let no_cursor_variants = [
        ActivePuzzleHudSnapshot::SafeDial {
            dial_pos: 14,
            matched_steps: 2,
        },
        ActivePuzzleHudSnapshot::PrisonGallows {
            cursor: 1,
            mounted: [true, false, false],
        },
        ActivePuzzleHudSnapshot::LabyrinthCube {
            plane: 0,
            roll: 2,
            passage_open: true,
            maria_path_open: false,
        },
        ActivePuzzleHudSnapshot::Hangman {
            cursor: 3,
            pull_mode: true,
            pulled: [false; 6],
        },
        ActivePuzzleHudSnapshot::MusicBox {
            cursor: 3,
            selected_item_id: 68,
            seats: [67, 69, 68],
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
    let (carsol_rgba, cw, ch) = synthetic_carsol_sheet();
    let carsol = Some((carsol_rgba.as_slice(), cw, ch));
    for snap in &no_cursor_variants {
        assert_eq!(puzzle_cursor_spec(snap), None);
        let mut rast = TextRasterizer::new(1280, 720);
        draw_puzzle_hud(snap, carsol, None, &mut rast);
        assert_eq!(
            count_opaque_pixels(&rast),
            0,
            "non-cursor puzzle {snap:?} must not draw any procedural banner"
        );
    }
}

#[test]
fn retail_carsol_and_cutaways_render_aligned_visual_proof_snapshots() {
    let Some(root) = retail_game_root() else {
        return;
    };
    let loader = sh2_assets::TextureLoader::new(root.join("data"), Some(root.join("sh2e")));
    let carsol_tex = loader
        .load_texture_for_quality(CARSOL_TEX_PATH, false, false)
        .expect("load vanilla data/pic/etc/carsol.tex");
    assert_eq!((carsol_tex.width, carsol_tex.height), (256, 128));
    let carsol = Some((
        carsol_tex.rgba.as_slice(),
        carsol_tex.width,
        carsol_tex.height,
    ));

    let composite_case =
        |cutaway_rel: &str, out_png: &str, draw_fn: &dyn Fn(&mut TextRasterizer)| {
            let bg = loader
                .load_texture_for_quality(cutaway_rel, false, false)
                .expect("load retail cutaway .tex");
            let mut rast = TextRasterizer::new(1280, 720);
            rast.fill_rect(0, 0, 1280, 720, [0, 0, 0, 255]);
            let rect = CutawayCursorRect::for_ps2_4x3_viewport(1280, 720);
            rast.blit_rgba_subrect_scaled(
                (
                    rect.offset_x,
                    rect.offset_y,
                    rect.offset_x + rect.draw_width,
                    rect.offset_y + rect.draw_height,
                ),
                (0.0, 0.0, 1.0, 1.0),
                &bg.rgba,
                bg.width,
                bg.height,
                1.0,
            );
            let before = rast.pixels.clone();
            draw_fn(&mut rast);
            assert_ne!(
                before, rast.pixels,
                "retail carsol.tex pointer must visibly render over {cutaway_rel}"
            );
            save_preview_png_if_requested(&rast, out_png);
        };

    // 1. Hospital Normal Elevator (3F selected, Blue cursor)
    let mut hsp_elev =
        MultiFloorElevatorPanel::new(ElevatorKind::HospitalNormal, ElevatorFloor::Floor3, true);
    hsp_elev.cursor_index = 1; // Floor3 -> (57, -128)
    composite_case(
        "pic/hsp/p_h_elevator.tex",
        "sh2_350_hospital_elevator.png",
        &|r| {
            draw_elevator_panel_hud(&hsp_elev, carsol, None, r);
        },
    );

    // 2. Hotel Employee Elevator (2F selected, SH2:EE Green cursor)
    let mut htl_elev =
        MultiFloorElevatorPanel::new(ElevatorKind::HotelEmployee, ElevatorFloor::Floor2, true);
    htl_elev.cursor_index = 1; // Floor2 -> (107.0, -30.7)
    composite_case(
        "pic/htl/p_htl_elevator.tex",
        "sh2_350_hotel_elevator.png",
        &|r| {
            draw_elevator_panel_hud(&htl_elev, carsol, None, r);
        },
    );

    // 3. Hospital 3F Keypad (button 5 selected, retail Green cursor)
    let hsp_kp = ActivePuzzleHudSnapshot::HospitalKeypad {
        cursor: 4,
        digits: [7, 3, 3, 0],
    };
    composite_case("pic/hsp/p_panel.tex", "sh2_350_hospital_keypad.png", &|r| {
        draw_puzzle_hud(&hsp_kp, carsol, None, r);
    });

    // 4. Roach Room Keypad (button 5 selected, Gray cursor)
    let roach_kp = ActivePuzzleHudSnapshot::RoachKeypad {
        cursor: 4,
        entered_len: 2,
        lit_buttons: [1, 4, 7],
    };
    composite_case("pic/dls/p_panelrun.tex", "sh2_350_roach_keypad.png", &|r| {
        draw_puzzle_hud(&roach_kp, carsol, None, r);
    });

    // 5. Quiz Chest (Q2-2 selected, Gray cursor)
    let quiz = ActivePuzzleHudSnapshot::QuizChest {
        row: 1,
        col: 1,
        answers: [3, 1, 0],
    };
    composite_case("pic/hsp/p_quiz.tex", "sh2_350_quiz_chest.png", &|r| {
        draw_puzzle_hud(&quiz, carsol, None, r);
    });

    // 6. Room 105 Coin Desk (Hole 2 selected, Gray cursor)
    let coins = ActivePuzzleHudSnapshot::CoinDesk {
        cursor_slot: 2,
        selected_coin_id: 50,
        placed: [51, 0, 50, 0, 52],
    };
    composite_case("pic/apt/p_desk_coin.tex", "sh2_350_coin_desk.png", &|r| {
        draw_puzzle_hud(&coins, carsol, None, r);
    });
}
