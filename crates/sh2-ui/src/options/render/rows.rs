//! Row rasterization for `OptionsSubScreen::None` (`SLUS_202.28` `Item/otn_option.c`):
//! - `option_font` (`0x0021a320`): unselected grey pass + crisp `(-2, -2)` selected pass.
//! - `look_bgm`/`look_se` (`0x002159d0`/`0x00216500`): 15-bar volume sliders.
//! - `allow_l`/`allow_r` (`0x002196c0`/`0x00219bd0`): pulsing lavender `< >` selection arrows.

use super::super::localized_strings;
use super::super::subscreens::{
    arrow_pulse_alpha, draw_option_row_arrow, viewport_512_448_dims, ArrowDir, OptionsSubScreen,
};
use super::super::{OptionsMenu, OptionsTab};
use super::primitives::draw_volume_block;
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use sh2_core::config::volume_gain_to_ps2_level;

/// Centered `512×448` tip X coordinate for left row arrow (base at `263.0` — `7 px` left of
/// value column `270.0`, matching `SLUS_202.28` `otn_option.c` `0x00210d50` gap with `10.0` width).
const ALLOW_L_CENTERED_X: f32 = -3.0;

/// Centered `512×448` tip X coordinate for right row arrow on 15-bar volume sliders (base at
/// `441.0` — `7 px` right of the 15th bar's right edge `434.0`, matching `otn_option.c` gap).
const ALLOW_R_SLIDER_CENTERED_X: f32 = 195.0;

/// Minimum centered `512×448` X coordinate for `allow_r` on short discrete values (`SLUS_202.28`
/// `otn_option.c` `0x00210d50:274, 339`, `0x3a` = `58.0` for `On`/`Off`).
const ALLOW_R_MIN_CENTERED_X: f32 = 58.0;

/// Maximum centered `512×448` X coordinate for `allow_r` on non-scrollable discrete rows
/// (`SLUS_202.28` `otn_option.c` `0x00210d50:357`, `0xdc` = `220.0`).
const ALLOW_R_MAX_CENTERED_X: f32 = 220.0;

/// Proportional row-arrow width in `512×448` space (`10.0 × 23.0`, flush with `look_bgm` `23.0` bars).
const ARROW_WIDTH_V: f32 = 10.0;

/// Horizontal gap between value text / volume bars and arrow base (`270.0 - 263.0 = 7.0`,
/// matching `441.0 - 434.0 = 7.0` from `otn_option.c`).
const ARROW_VALUE_GAP_V: f32 = 7.0;

/// Virtual-px right margin reserved between the value column and `Mods` `[^]` (`408.0`) or the
/// scrollbar `track_x` (`468.0`) so pulsing `allow_r` (`0x00219bd0`) never overlaps long value
/// text (`ARROW_VALUE_GAP_V + ARROW_WIDTH_V + 4.0 = 21.0`).
pub(crate) const VALUE_RIGHT_MARGIN_V: f32 = ARROW_VALUE_GAP_V + ARROW_WIDTH_V + 4.0;

/// Layout parameters for rendering visible options rows in `512×448` virtual space.
pub(super) struct RowLayout {
    pub x_offset: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub base_y_v: f32,
    pub step_y_v: f32,
    pub visible_start: usize,
    pub visible_end: usize,
    pub has_scrollbar: bool,
    pub draw_arrows: bool,
}

/// Screen-space bounding rectangle and pulse alpha for a GPU-composited `allow_l`/`allow_r`
/// (`SLUS_202.28` `0x002196c0`/`0x00219bd0`, `sh2pc.exe` `FUN_00460a00`/`FUN_00460e80`)
/// pulsing selection arrow (`SH2-530`).
///
/// Coordinates `(x, y, w, h)` are in `rast_vp` pixel space (matching `draw_option_row_arrow` /
/// `draw_option_arrow`), so GPU blitters map them into the orbited presentation viewport via
/// `vp_x + x * (vp_w / rast_w)`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OptionsPulsingArrow {
    /// Arrow direction (`ArrowDir::Left` or `ArrowDir::Right`).
    pub dir: ArrowDir,
    /// Left edge X in `rast_vp` pixels.
    pub x: f32,
    /// Top edge Y in `rast_vp` pixels.
    pub y: f32,
    /// Bounding box width in `rast_vp` pixels.
    pub w: f32,
    /// Bounding box height in `rast_vp` pixels.
    pub h: f32,
    /// Exact `sh2pc.exe` `FUN_00460a00` unshifted alpha (`50..=110` idle, `100..=160` pressed).
    pub alpha: u8,
}

