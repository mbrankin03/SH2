use super::{fmt_u32_stack, COMMAND_TEXT_X};
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use crate::inventory::atlas::{item_icon_rect, project_carousel_slot};
use crate::inventory::health_ecg::{ECG_GS_ALPHA, STATUS_SNAPSHOT_H_448, STATUS_SNAPSHOT_Y_448};
use crate::inventory::widgets::{
    draw_item_allay, draw_look_command, draw_look_volume, draw_look_zanzo_transition,
    draw_lookline, draw_sprite_bar_anchored, draw_stock_line, stock_line_width_for_count,
    Ps2Canvas, LOOK_COMMAND_ROW_PITCH, PS2_UI_HEIGHT, PS2_UI_WIDTH, SPRITE_BAR_WIDTH,
    SPRITE_BAR_X0, SPRITE_TOP_BAR_CY, STOCK_LINE_WIDTH_ON_OFF,
};
use crate::inventory::{
    localized_strings, InventoryFocus, InventoryPlayerSnapshot, InventoryScreen,
    CAROUSEL_UNSELECTED_SCALE, CMD_WIN_MOUSE_Y_MIN,
};
use crate::layout::UiAnchor;
use sh2_core::inventory::ITEM_ID_RADIO;
use sh2_core::lighting::darkness::ITEM_ID_FLASHLIGHT;
use sh2_core::{item_metadata, InventoryManager};
use std::borrow::Cow;

pub(super) fn draw_top_headers(
    screen: &InventoryScreen,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    include_dynamic_layers: bool,
) {
    // `font_print` (`0x001d5cb4..0x001d5cfc`, `sh2pc_00470000.c:2614` `fontCrushOff()` -> `FontSize[0]` = `20x30`)
    // centered over each `sprite` (`0x001d8890`) 6-layer cyan-blue bar (`x0 = 26, 186, 346`, `w = 140`, `cy = 35`).
    let font_px = ((30.0 * c.sy).round() as usize).max(14);
    let x_scale = c.sx / c.sy;
    let y_bar = c.yi(SPRITE_TOP_BAR_CY);
    let y_text = y_bar.saturating_sub(font_px / 2);

    let cmd_active = matches!(
        screen.focus,
        InventoryFocus::CommandWindow | InventoryFocus::RadioVolume
    );
    let msgs = screen.localized_messages.as_deref();
    let cols: [(&str, f32, bool); 3] = [
        (
            localized_strings::header_status(msgs),
            SPRITE_BAR_X0[0],
            false,
        ),
        (
            localized_strings::header_equipment(msgs),
            SPRITE_BAR_X0[1],
            false,
        ),
        (
            localized_strings::header_command(msgs),
            SPRITE_BAR_X0[2],
            cmd_active,
        ),
    ];
    for (col_idx, (label, bar_x, active)) in cols.into_iter().enumerate() {
        let anchor = UiAnchor::for_3col(col_idx);
        if include_dynamic_layers {
            draw_sprite_bar_anchored(
                rasterizer,
                c,
                anchor,
                bar_x,
                SPRITE_TOP_BAR_CY,
                active,
                screen.tab_pulse,
            );
        }
        let cx = c.anchor_xi(anchor, bar_x + SPRITE_BAR_WIDTH * 0.5);
        font.draw_line_centered_aspect(
            rasterizer,
            label,
            (cx, y_text),
            font_px,
            x_scale,
            Sh2TextColor::White,
            true,
        );
    }
}

