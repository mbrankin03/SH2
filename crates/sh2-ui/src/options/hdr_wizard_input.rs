//! Mouse hover and direct slider-click hit-testing for the 3-column HDR Calibration Wizard (`SH2-97`).
//!
//! Operates in full-window normalized coordinates `(norm_x, norm_y)` in `[0.0..=1.0]`, matching
//! the edge-to-edge widescreen presentation of `draw_hdr_calibration_wizard`.

use sh2_core::config::video::{
    HDR_CONTRAST_DEFAULT, HDR_CONTRAST_MAX, HDR_CONTRAST_MIN, HDR_CONTRAST_STEP,
    HDR_PAPER_WHITE_DEFAULT, HDR_PAPER_WHITE_MAX, HDR_PAPER_WHITE_MIN, HDR_PAPER_WHITE_STEP,
    HDR_PEAK_NITS_DEFAULT, HDR_PEAK_NITS_MAX, HDR_PEAK_NITS_MIN, HDR_PEAK_NITS_STEP,
};
use sh2_core::config::{PS2_DEFAULT_BRIGHTNESS_LEVEL, PS2_MAX_BRIGHTNESS_LEVEL};

use super::hdr_wizard::HDR_WIZARD_ROW_COUNT;
use super::{OptionsMenu, OptionsSoundCue};

/// Adjusts the selected wizard slider row (`0..=5`) left or right.
pub(crate) fn adjust_hdr_wizard_row(menu: &mut OptionsMenu, direction: i32) -> bool {
    let forward = direction > 0;
    match menu.hdr_wizard_row {
        0 => {
            menu.draft_config.video.hdr_output = !menu.draft_config.video.hdr_output;
            true
        }
        1 => {
            let cur = menu.draft_config.video.hdr_peak_nits;
            let next = if forward {
                (cur + HDR_PEAK_NITS_STEP).min(HDR_PEAK_NITS_MAX)
            } else {
                cur.saturating_sub(HDR_PEAK_NITS_STEP)
                    .max(HDR_PEAK_NITS_MIN)
            };
            menu.draft_config.video.hdr_peak_nits = next;
            next != cur
        }
        2 => {
            let cur = menu.draft_config.game.brightness_level;
            let next = if forward {
                (cur + 1).min(PS2_MAX_BRIGHTNESS_LEVEL)
            } else {
                cur.saturating_sub(1)
            };
            menu.draft_config.game.brightness_level = next;
            next != cur
        }
        3 => {
            let cur = menu.draft_config.video.hdr_contrast;
            let raw = if forward {
                cur + HDR_CONTRAST_STEP
            } else {
                cur - HDR_CONTRAST_STEP
            };
            let next = ((raw / HDR_CONTRAST_STEP).round() * HDR_CONTRAST_STEP)
                .clamp(HDR_CONTRAST_MIN, HDR_CONTRAST_MAX);
            menu.draft_config.video.hdr_contrast = next;
            (next - cur).abs() > 1e-4
        }
        4 => {
            let cur = menu.draft_config.video.hdr_paper_white_nits;
            let next = if forward {
                (cur + HDR_PAPER_WHITE_STEP).min(HDR_PAPER_WHITE_MAX)
            } else {
                cur.saturating_sub(HDR_PAPER_WHITE_STEP)
                    .max(HDR_PAPER_WHITE_MIN)
            };
            menu.draft_config.video.hdr_paper_white_nits = next;
            next != cur
        }
        5 => {
            menu.draft_config.video.oled_care_mode = !menu.draft_config.video.oled_care_mode;
            true
        }
        6 => {
            reset_hdr_wizard_defaults(menu);
            true
        }
        _ => false,
    }
}

/// Resets Brightness, HDR, and OLED Care settings to their calibrated defaults.
pub(crate) fn reset_hdr_wizard_defaults(menu: &mut OptionsMenu) {
    menu.draft_config.game.brightness_level = PS2_DEFAULT_BRIGHTNESS_LEVEL;
    menu.draft_config.video.hdr_peak_nits = HDR_PEAK_NITS_DEFAULT;
    menu.draft_config.video.hdr_contrast = HDR_CONTRAST_DEFAULT;
    menu.draft_config.video.hdr_paper_white_nits = HDR_PAPER_WHITE_DEFAULT;
    menu.draft_config.video.oled_care_mode = false;
    menu.draft_config.video.oled_pillarbar_guard = false;
}

/// Normalized left edge of the center column (`native-upgrade` 3-column wizard layout, `1/3`).
const COL_X0: f32 = 1.0 / 3.0;
/// Normalized right edge of the center column (`native-upgrade` 3-column wizard layout, `2/3`).
const COL_X1: f32 = 2.0 / 3.0;
/// Normalized vertical start (`44%`) matching `draw_hdr_calibration_wizard` (`native-upgrade`).
const ROWS_TOP_Y: f32 = 0.44;
/// Normalized per-row height (`6.2%`) matching `draw_hdr_calibration_wizard` (`native-upgrade`).
const ROW_H: f32 = 0.062;
/// Normalized left edge of the slider track (`native-upgrade`, `70%` of center column).
const TRACK_X0: f32 = COL_X0 + (COL_X1 - COL_X0) * 0.70;
/// Normalized right edge of the slider track (`native-upgrade`, `95%` of center column).
const TRACK_X1: f32 = COL_X0 + (COL_X1 - COL_X0) * 0.95;