/// Computes `(max_visible_rows, base_y_v, step_y_v)` for `OptionsSubScreen::None`.
#[inline]
pub(super) fn options_tab_row_metrics(tab: OptionsTab) -> (usize, f32, f32) {
    if tab == OptionsTab::Root {
        (11usize, 74.0f32, 25.0f32)
    } else {
        (10usize, 81.0f32, 27.0f32)
    }
}

/// Returns the pair of pulsing `allow_l`/`allow_r` arrows (`SLUS_202.28` `0x002196c0`/`0x00219bd0`,
/// `sh2pc.exe` `FUN_00460a00`/`FUN_00460e80`) visible for the current `OptionsMenu` state in
/// `rast_vp` pixel coordinates, or `None` when the active screen/row has no pulsing arrows.
#[must_use]
pub fn options_pulsing_arrows(
    menu: &OptionsMenu,
    font: &AtlasFont,
    rast_vp: (usize, usize),
) -> Option<[OptionsPulsingArrow; 2]> {
    if rast_vp.0 == 0 || rast_vp.1 == 0 {
        return None;
    }
    let (x_offset, scale_x, scale_y) = viewport_512_448_dims(rast_vp.0, rast_vp.1);
    let alpha = arrow_pulse_alpha(menu.anim_frame, false);
    let make_arrow =
        |dir: ArrowDir, vx_min: f32, vy_min: f32, vw: f32, vh: f32| OptionsPulsingArrow {
            dir,
            x: x_offset + (vx_min + 256.0) * scale_x,
            y: (vy_min + 224.0) * scale_y,
            w: vw * scale_x,
            h: vh * scale_y,
            alpha,
        };

    match menu.sub_screen {
        OptionsSubScreen::BrightnessCalibration => {
            // `bright_main` (`0x00212ec0`, `Item/otn_option.c:730-731`) & `sh2pc.exe`
            // `FUN_00460a00` (`sh2pc_00460000.c:3590`): `allow_l(10, 180)`, `allow_r(90, 180)`,
            // full-size `12.0 × 36.0` (`±18.0` vertical).
            let left = make_arrow(ArrowDir::Left, 10.0, 180.0 - 18.0, 12.0, 36.0);
            let right = make_arrow(ArrowDir::Right, 90.0 - 12.0, 180.0 - 18.0, 12.0, 36.0);
            Some([left, right])
        }
        OptionsSubScreen::None => {
            let item_count = menu.item_count();
            if item_count == 0 || menu.selected_index >= item_count {
                return None;
            }
            let (max_visible_rows, base_y_v, step_y_v) = options_tab_row_metrics(menu.active_tab);
            let visible_start = menu.scroll_offset.min(item_count.saturating_sub(1));
            let visible_end = (visible_start + max_visible_rows).min(item_count);
            if menu.selected_index < visible_start || menu.selected_index >= visible_end {
                return None;
            }
            let vis_row = menu.selected_index - visible_start;
            let y_v = base_y_v + vis_row as f32 * step_y_v;
            let row_cy = y_v - 224.0 + 12.0;

            let (label, val) = menu.item_display_cow(menu.selected_index)?;
            let raw_label = menu
                .item_display(menu.selected_index)
                .map(|(l, _)| l)
                .unwrap_or(label.as_ref());
            let opt_msgs = menu.localized_messages.as_deref();
            let val = if menu.active_tab == OptionsTab::Mods {
                val
            } else {
                localized_strings::localize_value(opt_msgs, raw_label, val)
            };

            let is_slider = (menu.active_tab == OptionsTab::Audio
                || menu.active_tab == OptionsTab::Root)
                && matches!(
                    raw_label,
                    "BGM Volume" | "SFX Volume" | "Master Volume" | "Dialogue Volume"
                );
            if !is_slider && !is_row_adjustable(menu, raw_label, val.as_ref()) {
                return None;
            }

            let right_tip_cx = if is_slider {
                ALLOW_R_SLIDER_CENTERED_X
            } else {
                let has_mods_buttons = menu.active_tab == OptionsTab::Mods && !menu.mods.is_empty();
                let has_scrollbar = item_count > max_visible_rows;
                let val_left_x = (x_offset + 270.0 * scale_x).round() as usize;
                let val_right_v = if has_mods_buttons {
                    408.0 - VALUE_RIGHT_MARGIN_V
                } else {
                    468.0 - VALUE_RIGHT_MARGIN_V
                };
                let val_right_x = (x_offset + val_right_v * scale_x).round() as usize;
                let max_val_w = val_right_x.saturating_sub(val_left_x);
                let max_arrow_r_cx = if has_mods_buttons {
                    408.0 - 4.0 - 256.0
                } else if has_scrollbar {
                    468.0 - 4.0 - 256.0
                } else {
                    ALLOW_R_MAX_CENTERED_X
                };
                let font_size = (22.5 * scale_y).round().max(14.0) as usize;
                let min_val_font_size = (14.0 * scale_y).round().max(11.0) as usize;
                let val_font_size =
                    fit_value_font_size(font, &val, font_size, min_val_font_size, max_val_w);
                let val_w_v = font.text_width(&val, val_font_size) as f32 / scale_x.max(0.01);
                let val_end_cx = (270.0 - 256.0) + val_w_v;
                (val_end_cx + ARROW_VALUE_GAP_V + ARROW_WIDTH_V)
                    .clamp(ALLOW_R_MIN_CENTERED_X, max_arrow_r_cx)
            };

            let left = make_arrow(
                ArrowDir::Left,
                ALLOW_L_CENTERED_X,
                row_cy - 11.5,
                ARROW_WIDTH_V,
                23.0,
            );
            let right = make_arrow(
                ArrowDir::Right,
                right_tip_cx - ARROW_WIDTH_V,
                row_cy - 11.5,
                ARROW_WIDTH_V,
                23.0,
            );
            Some([left, right])
        }
        OptionsSubScreen::HdrCalibrationWizard
        | OptionsSubScreen::ControllerConfig
        | OptionsSubScreen::CreditsAttribution
        | OptionsSubScreen::UnsavedChangesPrompt => None,
    }
}

