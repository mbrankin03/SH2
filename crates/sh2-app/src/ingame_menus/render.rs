//! Overlay renderer for single-screen Inventory, Paper Map, Memo Reader, and Save/Load.

use crate::state::AppState;
use sh2_ui::inventory::{
    draw_inventory_screen_with_fade, fullscreen_examine_fade_scrim_alpha,
    inventory_render_fingerprint_with_fade,
};
use sh2_ui::map::{
    chizu_current_position_check, draw_no_map_message, draw_paper_map, PaperMapPlayerState,
    PaperMapTextures,
};
use sh2_ui::{draw_options_screen_without_arrows, AtlasFont};

use super::actions::build_player_snapshot;
use super::assets::{ensure_examine_tex_loaded, ensure_item_messages_loaded, ensure_savebg_loaded};

/// Computes the fullscreen Save/Load fade overlay `(rgb, alpha_u8)` when the campaign orchestrator
/// is driving a Red Square Save fade-in (`1.5s` pure-red `0xFFFF0000`, `SLUS_202.28` `mcSaveMenu`
/// `0x00242c70`) or black exit fade-out (`1.5s` black, `SH2-335`).
#[inline]
pub(crate) fn compute_save_load_fade_overlay(
    orch: Option<&sh2_core::campaign::CampaignOrchestrator>,
) -> Option<([u8; 3], u8)> {
    let orch = orch?;
    if !matches!(
        orch.phase,
        sh2_core::campaign::CampaignPhase::OverlayMenu(sh2_core::campaign::OverlayMenuKind::Save)
            | sh2_core::campaign::CampaignPhase::SaveMenuFadeOut
    ) {
        return None;
    }
    let alpha = orch.fade.black_alpha();
    let fade_u8 = if alpha > 0.005 {
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8
    } else {
        0
    };
    (fade_u8 > 0).then_some((orch.fade.rgb_u8(), fade_u8))
}