/// Hit-tests `(norm_x, norm_y)` against the 6 interactive rows of the HDR Calibration Wizard.
#[must_use]
pub fn hit_test_hdr_wizard_row(norm_x: f32, norm_y: f32) -> Option<usize> {
    if !(COL_X0..=COL_X1).contains(&norm_x) || norm_y < ROWS_TOP_Y {
        return None;
    }
    let row = ((norm_y - ROWS_TOP_Y) / ROW_H).floor() as usize;
    (row < HDR_WIZARD_ROW_COUNT).then_some(row)
}

/// Updates `menu.hdr_wizard_row` when hovering over any of the 6 wizard rows.
pub fn handle_hdr_wizard_mouse_move(menu: &mut OptionsMenu, norm_x: f32, norm_y: f32) -> bool {
    if let Some(row) = hit_test_hdr_wizard_row(norm_x, norm_y) {
        if menu.hdr_wizard_row != row {
            menu.hdr_wizard_row = row;
            return true;
        }
    }
    false
}

/// Handles a left click in the HDR Calibration Wizard:
/// - Clicking on a slider track (`HDR Peak Nits`, `Brightness`, `UI Paper-White`) sets the
///   exact stepped value at the clicked horizontal position.
/// - Clicking elsewhere on a row toggles booleans, steps numeric values (+1 on right half,
///   -1 on left half), or triggers `Reset to Default` on row 5.
pub fn handle_hdr_wizard_mouse_click(
    menu: &mut OptionsMenu,
    norm_x: f32,
    norm_y: f32,
) -> Option<OptionsSoundCue> {
    let row = hit_test_hdr_wizard_row(norm_x, norm_y)?;
    menu.hdr_wizard_row = row;

    let on_track = (TRACK_X0 - 0.01..=TRACK_X1 + 0.01).contains(&norm_x);
    let t = ((norm_x - TRACK_X0) / (TRACK_X1 - TRACK_X0)).clamp(0.0, 1.0);
    let col_mid = 0.5 * (COL_X0 + COL_X1);
    let step_dir = if norm_x >= col_mid { 1 } else { -1 };

    let changed = match row {
        0 | 5 => adjust_hdr_wizard_row(menu, 1),
        1 if on_track => {
            let steps = (HDR_PEAK_NITS_MAX - HDR_PEAK_NITS_MIN) / HDR_PEAK_NITS_STEP;
            let idx = (t * steps as f32).round() as u32;
            let next = (HDR_PEAK_NITS_MIN + idx * HDR_PEAK_NITS_STEP).min(HDR_PEAK_NITS_MAX);
            let prev = menu.draft_config.video.hdr_peak_nits;
            menu.draft_config.video.hdr_peak_nits = next;
            next != prev
        }
        2 if on_track => {
            let next = (t * PS2_MAX_BRIGHTNESS_LEVEL as f32).round() as u8;
            let prev = menu.draft_config.game.brightness_level;
            menu.draft_config.game.brightness_level = next.min(PS2_MAX_BRIGHTNESS_LEVEL);
            menu.draft_config.game.brightness_level != prev
        }
        3 if on_track => {
            let raw = HDR_CONTRAST_MIN + t * (HDR_CONTRAST_MAX - HDR_CONTRAST_MIN);
            let next = ((raw / HDR_CONTRAST_STEP).round() * HDR_CONTRAST_STEP)
                .clamp(HDR_CONTRAST_MIN, HDR_CONTRAST_MAX);
            let prev = menu.draft_config.video.hdr_contrast;
            menu.draft_config.video.hdr_contrast = next;
            (next - prev).abs() > 1e-4
        }
        4 if on_track => {
            let steps = (HDR_PAPER_WHITE_MAX - HDR_PAPER_WHITE_MIN) / HDR_PAPER_WHITE_STEP;
            let idx = (t * steps as f32).round() as u32;
            let next = (HDR_PAPER_WHITE_MIN + idx * HDR_PAPER_WHITE_STEP).min(HDR_PAPER_WHITE_MAX);
            let prev = menu.draft_config.video.hdr_paper_white_nits;
            menu.draft_config.video.hdr_paper_white_nits = next;
            next != prev
        }
        1..=4 => adjust_hdr_wizard_row(menu, step_dir),
        6 => {
            reset_hdr_wizard_defaults(menu);
            true
        }
        _ => false,
    };

    menu.is_dirty = menu.draft_config != menu.original_config;
    Some(if changed {
        OptionsSoundCue::ValueChange
    } else {
        OptionsSoundCue::CursorMove
    })
}
