//! Overlay renderer for single-screen Inventory, Paper Map, Memo Reader, and Save/Load.

use crate::state::AppState;
use sh2_ui::inventory::draw_inventory_screen;
use sh2_ui::map::{
    chizu_current_position_check, draw_paper_map, PaperMapPlayerState, PaperMapTextures,
};
use sh2_ui::memo::{draw_memo_reader, MemoRenderContext, MemoRenderTextures};
use sh2_ui::{draw_options_screen, AtlasFont};

use super::actions::build_player_snapshot;
use super::assets::{ensure_examine_tex_loaded, ensure_item_messages_loaded, ensure_savebg_loaded};

/// Renders the Save/Load menu onto `menu_rasterizer` with `SH2-177` 64-bit state fingerprinting
/// so 4K overlays skip redundant clears and `write_texture` uploads on static frames (`SH2-124`).
pub(crate) fn render_save_load_overlay(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    font: &AtlasFont,
) {
    let scenario = state.menu_ctrl.title_sm.selected_scenario;
    ensure_savebg_loaded(state, scenario);
    let bg = state
        .ingame_menus
        .cached_savebg_tex
        .as_ref()
        .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
    let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5341_5645_4C4F_4144);
    h.write_usize(state.menu_rasterizer.width);
    h.write_usize(state.menu_rasterizer.height);
    h.write_u8(u8::from(font.renderer().is_vector()));
    h.write_opt_texture(bg);
    h.write_opt_cursor(state.last_cursor_pos);
    h.write_u32(state.surface_config.width);
    h.write_u32(state.surface_config.height);
    if let Some(ref sl) = state.ingame_menus.save_load {
        h.write_u8(1);
        h.write_u8(sl.mode as u8);
        h.write_u8(sl.step as u8);
        h.write_usize(sl.active_card);
        h.write_usize(sl.cursor_row);
        h.write_usize(sl.scroll_top);
        h.write_u8(sl.add_info_mode as u8);
        h.write_u8(sl.yes_no as u8);
        h.write_u8(sl.scenario as u8);
        h.write_i32(sh2_ui::save_load::mc_get_blink_alpha(sl.blink_phase));
        h.write_i32((sl.scroll_anim * 255.0).round() as i32);
        h.write_i32(sl.status_timer_frames);
        if let Some(ref msg) = sl.status_message {
            h.write_str(msg);
        }
        h.write_usize(sl.slots.len());
    } else {
        h.write_u8(0);
    }
    let fp = h.finish();
    state.reset_hud_overlay_tint();
    let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
    if needs_redraw {
        state.menu_rasterizer.clear();
        if let Some(ref sl) = state.ingame_menus.save_load {
            sh2_ui::draw_save_load_screen(sl, bg, font, &mut state.menu_rasterizer);
        }
        if let Some((mx, my)) = state.last_cursor_pos {
            let norm_x = (mx as f32) / state.surface_config.width.max(1) as f32;
            let norm_y = (my as f32) / state.surface_config.height.max(1) as f32;
            sh2_ui::menu::draw_pc_mouse_cursor(&mut state.menu_rasterizer, norm_x, norm_y);
        }
        state.menu_overlay_fingerprint = Some(fp);
    }
    state.present_hud_overlay(encoder, surface_view, needs_redraw);
}

