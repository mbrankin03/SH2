//! GPU-accelerated Status & Inventory overlay renderer (`Item/otn_itemmain.c`, `SH2-543`).
//!
//! Draws the per-frame animated layers (`look_hp` `0x001d9660`, `sprite` `0x001d8890`,
//! `look_command` `0x001d8f50`, `item_allay` `0x001d7640`) via `Ui2dRenderer` **strictly behind**
//! the cached static Inventory overlay (preserving exact 1:1 Z-order), excluding those animated
//! fields from the static CPU fingerprint so idle/pulsing Inventory frames do 0 CPU redraws/uploads.

use crate::state::AppState;
use sh2_renderer::Ui2dDrawBatch;
use sh2_ui::inventory::{
    draw_inventory_screen_with_options, fullscreen_examine_fade_scrim_alpha,
    inventory_dynamic_gpu_primitives, inventory_render_fingerprint_with_options,
};
use sh2_ui::AtlasFont;

use super::actions::build_player_snapshot;
use super::assets::{ensure_examine_tex_loaded, ensure_item_messages_loaded};

/// Renders the Status & Inventory overlay with GPU dynamic layers behind the cached static pass.
pub(crate) fn render_inventory_overlay(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    font: &AtlasFont,
) {
    if state.ingame_menus.inventory.is_fullscreen_examine() {
        super::render_examine::render_fullscreen_examine_overlay(
            state,
            encoder,
            surface_view,
            font,
        );
        return;
    }

    state.ingame_menus.inventory.map_too_dark = super::is_map_too_dark_at_player(state);
    let coin_side = state.ingame_menus.inventory.examine_coin_side;
    ensure_item_messages_loaded(state);
    if state.ingame_menus.inventory.focus == sh2_ui::inventory::InventoryFocus::ExamineOverlay {
        if let Some(id) = state.ingame_menus.inventory.selected_item_id() {
            ensure_examine_tex_loaded(state, id, coin_side);
        }
    }
    let snapshot = build_player_snapshot(state);
    let ui_mode = state
        .menu_ctrl
        .committed_config()
        .effective_ui_aspect_layout_mode();
    state.ingame_menus.inventory.ui_layout_mode = ui_mode;

    let sw = state.surface_config.width.max(1) as f32;
    let sh = state.surface_config.height.max(1) as f32;

    if ui_mode.is_responsive_widescreen() {
        let inv_vp = (state.menu_rasterizer.width, state.menu_rasterizer.height);
        // 1. Dynamic GPU layers (`look_hp`, `sprite`, `look_command`, `item_allay`) strictly behind static overlay.
        draw_inventory_dynamic_gpu(
            state,
            encoder,
            surface_view,
            &snapshot,
            inv_vp,
            (0.0, 0.0, sw, sh),
        );
        // 2. Cached static Inventory overlay (text, sprites, reticle, combine slots).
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
        let fp = inventory_render_fingerprint_with_options(
            &state.ingame_menus.inventory,
            &state.sim_core.scenario.inventory_mgr,
            &snapshot,
            item_atlas,
            examine_tex,
            inv_vp,
            false,
            false,
        );
        state.reset_hud_overlay_tint();
        let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
        if needs_redraw {
            state.menu_rasterizer.clear();
            draw_inventory_screen_with_options(
                &state.ingame_menus.inventory,
                &state.sim_core.scenario.inventory_mgr,
                &snapshot,
                item_atlas,
                examine_tex,
                font,
                &mut state.menu_rasterizer,
                false,
                false,
            );
            state.menu_overlay_fingerprint = Some(fp);
        }
        state.present_hud_overlay(encoder, surface_view, needs_redraw);
    } else {
        let vp = sh2_ui::inventory::ps2_ui_canvas_rect(sw, sh);
        let orbited_vp = state.ps2_ui_orbited_viewport(vp);
        let inv_vp = (
            state.inventory_rasterizer.width,
            state.inventory_rasterizer.height,
        );
        // 1. Dynamic GPU layers aligned identically to `orbited_vp`, strictly behind static overlay.
        draw_inventory_dynamic_gpu(state, encoder, surface_view, &snapshot, inv_vp, orbited_vp);
        // 2. Cached static Inventory overlay.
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
        let mut fp_hash = sh2_ui::UiFingerprintHasher::with_tag(0x494E_565F_5752_4151);
        fp_hash.write_u64(inventory_render_fingerprint_with_options(
            &state.ingame_menus.inventory,
            &state.sim_core.scenario.inventory_mgr,
            &snapshot,
            item_atlas,
            examine_tex,
            inv_vp,
            false,
            false,
        ));
        fp_hash.write_f32(vp.0);
        fp_hash.write_f32(vp.1);
        fp_hash.write_f32(vp.2);
        fp_hash.write_f32(vp.3);
        let fp = fp_hash.finish();

        let needs_redraw = state.inventory_overlay_fingerprint != Some(fp);
        if needs_redraw {
            state.inventory_rasterizer.clear();
            draw_inventory_screen_with_options(
                &state.ingame_menus.inventory,
                &state.sim_core.scenario.inventory_mgr,
                &snapshot,
                item_atlas,
                examine_tex,
                font,
                &mut state.inventory_rasterizer,
                false,
                false,
            );
            state.inventory_overlay_fingerprint = Some(fp);
        }
        state.present_inventory_overlay_in_viewport(encoder, surface_view, vp, needs_redraw);
    }

    let cursor_pos = state.visible_software_cursor_pos();
    crate::frame::title_overlay::render_software_cursor_gpu(
        state,
        encoder,
        surface_view,
        cursor_pos,
    );
    let fade_a = fullscreen_examine_fade_scrim_alpha(&state.ingame_menus.inventory);
    if fade_a > 0 {
        state.draw_fullscreen_dim_scrim(encoder, surface_view, fade_a);
    }
}

fn draw_inventory_dynamic_gpu(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    snapshot: &sh2_ui::inventory::InventoryPlayerSnapshot,
    logical_vp: (usize, usize),
    target_viewport: (f32, f32, f32, f32),
) {
    let prims = inventory_dynamic_gpu_primitives(
        &state.ingame_menus.inventory,
        &state.sim_core.scenario.inventory_mgr,
        snapshot,
        logical_vp,
    );
    if prims.is_empty() {
        return;
    }
    let raw_quads: Vec<_> = prims
        .quads
        .iter()
        .map(|q| (q.rect, q.uv, q.color))
        .collect();
    let raw_tris: Vec<_> = prims.tris.iter().map(|t| (t.pos, t.uv, t.color)).collect();
    let batch = [Ui2dDrawBatch {
        texture: None,
        quads: &raw_quads,
        tris: &raw_tris,
    }];
    state.ui_2d.draw_batches(
        &state.render_ctx.device,
        &state.render_ctx.queue,
        encoder,
        surface_view,
        wgpu::LoadOp::Load,
        target_viewport,
        (logical_vp.0 as f32, logical_vp.1 as f32),
        &batch,
    );
}
