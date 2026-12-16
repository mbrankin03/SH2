//! Multi-floor elevator cutaway cursor overlay (`SH2-350`).
//!
//! Renders ONLY the retail `data/pic/etc/carsol.tex` pointer sprite (`SLUS_202.28`
//! `EvSubPictureCursor` `0x001ad010`, `sh2pc.exe` `FUN_004a2a50` `0x004a2a50`) at the exact
//! `sh2pc.exe` elevator button center coordinates over the active retail cutaway
//! (`hsp/p_h_elevator.tex`, `hsp/p_h_elevator_2.tex`, `htl/p_htl_elevator.tex`,
//! `htl/p_htl_elevator_2.tex`) and `hsp/p_h_elevator_botan.tex` lit button overlays, tinted by
//! `MultiFloorElevatorPanel::cursor_color.gs_tint_rgb()` (`ElevatorCursorColorFix.cpp`).

use sh2_core::world::{ElevatorFloor, ElevatorKind, MultiFloorElevatorPanel};

use crate::font::TextRasterizer;

use super::cursor::{draw_carsol_pointer, CutawayCursorRect};

/// Brookhaven Hospital Normal & Otherworld elevator button centers `(x, y)` in PS2 `[-256..+256]`
/// cutaway space (`sh2pc.exe` `FUN_0058c650` `0x008d7b44` and `FUN_00588420` `0x008d56ec`,
/// 5 × `i16` pairs: `[3F, 2F, 1F, Open, Close]`).
pub const HOSPITAL_ELEVATOR_BTN_CENTERS: [(f32, f32); 5] = [
    (57.0, -128.0), // 0: 3F (`0x008d7b44`: 57, -128)
    (57.0, -75.0),  // 1: 2F (`0x008d7b48`: 57, -75)
    (57.0, -22.0),  // 2: 1F (`0x008d7b4c`: 57, -22)
    (29.0, 128.0),  // 3: Open / `<|>` (`0x008d7b50`: 29, 128)
    (85.0, 128.0),  // 4: Close / `>|<` (`0x008d7b54`: 85, 128)
];

/// Lakeview Hotel Employee Elevator (Normal & Otherworld) button centers `(x, y)` in PS2
/// `[-256..+256]` cutaway space (`sh2pc.exe` `FUN_00579290` `0x008ca550` and `FUN_00577370`
/// `0x008c8cdc`, 6 × `f32` pairs: `[3F, 2F, 1F, B1, Open, Close]`).
pub const HOTEL_ELEVATOR_BTN_CENTERS: [(f32, f32); 6] = [
    (107.0, -89.6), // 0: 3F (`0x008ca550`)
    (107.0, -30.7), // 1: 2F (`0x008ca558`)
    (107.0, 26.7),  // 2: 1F (`0x008ca560`)
    (107.0, 82.2),  // 3: B1 (`0x008ca568`)
    (67.2, 171.9),  // 4: Open (`0x008ca570`)
    (129.1, 171.9), // 5: Close (`0x008ca578`)
];

/// Returns the exact PS2 `[-256..+256]` cursor center `(x, y)` for `panel`'s currently
/// highlighted floor button (`sh2pc.exe` `0x008d7b44` / `0x008d56ec` / `0x008ca550` / `0x008c8cdc`).
#[must_use]
pub fn elevator_cursor_ps2_pos(panel: &MultiFloorElevatorPanel) -> (f32, f32) {
    let floors = panel.available_floors();
    let floor = floors
        .get(panel.cursor_index)
        .copied()
        .unwrap_or(panel.current_floor);
    match panel.kind {
        // Both `hsp/p_h_elevator.tex` (`FUN_0058c650` `0x008d7b44`) and `hsp/p_h_elevator_2.tex`
        // (`FUN_00588420` `0x008d56ec`) carry 5 buttons `[3F, 2F, 1F, Open <|> , Close >|<]` and
        // have no dedicated Roof or B1 button. Map `Roof` (Hospital Normal top entry) to button
        // `3` (`HOSPITAL_ELEVATOR_BTN_CENTERS[0]`) so Hospital Normal never opens pointing at
        // `<|>` Door Open, while `Basement1` (Hospital Otherworld bottom entry) maps to `<|>`
        // (`HOSPITAL_ELEVATOR_BTN_CENTERS[3]`, exit on current floor).
        ElevatorKind::HospitalNormal | ElevatorKind::HospitalOtherworld => match floor {
            ElevatorFloor::Floor3 | ElevatorFloor::Roof => HOSPITAL_ELEVATOR_BTN_CENTERS[0],
            ElevatorFloor::Floor2 => HOSPITAL_ELEVATOR_BTN_CENTERS[1],
            ElevatorFloor::Floor1 => HOSPITAL_ELEVATOR_BTN_CENTERS[2],
            ElevatorFloor::Basement1 => HOSPITAL_ELEVATOR_BTN_CENTERS[3],
        },
        ElevatorKind::HotelEmployee => match floor {
            ElevatorFloor::Floor3 | ElevatorFloor::Roof => HOTEL_ELEVATOR_BTN_CENTERS[0],
            ElevatorFloor::Floor2 => HOTEL_ELEVATOR_BTN_CENTERS[1],
            ElevatorFloor::Floor1 => HOTEL_ELEVATOR_BTN_CENTERS[2],
            ElevatorFloor::Basement1 => HOTEL_ELEVATOR_BTN_CENTERS[3],
        },
    }
}

/// Draws the retail `data/pic/etc/carsol.tex` elevator pointer cursor for `panel` into `rast`,
/// aligned 1:1 with `cutaway_rect` (defaulting to standard `4:3` PS2 cutaway framing if `None`).
pub fn draw_elevator_panel_hud(
    panel: &MultiFloorElevatorPanel,
    carsol_tex: Option<(&[u8], usize, usize)>,
    cutaway_rect: Option<CutawayCursorRect>,
    rast: &mut TextRasterizer,
) {
    if rast.width < 160 || rast.height < 120 {
        return;
    }
    let rect = cutaway_rect
        .unwrap_or_else(|| CutawayCursorRect::for_ps2_4x3_viewport(rast.width, rast.height));
    let pos = elevator_cursor_ps2_pos(panel);
    draw_carsol_pointer(
        rast,
        carsol_tex,
        rect,
        pos,
        panel.cursor_color.gs_tint_rgb(),
    );
}
