//! Authentic PS2 `Item/otn_option.c` (`0x002171a0`, `0x002184e0`, `0x0021a320`, `0x002196c0`/
//! `0x00219bd0`) screen rasterization, octagon panel geometry, volume slider blocks, and contextual
//! help strings.

mod fingerprint;
mod help_text;
pub(crate) mod primitives;
mod rows;

use super::localized_strings;
use super::subscreens::{
    draw_brightness_subscreen_with_arrows, draw_controller_config_subscreen, glyph_prompt_labels,
    viewport_512_448, OptionsSubScreen,
};
use super::unsaved_prompt::draw_unsaved_changes_prompt;
use super::{OptionsMenu, OptionsTab};
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
pub use fingerprint::{options_render_fingerprint, options_static_render_fingerprint};
pub(crate) use help_text::option_help_text;
use primitives::draw_look_cur_bar;
pub use primitives::draw_polygon;
pub(crate) use rows::fit_value_font_size;
#[cfg(test)]
pub(crate) use rows::VALUE_RIGHT_MARGIN_V;
use rows::{draw_options_rows, options_tab_row_metrics, RowLayout};
pub use rows::{options_pulsing_arrows, OptionsPulsingArrow};

/// Controls optional dynamic sub-layers when rasterizing the Options screen (`SH2-530`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OptionsRenderOptions {
    /// When `true` (default), rasterizes pulsing `allow_l`/`allow_r` arrows on the CPU.
    /// Set to `false` when compositing pulsing arrows on the GPU for zero-upload steady state.
    pub draw_arrows: bool,
}

impl Default for OptionsRenderOptions {
    fn default() -> Self {
        Self { draw_arrows: true }
    }
}

/// Draws the authentic options screen matching PS2 `Item/otn_option.c` (`look_board` `0x002171a0`,
/// `option_font` `0x0021a320`, `look_cur` `0x002184e0`, `look_bgm`/`look_se` `0x002159d0`/`0x00216500`,
/// `allow_l`/`allow_r` `0x002196c0`/`0x00219bd0`) and dispatches active PS2 subscreens (`bright_main`,
/// `config_main`).
pub fn draw_options_screen(menu: &OptionsMenu, font: &AtlasFont, rast: &mut TextRasterizer) {
    draw_options_screen_with_options(menu, font, rast, OptionsRenderOptions::default());
}

/// Draws the static Options screen layer without CPU-rasterized pulsing `allow_l`/`allow_r`
/// arrows so callers can composite arrows on the GPU (`SH2-530`).
pub fn draw_options_screen_without_arrows(
    menu: &OptionsMenu,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
) {
    draw_options_screen_with_options(
        menu,
        font,
        rast,
        OptionsRenderOptions { draw_arrows: false },
    );
}

/// Draws the Options screen with configurable dynamic sub-layers (`SH2-530`).
#[allow(clippy::excessive_precision)]
pub fn draw_options_screen_with_options(
    menu: &OptionsMenu,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
    opts: OptionsRenderOptions,
) {
    match menu.sub_screen {
        OptionsSubScreen::BrightnessCalibration => {
            draw_brightness_subscreen_with_arrows(menu, font, rast, opts.draw_arrows);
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
            crate::credits_attribution::draw_attribution_credits_screen_with_summary(
                rast,
                font,
                menu.sh2ee_installed,
                menu.sh2ee_credits_bik_present,
                menu.sh2ee_pack_summary.as_deref(),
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
    let (max_visible_rows, base_y_v, step_y_v) = options_tab_row_metrics(menu.active_tab);
    let visible_start = menu.scroll_offset.min(item_count.saturating_sub(1));
    let visible_end = (visible_start + max_visible_rows).min(item_count);
    let visible_sel_row = menu.selected_index.saturating_sub(visible_start);

    // Draw `look_cur` (`0x002184e0`) dark gradient highlight bar behind active row
    let sel_cy_512 = (base_y_v + visible_sel_row as f32 * step_y_v) - 224.0 + 12.0;
    draw_look_cur_bar(rast, sel_cy_512);

    // Draw right-edge vertical scrollbar track & beveled thumb on scrollable submenus (`item_count > max_visible_rows`)
    let has_scrollbar = item_count > max_visible_rows;
    if has_scrollbar {
        draw_scrollbar(
            rast,
            x_offset,
            scale_x,
            scale_y,
            item_count,
            max_visible_rows,
            visible_start,
        );
    }

    let layout = RowLayout {
        x_offset,
        scale_x,
        scale_y,
        base_y_v,
        step_y_v,
        visible_start,
        visible_end,
        has_scrollbar,
        draw_arrows: opts.draw_arrows,
    };
    draw_options_rows(menu, font, rast, &layout);

    // Description text inside the bottom chamfered panel (`[-210, +210]` = `[46, 466]` in 512×448;
    // safe inner width `400.0` px with `10 px` symmetric margins). Fit font size via
    // `fit_value_font_size` so no description ever overflows or clips off the footer border.
    let center_panel_x = (x_offset + 256.0 * scale_x).round() as usize;
    let help_y = (388.0 * scale_y).round() as usize;
    let help_base_size = if menu.active_tab == OptionsTab::Mods {
        (17.5 * scale_y).round().max(11.0) as usize
    } else {
        (19.0 * scale_y).round().max(12.0) as usize
    };
    let help_min_size = (11.0 * scale_y).round().max(9.0) as usize;
    let max_help_w = (400.0 * scale_x).round().max(64.0) as usize;

    let opt_msgs = menu.localized_messages.as_deref();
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

/// Draws the right-edge vertical scrollbar track and beveled metallic thumb for scrollable tabs.
fn draw_scrollbar(
    rast: &mut TextRasterizer,
    x_offset: f32,
    scale_x: f32,
    scale_y: f32,
    item_count: usize,
    max_visible_rows: usize,
    visible_start: usize,
) {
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

#[cfg(test)]
mod tests;
