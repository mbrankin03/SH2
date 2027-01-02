//! GPU-accelerated Save/Load menu overlay renderer (`MC/mc_menu.c`, `SH2-368`, `SH2-543`).
//!
//! Eliminates per-frame 4K CPU redraws on `mcGetBlinkAlpha` pulsing, mouse cursor movement, and
//! Red Square Save / black exit fades by:
//! 1. Blitting cached GPU `savebg.tbn2` (`mcDrawBG` `0x00247310` / `FUN_0044b490`),
//! 2. Caching static folder/slot/status foreground text (`include_blink_bar = false`),
//! 3. Drawing `save_load_blink_bar_quads` via `Ui2dRenderer` **after** `present_hud_overlay`
//!    (`mcDrawSlot` `0x00245e30` / `FUN_00450e70` Z-order),
//! 4. Drawing the software mouse cursor via GPU `render_software_cursor_gpu`,
//! 5. Drawing colored screen fades (`0xFFFF0000` Red Square Save / black exit fade) via `Ui2dRenderer`.

use crate::state::AppState;
use sh2_renderer::Ui2dDrawBatch;
use sh2_ui::AtlasFont;

use super::assets::ensure_savebg_loaded;

/// Computes the static Save/Load foreground fingerprint, excluding per-frame animated
/// `mc_get_blink_alpha`, `cursor_pos`, and `fade_overlay` (all rendered on GPU, `SH2-543`).
#[must_use]
pub(crate) fn save_load_static_fingerprint(
    save_load: Option<&sh2_ui::SaveLoadScreen>,
    rast_size: (usize, usize),
    is_vector_font: bool,
) -> u64 {
    let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5341_5645_4C4F_4145);
    h.write_usize(rast_size.0);
    h.write_usize(rast_size.1);
    h.write_u8(u8::from(is_vector_font));
    if let Some(sl) = save_load {
        h.write_u8(1);
        h.write_u8(sl.mode as u8);
        h.write_u8(sl.step as u8);
        h.write_usize(sl.active_card);
        h.write_usize(sl.cursor_row);
        h.write_usize(sl.scroll_top);
        h.write_u8(sl.add_info_mode as u8);
        h.write_u8(sl.yes_no as u8);
        h.write_u8(sl.scenario as u8);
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
    h.finish()
}

/// Renders the Save/Load menu with zero per-frame 4K CPU redraws on blinking highlights,
/// cursor movement, or colored fades (`SH2-543`).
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

    // 1. GPU-cached `mcDrawBG` (`0x00247310` / `sh2pc.exe` `FUN_0044b490`).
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

    // 2. Cached static foreground text & outlines (excludes blink bar, cursor, and fade scrim).
    let rast_size = (state.menu_rasterizer.width, state.menu_rasterizer.height);
    let fp = save_load_static_fingerprint(
        state.ingame_menus.save_load.as_ref(),
        rast_size,
        font.renderer().is_vector(),
    );
    state.reset_hud_overlay_tint();
    let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
    if needs_redraw {
        state.menu_rasterizer.clear();
        if let Some(ref sl) = state.ingame_menus.save_load {
            sh2_ui::save_load::draw_save_load_foreground_with_options(
                sl,
                font,
                &mut state.menu_rasterizer,
                false,
            );
        }
        state.menu_overlay_fingerprint = Some(fp);
    }
    state.present_hud_overlay(encoder, surface_view, needs_redraw);

    // 3. GPU blinking amber highlight bar(s) AFTER `present_hud_overlay` (`mcDrawSlot` / `FUN_00450e70`).
    let sw = state.surface_config.width.max(1) as f32;
    let sh = state.surface_config.height.max(1) as f32;
    if let Some(ref sl) = state.ingame_menus.save_load {
        let blink_quads = sh2_ui::save_load::save_load_blink_bar_quads(sl, rast_size);
        if !blink_quads.is_empty() {
            let raw_quads: Vec<([f32; 4], [f32; 4], [u8; 4])> = blink_quads
                .iter()
                .map(|q| (q.rect, q.uv, q.color))
                .collect();
            let batch = [Ui2dDrawBatch {
                texture: None,
                quads: &raw_quads,
                tris: &[],
            }];
            state.ui_2d.draw_batches(
                &state.render_ctx.device,
                &state.render_ctx.queue,
                encoder,
                surface_view,
                wgpu::LoadOp::Load,
                (0.0, 0.0, sw, sh),
                (rast_size.0 as f32, rast_size.1 as f32),
                &batch,
            );
        }
    }

    // 4. GPU software mouse cursor (`SH2-385`).
    let cursor_pos = state.visible_software_cursor_pos();
    crate::frame::title_overlay::render_software_cursor_gpu(
        state,
        encoder,
        surface_view,
        cursor_pos,
    );

    // 5. GPU colored fade scrim (`0xFFFF0000` Red Square Save / black exit fade, `mcSaveMenu` `0x00242c70`).
    if let Some((rgb, a)) = fade_overlay.filter(|(_, a)| *a > 0) {
        let scrim = [(
            [0.0, 0.0, sw, sh],
            [0.0, 0.0, 1.0, 1.0],
            [rgb[0], rgb[1], rgb[2], a],
        )];
        let batch = [Ui2dDrawBatch {
            texture: None,
            quads: &scrim,
            tris: &[],
        }];
        state.ui_2d.draw_batches(
            &state.render_ctx.device,
            &state.render_ctx.queue,
            encoder,
            surface_view,
            wgpu::LoadOp::Load,
            (0.0, 0.0, sw, sh),
            (sw, sh),
            &batch,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::scenario::ScenarioKind;
    use sh2_ui::save_load::{SaveLoadConfig, SaveLoadMode, SaveLoadScreen};

    #[test]
    fn sh2_543_save_load_static_fingerprint_ignores_blink_phase() {
        let mut sl = SaveLoadScreen::new(
            SaveLoadMode::Save,
            ScenarioKind::LetterFromSilentHeaven,
            SaveLoadConfig::default(),
        );
        sl.blink_phase = 0.0;
        let fp_a = save_load_static_fingerprint(Some(&sl), (3840, 2160), true);
        sl.blink_phase = 0.75;
        let fp_b = save_load_static_fingerprint(Some(&sl), (3840, 2160), true);
        assert_eq!(
            fp_a, fp_b,
            "Static Save/Load fingerprint must ignore per-frame blink_phase"
        );
        sl.cursor_row = 1;
        let fp_c = save_load_static_fingerprint(Some(&sl), (3840, 2160), true);
        assert_ne!(fp_a, fp_c, "Cursor row change must invalidate static cache");
    }
}
