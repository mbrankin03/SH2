//! Bottom status, warning, and Yes/No confirmation renderers (`mcDrawStatus`, `mcDrawWarning`)
//! for `MC/mc_menu.c`.
//!
//! # Ground Truth References
//! - **PS2 Prototype (`SLUS_202.28`):** `mcDrawWarning` (`0x00246bd0`), `mcDrawStatus`
//!   (`0x00246c30`), `fontSetColor(10)` (`0x002baf10`), `fontSetColor(2)` (`0x002baed0`).
//! - **Retail PC (`sh2pc.exe`):** `FUN_00450e70` (`80 × 32` Yes/No highlight box).

use std::fmt::Write as _;

use super::canvas::{gs_channel_to_u8, McCanvas};
use super::state::{SaveLoadMode, SaveLoadScreen, SaveLoadStep, YesNoChoice};
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use sh2_core::config::{ActionDifficulty, ButtonGlyphStyle, RiddleDifficulty};

/// Returns the dynamic Save/Load delete control hint matching the active input device and
/// [`ButtonGlyphStyle`] (`SH2-335`, `SLUS_202.28` `mcSelectData` `0x00244a50` `shPadTrigger(0, 8)`).
#[must_use]
pub const fn save_load_delete_hint(gamepad_active: bool, style: ButtonGlyphStyle) -> &'static str {
    if gamepad_active {
        match style {
            ButtonGlyphStyle::PlayStation => "Select: Delete Save",
            ButtonGlyphStyle::Xbox => "View: Delete Save",
            ButtonGlyphStyle::HandheldThor => "Select: Delete Save",
        }
    } else {
        "Del / X: Delete Save"
    }
}

/// Returns the full Save/Load bottom control prompt line (Confirm + Back + optional Delete)
/// matching the active input device, [`ButtonGlyphStyle`], [`SaveLoadMode`], and [`SaveLoadStep`]
/// (`SH2-368`, `SLUS_202.28` `mcSelectData` `0x00244a50` confirm/cancel/delete `shPadTrigger(0, 8)`).
#[must_use]
pub const fn save_load_control_hint(
    gamepad_active: bool,
    style: ButtonGlyphStyle,
    mode: SaveLoadMode,
    step: SaveLoadStep,
    can_delete: bool,
) -> &'static str {
    match step {
        SaveLoadStep::SelectSlot => match (mode, can_delete, gamepad_active, style) {
            (SaveLoadMode::Save, true, true, ButtonGlyphStyle::PlayStation) => {
                "Cross: Save   Circle: Back   Square: Delete"
            }
            (
                SaveLoadMode::Save,
                true,
                true,
                ButtonGlyphStyle::Xbox | ButtonGlyphStyle::HandheldThor,
            ) => "A: Save   B: Back   X: Delete",
            (SaveLoadMode::Save, true, false, _) => "Enter: Save   Esc: Back   Del: Delete",
            (SaveLoadMode::Load, true, true, ButtonGlyphStyle::PlayStation) => {
                "Cross: Load   Circle: Back   Square: Delete"
            }
            (
                SaveLoadMode::Load,
                true,
                true,
                ButtonGlyphStyle::Xbox | ButtonGlyphStyle::HandheldThor,
            ) => "A: Load   B: Back   X: Delete",
            (SaveLoadMode::Load, true, false, _) => "Enter: Load   Esc: Back   Del: Delete",
            (SaveLoadMode::Save, false, true, ButtonGlyphStyle::PlayStation) => {
                "Cross: Save   Circle: Back"
            }
            (SaveLoadMode::Save, false, true, _) => "A: Save   B: Back",
            (SaveLoadMode::Save, false, false, _) => "Enter: Save   Esc: Back",
            (SaveLoadMode::Load, false, true, ButtonGlyphStyle::PlayStation) => {
                "Cross: Load   Circle: Back"
            }
            (SaveLoadMode::Load, false, true, _) => "A: Load   B: Back",
            (SaveLoadMode::Load, false, false, _) => "Enter: Load   Esc: Back",
        },
        SaveLoadStep::ConfirmOverwrite | SaveLoadStep::ConfirmDelete => {
            if gamepad_active {
                match style {
                    ButtonGlyphStyle::PlayStation => "Cross: Confirm   Circle: Cancel",
                    ButtonGlyphStyle::Xbox | ButtonGlyphStyle::HandheldThor => {
                        "A: Confirm   B: Cancel"
                    }
                }
            } else {
                "Enter: Confirm   Esc: Cancel"
            }
        }
        SaveLoadStep::SaveDone
        | SaveLoadStep::DeleteDone
        | SaveLoadStep::LoadDone
        | SaveLoadStep::LoadError => "",
    }
}

