//! GPU-accelerated Fullscreen Paper Map renderer (`Event/chizu.c`, `SH2-543`).
//!
//! Uploads `cached_map_sheet_gpu`, `cached_map_marks_gpu`, and `cached_map_cursor_gpu` once per
//! map ID and composites all 4 Paper Map layers (`ChizuDisplay`, `ChizuMarkerDraw`,
//! `ChizuConnectArrowDraw`, `ChizuCurrentPositionDraw`) + pillarboxes via `Ui2dRenderer` and
//! GPU `draw_fullscreen_dim_scrim` with zero per-frame CPU resampling or PCIe texture uploads.

use crate::state::AppState;
use sh2_renderer::Ui2dDrawBatch;
use sh2_ui::map::{
    build_paper_map_gpu_draw_list, chizu_current_position_check, draw_no_map_message,
    PaperMapPlayerState,
};
use sh2_ui::AtlasFont;

/// Renders the Fullscreen Paper Map (`Event/chizu.c`) directly on the GPU (`SH2-543`).
pub(crate) fn render_map_overlay(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    font: &AtlasFont,
) {
    state.reset_hud_overlay_tint();

    // Static `"I don't have a map of this area."` screen (`ChizuMain` case 3..4) stays cached on CPU.
    if let Some(ref no_map_msg) = state.ingame_menus.map_viewer.no_map_message {
        let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x4E4F_4D41_504D_5347);
        h.write_usize(state.menu_rasterizer.width);
        h.write_usize(state.menu_rasterizer.height);
        h.write_u8(u8::from(font.renderer().is_vector()));
        h.write_str(no_map_msg);
        let fp = h.finish();
        let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
        if needs_redraw {
            draw_no_map_message(no_map_msg, font, &mut state.menu_rasterizer);
            state.menu_overlay_fingerprint = Some(fp);
        }
        state.present_hud_overlay(encoder, surface_view, needs_redraw);
        return;
    }

    let cur_id = state.ingame_menus.map_viewer.current_map_id;

    // 1. Lazy one-time GPU upload for base map sheet, marker atlas, and `carsol.tex`.
    let sheet_dims = if let Some((id, w, h, ref rgba)) = state.ingame_menus.cached_map_sheet {
        if id == cur_id {
            let needs_upload = !state
                .ingame_menus
                .cached_map_sheet_gpu
                .as_ref()
                .is_some_and(|(gid, _)| *gid == cur_id);
            if needs_upload {
                let tex = state.ui_2d.create_texture(
                    &state.render_ctx.device,
                    &state.render_ctx.queue,
                    w as u32,
                    h as u32,
                    rgba,
                    Some("Paper Map Sheet GPU Texture"),
                );
                state.ingame_menus.cached_map_sheet_gpu = Some((cur_id, tex));
            }
            Some((w, h))
        } else {
            state.ingame_menus.cached_map_sheet_gpu = None;
            None
        }
    } else {
        state.ingame_menus.cached_map_sheet_gpu = None;
        None
    };

    let has_marks = if let Some((id, w, h, ref rgba)) = state.ingame_menus.cached_map_marks {
        if id == cur_id {
            let needs_upload = !state
                .ingame_menus
                .cached_map_marks_gpu
                .as_ref()
                .is_some_and(|(gid, _)| *gid == cur_id);
            if needs_upload {
                let tex = state.ui_2d.create_texture(
                    &state.render_ctx.device,
                    &state.render_ctx.queue,
                    w as u32,
                    h as u32,
                    rgba,
                    Some("Paper Map Marks GPU Texture"),
                );
                state.ingame_menus.cached_map_marks_gpu = Some((cur_id, tex));
            }
            true
        } else {
            state.ingame_menus.cached_map_marks_gpu = None;
            false
        }
    } else {
        state.ingame_menus.cached_map_marks_gpu = None;
        false
    };

    let has_cursor = if let Some((w, h, ref rgba)) = state.ingame_menus.cached_map_cursor {
        if state.ingame_menus.cached_map_cursor_gpu.is_none() {
            let tex = state.ui_2d.create_texture(
                &state.render_ctx.device,
                &state.render_ctx.queue,
                w as u32,
                h as u32,
                rgba,
                Some("Paper Map Cursor GPU Texture"),
            );
            state.ingame_menus.cached_map_cursor_gpu = Some(tex);
        }
        true
    } else {
        state.ingame_menus.cached_map_cursor_gpu = None;
        false
    };

    // 2. Build clipped GPU draw list for all 4 layers + pillarboxes in swapchain pixel space.
    let sw = state.surface_config.width.max(1) as usize;
    let sh = state.surface_config.height.max(1) as usize;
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
    let list = build_paper_map_gpu_draw_list(
        &state.ingame_menus.map_viewer,
        &state.sim_core.scenario.flags,
        player_state,
        sheet_dims,
        has_marks,
        has_cursor,
        (sw, sh),
    );

    let sheet_quads: Vec<_> = list
        .sheet_quad
        .iter()
        .map(|q| (q.rect, q.uv, q.color))
        .collect();
    let fallback_quads: Vec<_> = list
        .fallback_paper_quad
        .iter()
        .map(|q| (q.rect, q.uv, q.color))
        .collect();
    let mark_quads: Vec<_> = list
        .marker_quads
        .iter()
        .map(|q| (q.rect, q.uv, q.color))
        .collect();
    let arrow_quads: Vec<_> = list
        .connect_arrow_quads
        .iter()
        .map(|q| (q.rect, q.uv, q.color))
        .collect();
    let player_tris: Vec<_> = list
        .player_arrow_tris
        .iter()
        .map(|t| (t.pos, t.uv, t.color))
        .collect();
    let pillar_quads: Vec<_> = list
        .pillarbox_quads
        .iter()
        .map(|q| (q.rect, q.uv, q.color))
        .collect();

    let mut batches: Vec<Ui2dDrawBatch<'_>> = Vec::with_capacity(5);
    if !sheet_quads.is_empty() {
        if let Some((_, ref tex)) = state.ingame_menus.cached_map_sheet_gpu {
            batches.push(Ui2dDrawBatch {
                texture: Some(tex),
                quads: &sheet_quads,
                tris: &[],
            });
        }
    } else if !fallback_quads.is_empty() {
        batches.push(Ui2dDrawBatch {
            texture: None,
            quads: &fallback_quads,
            tris: &[],
        });
    }
    if !mark_quads.is_empty() {
        if let Some((_, ref tex)) = state.ingame_menus.cached_map_marks_gpu {
            batches.push(Ui2dDrawBatch {
                texture: Some(tex),
                quads: &mark_quads,
                tris: &[],
            });
        }
    }
    if (!arrow_quads.is_empty() || !player_tris.is_empty())
        && state.ingame_menus.cached_map_cursor_gpu.is_some()
    {
        if let Some(ref tex) = state.ingame_menus.cached_map_cursor_gpu {
            batches.push(Ui2dDrawBatch {
                texture: Some(tex),
                quads: &arrow_quads,
                tris: &player_tris,
            });
        }
    }
    if !pillar_quads.is_empty() {
        batches.push(Ui2dDrawBatch {
            texture: None,
            quads: &pillar_quads,
            tris: &[],
        });
    }

    let sw_f = sw as f32;
    let sh_f = sh as f32;
    state.ui_2d.draw_batches(
        &state.render_ctx.device,
        &state.render_ctx.queue,
        encoder,
        surface_view,
        wgpu::LoadOp::Clear(wgpu::Color::BLACK),
        (0.0, 0.0, sw_f, sh_f),
        (sw_f, sh_f),
        &batches,
    );

    if list.fade_scrim_alpha > 0 {
        state.draw_fullscreen_dim_scrim(encoder, surface_view, list.fade_scrim_alpha);
    }
}