/// Returns `true` if a row with `(tab, raw_label, val)` is a horizontally adjustable option
/// (volume slider or discrete setting) that should display `allow_l`/`allow_r` (`0x002196c0`/
/// `0x00219bd0`) pulsing `< >` arrows when selected.
///
/// Excludes submenu launchers (empty value), action/subscreen launchers, and locked rows.
#[must_use]
pub(super) fn is_row_adjustable(menu: &OptionsMenu, raw_label: &str, val: &str) -> bool {
    if val.is_empty() || val.starts_with("LOCKED") || val.starts_with("[Press") {
        return false;
    }
    if menu.active_tab == OptionsTab::Mods && menu.mods.is_empty() {
        return false;
    }
    !matches!(
        raw_label,
        "FMV Cutscene Viewer"
            | "Test Rooms"
            | "Loading Screen Preview"
            | "Test Rooms Launcher"
            | "HDR & Display Wizard"
            | "Brightness Calibration"
            | "Controller Config (PS2)"
            | "Credits & Attribution"
            | "Import SH2:EE d3d8.ini"
            | "SH2:EE Enhancements"
            | "Installed Mods"
    )
}

/// Draws all visible option rows, volume slider bars, mod-order buttons, and pulsing lavender
/// `allow_l`/`allow_r` (`0x002196c0`/`0x00219bd0`) selection arrows on the active adjustable row.
pub(super) fn draw_options_rows(
    menu: &OptionsMenu,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
    layout: &RowLayout,
) {
    let x_offset = layout.x_offset;
    let scale_x = layout.scale_x;
    let scale_y = layout.scale_y;

    let center_panel_x = (x_offset + 256.0 * scale_x).round() as usize;
    let label_right_x = (x_offset + 240.0 * scale_x).round() as usize;
    // `option_font` (`0x0021a320`): value column `x = 0x10e` (270) unselected, `0x10c` (268) selected.
    // Reserve `VALUE_RIGHT_MARGIN_V` (`ARROW_VALUE_GAP_V + ARROW_WIDTH_V + 4.0 = 21.0`) virtual px
    // before `Mods` `[^]` (`408.0`) or scrollbar `track_x` (`468.0`) so `allow_r` never overlaps
    // long value text.
    let val_left_x = (x_offset + 270.0 * scale_x).round() as usize;
    let has_mods_buttons = menu.active_tab == OptionsTab::Mods && !menu.mods.is_empty();
    let val_right_v = if has_mods_buttons {
        408.0 - VALUE_RIGHT_MARGIN_V
    } else {
        468.0 - VALUE_RIGHT_MARGIN_V
    };
    let val_right_x = (x_offset + val_right_v * scale_x).round() as usize;
    let max_val_w = val_right_x.saturating_sub(val_left_x);

    let max_arrow_r_cx = if has_mods_buttons {
        408.0 - 4.0 - 256.0
    } else if layout.has_scrollbar {
        468.0 - 4.0 - 256.0
    } else {
        ALLOW_R_MAX_CENTERED_X
    };

    let font_size = (22.5 * scale_y).round().max(14.0) as usize;
    let min_val_font_size = (14.0 * scale_y).round().max(11.0) as usize;
    let pop_dx = (2.0 * scale_x).round().max(1.0) as usize;
    let pop_dy = (2.0 * scale_y).round().max(1.0) as usize;

    // `option_font` (`SLUS_202.28` `0x0021a320`, `Item/otn_option.c:2996-3001` & `sh2pc.exe`
    // `FUN_004613a0` `0x004613a0`): unselected pass uses `fontSetColorDirect(0x3f, 0x3f, 0x3f, 0x60)`
    // in PS2 GS `0..=0x80` (`0x80` = unity) space -> `0x3f * 255 / 128 = 125` (`0x7d`),
    // `0x60 * 255 / 128 = 191` (`0xbf`, 75% opacity).
    // Selected rows draw only the crisp `(-2, -2)` full-alpha pass with a subtle dark drop shadow
    // so thin HD vector glyphs never ghost.
    let unsel_rgb = crate::atlas_font::ps2_gs_channel_to_u8(0x3f);
    let unsel_alpha = crate::atlas_font::ps2_gs_channel_to_u8(0x60);
    let unselected_color = Sh2TextColor::Custom {
        top: [unsel_rgb, unsel_rgb, unsel_rgb, unsel_alpha],
        bottom: [unsel_rgb, unsel_rgb, unsel_rgb, unsel_alpha],
    };
    let dirty_unselected_color = Sh2TextColor::Custom {
        top: [0xe8, 0xc8, 0x70, 0xb8],
        bottom: [0xd4, 0xaa, 0x50, 0xb8],
    };
    let dirty_selected_color = Sh2TextColor::GoldSelected;

    let opt_msgs = menu.localized_messages.as_deref();
    for (vis_row, idx) in (layout.visible_start..layout.visible_end).enumerate() {
        let Some((label, val)) = menu.item_display_cow(idx) else {
            continue;
        };
        let is_dirty_row = menu.is_row_dirty(idx);
        let raw_label = menu
            .item_display(idx)
            .map(|(l, _)| l)
            .unwrap_or(label.as_ref());
        let disp_label = if menu.active_tab == OptionsTab::Mods {
            label.as_ref()
        } else {
            localized_strings::localize_label(opt_msgs, raw_label)
        };
        let label_owned;
        let label: &str = if is_dirty_row {
            label_owned = format!("* {disp_label}");
            &label_owned
        } else {
            disp_label
        };
        let val = if menu.active_tab == OptionsTab::Mods {
            val
        } else {
            localized_strings::localize_value(opt_msgs, raw_label, val)
        };
        let y_v = layout.base_y_v + vis_row as f32 * layout.step_y_v;
        let y = (y_v * scale_y).round() as usize;
        let row_cy = y_v - 224.0 + 12.0;
        let is_selected = idx == menu.selected_index;
        let row_unselected_color = if is_dirty_row {
            dirty_unselected_color
        } else {
            unselected_color
        };
        let row_selected_color = if is_dirty_row {
            dirty_selected_color
        } else {
            Sh2TextColor::White
        };

        let is_slider = (menu.active_tab == OptionsTab::Audio
            || menu.active_tab == OptionsTab::Root)
            && matches!(
                raw_label,
                "BGM Volume" | "SFX Volume" | "Master Volume" | "Dialogue Volume"
            );

        if val.is_empty()
            || matches!(
                raw_label,
                "FMV Cutscene Viewer"
                    | "Test Rooms"
                    | "Loading Screen Preview"
                    | "Test Rooms Launcher"
            )
        {
            if is_selected {
                font.draw_line_centered(
                    rast,
                    label,
                    (
                        center_panel_x.saturating_sub(pop_dx),
                        y.saturating_sub(pop_dy),
                    ),
                    font_size,
                    row_selected_color,
                    true,
                );
            } else {
                font.draw_line_centered(
                    rast,
                    label,
                    (center_panel_x, y),
                    font_size,
                    row_unselected_color,
                    false,
                );
            }
            continue;
        }

        let label_w = font.text_width(label, font_size);
        let lx = label_right_x.saturating_sub(label_w);
        if is_selected {
            font.draw_line_styled(
                rast,
                label,
                (lx.saturating_sub(pop_dx), y.saturating_sub(pop_dy)),
                font_size,
                row_selected_color,
                true,
            );
        } else {
            font.draw_line_styled(rast, label, (lx, y), font_size, row_unselected_color, false);
        }

        if is_slider {
            let vol_pct = match raw_label {
                "Master Volume" => menu.draft_config.audio.master_volume,
                "BGM Volume" => menu.draft_config.audio.bgm_volume,
                "SFX Volume" => menu.draft_config.audio.sfx_volume,
                "Dialogue Volume" => menu.draft_config.audio.dialogue_volume,
                _ => 1.0,
            };
            // `look_bgm`/`look_se` (`0x002159d0`/`0x00216500`): 16 levels (`0..=15`),
            // 15 vertical bars starting at centered `x = 15` (`271` top-left), pitch `0xb` (11px).
            let active_blocks = volume_gain_to_ps2_level(vol_pct) as usize;
            let block_y = (y_v * scale_y).round() as i32;
            for b in 0..15 {
                let bx_v = 271.0 + (b as f32) * 11.0;
                let bx = (x_offset + bx_v * scale_x).round() as i32;
                draw_volume_block(
                    rast,
                    bx,
                    block_y,
                    scale_x,
                    scale_y,
                    b < active_blocks,
                    is_selected,
                );
            }
            if is_selected && layout.draw_arrows {
                draw_option_row_arrow(
                    rast,
                    ALLOW_L_CENTERED_X,
                    row_cy,
                    ArrowDir::Left,
                    menu.anim_frame,
                    false,
                );
                draw_option_row_arrow(
                    rast,
                    ALLOW_R_SLIDER_CENTERED_X,
                    row_cy,
                    ArrowDir::Right,
                    menu.anim_frame,
                    false,
                );
            }
        } else {
            let val_font_size =
                fit_value_font_size(font, &val, font_size, min_val_font_size, max_val_w);
            if is_selected {
                font.draw_line_styled(
                    rast,
                    &val,
                    (val_left_x.saturating_sub(pop_dx), y.saturating_sub(pop_dy)),
                    val_font_size,
                    row_selected_color,
                    true,
                );
                if layout.draw_arrows && is_row_adjustable(menu, raw_label, val.as_ref()) {
                    let val_w_v = font.text_width(&val, val_font_size) as f32 / scale_x.max(0.01);
                    let val_end_cx = (270.0 - 256.0) + val_w_v;
                    let right_tip_cx = (val_end_cx + ARROW_VALUE_GAP_V + ARROW_WIDTH_V)
                        .clamp(ALLOW_R_MIN_CENTERED_X, max_arrow_r_cx);
                    draw_option_row_arrow(
                        rast,
                        ALLOW_L_CENTERED_X,
                        row_cy,
                        ArrowDir::Left,
                        menu.anim_frame,
                        false,
                    );
                    draw_option_row_arrow(
                        rast,
                        right_tip_cx,
                        row_cy,
                        ArrowDir::Right,
                        menu.anim_frame,
                        false,
                    );
                }
            } else {
                font.draw_line_styled(
                    rast,
                    &val,
                    (val_left_x, y),
                    val_font_size,
                    row_unselected_color,
                    false,
                );
            }

            if has_mods_buttons {
                let up_x = (x_offset + 408.0 * scale_x).round() as usize;
                let dn_x = (x_offset + 436.0 * scale_x).round() as usize;
                let order_color = if is_selected {
                    Sh2TextColor::White
                } else {
                    unselected_color
                };
                let draw_y = if is_selected {
                    y.saturating_sub(pop_dy)
                } else {
                    y
                };
                font.draw_line_styled(
                    rast,
                    "[^]",
                    (up_x, draw_y),
                    font_size,
                    order_color,
                    is_selected,
                );
                font.draw_line_styled(
                    rast,
                    "[v]",
                    (dn_x, draw_y),
                    font_size,
                    order_color,
                    is_selected,
                );
            }
        }
    }
}

/// Reduces `base_size` down to `min_size` in O(1) font-size steps so `text` fits within `max_width` pixels.
pub(crate) fn fit_value_font_size(
    font: &AtlasFont,
    text: &str,
    base_size: usize,
    min_size: usize,
    max_width: usize,
) -> usize {
    if base_size <= min_size || font.text_width(text, base_size) <= max_width {
        return base_size;
    }
    let raw_adv: usize = text.chars().map(|c| font.advance(c)).sum();
    if raw_adv == 0 {
        return base_size;
    }
    // `text_width(text, s) == ((raw_adv * s) / 64.0).round()`, so solve directly for `s` and clamp.
    let est = (((max_width as f32 + 0.5) * 64.0) / raw_adv as f32).floor() as usize;
    let mut size = est.clamp(min_size, base_size);
    while size < base_size && font.text_width(text, size + 1) <= max_width {
        size += 1;
    }
    while size > min_size && font.text_width(text, size) > max_width {
        size -= 1;
    }
    size
}
