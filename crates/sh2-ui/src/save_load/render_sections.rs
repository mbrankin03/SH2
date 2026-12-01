//! Slot list (`mcDrawSlot`, `mcDrawPlace`, `mcDrawAddInfo`) and bottom status/confirmation
//! (`mcDrawStatus`) renderers for `MC/mc_menu.c`.
//!
//! # Ground Truth References
//! - **PS2 Prototype (`SLUS_202.28`):** `mcDrawSlot` (`0x00245e30`), `mcDrawPlace` (`0x002467a0`),
//!   `mcDrawAddInfo` (`0x00246910`), `mcDrawWarning` (`0x00246bd0`), `mcDrawStatus` (`0x00246c30`),
//!   `fontSetColor(10)` (`0x002baf10`), `fontSetColor(2)` (`0x002baed0`).
//! - **Retail PC (`sh2pc.exe`):** `FUN_00450770` (selection highlight bar), `FUN_00450ab0`
//!   (list-boundary corner triangles), `FUN_00450e70` (`80 × 32` Yes/No highlight box).

use std::fmt::Write as _;

use super::canvas::{gs_channel_to_u8, McCanvas};
use super::state::{
    format_mc_time, save_point_location_name, SaveAddInfoMode, SaveLoadMode, SaveLoadScreen,
    SaveLoadStep, YesNoChoice, MC_VISIBLE_ROWS,
};
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use sh2_core::campaign::SaveSlotKind;
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};

/// `mcDrawPlace` (`0x002467a0`) & `mcDrawSlot` (`0x00245e30`): row outline & corner triangles
/// `0x40000000` (50% alpha black).
const COLOR_ROW_OUTLINE: [u8; 4] = [0, 0, 0, gs_channel_to_u8(0x40)];

/// `mcDrawSlot` (`0x00245e30:1348`): `"File N"` header `(0x80, 0x80, 0x60, 0x80)`.
const COLOR_FILE_HEADER: Sh2TextColor = Sh2TextColor::Custom {
    top: [
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x60),
        gs_channel_to_u8(0x80),
    ],
    bottom: [
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x80),
        gs_channel_to_u8(0x60),
        gs_channel_to_u8(0x80),
    ],
};

/// `mcDrawAddInfo` (`0x00246910:1621`): secondary timer `(0x50, 0x50, 0x10, 0x80)`.
const COLOR_SECONDARY_TIME: Sh2TextColor = Sh2TextColor::Custom {
    top: [
        gs_channel_to_u8(0x50),
        gs_channel_to_u8(0x50),
        gs_channel_to_u8(0x10),
        gs_channel_to_u8(0x80),
    ],
    bottom: [
        gs_channel_to_u8(0x50),
        gs_channel_to_u8(0x50),
        gs_channel_to_u8(0x10),
        gs_channel_to_u8(0x80),
    ],
};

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

