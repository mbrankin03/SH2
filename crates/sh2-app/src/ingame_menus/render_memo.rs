//! GPU-accelerated Memo Reader overlay renderer (`Event/memo.c`, `SH2-308`, `SH2-372`).
//!
//! Computes exact [`sh2_core::FullscreenImageLayout`] framing (`FullscreenImages.cpp:553..578`,
//! `FullscreenImages.h:107,278`) so scalable memo cutaways (`pic/apt/clock_name.tex`, etc.,
//! `IsScaled = 1`) fill 16:9 edge-to-edge under `CutawayAspectMode::Fill16x9WidescreenCrop`
//! while `pic/etc/p_memo.tex` (`IsScaled = 0`) and strict `OriginalPs2` / `Fit4x3Pillarbox`
//! modes remain authentic 4:3 pillarboxed.

use crate::state::AppState;
use sh2_ui::memo::{
    draw_memo_reader_foreground, draw_memo_reader_foreground_with_layout,
    memo_foreground_render_fingerprint, MemoRenderContext,
};
use sh2_ui::AtlasFont;

/// Renders the active Memo Reader overlay (`MemoSelect` list or `MemoDisplay` cutaway/text).
pub(super) fn render_memo_overlay(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    font: &AtlasFont,
) {
    let vp = state.ps2_ui_viewport();
    let sw = state.surface_config.width.max(1) as f32;
    let sh = state.surface_config.height.max(1) as f32;
    let video = &state.menu_ctrl.options_menu.original_config.video;
    let effective_aspect_mode =
        if video.texture_quality == sh2_core::config::WorldTextureQuality::OriginalPs2 {
            sh2_core::CutawayAspectMode::Fit4x3Pillarbox
        } else {
            video.cutaway_aspect_mode
        };
    let backdrop_path_for_layout = state
        .ingame_menus
        .cached_memo_backdrop
        .as_ref()
        .map_or(sh2_ui::memo::DEFAULT_MEMO_BACKDROP_TEX, |(p, _, _, _)| *p);
    let mut fs_layout = sh2_core::FullscreenImageLayout::compute(
        sw,
        sh,
        backdrop_path_for_layout,
        effective_aspect_mode,
    );
    let baked_ps2_letterbox = !fs_layout.is_widescreen_cropped
        && state
            .ingame_menus
            .cached_memo_backdrop
            .as_ref()
            .is_some_and(|(_, bw, bh, rgba)| {
                sh2_core::cutaway::has_baked_ps2_letterbox_bars(rgba, *bw, *bh)
            });
    if baked_ps2_letterbox {
        let canvas_h = fs_layout.canvas.canvas_height();
        let draw_h = canvas_h * sh2_core::cutaway::PS2_CUTAWAY_LETTERBOX_HEIGHT_RATIO;
        fs_layout.draw_y = fs_layout.canvas.canvas_top + (canvas_h - draw_h) * 0.5;
        fs_layout.draw_h = draw_h;
    }

    if let Some((path, bw, bh, ref rgba)) = state.ingame_menus.cached_memo_backdrop {
        let needs_gpu_upload = !state
            .ingame_menus
            .cached_memo_backdrop_gpu
            .as_ref()
            .is_some_and(|(p, _, _)| *p == path);
        if needs_gpu_upload {
            let uniform_buf = state
                .render_ctx
                .device
                .create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Memo Backdrop Uniform Buffer"),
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
                Some("Memo Backdrop GPU Texture"),
            );
            state.ingame_menus.cached_memo_backdrop_gpu = Some((path, bg, uniform_buf));
        }
    } else {
        state.ingame_menus.cached_memo_backdrop_gpu = None;
    }

    if let Some((_, ref bg, ref uniform_buf)) = state.ingame_menus.cached_memo_backdrop_gpu {
        // `MemoPictureBaseDraw` (`0x00231510`): PS2 sRGB brightness `0x60/0x80` (List) or
        // `((dim_alpha * 64) + 0x40) / 0x80` (Display), converted to linear for sRGB blitter.
        let b_srgb = (state.ingame_menus.memo_reader.backdrop_brightness_ps2() as f32) / 128.0;
        let tint = b_srgb.powf(2.2);
        let u0 = (fs_layout.canvas.canvas_left - fs_layout.draw_x) / fs_layout.draw_w.max(1.0);
        let v0 = (fs_layout.canvas.canvas_top - fs_layout.draw_y) / fs_layout.draw_h.max(1.0);
        let u1 = (fs_layout.canvas.canvas_right - fs_layout.draw_x) / fs_layout.draw_w.max(1.0);
        let v1 = (fs_layout.canvas.canvas_bottom - fs_layout.draw_y) / fs_layout.draw_h.max(1.0);
        let uniforms = [tint, tint, tint, 1.0f32, u0, v0, u1, v1];
        state
            .render_ctx
            .queue
            .write_buffer(uniform_buf, 0, bytemuck::cast_slice(&uniforms));
        let backdrop_vp = (
            fs_layout.canvas.canvas_left,
            fs_layout.canvas.canvas_top,
            fs_layout.canvas.canvas_width(),
            fs_layout.canvas.canvas_height(),
        );
        let orbited_vp = state.ps2_ui_orbited_viewport(backdrop_vp);
        state.blitter.render_with_bind_group_in_viewport(
            encoder,
            bg,
            surface_view,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            orbited_vp,
        );
    } else {
        state.draw_fullscreen_dim_scrim(encoder, surface_view, 255);
    }

    let layer = state
        .ingame_menus
        .cached_memo_layer
        .as_ref()
        .map(|(_, w, h, rgba)| (rgba.as_slice(), *w, *h));
    let memo_ctx = Some(MemoRenderContext {
        flags: &state.sim_core.scenario.flags,
        puzzle: &state.sim_core.scenario.puzzle_state,
        riddle: state.sim_core.scenario.riddle_difficulty,
    });
    if (fs_layout.is_widescreen_cropped || baked_ps2_letterbox) && layer.is_some() {
        let mw = state.menu_rasterizer.width;
        let mh = state.menu_rasterizer.height;
        let fp = memo_foreground_render_fingerprint(
            &state.ingame_menus.memo_reader,
            state.ingame_menus.memo_messages.is_some(),
            layer,
            memo_ctx,
            (mw, mh),
        );
        let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
        if needs_redraw {
            let text_canvas = sh2_ui::inventory::ps2_ui_canvas_rect(mw as f32, mh as f32);
            let mut rast_fs = sh2_core::FullscreenImageLayout::compute(
                mw as f32,
                mh as f32,
                backdrop_path_for_layout,
                effective_aspect_mode,
            );
            if baked_ps2_letterbox {
                let ch = rast_fs.canvas.canvas_height();
                let dh = ch * sh2_core::cutaway::PS2_CUTAWAY_LETTERBOX_HEIGHT_RATIO;
                rast_fs.draw_y = rast_fs.canvas.canvas_top + (ch - dh) * 0.5;
                rast_fs.draw_h = dh;
            }
            let layer_rect = (
                rast_fs.draw_x,
                rast_fs.draw_y,
                rast_fs.draw_w,
                rast_fs.draw_h,
            );
            state.menu_rasterizer.clear();
            draw_memo_reader_foreground_with_layout(
                &state.ingame_menus.memo_reader,
                state.ingame_menus.memo_messages.as_ref(),
                layer,
                memo_ctx,
                text_canvas,
                layer_rect,
                font,
                &mut state.menu_rasterizer,
            );
            state.menu_overlay_fingerprint = Some(fp);
        }
        state.present_hud_overlay(encoder, surface_view, needs_redraw);
    } else {
        let inv_vp = (
            state.inventory_rasterizer.width,
            state.inventory_rasterizer.height,
        );
        let fp = memo_foreground_render_fingerprint(
            &state.ingame_menus.memo_reader,
            state.ingame_menus.memo_messages.is_some(),
            layer,
            memo_ctx,
            inv_vp,
        );
        let needs_redraw = state.inventory_overlay_fingerprint != Some(fp);
        if needs_redraw {
            state.inventory_rasterizer.clear();
            draw_memo_reader_foreground(
                &state.ingame_menus.memo_reader,
                state.ingame_menus.memo_messages.as_ref(),
                layer,
                memo_ctx,
                font,
                &mut state.inventory_rasterizer,
            );
            state.inventory_overlay_fingerprint = Some(fp);
        }
        state.present_inventory_overlay_in_viewport(encoder, surface_view, vp, needs_redraw);
    }

    if state.ingame_menus.memo_reader.screen_fade_alpha > 0.001 {
        let fade_a = (state
            .ingame_menus
            .memo_reader
            .screen_fade_alpha
            .clamp(0.0, 1.0)
            * 255.0)
            .round() as u8;
        state.draw_fullscreen_dim_scrim(encoder, surface_view, fade_a);
    }
}