/// Renders whichever single-screen in-game menu overlay is currently active.
pub(crate) fn render_overlay(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    if !state.ingame_menus.is_any_open() {
        return;
    }

    let font = AtlasFont::shared(None);
    let menu_vp = (state.menu_rasterizer.width, state.menu_rasterizer.height);

    if state.ingame_menus.options_from_inventory {
        // `otn_option.c` (`0x002170c0`): solid black fullscreen backdrop + native widescreen
        // Options UI (`menu_rasterizer`) with full-viewport `1.0` s fade-in scrim.
        state.reset_hud_overlay_tint();
        state.draw_fullscreen_dim_scrim(encoder, surface_view, 255);
        let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x494E_564F_5054_3031);
        h.write_u64(sh2_ui::options_render_fingerprint(
            &state.menu_ctrl.options_menu,
            menu_vp,
        ));
        h.write_f32(state.ingame_menus.options_fade_alpha);
        h.write_u32(state.surface_config.width);
        h.write_u32(state.surface_config.height);
        h.write_opt_cursor(state.last_cursor_pos);
        let fp = h.finish();
        let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
        if needs_redraw {
            state.menu_rasterizer.clear();
            draw_options_screen(
                &state.menu_ctrl.options_menu,
                font,
                &mut state.menu_rasterizer,
            );
            if let Some((mx, my)) = state.last_cursor_pos {
                let norm_x = (mx as f32) / state.surface_config.width.max(1) as f32;
                let norm_y = (my as f32) / state.surface_config.height.max(1) as f32;
                sh2_ui::menu::draw_pc_mouse_cursor(&mut state.menu_rasterizer, norm_x, norm_y);
            }
            if state.ingame_menus.options_fade_alpha > 0.001 {
                let a =
                    (state.ingame_menus.options_fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
                let rw = state.menu_rasterizer.width;
                let rh = state.menu_rasterizer.height;
                state.menu_rasterizer.fill_rect(0, 0, rw, rh, [0, 0, 0, a]);
            }
            state.menu_overlay_fingerprint = Some(fp);
        }
        state.present_hud_overlay(encoder, surface_view, needs_redraw);
    } else if state.ingame_menus.save_load.is_some() {
        render_save_load_overlay(state, encoder, surface_view, font);
    } else if state.ingame_menus.map_viewer.is_open {
        state.reset_hud_overlay_tint();
        let cur_id = state.ingame_menus.map_viewer.current_map_id;
        let sheet = state
            .ingame_menus
            .cached_map_sheet
            .as_ref()
            .filter(|(id, _, _, _)| *id == cur_id)
            .map(|(_, w, h, rgba)| (rgba.as_slice(), *w, *h));
        let marks = state
            .ingame_menus
            .cached_map_marks
            .as_ref()
            .filter(|(id, _, _, _)| *id == cur_id)
            .map(|(_, w, h, rgba)| (rgba.as_slice(), *w, *h));
        let cursor = state
            .ingame_menus
            .cached_map_cursor
            .as_ref()
            .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
        let pos = state.sim_core.scenario.player_position;
        let room_id = super::resolve_live_map_room_id(
            state.sim_core.scenario.current_stage,
            [pos.x, pos.y, pos.z],
            state.active_maria,
        );
        let pos_ps2 = chizu_current_position_check(
            room_id,
            cur_id,
            [pos.x, pos.y, pos.z],
            &state.sim_core.scenario.flags,
        );
        let player_state = PaperMapPlayerState {
            room_id,
            pos_ps2,
            yaw_rad: state.sim_core.scenario.player_yaw,
        };
        let textures = PaperMapTextures {
            sheet_rgba: sheet,
            mark_atlas_rgba: marks,
            cursor_rgba: cursor,
        };
        let fp = sh2_ui::paper_map_render_fingerprint(
            &state.ingame_menus.map_viewer,
            &state.sim_core.scenario.flags,
            player_state,
            textures,
            menu_vp,
        );
        let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
        if needs_redraw {
            draw_paper_map(
                &state.ingame_menus.map_viewer,
                &state.sim_core.scenario.flags,
                player_state,
                textures,
                &mut state.menu_rasterizer,
            );
            state.menu_overlay_fingerprint = Some(fp);
        }
        state.present_hud_overlay(encoder, surface_view, needs_redraw);
    } else if state.ingame_menus.memo_reader.is_open {
        state.reset_hud_overlay_tint();
        let backdrop = state
            .ingame_menus
            .cached_memo_backdrop
            .as_ref()
            .map(|(_, w, h, rgba)| (rgba.as_slice(), *w, *h));
        let layer = state
            .ingame_menus
            .cached_memo_layer
            .as_ref()
            .map(|(_, w, h, rgba)| (rgba.as_slice(), *w, *h));
        let textures = MemoRenderTextures {
            backdrop_rgba: backdrop,
            layer_rgba: layer,
        };
        let memo_ctx = Some(MemoRenderContext {
            flags: &state.sim_core.scenario.flags,
            puzzle: &state.sim_core.scenario.puzzle_state,
            riddle: state.sim_core.scenario.riddle_difficulty,
        });
        let fp = sh2_ui::memo_render_fingerprint(
            &state.ingame_menus.memo_reader,
            state.ingame_menus.memo_messages.is_some(),
            textures,
            memo_ctx,
            menu_vp,
        );
        let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
        if needs_redraw {
            draw_memo_reader(
                &state.ingame_menus.memo_reader,
                state.ingame_menus.memo_messages.as_ref(),
                textures,
                memo_ctx,
                font,
                &mut state.menu_rasterizer,
            );
            state.menu_overlay_fingerprint = Some(fp);
        }
        state.present_hud_overlay(encoder, surface_view, needs_redraw);
    } else if state.ingame_menus.inventory.is_open {
        let coin_side = state.ingame_menus.inventory.examine_coin_side;
        ensure_item_messages_loaded(state);
        if state.ingame_menus.inventory.focus == sh2_ui::inventory::InventoryFocus::ExamineOverlay {
            if let Some(id) = state.ingame_menus.inventory.selected_item_id() {
                ensure_examine_tex_loaded(state, id, coin_side);
            }
        }
        let snapshot = build_player_snapshot(state);
        let item_atlas = state
            .ingame_menus
            .cached_item_atlas
            .as_ref()
            .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
        let examine_tex = state
            .ingame_menus
            .inventory
            .selected_item_id()
            .and_then(|sel_id| {
                state
                    .ingame_menus
                    .cached_examine_tex
                    .as_ref()
                    .filter(|(id, side, _, _, _)| *id == sel_id && *side == coin_side)
                    .map(|(_, _, w, h, rgba)| (rgba.as_slice(), *w, *h))
            });
        let vp = sh2_ui::inventory::ps2_ui_canvas_rect(
            state.surface_config.width as f32,
            state.surface_config.height as f32,
        );
        let inv_vp = (
            state.inventory_rasterizer.width,
            state.inventory_rasterizer.height,
        );
        let mut fp_hash = sh2_ui::UiFingerprintHasher::with_tag(0x494E_565F_5752_4150);
        fp_hash.write_u64(sh2_ui::inventory_render_fingerprint(
            &state.ingame_menus.inventory,
            &state.sim_core.scenario.inventory_mgr,
            &snapshot,
            item_atlas,
            examine_tex,
            inv_vp,
        ));
        fp_hash.write_f32(vp.0);
        fp_hash.write_f32(vp.1);
        fp_hash.write_f32(vp.2);
        fp_hash.write_f32(vp.3);
        fp_hash.write_opt_cursor(state.last_cursor_pos);
        let fp = fp_hash.finish();

        let needs_redraw = state.inventory_overlay_fingerprint != Some(fp);
        if needs_redraw {
            state.inventory_rasterizer.clear();
            draw_inventory_screen(
                &state.ingame_menus.inventory,
                &state.sim_core.scenario.inventory_mgr,
                &snapshot,
                item_atlas,
                examine_tex,
                font,
                &mut state.inventory_rasterizer,
            );
            if let Some((mx, my)) = state.last_cursor_pos {
                let norm_x = (mx as f32 - vp.0) / vp.2.max(1.0);
                let norm_y = (my as f32 - vp.1) / vp.3.max(1.0);
                sh2_ui::menu::draw_pc_mouse_cursor(&mut state.inventory_rasterizer, norm_x, norm_y);
            }
            state.inventory_overlay_fingerprint = Some(fp);
        }
        state.present_inventory_overlay_in_viewport(encoder, surface_view, vp, needs_redraw);
    }
}
