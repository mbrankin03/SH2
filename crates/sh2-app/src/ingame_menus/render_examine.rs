//! GPU-accelerated fullscreen Item Examine overlay renderer (`Item/otn_itemmain.c`, `SH2-410`).
//!
//! Mirrors `render_memo.rs` (`cached_memo_backdrop_gpu`) and `render.rs` (`cached_savebg_gpu`):
//! uploads `p_letterm.tex` (and any other fullscreen examine `.tex` still) once into a cached GPU
//! texture and renders the backdrop, `examine_rgb` dim (`128 -> 69`, `SLUS_202.28` `examine_main`
//! `0x001d3a00`), and `screen_fade_alpha` scrim (`item_examine_fade_out` `0x001db170`) directly on
//! the GPU. Only the sparse reading text overlay (`ExaminePhase::FullscreenReading`) is rasterized
//! onto `inventory_rasterizer`, and only when `examine_page` / `examine_phase` / item text changes.

use crate::state::AppState;
use sh2_ui::inventory::{
    draw_fullscreen_examine_foreground, fullscreen_examine_backdrop_srgb_brightness,
    fullscreen_examine_backdrop_viewport, fullscreen_examine_fade_scrim_alpha,
    fullscreen_examine_foreground_fingerprint, ExaminePhase, InventoryScreen,
};
use sh2_ui::AtlasFont;

use super::assets::{ensure_examine_tex_loaded, ensure_item_messages_loaded};

/// Computes the linear RGB tint multiplier for the GPU examine backdrop uniform buffer (`SH2-410`).
///
/// Converts `SLUS_202.28` `examine_main` (`0x001d3a00`, `otn_itemmain.c:1678-1699`) sRGB brightness
/// (`1.0` in `FullscreenInspect`, `(examine_rgb / 128.0)` in `FullscreenReading`) to linear space
/// for `Rgba8UnormSrgb` `SurfaceBlitter` sampling and applies HDR paper-white scRGB scaling when
/// `hdr_active` is enabled.
#[must_use]
pub(crate) fn compute_examine_backdrop_linear_tint(
    screen: &InventoryScreen,
    hdr_active: bool,
    paper_white_nits: u32,
) -> f32 {
    let b_srgb = fullscreen_examine_backdrop_srgb_brightness(screen);
    let hdr_scale = if hdr_active {
        sh2_renderer::post::nits_to_scrgb(paper_white_nits as f32)
    } else {
        1.0
    };
    b_srgb.powf(2.2) * hdr_scale
}

/// Renders the active fullscreen `examine_main` (`0x001d3a00`) overlay using a cached GPU backdrop
/// texture, GPU brightness dim + fade scrim, and dirty-checked sparse foreground text (`SH2-410`).
pub(super) fn render_fullscreen_examine_overlay(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    font: &AtlasFont,
) {
    let coin_side = state.ingame_menus.inventory.examine_coin_side;
    ensure_item_messages_loaded(state);
    let sel_id = state.ingame_menus.inventory.selected_item_id();
    if let Some(id) = sel_id {
        ensure_examine_tex_loaded(state, id, coin_side);
    }

    // 1. Upload fullscreen examine texture once into GPU cache keyed by `(item_id, coin_side, w, h)`.
    if let Some((id, side, bw, bh, ref rgba)) = state
        .ingame_menus
        .cached_examine_tex
        .as_ref()
        .filter(|(id, side, _, _, _)| sel_id == Some(*id) && *side == coin_side)
    {
        let needs_gpu_upload = !state
            .ingame_menus
            .cached_examine_backdrop_gpu
            .as_ref()
            .is_some_and(|(gid, gside, gw, gh, _, _)| {
                *gid == *id && *gside == *side && *gw == *bw && *gh == *bh
            });
        if needs_gpu_upload {
            let uniform_buf = state
                .render_ctx
                .device
                .create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Examine Backdrop Uniform Buffer"),
                    size: std::mem::size_of::<[f32; 8]>() as u64,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
            let bg = state.render_ctx.create_blitter_bind_group(
                &state.blitter,
                *bw as u32,
                *bh as u32,
                rgba,
                &uniform_buf,
                Some("Examine Backdrop GPU Texture"),
            );
            state.ingame_menus.cached_examine_backdrop_gpu =
                Some((*id, *side, *bw, *bh, bg, uniform_buf));
        }
    } else {
        state.ingame_menus.cached_examine_backdrop_gpu = None;
    }

    // 2. Clear swapchain to pure black and blit the GPU examine backdrop with `examine_rgb` dim.
    let vp = state.ps2_ui_viewport();
    if let Some((_, _, bw, bh, ref bg, ref uniform_buf)) =
        state.ingame_menus.cached_examine_backdrop_gpu
    {
        let hdr_active = state.render_ctx.is_hdr_output_enabled();
        let paper_white_nits = state
            .menu_ctrl
            .committed_config()
            .video
            .hdr_paper_white_nits;
        let tint = compute_examine_backdrop_linear_tint(
            &state.ingame_menus.inventory,
            hdr_active,
            paper_white_nits,
        );
        let uniforms = [tint, tint, tint, 1.0f32, 0.0, 0.0, 1.0, 1.0];
        state
            .render_ctx
            .queue
            .write_buffer(uniform_buf, 0, bytemuck::cast_slice(&uniforms));
        let backdrop_vp = fullscreen_examine_backdrop_viewport(vp, bw, bh);
        let orbited_vp = state.ps2_ui_orbited_viewport(backdrop_vp);
        state.blitter.render_with_bind_group_in_viewport(
            encoder,
            bg,
            surface_view,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
            orbited_vp,
        );
    } else {
        let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Examine Fallback Black Clear Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: surface_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
    }

    // 3. In `FullscreenReading`, composite only the sparse reading text overlay on
    //    `inventory_rasterizer`, redrawing exclusively on page/phase/item/viewport changes.
    if state.ingame_menus.inventory.examine_phase == ExaminePhase::FullscreenReading {
        let inv_vp = (
            state.inventory_rasterizer.width,
            state.inventory_rasterizer.height,
        );
        let fp = fullscreen_examine_foreground_fingerprint(&state.ingame_menus.inventory, inv_vp);
        let needs_redraw = state.inventory_overlay_fingerprint != Some(fp);
        if needs_redraw {
            state.inventory_rasterizer.clear();
            draw_fullscreen_examine_foreground(
                &state.ingame_menus.inventory,
                font,
                &mut state.inventory_rasterizer,
            );
            state.inventory_overlay_fingerprint = Some(fp);
        }
        state.present_inventory_overlay_in_viewport(encoder, surface_view, vp, needs_redraw);
    }

    // 4. Composite software PC cursor directly on GPU without invalidating the 4K text cache.
    let cursor_pos = state.visible_software_cursor_pos();
    crate::frame::title_overlay::render_software_cursor_gpu(
        state,
        encoder,
        surface_view,
        cursor_pos,
    );

    // 5. Apply `0.5` s fade-in / fade-out scrim on GPU (`item_examine_fade_out` `0x001db170`).
    let fade_a = fullscreen_examine_fade_scrim_alpha(&state.ingame_menus.inventory);
    if fade_a > 0 {
        state.draw_fullscreen_dim_scrim(encoder, surface_view, fade_a);
    }
}