/// `mcDrawSlot` (`0x00245e30`), `mcDrawPlace` (`0x002467a0`), `mcDrawAddInfo` (`0x00246910`):
/// `"File N"` header, 5 visible rows with `440 × 39` outlines, uniform `30px` row text,
/// blinking amber highlight bar blended AFTER text, and `6 × 6` list-boundary corner triangles.
pub(super) fn draw_slots(
    screen: &SaveLoadScreen,
    c: &McCanvas,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    sel_alpha: u8,
) {
    let normal_px = c.hi(30.0).max(12);
    let x_scale = c.font_x_scale();
    let total_rows = screen.total_selectable_rows();

    if total_rows == 0 {
        // `mcDrawWarning` (`0x00246bd0`): `(0x100, 0xeb)` h+v centered.
        font.draw_line_centered_aspect(
            rasterizer,
            "No Save Data",
            (c.xi(256.0), c.yi(235.0).saturating_sub(normal_px / 2)),
            normal_px,
            x_scale,
            COLOR_WARNING_YELLOW,
            false,
        );
        return;
    }

    // `"File N"` header at `(36, 110)` (`0x24, 0x6e`, `MC/mc_menu.c:1348, 1379`).
    let header = if screen.config.unlimited_slots {
        "SILENT HILL 2 Save Files"
    } else {
        "File 1"
    };
    font.draw_line_styled_aspect(
        rasterizer,
        header,
        (c.xi(36.0), c.yi(110.0)),
        normal_px,
        x_scale,
        COLOR_FILE_HEADER,
        false,
    );

    let rx0 = c.xi(36.0);
    let rw = c.wi(440.0);
    let rh = c.hi(39.0);
    let stroke = c.sy.round().max(1.0) as usize;
    let mut scratch = String::with_capacity(64);
    let mut visible_slots = screen.active_card_slots_iter().skip(screen.scroll_top);

    for vis in 0..MC_VISIBLE_ROWS {
        let row_idx = screen.scroll_top + vis;
        if row_idx >= total_rows {
            break;
        }
        // `mcDrawPlace` (`0x002467a0:1556-1575`): row box `x=36..476`, `y=row_y..row_y+39`,
        // text at `(44, row_y + 4)`.
        let row_y = 150.0 + (vis as f32) * 40.0;
        rasterizer.draw_rect_outline(rx0, c.yi(row_y), rw, rh, stroke, COLOR_ROW_OUTLINE);

        let text_y = c.yi(row_y + 4.0);
        if let Some(entry) = visible_slots.next() {
            let label: &str = if entry.is_corrupted {
                "Corrupted Data"
            } else {
                let base = save_point_location_name(
                    entry.snapshot.save_point_name_id,
                    &entry.snapshot.room_id,
                );
                match entry.kind {
                    SaveSlotKind::Manual => base,
                    SaveSlotKind::Quicksave => {
                        scratch.clear();
                        let _ = write!(scratch, "[QS] {base}");
                        scratch.as_str()
                    }
                    SaveSlotKind::Autosave => {
                        scratch.clear();
                        let _ = write!(scratch, "[AUTO] {base}");
                        scratch.as_str()
                    }
                }
            };
            font.draw_line_styled_aspect(
                rasterizer,
                label,
                (c.xi(44.0), text_y),
                normal_px,
                x_scale,
                Sh2TextColor::White,
                false,
            );

            // `mcDrawAddInfo` (`0x00246910`): right-column play time / secondary timer / endings.
            if !entry.is_corrupted {
                match screen.add_info_mode {
                    SaveAddInfoMode::PlayTime => {
                        let t = format_mc_time(entry.snapshot.play_time_secs);
                        font.draw_line_styled_aspect(
                            rasterizer,
                            &t,
                            (c.xi(316.0), text_y),
                            normal_px,
                            x_scale,
                            Sh2TextColor::White,
                            false,
                        );
                    }
                    SaveAddInfoMode::SecondaryTime => {
                        let t = format_mc_time(entry.snapshot.secondary_timer_secs);
                        font.draw_line_styled_aspect(
                            rasterizer,
                            &t,
                            (c.xi(316.0), text_y),
                            normal_px,
                            x_scale,
                            COLOR_SECONDARY_TIME,
                            false,
                        );
                    }
                    SaveAddInfoMode::EndingsCleared => {
                        const STARS: &str = "*******";
                        let count =
                            ((entry.endings_seen_mask() & 0x7f).count_ones() as usize).min(7);
                        if count > 0 {
                            let stars = &STARS[..count];
                            // `mcDrawAddInfo:1612`: `x = 0x1d4 (468) - count * 0x16 (22)`.
                            let x_512 = 468.0 - (count as f32) * 22.0;
                            font.draw_line_styled_aspect(
                                rasterizer,
                                stars,
                                (c.xi(x_512), text_y),
                                normal_px,
                                x_scale,
                                Sh2TextColor::GoldSelected,
                                false,
                            );
                        }
                    }
                }
            }
        } else {
            font.draw_line_styled_aspect(
                rasterizer,
                "Save Possible",
                (c.xi(44.0), text_y),
                normal_px,
                x_scale,
                Sh2TextColor::White,
                false,
            );
        }
    }

    // Selection highlight bar blended AFTER row text (`mcDrawSlot:1430-1448` / `FUN_00450770`):
    // PS2 GS `0x208080` (`RGB = [255, 255, 64]`), height `h(39.0)`.
    if screen.cursor_row >= screen.scroll_top
        && screen.cursor_row < screen.scroll_top + MC_VISIBLE_ROWS
    {
        let vis_cursor = (screen.cursor_row - screen.scroll_top) as f32;
        let bar_y_512 = 150.0 + vis_cursor * 40.0 + screen.scroll_anim * 40.0;
        rasterizer.fill_rect(
            rx0,
            c.yi(bar_y_512),
            rw,
            rh,
            [
                gs_channel_to_u8(0x80),
                gs_channel_to_u8(0x80),
                gs_channel_to_u8(0x20),
                sel_alpha,
            ],
        );
    }

    // Top & bottom `6 × 6` list-boundary corner triangles (`mcDrawSlot:1449-1513` / `FUN_00450ab0`).
    let tri = |p0: (f32, f32), p1: (f32, f32), p2: (f32, f32)| {
        [
            (c.x(p0.0), c.y(p0.1)),
            (c.x(p1.0), c.y(p1.1)),
            (c.x(p2.0), c.y(p2.1)),
        ]
    };
    if screen.scroll_top == 0 {
        rasterizer.fill_triangle(
            tri((37.0, 151.0), (43.0, 151.0), (37.0, 157.0)),
            COLOR_ROW_OUTLINE,
        );
        rasterizer.fill_triangle(
            tri((475.0, 151.0), (469.0, 151.0), (475.0, 157.0)),
            COLOR_ROW_OUTLINE,
        );
    }
    if screen.scroll_top + MC_VISIBLE_ROWS >= total_rows {
        let vis_count = (total_rows - screen.scroll_top).min(MC_VISIBLE_ROWS);
        let y_bot = 149.0 + (vis_count as f32) * 40.0;
        rasterizer.fill_triangle(
            tri((37.0, y_bot), (43.0, y_bot), (37.0, y_bot - 6.0)),
            COLOR_ROW_OUTLINE,
        );
        rasterizer.fill_triangle(
            tri((475.0, y_bot), (469.0, y_bot), (475.0, y_bot - 6.0)),
            COLOR_ROW_OUTLINE,
        );
    }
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
            }
        }
    }
}
