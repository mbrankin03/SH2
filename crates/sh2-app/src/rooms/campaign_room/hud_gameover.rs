//! GPU-accelerated Game Over HUD renderer (`GameoverMain` `0x001c4c70` / `draw_opd_wowk_main`
//! `0x001c4de0`, `SH2-543`).
//!
//! Uploads `pic/etc/gameover1.tex` to VRAM once (`cached_gameover_gpu`) and draws the up-to-7
//! `opd_w` jitter + `org_title` quads via `Ui2dRenderer`, eliminating per-frame 4K CPU redraws.

use crate::state::AppState;
use sh2_renderer::Ui2dDrawBatch;
use sh2_ui::AtlasFont;

/// Renders the `CampaignPhase::GameOver` screen on the GPU when `gameover1.tex` is loaded,
/// falling back to the cached CPU `"GAME OVER"` text renderer if the retail texture is absent.
pub(super) fn render_gameover_hud(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    font: &AtlasFont,
) {
    crate::ingame_menus::ensure_gameover_tex_loaded(state);
    let ui_mode = state
        .menu_ctrl
        .committed_config()
        .effective_ui_aspect_layout_mode();
    state.ingame_menus.gameover.ui_layout_mode = ui_mode;

    if let Some((tw, th, ref rgba)) = state.ingame_menus.cached_gameover_tex {
        if state.ingame_menus.cached_gameover_gpu.is_none() {
            let tex = state.ui_2d.create_texture(
                &state.render_ctx.device,
                &state.render_ctx.queue,
                tw as u32,
                th as u32,
                rgba,
                Some("GameOver gameover1.tex GPU Texture"),
            );
            state.ingame_menus.cached_gameover_gpu = Some(tex);
        }
        let sw = state.surface_config.width.max(1) as usize;
        let sh = state.surface_config.height.max(1) as usize;
        let quads = sh2_ui::gameover_gpu_quads(&state.ingame_menus.gameover, (tw, th), (sw, sh));
        let raw_quads: Vec<_> = quads.iter().map(|q| (q.rect, q.uv, q.color)).collect();
        let batches: Vec<Ui2dDrawBatch<'_>> = if let (Some(ref tex), false) = (
            &state.ingame_menus.cached_gameover_gpu,
            raw_quads.is_empty(),
        ) {
            vec![Ui2dDrawBatch {
                texture: Some(tex),
                quads: &raw_quads,
                tris: &[],
            }]
        } else {
            Vec::new()
        };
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
        return;
    }

    // Fallback when `gameover1.tex` is absent on disk: cached CPU `"GAME OVER"` text.
    let go = &state.ingame_menus.gameover;
    let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x4741_4D45_4F56_4553);
    h.write_usize(state.menu_rasterizer.width);
    h.write_usize(state.menu_rasterizer.height);
    h.write_u8(ui_mode as u8);
    h.write_u8(u8::from(font.renderer().is_vector()));
    h.write_u8(go.phase as u8);
    h.write_u8(go.ps2_alpha);
    let fp = h.finish();
    state.reset_hud_overlay_tint();
    let needs_redraw = state.menu_overlay_fingerprint != Some(fp);
    if needs_redraw {
        state.menu_rasterizer.clear();
        sh2_ui::draw_gameover_screen(
            &state.ingame_menus.gameover,
            None,
            font,
            &mut state.menu_rasterizer,
        );
        state.menu_overlay_fingerprint = Some(fp);
    }
    state.present_hud_overlay(encoder, surface_view, needs_redraw);
}
