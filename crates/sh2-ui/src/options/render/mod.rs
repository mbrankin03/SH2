//! Authentic PS2 `optmenu.c` (`0x45e750`, `0x461600`, `0x45bf10`) screen rasterization,
//! octagon panel geometry, volume slider blocks, and contextual help strings.

mod help_text;
pub(crate) mod primitives;

use super::localized_strings;
use super::subscreens::{
    draw_brightness_subscreen, draw_controller_config_subscreen, glyph_prompt_labels,
    viewport_512_448, OptionsSubScreen,
};
use super::unsaved_prompt::draw_unsaved_changes_prompt;
use super::{OptionsMenu, OptionsTab};
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::fingerprint::UiFingerprintHasher;
use crate::font::TextRasterizer;
pub(crate) use help_text::option_help_text;
pub use primitives::draw_polygon;
use primitives::{draw_look_cur_bar, draw_volume_block};
use sh2_core::config::volume_gain_to_ps2_level;

/// Computes a deterministic 64-bit state fingerprint for [`draw_options_screen`] (`SH2-177`).
///
/// Includes active tab, cursor/scroll state, active subscreen & animation phase (`anim_frame % 40`),
/// visible option values, volume slider levels, and viewport dimensions.
#[must_use]
pub fn options_render_fingerprint(menu: &OptionsMenu, viewport: (usize, usize)) -> u64 {
    let mut h = UiFingerprintHasher::with_tag(0x4F50_5449_4F4E_5331);
    h.write_usize(viewport.0);
    h.write_usize(viewport.1);
    h.write_u8(menu.active_tab as u8);
    h.write_usize(menu.selected_index);
    h.write_usize(menu.scroll_offset);
    h.write_bool(menu.is_dirty);
    h.write_u8(menu.draft_config.controls.glyph_style as u8);
    h.write_u8(menu.sub_screen as u8);
    match menu.sub_screen {
        OptionsSubScreen::BrightnessCalibration => {
            h.write_u8(menu.draft_config.game.brightness_level);
            h.write_u32(menu.anim_frame % 40);
        }
        OptionsSubScreen::ControllerConfig => {
            h.write_usize(menu.config_row);
            h.write_usize(menu.config_preset_col);
            h.write_u8(menu.draft_config.controls.ps2_bindings.preset as u8);
            for &mask in &menu.draft_config.controls.ps2_bindings.actions {
                h.write_u32(mask);
            }
        }
        OptionsSubScreen::HdrCalibrationWizard => {
            h.write_usize(menu.hdr_wizard_row);
            h.write_u8(menu.draft_config.game.brightness_level);
            h.write_bool(menu.draft_config.video.hdr_output);
            h.write_u32(menu.draft_config.video.hdr_peak_nits);
            h.write_u32(menu.draft_config.video.hdr_paper_white_nits);
            h.write_bool(menu.draft_config.video.oled_care_mode);
            return h.finish();
        }
        OptionsSubScreen::UnsavedChangesPrompt => {
            h.write_u8(menu.unsaved_choice as u8);
        }
        OptionsSubScreen::CreditsAttribution => {
            h.write_bool(menu.sh2ee_installed);
            h.write_bool(menu.sh2ee_credits_bik_present);
            return h.finish();
        }
        OptionsSubScreen::None => {
            h.write_usize(
                menu.localized_messages
                    .as_ref()
                    .map_or(0, |m| std::sync::Arc::as_ptr(m) as usize),
            );
            h.write_bool(menu.audio_pack_status.sh2ee_lossless_present);
            h.write_bool(menu.audio_pack_status.ps2_original_present);
            let item_count = menu.item_count();
            h.write_usize(item_count);
            let max_visible_rows = if menu.active_tab == OptionsTab::Root {
                11usize
            } else {
                10usize
            };
            let visible_start = menu.scroll_offset.min(item_count.saturating_sub(1));
            let visible_end = (visible_start + max_visible_rows).min(item_count);
            for idx in visible_start..visible_end {
                if let Some((label, val)) = menu.item_display_cow(idx) {
                    h.write_str(label.as_ref());
                    h.write_str(val.as_ref());
                }
            }
            if matches!(menu.active_tab, OptionsTab::Root | OptionsTab::Audio) {
                h.write_u8(volume_gain_to_ps2_level(
                    menu.draft_config.audio.master_volume,
                ));
                h.write_u8(volume_gain_to_ps2_level(menu.draft_config.audio.bgm_volume));
                h.write_u8(volume_gain_to_ps2_level(menu.draft_config.audio.sfx_volume));
                h.write_u8(volume_gain_to_ps2_level(
                    menu.draft_config.audio.dialogue_volume,
                ));
            }
            if menu.active_tab == OptionsTab::Mods {
                h.write_usize(menu.mods.len());
                if let Some(m) = menu.mods.get(menu.selected_index) {
                    h.write_str(&m.version);
                    h.write_str(&m.author);
                    h.write_str(&m.description);
                }
            }
        }
    }
    h.finish()
}

