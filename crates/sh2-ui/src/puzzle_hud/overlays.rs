//! Interactive puzzle cutaway cursor overlay (`SH2-350`).
//!
//! Replaces procedural dark-slate boxes and debug keyboard prompt banners with the authentic
//! retail `data/pic/etc/carsol.tex` pointer sprite (`SLUS_202.28` `EvSubPictureCursor`
//! `0x001ad010`, `sh2pc.exe` `FUN_004a2a50` `0x004a2a50`) positioned at the exact retail button
//! and slot centers verified from `sh2pc.exe`.
//!
//! Puzzles that have NO `FUN_004a2a50` cursor in retail `sh2pc.exe` (`SafeDial`, `PrisonGallows`,
//! `LabyrinthCube`, `Hangman`, `MusicBox`, `Room312Vcr`, `BaldwinTombstone`) emit nothing here,
//! leaving the authentic retail cutaway `.tex` + `CutawayOverlayEngine` sprites or 3D room
//! completely unobstructed.

use sh2_core::events::stage_programs::ActivePuzzleHudSnapshot;

use crate::font::TextRasterizer;

use super::cursor::{draw_carsol_pointer, CutawayCursorRect, PS2_GS_TINT_GRAY, PS2_GS_TINT_GREEN};

/// Room 105 5-Hole Coin Desk slot centers `(x, y)` in PS2 `[-256..+256]` cutaway space, derived
/// from the midpoints of `sh2pc.exe` `0x00597ce0` `EE_XY` (`cutaway/draw.rs:150-156`, 12.4
/// fixed-point rects over `apt/p_desk_coin.tex`; `0x00598aa0` calls `FUN_004a2a50(0)`).
pub const COIN_DESK_CENTERS: [(f32, f32); 5] = [
    (-164.0625, -10.8125), // Hole 0: [-3160..-2090, -708..362] / 16
    (-78.4375, -9.1875),   // Hole 1: [-1790..-720, -682..388] / 16
    (7.5625, -7.1875),     // Hole 2: [-414..656, -650..420] / 16
    (93.5625, -4.8125),    // Hole 3: [962..2032, -612..458] / 16
    (180.1875, -2.8125),   // Hole 4: [2348..3418, -580..490] / 16
];

/// Brookhaven Hospital 3F Patient Wing 3×3 keypad button centers `(x, y)` in PS2 `[-256..+256]`
/// cutaway space (`sh2pc.exe` `FUN_0058ea40` `0x008d8b28`, 9 × `i32` pairs over `hsp/p_panel.tex`;
/// `0x0058f9e0` / `0x0058ea25` calls `FUN_004a2a50(4)` -> Green tint `0x00608060`).
pub const HOSPITAL_KEYPAD_CENTERS: [(f32, f32); 9] = [
    (-23.0, -23.0), // 1
    (-4.0, -23.0),  // 2
    (17.0, -22.0),  // 3
    (-24.0, 12.0),  // 4
    (-4.0, 13.0),   // 5
    (16.0, 13.0),   // 6
    (-24.0, 48.0),  // 7
    (-4.0, 49.0),   // 8
    (16.0, 49.0),   // 9
];

/// Delusion 3 Roach Room 3×3 keypad button centers `(x, y)` in PS2 `[-256..+256]` cutaway space,
/// computed as `(x0 + 16.0, y0 + 20.0)` of the `32×40` rendered button tiles (`0x200 >> 4 × 0x280 >> 4`,
/// `sh2pc.exe` `FUN_00586180`, `docs/decomp/sh2pc/sh2pc_00580000.c:503,509`) over
/// `dls/p_panelrun.tex` (`0x005873d4` calls `FUN_004a2a50(0)` -> Gray tint `0x00808080`).
pub const ROACH_KEYPAD_CENTERS: [(f32, f32); 9] = [
    (-18.0625, 4.25),    // 1: (-545/16 + 16, -252/16 + 20)
    (9.0625, 1.3125),    // 2: (-111/16 + 16, -299/16 + 20)
    (37.9375, 1.5),      // 3: (351/16 + 16, -296/16 + 20)
    (-20.5625, 40.8125), // 4: (-585/16 + 16, 333/16 + 20)
    (9.8125, 38.875),    // 5: (-99/16 + 16, 302/16 + 20)
    (38.8125, 37.875),   // 6: (365/16 + 16, 286/16 + 20)
    (-19.9375, 79.6875), // 7: (-575/16 + 16, 955/16 + 20)
    (9.1875, 77.9375),   // 8: (-109/16 + 16, 927/16 + 20)
    (38.125, 76.375),    // 9: (354/16 + 16, 902/16 + 20)
];