pub(super) fn draw_equipped_weapon_panel(
    snapshot: &InventoryPlayerSnapshot,
    item_atlas_rgba: Option<(&[u8], usize, usize)>,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
) {
    // Center of middle `Equipment` column (`sprite` col 1: `186 + 140/2 = 256`,
    // `look_hp` vertical center `49 + 105/2 = 101.5`)
    let cx = c.x(SPRITE_BAR_X0[1] + SPRITE_BAR_WIDTH * 0.5);
    let cy = c.y(STATUS_SNAPSHOT_Y_448 + STATUS_SNAPSHOT_H_448 * 0.5);
    let Some(weapon_id) = snapshot.equipped_weapon_item_id else {
        return;
    };

    if let (Some((atlas, aw, ah)), Some(rect)) = (item_atlas_rgba, item_icon_rect(weapon_id)) {
        let sprite_h = (STATUS_SNAPSHOT_H_448 * CAROUSEL_UNSELECTED_SCALE) * c.sy;
        let sprite_w = c.width_for_height(sprite_h, rect.aspect());
        let (u0, v0, u1, v1) = rect.normalized_uv();
        let x0 = cx - sprite_w * 0.5;
        let y0 = cy - sprite_h * 0.5;
        let x1 = cx + sprite_w * 0.5;
        let y1 = cy + sprite_h * 0.5;
        rasterizer.blit_rgba_subrect_scaled((x0, y0, x1, y1), (u0, v0, u1, v1), atlas, aw, ah, 1.0);
    } else if let Some(meta) = item_metadata(weapon_id) {
        let font_sm = ((14.0 * c.sy).round() as usize).clamp(10, 22);
        font.draw_line_centered(
            rasterizer,
            meta.name,
            (cx as usize, cy as usize),
            font_sm,
            Sh2TextColor::SilverUnselected,
            true,
        );
    }

    // `font_print` (`0x001d4c00` lines 2482–2493) + `stock_line(width, 1)` (`0x001da170`):
    // bare magazine count in `FontSize[0]` (`28.0 * c.sy`, `x_scale = c.sx / c.sy`) flanked by
    // two 2px `0xffa0a0a0` bars (`0x1f` / `0x2d`).
    if let Some(loaded) = snapshot.equipped_magazine_rounds {
        let width_512 = stock_line_width_for_count(loaded);
        let (mid_x, mid_y) = draw_stock_line(rasterizer, c, width_512, true);
        let count_px = ((28.0 * c.sy).round() as usize).max(12);
        let x_scale = c.sx / c.sy;
        let mut num_buf = [0u8; 16];
        let num_str = fmt_u32_stack(loaded, &mut num_buf);
        font.draw_line_centered_aspect(
            rasterizer,
            num_str,
            (c.xi(mid_x), c.yi(mid_y).saturating_sub(count_px / 2)),
            count_px,
            x_scale,
            Sh2TextColor::White,
            true,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_command_column(
    screen: &InventoryScreen,
    inventory: &InventoryManager,
    snapshot: &InventoryPlayerSnapshot,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    include_dynamic_layers: bool,
) {
    // `sh2pc_00470000.c:2614` (`fontCrushOff()` -> `FontSize[0]` = `20x30` in `512x448` space).
    let font_px = ((28.0 * c.sy).round() as usize).max(12);
    let x_scale = c.sx / c.sy;
    let text_x = c.anchor_xi(UiAnchor::Right, COMMAND_TEXT_X);

    // `command_main` case 7 (`DAT_0116e3e4 == 1`, `0x001d0790`) + `look_volume` (`0x001d9480`):
    // render `"Volume"` header at `font_print` `(0x15e = 350, 0x5a = 90)` and 16-bar green meter at `y = 104..124`.
    if screen.focus == InventoryFocus::RadioVolume {
        font.draw_line_styled_aspect(
            rasterizer,
            localized_strings::command_label(
                screen.localized_messages.as_deref(),
                crate::inventory::ItemCommand::Volume,
            ),
            (
                c.anchor_xi(UiAnchor::Right, 350.0),
                c.yi(90.0).saturating_sub(font_px),
            ),
            font_px,
            x_scale,
            Sh2TextColor::White,
            true,
        );
        draw_look_volume(rasterizer, c, snapshot.radio_volume);
        return;
    }

    let cmds: Cow<'_, [crate::inventory::ItemCommand]> =
        if screen.focus == InventoryFocus::CommandWindow {
            Cow::Borrowed(screen.active_commands.as_slice())
        } else if let Some(id) = screen.selected_item_id() {
            Cow::Owned(screen.commands_for_item(id, inventory, snapshot))
        } else {
            return;
        };

    // Exact `look_command` (`0x001d8f50`): smoothly eased Y via `move_near`, `26.0` px/row pitch,
    // full 140px Command column (`x = 90..230` centered = `346..486`), 6-layer green-teal glow.
    let y0_448 = CMD_WIN_MOUSE_Y_MIN;
    let in_cmd = screen.focus == InventoryFocus::CommandWindow;
    if include_dynamic_layers && screen.command_glow > 0.0 && !cmds.is_empty() {
        let half_font_448 = (font_px as f32 / c.sy) * 0.5;
        let bar_cy_448 = y0_448 + half_font_448 + screen.command_cursor_y * LOOK_COMMAND_ROW_PITCH;
        draw_look_command(rasterizer, c, bar_cy_448, screen.command_glow);
    }

    let msgs = screen.localized_messages.as_deref();
    for (idx, cmd) in cmds.iter().enumerate() {
        let ry = c.yi(y0_448 + (idx as f32) * LOOK_COMMAND_ROW_PITCH);
        // `SLUS_202.28` `font_print` (`0x001d4c00`): all active Command Window entries render
        // bright white while the green `look_command` bar highlights the active selection.
        let color = if in_cmd {
            Sh2TextColor::White
        } else {
            Sh2TextColor::MutedFooter
        };
        font.draw_line_styled_aspect(
            rasterizer,
            localized_strings::command_label(msgs, *cmd),
            (text_x, ry),
            font_px,
            x_scale,
            color,
            true,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_carousel_arc(
    screen: &InventoryScreen,
    inventory: &InventoryManager,
    snapshot: &InventoryPlayerSnapshot,
    item_atlas_rgba: Option<(&[u8], usize, usize)>,
    font: &AtlasFont,
    rasterizer: &mut TextRasterizer,
    c: Ps2Canvas,
    include_dynamic_layers: bool,
) {
    // Center of `512x448` PS2 screen (`256, 224`)
    let cx = c.x(PS2_UI_WIDTH * 0.5);
    let cy = c.y(PS2_UI_HEIGHT * 0.5);
    let font_px = ((16.0 * c.sy).round() as usize).clamp(10, 24);

    // `lookline` (`SLUS_202.28` `0x001d6c30`, `otn_itemmain.c:386`: hidden during `0xc`/`0xd` ExamineOverlay)
    // + `look_zanzo` (`0x001daab0`) motion-trail quad while `focus_rect` glides between targets (`FUN_0046af30`).
    if screen.focus != InventoryFocus::ExamineOverlay {
        draw_look_zanzo_transition(
            rasterizer,
            c,
            screen.prev_focus_anchor_t,
            screen.prev_focus_rect,
            screen.focus_anchor_t,
            screen.focus_rect,
        );
        let [ret_x0_512, ret_y0_448, ret_x1_512, ret_y1_448] = screen.focus_rect;
        let rx = c
            .layout
            .anchor_x_factor(screen.focus_anchor_t, ret_x0_512)
            .round()
            .max(0.0) as usize;
        let ry = c.yi(ret_y0_448);
        let ret_w = (c
            .layout
            .anchor_x_factor(screen.focus_anchor_t, ret_x1_512)
            .round()
            .max(0.0) as usize)
            .saturating_sub(rx);
        let ret_h = c.yi(ret_y1_448).saturating_sub(ry);
        // `otn_itemmain.c:2611`: outer L-brackets appear only once the reticle settles (`DAT_0116e3e6 == 0`).
        let is_settled = screen.is_focus_rect_settled();
        let show_corner_brackets = is_settled
            && matches!(
                screen.focus,
                InventoryFocus::Carousel
                    | InventoryFocus::CommandWindow
                    | InventoryFocus::RadioVolume
                    | InventoryFocus::Corner(_)
            );
        let ret_a = if matches!(
            screen.focus,
            InventoryFocus::Carousel
                | InventoryFocus::CombineTarget
                | InventoryFocus::CommandWindow
                | InventoryFocus::RadioVolume
                | InventoryFocus::Corner(_)
        ) {
            0xff
        } else {
            ECG_GS_ALPHA
        };
        draw_lookline(
            rasterizer,
            c,
            rx,
            ry,
            ret_w,
            ret_h,
            ret_a,
            show_corner_brackets,
        );
    }

    if screen.owned_items.is_empty() {
        font.draw_line_centered(
            rasterizer,
            "(No items carried)",
            (cx as usize, cy as usize),
            font_px,
            Sh2TextColor::MutedFooter,
            true,
        );
        return;
    }

    // `item_allay` (`0x001d7640`): pulsing double-chevron L/R arrows flanking carousel reticle
    if include_dynamic_layers && screen.owned_items.len() > 1 {
        draw_item_allay(rasterizer, c, screen.arrow_pulse, screen.arrow_fade);
    }

    let total = screen.owned_items.len();
    let draw_order: &[isize] = if total >= 7 {
        &[-3, 3, -2, 2, -1, 1, 0]
    } else if total >= 5 {
        &[-2, 2, -1, 1, 0]
    } else if total >= 3 {
        &[-1, 1, 0]
    } else if total == 2 {
        &[1, 0]
    } else {
        &[0]
    };

    // Scale `project_carousel_slot` X offset from 640-wide reference into `512x448` space (`512/640 = 0.8`)
    let x_640_to_512 = PS2_UI_WIDTH / 640.0;

    for &ofs in draw_order {
        let idx = ((screen.selected_index as isize + ofs).rem_euclid(total as isize)) as usize;
        let item_id = screen.owned_items[idx];
        let slot_scale = if ofs == 0 {
            screen.selected_scale
        } else {
            CAROUSEL_UNSELECTED_SCALE
        };
        let proj = project_carousel_slot(ofs as f32 + screen.carousel_anim_offset, slot_scale);
        let px = cx + proj.offset_x_640 * x_640_to_512 * c.sx;
        let py = cy;
        let alpha = if ofs == 0 { 1.0 } else { proj.alpha };
        let sprite_h = STATUS_SNAPSHOT_H_448 * proj.scale * c.sy;

        if let (Some((atlas, aw, ah)), Some(rect)) = (item_atlas_rgba, item_icon_rect(item_id)) {
            let sprite_w = c.width_for_height(sprite_h, rect.aspect());
            let (u0, v0, u1, v1) = rect.normalized_uv();
            let x0 = px - sprite_w * 0.5;
            let y0 = py - sprite_h * 0.5;
            let x1 = px + sprite_w * 0.5;
            let y1 = py + sprite_h * 0.5;
            rasterizer.blit_rgba_subrect_scaled(
                (x0, y0, x1, y1),
                (u0, v0, u1, v1),
                atlas,
                aw,
                ah,
                alpha,
            );
        } else {
            let name = item_metadata(item_id)
                .map(|m| {
                    localized_strings::item_name(screen.localized_messages.as_deref(), m.id, m.name)
                })
                .unwrap_or("Item");
            let end = name.char_indices().nth(12).map_or(name.len(), |(i, _)| i);
            let short = &name[..end];
            font.draw_line_centered(
                rasterizer,
                short,
                (
                    px.max(16.0) as usize,
                    (py - font_px as f32 * 0.5).max(0.0) as usize,
                ),
                font_px,
                if ofs == 0 {
                    Sh2TextColor::White
                } else {
                    Sh2TextColor::MutedFooter
                },
                true,
            );
        }

        // `stock_line` (`0x001da170`) & `font_print` (`0x001d4c00` lines 2444–2481):
        // bare number in `FontSize[0]` (`28.0 * c.sy`, `x_scale = c.sx / c.sy`) flanked by two
        // 2px `0xffa0a0a0` bars, or Flashlight/Radio `"ON"`/`"OFF"` badge.
        if ofs == 0 {
            let count_px = ((28.0 * c.sy).round() as usize).max(12);
            let x_scale = c.sx / c.sy;
            if item_id == ITEM_ID_FLASHLIGHT || item_id == ITEM_ID_RADIO {
                let is_on = if item_id == ITEM_ID_FLASHLIGHT {
                    snapshot.flashlight_on
                } else {
                    snapshot.radio_on
                };
                let (mid_x, mid_y) = draw_stock_line(rasterizer, c, STOCK_LINE_WIDTH_ON_OFF, false);
                let label = if is_on { "ON" } else { "OFF" };
                font.draw_line_centered_aspect(
                    rasterizer,
                    label,
                    (c.xi(mid_x), c.yi(mid_y).saturating_sub(count_px / 2)),
                    count_px,
                    x_scale,
                    Sh2TextColor::White,
                    true,
                );
            } else {
                let count = inventory.count(item_id);
                if count > 1 || item_metadata(item_id).is_some_and(|m| m.is_stackable()) {
                    let width_512 = stock_line_width_for_count(count as u32);
                    let (mid_x, mid_y) = draw_stock_line(rasterizer, c, width_512, false);
                    let mut count_buf = [0u8; 16];
                    let count_str = fmt_u32_stack(count as u32, &mut count_buf);
                    font.draw_line_centered_aspect(
                        rasterizer,
                        count_str,
                        (c.xi(mid_x), c.yi(mid_y).saturating_sub(count_px / 2)),
                        count_px,
                        x_scale,
                        Sh2TextColor::White,
                        true,
                    );
                }
            }
        }
    }
}