/// Draws the authentic options screen matching PS2 `Item/otn_option.c` (`look_board` `0x002171a0`,
/// `option_font` `0x0021a320`, `look_cur` `0x002184e0`, `look_bgm`/`look_se` `0x002159d0`/`0x00216500`)
/// and dispatches active PS2 subscreens (`bright_main`, `config_main`, `position_main`).
#[allow(clippy::excessive_precision)]
pub fn draw_options_screen(menu: &OptionsMenu, font: &AtlasFont, rast: &mut TextRasterizer) {
    match menu.sub_screen {
        OptionsSubScreen::BrightnessCalibration => {
            draw_brightness_subscreen(menu, font, rast);
            return;
        }
        OptionsSubScreen::HdrCalibrationWizard => {
            super::hdr_wizard::draw_hdr_calibration_wizard(menu, font, rast);
            return;
        }
        OptionsSubScreen::ControllerConfig => {
            draw_controller_config_subscreen(menu, font, rast);
            return;
        }
        OptionsSubScreen::CreditsAttribution => {
            crate::credits_attribution::draw_attribution_credits_screen(
                rast,
                font,
                menu.sh2ee_installed,
                menu.sh2ee_credits_bik_present,
            );
            return;
        }
        OptionsSubScreen::UnsavedChangesPrompt | OptionsSubScreen::None => {}
    }

    // 4:3 pillarboxed projection from PS2 512×448 centered space (`[-256..+256] × [-224..+224]`)
    let (x_offset, scale_x, scale_y) = viewport_512_448(rast);
    let to_centered = |cx: f32, cy: f32| -> (i32, i32) {
        (
            (x_offset + (cx + 256.0) * scale_x).round() as i32,
            ((cy + 224.0) * scale_y).round() as i32,
        )
    };

    // Exact `look_board` (`0x002171a0`) chamfered panels in centered 512×448 coordinates:
    // Top panel: (-210,-165), (+210,-165), (+227,-145), (+227,+155), (-227,+155), (-227,-145)
    let panel_pts = [
        to_centered(-210.0, -165.0),
        to_centered(210.0, -165.0),
        to_centered(227.0, -145.0),
        to_centered(227.0, 155.0),
        to_centered(-227.0, 155.0),
        to_centered(-227.0, -145.0),
    ];

    // Bottom description box: (-227,+161), (+227,+161), (+227,+185), (+210,+205), (-210,+205), (-227,+185)
    let box_pts = [
        to_centered(-227.0, 161.0),
        to_centered(227.0, 161.0),
        to_centered(227.0, 185.0),
        to_centered(210.0, 205.0),
        to_centered(-210.0, 205.0),
        to_centered(-227.0, 185.0),
    ];

    // Outer octagon border: (-212,-170), (+212,-170), (+232,-147), (+232,+187), (+212,+210), (-212,+210), (-232,+187), (-232,-147)
    let outline_pts = [
        to_centered(-212.0, -170.0),
        to_centered(212.0, -170.0),
        to_centered(232.0, -147.0),
        to_centered(232.0, 187.0),
        to_centered(212.0, 210.0),
        to_centered(-212.0, 210.0),
        to_centered(-232.0, 187.0),
        to_centered(-232.0, -147.0),
    ];

    // Exact `look_board` (`0x002171a0`) colors in `sh2pc.exe` D3D8:
    // - `fill: 0x20808080` -> dark charcoal `[0x20, 0x20, 0x20, 0xd8]`
    // - `border: 0x30d06060` -> PS2 `0x30` alpha passed unshifted into D3D8 `0..255` (`48/255 = 18.8%`),
    //   producing SH2:EE's subtle dark blue-gray octagon border `[0x60, 0x60, 0xd0, 0x30]`.
    let fill_color = [0x20, 0x20, 0x20, 0xd8];
    let border_color = [0x60, 0x60, 0xd0, 0x30];

    draw_polygon(rast, &panel_pts, Some(fill_color), Some(border_color));
    draw_polygon(rast, &box_pts, Some(fill_color), Some(border_color));
    draw_polygon(rast, &outline_pts, None, Some(border_color));

    let title_x = (x_offset + 256.0 * scale_x).round() as usize;
    let title_y = (32.0 * scale_y).round() as usize;

    let category_header = match menu.active_tab {
        OptionsTab::Root => "O P T I O N S",
        OptionsTab::Video => "A D V A N C E D   O P T I O N S",
        OptionsTab::Audio => "A U D I O   O P T I O N S",
        OptionsTab::Controls => "C O N T R O L   O P T I O N S",
        OptionsTab::Game => "G A M E   O P T I O N S",
        OptionsTab::Enhanced => "E N H A N C E D   O P T I O N S",
        OptionsTab::Mods => "M O D   M A N A G E R",
        OptionsTab::Debug => "D E B U G   T O O L S",
    };

    font.draw_line_centered(
        rast,
        category_header,
        (title_x, title_y),
        (26.0 * scale_y).round().max(16.0) as usize,
        Sh2TextColor::White,
        true,
    );

    // `option_font` (`0x0021a320`): PS2 baseline `y = 100` (`0x64`), pitch `27` (`0x1b`) in 512×448.
    // Cap visible rows to 10 (`scroll_offset..scroll_offset+10`) so rows never overflow past `y = 379`.
    let item_count = menu.item_count();
    let (max_visible_rows, base_y_v, step_y_v) = if menu.active_tab == OptionsTab::Root {
        (11usize, 74.0f32, 25.0f32)
    } else {
        (10usize, 81.0f32, 27.0f32)
    };
    let visible_start = menu.scroll_offset.min(item_count.saturating_sub(1));
    let visible_end = (visible_start + max_visible_rows).min(item_count);
    let visible_sel_row = menu.selected_index.saturating_sub(visible_start);

    // Draw `look_cur` (`0x002184e0`) dark gradient highlight bar behind active row
    let sel_cy_512 = (base_y_v + visible_sel_row as f32 * step_y_v) - 224.0 + 12.0;
    draw_look_cur_bar(rast, sel_cy_512);

    // Draw right-edge vertical scrollbar track & beveled thumb on scrollable submenus (`item_count > max_visible_rows`)
    if item_count > max_visible_rows {
        let track_x = (x_offset + 468.0 * scale_x).round() as usize;
        let track_y = (80.0 * scale_y).round() as usize;
        let track_w = (4.0 * scale_x).round().max(3.0) as usize;
        let track_h = (264.0 * scale_y).round().max(40.0) as usize;

        // Recessed dark track with subtle border matching `look_board` (`0x002171a0`)
        rast.fill_rect(track_x, track_y, track_w, track_h, [0x12, 0x12, 0x15, 0xe0]);
        let max_scroll = (item_count - max_visible_rows).max(1);
        let thumb_h = ((track_h as f32 * max_visible_rows as f32) / item_count as f32)
            .round()
            .max(18.0 * scale_y) as usize;
        let avail_h = track_h.saturating_sub(thumb_h);
        let scroll_t = (visible_start as f32 / max_scroll as f32).clamp(0.0, 1.0);
        let thumb_y = track_y + (avail_h as f32 * scroll_t).round() as usize;
        let thumb_w = (6.0 * scale_x).round().max(4.0) as usize;
        let thumb_x = track_x.saturating_sub((thumb_w.saturating_sub(track_w)) / 2);
        let bevel = (1.0 * scale_x).round().max(1.0) as usize;

        // Beveled metallic grey thumb matching `look_bgm` (`0x002159d0`) volume bars
        rast.fill_rect(thumb_x, thumb_y, thumb_w, thumb_h, [0x45, 0x45, 0x4a, 0xff]);
        rast.fill_rect(
            thumb_x,
            thumb_y,
            thumb_w.saturating_sub(bevel),
            thumb_h.saturating_sub(bevel),
            [0xb8, 0xb8, 0xc0, 0xff],
        );
        if thumb_w > 2 * bevel && thumb_h > 2 * bevel {
            rast.fill_rect(
                thumb_x + bevel,
                thumb_y + bevel,
                thumb_w - 2 * bevel,
                thumb_h - 2 * bevel,
                [0x86, 0x86, 0x8e, 0xff],
            );
        }
    }

    let center_panel_x = (x_offset + 256.0 * scale_x).round() as usize;
    let label_right_x = (x_offset + 240.0 * scale_x).round() as usize;
    // `option_font` (`0x0021a320`): value column `x = 0x10e` (270) unselected, `0x10c` (268) selected.
    // Right bound is derived from existing `Mods` `[^]` button (`408.0`) or scrollbar `track_x` (`468.0`,
    // inside `look_board` `0x002171a0` right border `483.0`) minus a `6.0` virtual-px gutter.
    let val_left_x = (x_offset + 270.0 * scale_x).round() as usize;
    let val_right_v = if menu.active_tab == OptionsTab::Mods && !menu.mods.is_empty() {
        408.0 - 6.0
    } else {
        468.0 - 6.0
    };
    let val_right_x = (x_offset + val_right_v * scale_x).round() as usize;
    let max_val_w = val_right_x.saturating_sub(val_left_x);
    let font_size = (22.5 * scale_y).round().max(14.0) as usize;
    let min_val_font_size = (14.0 * scale_y).round().max(11.0) as usize;
    let pop_dx = (2.0 * scale_x).round().max(1.0) as usize;
    let pop_dy = (2.0 * scale_y).round().max(1.0) as usize;

    // Exact `option_font` (`0x0021a320`) unselected pass color: `alpha = 0x60` soft grey so
    // the selected `(-2, -2)` full-alpha white pass reads as a crisp pop with subtle shadow.
    let unselected_color = Sh2TextColor::Custom {
        top: [0x90, 0x90, 0x90, 0x60],
        bottom: [0x90, 0x90, 0x90, 0x60],
    };
    let dirty_unselected_color = Sh2TextColor::Custom {
        top: [0xe8, 0xc8, 0x70, 0xb8],
        bottom: [0xd4, 0xaa, 0x50, 0xb8],
    };
    let dirty_selected_color = Sh2TextColor::GoldSelected;

    let opt_msgs = menu.localized_messages.as_deref();
    for (vis_row, idx) in (visible_start..visible_end).enumerate() {
        if let Some((label, val)) = menu.item_display_cow(idx) {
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
            let y_v = base_y_v + vis_row as f32 * step_y_v;
            let y = (y_v * scale_y).round() as usize;
            let is_selected = idx == menu.selected_index;
            let row_unselected_color = if is_dirty_row && !is_selected {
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
                && (raw_label == "BGM Volume"
                    || raw_label == "SFX Volume"
                    || raw_label == "Master Volume"
                    || raw_label == "Dialogue Volume");

            if val.is_empty()
                || raw_label == "FMV Cutscene Viewer"
                || raw_label == "Test Rooms"
                || raw_label == "Loading Screen Preview"
                || raw_label == "Test Rooms Launcher"
            {
                font.draw_line_centered(
                    rast,
                    label,
                    (center_panel_x, y),
                    font_size,
                    row_unselected_color,
                    false,
                );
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
                        false,
                    );
                }
            } else {
                let label_w = font.text_width(label, font_size);
                let lx = label_right_x.saturating_sub(label_w);

                // Unselected base pass (`alpha = 0x60`)
                font.draw_line_styled(rast, label, (lx, y), font_size, row_unselected_color, false);
                if is_selected {
                    // Selected crisp pass at `(-2, -2)` (`option_font` `0x0021a320`, `alpha = 0xff`)
                    font.draw_line_styled(
                        rast,
                        label,
                        (lx.saturating_sub(pop_dx), y.saturating_sub(pop_dy)),
                        font_size,
                        row_selected_color,
                        false,
                    );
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
                } else {
                    let val_font_size =
                        fit_value_font_size(font, &val, font_size, min_val_font_size, max_val_w);
                    font.draw_line_styled(
                        rast,
                        &val,
                        (val_left_x, y),
                        val_font_size,
                        row_unselected_color,
                        false,
                    );
                    if is_selected {
                        font.draw_line_styled(
                            rast,
                            &val,
                            (val_left_x.saturating_sub(pop_dx), y.saturating_sub(pop_dy)),
                            val_font_size,
                            row_selected_color,
                            false,
                        );
                    }
                    if menu.active_tab == OptionsTab::Mods && !menu.mods.is_empty() {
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
                            false,
                        );
                        font.draw_line_styled(
                            rast,
                            "[v]",
                            (dn_x, draw_y),
                            font_size,
                            order_color,
                            false,
                        );
                    }
                }
            }
        }
    }

    // Description text inside the bottom chamfered panel (`[-210, +210]` = `[46, 466]` in 512×448;
    // safe inner width `400.0` px with `10 px` symmetric margins). Fit font size via
    // `fit_value_font_size` so no description ever overflows or clips off the footer border.
    let help_y = (388.0 * scale_y).round() as usize;
    let help_base_size = if menu.active_tab == OptionsTab::Mods {
        (17.5 * scale_y).round().max(11.0) as usize
    } else {
        (19.0 * scale_y).round().max(12.0) as usize
    };
    let help_min_size = (11.0 * scale_y).round().max(9.0) as usize;
    let max_help_w = (400.0 * scale_x).round().max(64.0) as usize;

    let mod_help_owned;
    let help_text = if menu.active_tab == OptionsTab::Mods {
        mod_help_owned = menu.mod_help_text(menu.selected_index);
        mod_help_owned.as_str()
    } else {
        let selected_label = menu
            .item_display(menu.selected_index)
            .map(|(l, _)| l)
            .unwrap_or("");
        let fallback = option_help_text(menu.active_tab, selected_label);
        localized_strings::localize_help(opt_msgs, menu.active_tab, selected_label, fallback)
    };
    let help_font_size =
        fit_value_font_size(font, help_text, help_base_size, help_min_size, max_help_w);
    font.draw_line_centered(
        rast,
        help_text,
        (center_panel_x, help_y),
        help_font_size,
        Sh2TextColor::Custom {
            top: [0xa8, 0xa8, 0xa8, 0xff],
            bottom: [0x88, 0x88, 0x88, 0xff],
        },
        true,
    );

    // Dirty/Apply footer hint inside the bottom chamfered box, obeying `controls.glyph_style` (`SH2-253`)
    let footer_y = (410.0 * scale_y).round() as usize;
    let footer_sz = (15.5 * scale_y).round().max(10.0) as usize;
    let (confirm_lbl, cancel_lbl, adjust_lbl) =
        glyph_prompt_labels(menu.draft_config.controls.glyph_style);
    let footer_owned;
    let (footer_text, footer_color) = if menu.has_unsaved_changes() {
        footer_owned =
            format!("[{confirm_lbl}] Apply & Save*   [{cancel_lbl}] Back (Unsaved Changes)");
        (footer_owned.as_str(), Sh2TextColor::GoldSelected)
    } else {
        footer_owned =
            format!("[{adjust_lbl}] Adjust   [{confirm_lbl}] Save & Apply   [{cancel_lbl}] Back");
        (
            footer_owned.as_str(),
            Sh2TextColor::Custom {
                top: [0x88, 0x88, 0x98, 0xd8],
                bottom: [0x70, 0x70, 0x80, 0xd8],
            },
        )
    };
    font.draw_line_centered(
        rast,
        footer_text,
        (center_panel_x, footer_y),
        footer_sz,
        footer_color,
        true,
    );

    if menu.sub_screen == OptionsSubScreen::UnsavedChangesPrompt {
        draw_unsaved_changes_prompt(menu, font, rast);
    }
}

/// Reduces `base_size` down to `min_size` in O(1) font-size steps so `text` fits within `max_width` pixels.
fn fit_value_font_size(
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

#[cfg(test)]
mod tests;
