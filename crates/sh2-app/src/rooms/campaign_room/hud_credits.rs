//! GPU-accelerated Ending Credits & Epilogue Letter Scroll HUD renderer (`SH2-543`).
//!
//! Eliminates per-frame 4K CPU redraws during Credits:
//! 1. Early-outs immediately on no-op phases (`Idle`, `InWaterBedside`, `EpilogueScene`, `Finished`),
//! 2. Caches active `UfoSlideShow` `.tex` slides on GPU (`EvProgUfoMado` `0x00578c50`),
//! 3. Pre-rasterizes `MaryLetterScroll` (`16.5` px/s at `0x006388a0`) and `ScrollingStaffRoll`
//!    once into `<= 4096` px tall GPU strip tiles scrolled via UV offset in `Ui2dRenderer`.

use crate::ingame_menus::CreditsGpuStripCache;
use crate::state::AppState;
use sh2_core::endings::{LETTER_W1_MSG_E_ENTRIES, TEAM_SILENT_STAFF_SECTIONS};
use sh2_renderer::Ui2dDrawBatch;
use sh2_ui::credits::{
    credits_strip_visible_quads, rasterize_letter_scroll_strip, rasterize_staff_roll_strip,
    ufo_slide_gpu_quad, CreditsSequencePhase,
};
use sh2_ui::AtlasFont;

/// Renders the active `CampaignPhase::EndingCredits { showing_results: false, .. }` overlay
/// with zero per-frame 4K CPU rasterization or texture uploads (`SH2-543`).
pub(super) fn render_credits_hud(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
    font: &AtlasFont,
) {
    let Some(ref seq) = state.campaign_credits_seq else {
        return;
    };

    // 1. Early-out on no-op phases (`Idle`, `InWaterBedside`, `EpilogueScene`, `Finished`).
    if seq.is_render_noop() {
        return;
    }

    let sw = state.surface_config.width.max(1) as usize;
    let sh = state.surface_config.height.max(1) as usize;
    let sw_f = sw as f32;
    let sh_f = sh as f32;

    // 2. `UfoSlideShow`: cache active `.tex` slide on GPU and blit centered 4:3 over black.
    if let CreditsSequencePhase::UfoSlideShow(ref player) = seq.phase {
        let cur_path = player.current_texture_path();
        if let Some(slide) = seq.cached_ufo_slide.as_ref().filter(|s| s.path == cur_path) {
            let needs_upload = !state
                .ingame_menus
                .cached_credits_ufo_gpu
                .as_ref()
                .is_some_and(|(p, _)| p == cur_path);
            if needs_upload {
                let tex = state.ui_2d.create_texture(
                    &state.render_ctx.device,
                    &state.render_ctx.queue,
                    slide.width as u32,
                    slide.height as u32,
                    &slide.rgba,
                    Some("Credits UFO Slide GPU Texture"),
                );
                state.ingame_menus.cached_credits_ufo_gpu = Some((slide.path.clone(), tex));
            }
        }
        let quad = ufo_slide_gpu_quad((sw, sh));
        let raw_quad = [(quad.rect, quad.uv, quad.color)];
        let batches: Vec<Ui2dDrawBatch<'_>> =
            if let Some((_, ref tex)) = state.ingame_menus.cached_credits_ufo_gpu {
                vec![Ui2dDrawBatch {
                    texture: Some(tex),
                    quads: &raw_quad,
                    tris: &[],
                }]
            } else {
                Vec::new()
            };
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

    // 3. `PreludeFmv` / `MaryLetterScroll` / `ScrollingStaffRoll`: pre-rasterized `<= 4096` px
    //    GPU strip tiles scrolled via UV offset.
    let Some(scroll_top_y) = seq.gpu_strip_scroll_top_y(sh) else {
        return;
    };
    let is_vector = font.renderer().is_vector();
    let strip_key = match &seq.phase {
        CreditsSequencePhase::PreludeFmv { .. } => (
            1u8,
            LETTER_W1_MSG_E_ENTRIES.as_ptr() as usize,
            sw,
            sh,
            is_vector,
        ),
        CreditsSequencePhase::MaryLetterScroll { entries, .. } => {
            (2u8, entries.as_ptr() as usize, sw, sh, is_vector)
        }
        CreditsSequencePhase::ScrollingStaffRoll { .. } => (
            3u8,
            seq.descriptor.music_theme.title().as_ptr() as usize,
            sw,
            sh,
            is_vector,
        ),
        _ => return,
    };

    let needs_build = !state
        .ingame_menus
        .cached_credits_strip_gpu
        .as_ref()
        .is_some_and(|c| c.key == strip_key);
    if needs_build {
        let strip = match &seq.phase {
            CreditsSequencePhase::PreludeFmv { .. } => {
                rasterize_letter_scroll_strip(sw, sh, font, LETTER_W1_MSG_E_ENTRIES)
            }
            CreditsSequencePhase::MaryLetterScroll { entries, .. } => {
                rasterize_letter_scroll_strip(sw, sh, font, entries)
            }
            CreditsSequencePhase::ScrollingStaffRoll { .. } => rasterize_staff_roll_strip(
                sw,
                sh,
                font,
                &TEAM_SILENT_STAFF_SECTIONS,
                seq.descriptor.music_theme.title(),
            ),
            _ => return,
        };
        let mut tile_bounds = Vec::with_capacity(strip.tiles.len());
        let mut gpu_tiles = Vec::with_capacity(strip.tiles.len());
        for tile in strip.tiles {
            tile_bounds.push((tile.y_offset_px, tile.height));
            gpu_tiles.push(state.ui_2d.create_texture(
                &state.render_ctx.device,
                &state.render_ctx.queue,
                tile.width as u32,
                tile.height as u32,
                &tile.rgba,
                Some("Credits Scroll Strip Tile GPU Texture"),
            ));
        }
        state.ingame_menus.cached_credits_strip_gpu = Some(CreditsGpuStripCache {
            key: strip_key,
            tile_bounds,
            tiles: gpu_tiles,
        });
    }

    let Some(ref cache) = state.ingame_menus.cached_credits_strip_gpu else {
        return;
    };
    let visible = credits_strip_visible_quads(&cache.tile_bounds, sw, scroll_top_y, sh);
    if visible.is_empty() {
        return;
    }
    let raw_quads: Vec<([f32; 4], [f32; 4], [u8; 4])> = visible
        .iter()
        .map(|(_, q)| (q.rect, q.uv, q.color))
        .collect();
    let batches: Vec<Ui2dDrawBatch<'_>> = visible
        .iter()
        .enumerate()
        .filter_map(|(i, &(tile_idx, _))| {
            cache.tiles.get(tile_idx).map(|tex| Ui2dDrawBatch {
                texture: Some(tex),
                quads: &raw_quads[i..=i],
                tris: &[],
            })
        })
        .collect();
    if batches.is_empty() {
        return;
    }
    state.ui_2d.draw_batches(
        &state.render_ctx.device,
        &state.render_ctx.queue,
        encoder,
        surface_view,
        wgpu::LoadOp::Load,
        (0.0, 0.0, sw_f, sh_f),
        (sw_f, sh_f),
        &batches,
    );
}