/// Brookhaven Hospital 2F S14 Louise Box 3×3 keypad button centers `(x, y)` in PS2 `[-256..+256]`
/// cutaway space (`sh2pc.exe` `0x008d8b00` in `0x0058e430`, 9 × `i16` 12.4 fixed-point pairs over
/// `hsp/p_box.tex`; `0x0058f374` calls `FUN_004a2a50(0)` -> Gray tint `0x00808080`).
pub const LOUISE_BOX_KEYPAD_CENTERS: [(f32, f32); 9] = [
    (64.625, 125.5625),  // 1: (0x040a, 0x07d9) / 16
    (80.625, 110.375),   // 2: (0x050a, 0x06e6) / 16
    (96.625, 93.5625),   // 3: (0x060a, 0x05d9) / 16
    (81.25, 151.9375),   // 4: (0x0514, 0x097f) / 16
    (97.25, 135.1875),   // 5: (0x0614, 0x0873) / 16
    (113.875, 119.1875), // 6: (0x071e, 0x0773) / 16
    (97.875, 178.375),   // 7: (0x061e, 0x0b26) / 16
    (114.5, 162.375),    // 8: (0x0728, 0x0a26) / 16
    (130.5, 146.375),    // 9: (0x0828, 0x0926) / 16
];

/// Brookhaven Hospital 2F S14 Louise Box 4-wheel rotary lock centers `(x, y)` in PS2
/// `[-256..+256]` cutaway space, derived from `OV_BOX` offset `40..56` (`0x008d89a8` in
/// `sh2pc.exe` 1.0 `FUN_0058e020` / `0x008db678` in Director's Cut 1.1; hit-test polygons at
/// `0x008d8aec` in `FUN_0058e430`), `i16` 12.4 fixed-point top-left + `(32, 24)` half-size of
/// `64×48` wheel tiles.
pub const LOUISE_BOX_WHEEL_CENTERS: [(f32, f32); 4] = [
    (-116.9375, 44.5625),  // Wheel 0: (-2383/16 + 32, 329/16 + 24)
    (-121.25, 66.0),       // Wheel 1: (-2452/16 + 32, 672/16 + 24)
    (-124.8125, 86.125),   // Wheel 2: (-2509/16 + 32, 994/16 + 24)
    (-128.9375, 107.5625), // Wheel 3: (-2575/16 + 32, 1337/16 + 24)
];

/// Hospital 3F Otherworld Trick-or-Treat Quiz Chest 3×3 button centers `(x, y)` in PS2
/// `[-256..+256]` cutaway space, derived from `sh2pc.exe` `0x00589820` (`cutaway/draw.rs:292-302`,
/// 12.4 fixed-point top-left + `(15, 15)` half-size of `30×30` buttons over `hsp/p_quiz.tex`;
/// `0x0058a5da` calls `FUN_004a2a50(0)` -> Gray tint `0x00808080`).
pub const QUIZ_CHEST_CENTERS: [(f32, f32); 9] = [
    (-1.375, -112.0625), // Q1-1: (-262/16 + 15, -2033/16 + 15)
    (17.4375, -106.0),   // Q1-2: (39/16 + 15, -1936/16 + 15)
    (35.8125, -99.9375), // Q1-3: (333/16 + 15, -1839/16 + 15)
    (-11.375, -95.875),  // Q2-1: (-422/16 + 15, -1774/16 + 15)
    (8.1875, -90.125),   // Q2-2: (-109/16 + 15, -1682/16 + 15)
    (26.375, -83.0625),  // Q2-3: (182/16 + 15, -1569/16 + 15)
    (-21.875, -76.8125), // Q3-1: (-590/16 + 15, -1469/16 + 15)
    (-3.625, -71.3125),  // Q3-2: (-298/16 + 15, -1381/16 + 15)
    (17.0, -63.25),      // Q3-3: (32/16 + 15, -1252/16 + 15)
];

