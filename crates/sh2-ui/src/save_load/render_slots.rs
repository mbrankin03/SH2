//! Slot list (`mcDrawSlot`, `mcDrawPlace`, `mcDrawAddInfo`) renderer for `MC/mc_menu.c`.
//!
//! # Ground Truth References
//! - **PS2 Prototype (`SLUS_202.28`):** `mcDrawSlot` (`0x00245e30`), `mcDrawPlace` (`0x002467a0`),
//!   `mcDrawAddInfo` (`0x00246910`).
//! - **Retail PC (`sh2pc.exe`):** `FUN_00450770` (selection highlight bar), `FUN_00450ab0`
//!   (list-boundary corner triangles).

use std::fmt::Write as _;

use super::canvas::{gs_channel_to_u8, McCanvas};
use super::render_status::draw_warning;
use super::state::{
    format_mc_time, save_point_location_name, SaveAddInfoMode, SaveLoadScreen, MC_VISIBLE_ROWS,
};
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use sh2_core::campaign::SaveSlotKind;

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
        draw_warning(c, font, rasterizer, "No Save Data");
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
