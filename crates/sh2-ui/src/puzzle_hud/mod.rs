//! Live campaign interactive puzzle & multi-floor elevator cutaway cursor overlays (`SH2-350`).
//!
//! Renders the authentic retail `data/pic/etc/carsol.tex` pointer sprite (`SLUS_202.28`
//! `EvSubPictureCursor` `0x001ad010`, `sh2pc.exe` `FUN_004a2a50` `0x004a2a50`) at the exact
//! binary-verified button/slot centers over the active retail cutaway stills and
//! `CutawayOverlayEngine` sprite overlays.

mod cursor;
mod elevator;
mod overlays;
#[cfg(test)]
mod tests;

pub use cursor::{
    draw_carsol_pointer, gs_tint_to_rgba, CutawayCursorRect, CARSOL_HEIGHT_PX, CARSOL_OFFSET_X_PX,
    CARSOL_OFFSET_Y_PX, CARSOL_POINTER_UV, CARSOL_TEX_PATH, CARSOL_WIDTH_PX, PS2_GS_TINT_BLUE,
    PS2_GS_TINT_GRAY, PS2_GS_TINT_GREEN, PS2_GS_TINT_RED,
};
pub use elevator::{
    draw_elevator_panel_hud, elevator_cursor_ps2_pos, HOSPITAL_ELEVATOR_BTN_CENTERS,
    HOTEL_ELEVATOR_BTN_CENTERS,
};
pub use overlays::{
    draw_puzzle_hud, puzzle_cursor_spec, BRIEFCASE_DRUM_CENTERS, COIN_DESK_CENTERS,
    HOSPITAL_KEYPAD_CENTERS, LOUISE_BOX_KEYPAD_CENTERS, LOUISE_BOX_WHEEL_CENTERS,
    QUIZ_CHEST_CENTERS, ROACH_KEYPAD_CENTERS,
};