/// Lakeview Hotel Room 204 4-Drum Briefcase drum centers `(x, y)` in PS2 `[-256..+256]` cutaway
/// space (`sh2pc.exe` `0x00579be0`: `x = [d * 34.0 - 64.0 .. (d + 1) * 34.0 - 64.0]` with `34.0`
/// at `0x007144f8` and `64.0` at `0x0069f394`, `y = -5.0` at `0x007144f0`; `0x0057aefd` calls
/// `FUN_004a2a50(0)` -> Gray tint `0x00808080`).
pub const BRIEFCASE_DRUM_CENTERS: [(f32, f32); 4] = [
    (-47.0, -5.0), // Drum 0: [-64, -30] midpoint
    (-13.0, -5.0), // Drum 1: [-30, +4] midpoint
    (21.0, -5.0),  // Drum 2: [+4, +38] midpoint
    (55.0, -5.0),  // Drum 3: [+38, +72] midpoint
];

/// Returns `Some(((ps2_x, ps2_y), gs_tint_rgb))` for interactive puzzles that render the retail
/// `data/pic/etc/carsol.tex` pointer via `FUN_004a2a50` (`EvSubPictureCursor`), or `None` for
/// puzzles that render no 2D pointer overlay in retail `sh2pc.exe`.
#[must_use]
pub fn puzzle_cursor_spec(snapshot: &ActivePuzzleHudSnapshot) -> Option<((f32, f32), u32)> {
    match snapshot {
        ActivePuzzleHudSnapshot::CoinDesk { cursor_slot, .. } => {
            let pos = COIN_DESK_CENTERS[(*cursor_slot).min(4)];
            Some((pos, PS2_GS_TINT_GRAY))
        }
        ActivePuzzleHudSnapshot::HospitalKeypad { cursor, .. } => {
            let pos = HOSPITAL_KEYPAD_CENTERS[(*cursor).min(8)];
            Some((pos, PS2_GS_TINT_GREEN))
        }
        ActivePuzzleHudSnapshot::RoachKeypad { cursor, .. } => {
            let pos = ROACH_KEYPAD_CENTERS[(*cursor).min(8)];
            Some((pos, PS2_GS_TINT_GRAY))
        }
        ActivePuzzleHudSnapshot::LouiseBox {
            wheel_mode, cursor, ..
        } => {
            let pos = if *wheel_mode {
                LOUISE_BOX_WHEEL_CENTERS[(*cursor).min(3)]
            } else {
                LOUISE_BOX_KEYPAD_CENTERS[(*cursor).min(8)]
            };
            Some((pos, PS2_GS_TINT_GRAY))
        }
        ActivePuzzleHudSnapshot::QuizChest { row, col, .. } => {
            let idx = (*row).min(2) * 3 + (*col).min(2);
            Some((QUIZ_CHEST_CENTERS[idx], PS2_GS_TINT_GRAY))
        }
        ActivePuzzleHudSnapshot::BriefcaseDrums { cursor, .. } => {
            let pos = BRIEFCASE_DRUM_CENTERS[(*cursor).min(3)];
            Some((pos, PS2_GS_TINT_GRAY))
        }
        // Retail `sh2pc.exe` draws NO `FUN_004a2a50` pointer cursor or HUD banner on these
        // puzzles; their retail cutaway `.tex` + `CutawayOverlayEngine` sprites (or 3D room
        // geometry) are the complete 1:1 visual presentation.
        ActivePuzzleHudSnapshot::SafeDial { .. }
        | ActivePuzzleHudSnapshot::PrisonGallows { .. }
        | ActivePuzzleHudSnapshot::LabyrinthCube { .. }
        | ActivePuzzleHudSnapshot::Hangman { .. }
        | ActivePuzzleHudSnapshot::MusicBox { .. }
        | ActivePuzzleHudSnapshot::Room312Vcr { .. }
        | ActivePuzzleHudSnapshot::BaldwinTombstone { .. } => None,
    }
}

/// Draws the active interactive puzzle's retail `data/pic/etc/carsol.tex` pointer cursor into
/// `rast`, aligned 1:1 with `cutaway_rect` (defaulting to standard `4:3` PS2 cutaway framing if
/// `None`).
pub fn draw_puzzle_hud(
    snapshot: &ActivePuzzleHudSnapshot,
    carsol_tex: Option<(&[u8], usize, usize)>,
    cutaway_rect: Option<CutawayCursorRect>,
    rast: &mut TextRasterizer,
) {
    if rast.width < 160 || rast.height < 120 {
        return;
    }
    let Some((pos, tint_rgb)) = puzzle_cursor_spec(snapshot) else {
        return;
    };
    let rect = cutaway_rect
        .unwrap_or_else(|| CutawayCursorRect::for_ps2_4x3_viewport(rast.width, rast.height));
    draw_carsol_pointer(rast, carsol_tex, rect, pos, tint_rgb);
}