/// `mcDrawWarning` (`0x00246bd0:1643`): warning/empty text `(0x80, 0x80, 0x20, 0x80)`.
const COLOR_WARNING_YELLOW: Sh2TextColor = Sh2TextColor::Custom {
    top: [
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x20),
        gs_channel_to_u8(0x80),
    ],
    bottom: [
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x20),
        gs_channel_to_u8(0x80),
    ],
};

/// `mcDrawStatus` (`0x00246c30:1675`): `fontSetColor(10)` (`SLUS_202.28` `0x002baf10`:
/// top `0x00909090`, bottom `0x00202020`, alpha `0x80`).
const COLOR_STATUS_GRADIENT: Sh2TextColor = Sh2TextColor::Custom {
    top: [
        gs_channel_to_u8(0x90),
        gs_channel_to_u8(0x90),
        gs_channel_to_u8(0x90),
        gs_channel_to_u8(0x80),
    ],
    bottom: [
        gs_channel_to_u8(0x20),
        gs_channel_to_u8(0x20),
        gs_channel_to_u8(0x20),
        gs_channel_to_u8(0x80),
    ],
};

/// `fontSetColor(2)` (`SLUS_202.28` `0x002baed0`: `0x00303080`, red error text).
const COLOR_ERROR_RED: Sh2TextColor = Sh2TextColor::Custom {
    top: [
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x30),
        gs_channel_to_u8(0x30),
        gs_channel_to_u8(0x80),
    ],
    bottom: [
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x30),
        gs_channel_to_u8(0x30),
        gs_channel_to_u8(0x80),
    ],
};

/// `mcDrawWarning` (`SLUS_202.28` `0x00246bd0`): renders centered warning/empty text at
/// `(0x100, 0xeb)` (`256, 235`) in `COLOR_WARNING_YELLOW`.
pub(super) fn draw_warning(
    c: &McCanvas,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    message: &str,
) {
    let normal_px = c.hi(30.0).max(12);
    font.draw_line_centered_aspect(
        rasterizer,
        message,
        (c.xi(256.0), c.yi(235.0).saturating_sub(normal_px / 2)),
        normal_px,
        c.font_x_scale(),
        COLOR_WARNING_YELLOW,
        false,
    );
}