/// Renders the Save/Load menu onto `menu_rasterizer` with `SH2-177` 64-bit state fingerprinting
/// so 4K overlays skip redundant clears and `write_texture` uploads on static frames (`SH2-124`).
///
/// When `fade_overlay` is `Some((rgb, alpha))` with `alpha > 0`, composites the fullscreen
/// colored screen fade (e.g., `mcSaveMenu` `0x00242c70` / `sh2pc.exe` `0x00453d60` `1.5s` pure-red
/// fade-in `0xFFFF0000` or `1.5s` black exit fade-out) cleanly over the Save/Load UI.
pub(crate) fn render_save_load_overlay(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    font: &AtlasFont,
    fade_overlay: Option<([u8; 3], u8)>,
) {
    let scenario = state.menu_ctrl.title_sm.selected_scenario;
    ensure_savebg_loaded(state, scenario);
    let cfg = state.menu_ctrl.committed_config();
    let glyph_style = cfg.controls.glyph_style;
    let ui_layout_mode = cfg.effective_ui_aspect_layout_mode();
    let gamepad_active = state.last_input_was_gamepad;
    if let Some(ref mut sl) = state.ingame_menus.save_load {
        sl.glyph_style = glyph_style;
        sl.gamepad_active = gamepad_active;
        sl.ui_layout_mode = ui_layout_mode;
    }
    // 1. GPU-accelerated `mcDrawBG` (`0x00247310` / `sh2pc.exe` `FUN_0044b490`): upload
    //    `savebg.tbn2` once per scenario and blit fullscreen with `0x40/0x80` (`0.5×` sRGB)
    //    brightness modulation & cover-fill UV crop (`SH2-368`), eliminating per-frame 8.3M-pixel
    //    CPU resampling at 4K.
    if let Some((bw, bh, ref rgba)) = state.ingame_menus.cached_savebg_tex {
        let needs_gpu_upload = !state
            .ingame_menus
            .cached_savebg_gpu
            .as_ref()
            .is_some_and(|(sc, _, _)| *sc == scenario);
        if needs_gpu_upload {
            let uniform_buf = state
                .render_ctx
                .device
                .create_buffer(&wgpu::BufferDescriptor {
                    label: Some("SaveBG Uniform Buffer"),
                    size: std::mem::size_of::<[f32; 8]>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            let bg = state.render_ctx.create_blitter_bind_group(
                &state.blitter,
                bw as u32,
                bh as u32,
                rgba,
                &uniform_buf,
                Some("SaveBG GPU Texture"),
            );
            state.ingame_menus.cached_savebg_gpu = Some((scenario, bg, uniform_buf));
        }
        if let Some((_, ref bg, ref uniform_buf)) = state.ingame_menus.cached_savebg_gpu {
            let [u0, v0, u1, v1] = sh2_ui::save_load::savebg_cover_uv_rect(
                state.surface_config.width.max(1) as usize,
                state.surface_config.height.max(1) as usize,
                bw,
                bh,
            );
            // PS2 GS `0x40/0x80 = 0.5×` sRGB modulation converted to linear for sRGB blitter.
            let tint = (f32::from(0x40_u8) / f32::from(0x80_u8)).powf(2.2);
            let uniforms = [tint, tint, tint, 1.0f32, u0, v0, u1, v1];
            state
                .render_ctx
                .queue
                .write_buffer(uniform_buf, 0, bytemuck::cast_slice(&uniforms));
            state.blitter.render_with_bind_group_and_load_op(
                encoder,
                bg,
                surface_view,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            );
        }
    } else {
        state.ingame_menus.cached_savebg_gpu = None;
        state.draw_fullscreen_dim_scrim(encoder, surface_view, 255);
    }

    let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5341_5645_4C4F_4144);
    h.write_usize(state.menu_rasterizer.width);
    h.write_usize(state.menu_rasterizer.height);
    h.write_u8(u8::from(font.renderer().is_vector()));
    let cursor_pos = state.visible_software_cursor_pos();
    h.write_opt_cursor(cursor_pos);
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
        // Preserve exact 1:1 `mcGetBlinkAlpha` (`SLUS_202.28` `0x00245440`, `0..=32`) smoothness
        // now that 8.3M-pixel `savebg.tbn2` resampling is offloaded to the GPU (`SH2-368`).
        h.write_i32(sh2_ui::save_load::mc_get_blink_alpha(sl.blink_phase));
        h.write_i32((sl.scroll_anim * 255.0).round() as i32);
        h.write_i32(sl.status_timer_frames);
        if let Some(ref msg) = sl.status_message {
            h.write_str(msg);
        }
        h.write_usize(sl.slots.len());
        h.write_u8(sl.glyph_style as u8);
        h.write_bool(sl.gamepad_active);
        h.write_u8(sl.ui_layout_mode as u8);
    } else {
        h.write_u8(0);
    }
    let fade_rgba =
        fade_overlay.and_then(|(rgb, a)| (a > 0).then_some([rgb[0], rgb[1], rgb[2], a]));
    if let Some(rgba) = fade_rgba {
        h.write_u8(1);
        for c in rgba {
            h.write_u8(c);
        }
    } else {
        h.write_u8(0);
    }
    let fp = h.finish();
    state.reset_hud_overlay_tint();
    let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
    if needs_redraw {
        state.menu_rasterizer.clear();
        if let Some(ref sl) = state.ingame_menus.save_load {
            sh2_ui::save_load::draw_save_load_foreground(sl, font, &mut state.menu_rasterizer);
        }
        if let Some((mx, my)) = cursor_pos {
            let norm_x = (mx as f32) / state.surface_config.width.max(1) as f32;
            let norm_y = (my as f32) / state.surface_config.height.max(1) as f32;
            sh2_ui::menu::draw_pc_mouse_cursor(&mut state.menu_rasterizer, norm_x, norm_y);
        }
        if let Some(rgba) = fade_rgba {
            let w = state.menu_rasterizer.width;
            let h_px = state.menu_rasterizer.height;
            state.menu_rasterizer.fill_rect(0, 0, w, h_px, rgba);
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
        // `otn_option.c` (`0x002170c0`): solid black fullscreen backdrop + 4:3 `inventory_rasterizer`
        // static layer + GPU-composited pulsing arrows, software cursor, and `1.0` s fade scrim
        // (`SH2-530`).
        state.reset_hud_overlay_tint();
        let in_hdr_wizard = state.menu_ctrl.options_menu.sub_screen
            == sh2_ui::OptionsSubScreen::HdrCalibrationWizard;
        if !in_hdr_wizard {
            state.draw_fullscreen_dim_scrim(encoder, surface_view, 255);
        }
        let vp = if in_hdr_wizard {
            (
                0.0,
                0.0,
                state.surface_config.width.max(1) as f32,
                state.surface_config.height.max(1) as f32,
            )
        } else {
            state.ps2_ui_viewport()
        };
        let rast_vp = (
            state.inventory_rasterizer.width,
            state.inventory_rasterizer.height,
        );
        let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x494E_564F_5054_3031);
        h.write_u64(sh2_ui::options_static_render_fingerprint(
            &state.menu_ctrl.options_menu,
            rast_vp,
        ));
        h.write_f32(vp.0);
        h.write_f32(vp.1);
        h.write_f32(vp.2);
        h.write_f32(vp.3);
        let fp = h.finish();
        let needs_redraw = state.inventory_overlay_fingerprint != Some(fp);
        if needs_redraw {
            state.inventory_rasterizer.clear();
            draw_options_screen_without_arrows(
                &state.menu_ctrl.options_menu,
                font,
                &mut state.inventory_rasterizer,
            );
            state.inventory_overlay_fingerprint = Some(fp);
        }
        state.present_inventory_overlay_in_viewport(encoder, surface_view, vp, needs_redraw);
        crate::frame::title_overlay::render_options_arrows_gpu(state, encoder, surface_view, vp);
        let cursor_pos = state.visible_software_cursor_pos();
        crate::frame::title_overlay::render_software_cursor_gpu(
            state,
            encoder,
            surface_view,
            cursor_pos,
        );
        if !in_hdr_wizard && state.ingame_menus.options_fade_alpha > 0.001 {
            let fade_a =
                (state.ingame_menus.options_fade_alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
            if fade_a > 0 {
                state.draw_fullscreen_dim_scrim(encoder, surface_view, fade_a);
            }
        }
    } else if state.ingame_menus.save_load.is_some() {
        let fade_overlay = compute_save_load_fade_overlay(state.campaign_orchestrator.as_ref());
        render_save_load_overlay(state, encoder, surface_view, font, fade_overlay);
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
            if let Some(ref no_map_msg) = state.ingame_menus.map_viewer.no_map_message {
                draw_no_map_message(no_map_msg, font, &mut state.menu_rasterizer);
            } else {
                draw_paper_map(
                    &state.ingame_menus.map_viewer,
                    &state.sim_core.scenario.flags,
                    player_state,
                    textures,
                    &mut state.menu_rasterizer,
                );
            }
            state.menu_overlay_fingerprint = Some(fp);
        }
        state.present_hud_overlay(encoder, surface_view, needs_redraw);
    } else if state.ingame_menus.memo_reader.is_open {
        super::render_memo::render_memo_overlay(state, encoder, surface_view, font);
    } else if state.ingame_menus.inventory.is_open {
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
        let ui_mode = state
            .menu_ctrl
            .committed_config()
            .effective_ui_aspect_layout_mode();
        state.ingame_menus.inventory.ui_layout_mode = ui_mode;
        let inv_target =
            |rasterizer: &mut sh2_ui::TextRasterizer,
             inv_screen: &sh2_ui::inventory::InventoryScreen,
             inv_mgr: &sh2_core::InventoryManager,
             snap: &sh2_ui::inventory::InventoryPlayerSnapshot| {
                rasterizer.clear();
                draw_inventory_screen_with_fade(
                    inv_screen,
                    inv_mgr,
                    snap,
                    item_atlas,
                    examine_tex,
                    font,
                    rasterizer,
                    false,
                );
            };
        if ui_mode.is_responsive_widescreen() {
            let inv_vp = (state.menu_rasterizer.width, state.menu_rasterizer.height);
            let fp = inventory_render_fingerprint_with_fade(
                &state.ingame_menus.inventory,
                &state.sim_core.scenario.inventory_mgr,
                &snapshot,
                item_atlas,
                examine_tex,
                inv_vp,
                false,
            );
            state.reset_hud_overlay_tint();
            let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
            if needs_redraw {
                inv_target(
                    &mut state.menu_rasterizer,
                    &state.ingame_menus.inventory,
                    &state.sim_core.scenario.inventory_mgr,
                    &snapshot,
                );
                state.menu_overlay_fingerprint = Some(fp);
            }
            state.present_hud_overlay(encoder, surface_view, needs_redraw);
        } else {
            let vp = sh2_ui::inventory::ps2_ui_canvas_rect(
                state.surface_config.width as f32,
                state.surface_config.height as f32,
            );
            let inv_vp = (
                state.inventory_rasterizer.width,
                state.inventory_rasterizer.height,
            );
            let mut fp_hash = sh2_ui::UiFingerprintHasher::with_tag(0x494E_565F_5752_4150);
            fp_hash.write_u64(inventory_render_fingerprint_with_fade(
                &state.ingame_menus.inventory,
                &state.sim_core.scenario.inventory_mgr,
                &snapshot,
                item_atlas,
                examine_tex,
                inv_vp,
                false,
            ));
            fp_hash.write_f32(vp.0);
            fp_hash.write_f32(vp.1);
            fp_hash.write_f32(vp.2);
            fp_hash.write_f32(vp.3);
            let fp = fp_hash.finish();

            let needs_redraw = state.inventory_overlay_fingerprint != Some(fp);
            if needs_redraw {
                inv_target(
                    &mut state.inventory_rasterizer,
                    &state.ingame_menus.inventory,
                    &state.sim_core.scenario.inventory_mgr,
                    &snapshot,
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, FadeColor, OverlayMenuKind};
    use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
    use sh2_core::scenario::ScenarioKind;

    #[test]
    fn sh2_335_compute_save_load_fade_overlay_tracks_red_and_black_save_fades() {
        assert_eq!(compute_save_load_fade_overlay(None), None);

        let mut orch = CampaignOrchestrator::new_game(
            ScenarioKind::LetterFromSilentHeaven,
            ActionDifficulty::Normal,
            RiddleDifficulty::Normal,
            OutdoorStreamingMode::default(),
            false,
        );
        orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Save);
        orch.fade.start_fade_in_colored(FadeColor::Red, 1.5, false);
        let red_start = compute_save_load_fade_overlay(Some(&orch));
        assert_eq!(red_start, Some(([255, 0, 0], 255)));

        // Mid-fade (~0.75s into 1.5s red fade-in).
        orch.tick_save_menu_fade(0.75);
        let (rgb, alpha) = compute_save_load_fade_overlay(Some(&orch)).expect("mid red fade");
        assert_eq!(rgb, [255, 0, 0]);
        assert!((100..=155).contains(&alpha), "expected ~128, got {alpha}");

        // Once clear, overlay disappears.
        orch.tick_save_menu_fade(1.0);
        assert_eq!(compute_save_load_fade_overlay(Some(&orch)), None);

        // ActiveGameplay never composites a Save fade overlay.
        orch.phase = CampaignPhase::ActiveGameplay;
        orch.fade
            .start_fade_in_colored(FadeColor::Black, 1.2, false);
        assert_eq!(compute_save_load_fade_overlay(Some(&orch)), None);
    }
}