/// `mcDrawStatus` (`SLUS_202.28` `0x00246c30`) / `sh2pc.exe` `FUN_00450e70`:
/// bottom slot metadata (`fontSetColor(10)` silver-to-dark-grey gradient, `fontWide(24, 36)`)
/// or Yes/No confirmation prompt with `80 × 32` blinking amber highlight box.
pub(super) fn draw_status(
    screen: &SaveLoadScreen,
    c: &McCanvas,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    sel_alpha: u8,
    include_blink_bar: bool,
) {
    let normal_px = c.hi(30.0).max(12);
    let status_px = c.hi(36.0).max(14);
    let x_scale = c.font_x_scale();

    match screen.step {
        SaveLoadStep::ConfirmOverwrite | SaveLoadStep::ConfirmDelete => {
            let is_delete = screen.step == SaveLoadStep::ConfirmDelete;
            let prompt = if is_delete {
                "Delete this save data?"
            } else {
                "Do you wish to overwrite?"
            };
            font.draw_line_centered_aspect(
                rasterizer,
                prompt,
                (c.xi(256.0), c.yi(404.0).saturating_sub(normal_px / 2)),
                normal_px,
                x_scale,
                Sh2TextColor::White,
                false,
            );
            // `mcDrawStatus:1759-1765`: `0x1ca` (458) for Delete, `0x1c0` (448) for Overwrite.
            let yes_no_y = if is_delete { 458.0 } else { 448.0 };
            let text_y_top = c.yi(yes_no_y).saturating_sub(normal_px / 2);
            font.draw_line_centered_aspect(
                rasterizer,
                "Yes",
                (c.xi(200.0), text_y_top),
                normal_px,
                x_scale,
                Sh2TextColor::White,
                false,
            );
            font.draw_line_centered_aspect(
                rasterizer,
                "No",
                (c.xi(312.0), text_y_top),
                normal_px,
                x_scale,
                Sh2TextColor::White,
                false,
            );
            // `80 × 32` blinking amber highlight box (`mcDrawStatus:1766-1780` / `FUN_00450e70`).
            if include_blink_bar {
                let cx = if screen.yes_no == YesNoChoice::Yes {
                    200.0
                } else {
                    312.0
                };
                rasterizer.fill_rect(
                    c.xi(cx - 40.0),
                    c.yi(yes_no_y - 14.0),
                    c.wi(80.0),
                    c.hi(32.0),
                    [
                        gs_channel_to_u8(0x80),
                        gs_channel_to_u8(0x80),
                        gs_channel_to_u8(0x20),
                        sel_alpha,
                    ],
                );
            }
            let hint = save_load_control_hint(
                screen.gamepad_active,
                screen.glyph_style,
                screen.mode,
                screen.step,
                false,
            );
            if !hint.is_empty() {
                let hint_px = c.hi(18.0).max(10);
                font.draw_line_centered_aspect(
                    rasterizer,
                    hint,
                    (c.xi(256.0), c.yi(486.0).saturating_sub(hint_px / 2)),
                    hint_px,
                    x_scale,
                    COLOR_STATUS_GRADIENT,
                    false,
                );
            }
        }
        SaveLoadStep::SaveDone => {
            font.draw_line_centered_aspect(
                rasterizer,
                "Save completed.",
                (c.xi(256.0), c.yi(404.0).saturating_sub(normal_px / 2)),
                normal_px,
                x_scale,
                Sh2TextColor::White,
                false,
            );
        }
        SaveLoadStep::DeleteDone => {
            font.draw_line_centered_aspect(
                rasterizer,
                "Delete completed.",
                (c.xi(256.0), c.yi(404.0).saturating_sub(normal_px / 2)),
                normal_px,
                x_scale,
                Sh2TextColor::White,
                false,
            );
        }
        SaveLoadStep::LoadError => {
            font.draw_line_centered_aspect(
                rasterizer,
                "Load failed (corrupted data).",
                (c.xi(256.0), c.yi(404.0).saturating_sub(normal_px / 2)),
                normal_px,
                x_scale,
                COLOR_ERROR_RED,
                false,
            );
        }
        SaveLoadStep::SelectSlot | SaveLoadStep::LoadDone => {
            let selected_slot = screen.active_card_slot(screen.cursor_row);
            if let Some(entry) = selected_slot {
                if !entry.is_corrupted {
                    let row1_y = c.yi(404.0).saturating_sub(status_px / 2);
                    let row2_y = c.yi(448.0).saturating_sub(status_px / 2);

                    // Left-aligned, vertically centered labels (`mcDrawStatus:1677-1680`).
                    font.draw_line_styled_aspect(
                        rasterizer,
                        "Data",
                        (c.xi(46.0), row1_y),
                        status_px,
                        x_scale,
                        COLOR_STATUS_GRADIENT,
                        false,
                    );
                    font.draw_line_styled_aspect(
                        rasterizer,
                        "Saves",
                        (c.xi(266.0), row1_y),
                        status_px,
                        x_scale,
                        COLOR_STATUS_GRADIENT,
                        false,
                    );
                    font.draw_line_styled_aspect(
                        rasterizer,
                        "Action",
                        (c.xi(46.0), row2_y),
                        status_px,
                        x_scale,
                        COLOR_STATUS_GRADIENT,
                        false,
                    );
                    font.draw_line_styled_aspect(
                        rasterizer,
                        "Riddle",
                        (c.xi(266.0), row2_y),
                        status_px,
                        x_scale,
                        COLOR_STATUS_GRADIENT,
                        false,
                    );

                    // Separately h+v centered values (`mcDrawStatus:1681-1698`).
                    let mut val_buf = String::with_capacity(16);
                    let _ = write!(val_buf, "{}", entry.file_index + 1);
                    font.draw_line_centered_aspect(
                        rasterizer,
                        &val_buf,
                        (c.xi(156.0), row1_y),
                        status_px,
                        x_scale,
                        COLOR_STATUS_GRADIENT,
                        false,
                    );
                    val_buf.clear();
                    let _ = write!(val_buf, "{}", entry.snapshot.save_count);
                    font.draw_line_centered_aspect(
                        rasterizer,
                        &val_buf,
                        (c.xi(376.0), row1_y),
                        status_px,
                        x_scale,
                        COLOR_STATUS_GRADIENT,
                        false,
                    );
                    let act = match entry.snapshot.action_difficulty {
                        ActionDifficulty::Beginner => "Beginner",
                        ActionDifficulty::Easy => "Easy",
                        ActionDifficulty::Normal => "Normal",
                        ActionDifficulty::Hard => "Hard",
                    };
                    let rid = match entry.snapshot.riddle_difficulty {
                        RiddleDifficulty::Easy => "Easy",
                        RiddleDifficulty::Normal => "Normal",
                        RiddleDifficulty::Hard => "Hard",
                        RiddleDifficulty::Extra => "Extra",
                    };
                    font.draw_line_centered_aspect(
                        rasterizer,
                        act,
                        (c.xi(186.0), row2_y),
                        status_px,
                        x_scale,
                        COLOR_STATUS_GRADIENT,
                        false,
                    );
                    font.draw_line_centered_aspect(
                        rasterizer,
                        rid,
                        (c.xi(406.0), row2_y),
                        status_px,
                        x_scale,
                        COLOR_STATUS_GRADIENT,
                        false,
                    );
                }
                // Bottom control prompt bar (Confirm + Back + Delete) below the 2-row slot metadata
                // (`SH2-335`, `SH2-368`), placed at `y_512 = 482.0` inside the visible `16..=496`
                // `McCanvas` band, dynamically adapting to controller vs keyboard/mouse + `glyph_style`.
                if screen.step == SaveLoadStep::SelectSlot {
                    let hint_px = c.hi(20.0).max(10);
                    let hint = save_load_control_hint(
                        screen.gamepad_active,
                        screen.glyph_style,
                        screen.mode,
                        screen.step,
                        true,
                    );
                    font.draw_line_centered_aspect(
                        rasterizer,
                        hint,
                        (c.xi(256.0), c.yi(482.0).saturating_sub(hint_px / 2)),
                        hint_px,
                        x_scale,
                        COLOR_STATUS_GRADIENT,
                        false,
                    );
                }
            } else if screen.mode == SaveLoadMode::Save {
                // `mcDrawStatus:1735-1742`: `(0x100, 0x194)` h+v centered.
                font.draw_line_centered_aspect(
                    rasterizer,
                    "32 KB needed for new game save",
                    (c.xi(256.0), c.yi(404.0).saturating_sub(normal_px / 2)),
                    normal_px,
                    x_scale,
                    Sh2TextColor::White,
                    false,
                );
                if screen.step == SaveLoadStep::SelectSlot {
                    let hint_px = c.hi(20.0).max(10);
                    let hint = save_load_control_hint(
                        screen.gamepad_active,
                        screen.glyph_style,
                        screen.mode,
                        screen.step,
                        false,
                    );
                    font.draw_line_centered_aspect(
                        rasterizer,
                        hint,
                        (c.xi(256.0), c.yi(482.0).saturating_sub(hint_px / 2)),
                        hint_px,
                        x_scale,
                        COLOR_STATUS_GRADIENT,
                        false,
                    );
                }
            } else if screen.step == SaveLoadStep::SelectSlot {
                let hint_px = c.hi(20.0).max(10);
                let hint = save_load_control_hint(
                    screen.gamepad_active,
                    screen.glyph_style,
                    screen.mode,
                    screen.step,
                    false,
                );
                font.draw_line_centered_aspect(
                    rasterizer,
                    hint,
                    (c.xi(256.0), c.yi(482.0).saturating_sub(hint_px / 2)),
                    hint_px,
                    x_scale,
                    COLOR_STATUS_GRADIENT,
                    false,
                );
            }
        }
    }
}
