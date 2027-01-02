//! Overlay renderer dispatcher for single-screen Inventory, Paper Map, Memo Reader, Save/Load,
//! and Inventory -> Options (`SH2-543`).

use crate::state::AppState;
use sh2_ui::{draw_options_screen_without_arrows, AtlasFont};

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
        super::render_save_load::render_save_load_overlay(
            state,
            encoder,
            surface_view,
            font,
            fade_overlay,
        );
    } else if state.ingame_menus.map_viewer.is_open {
        super::render_map::render_map_overlay(state, encoder, surface_view, font);
    } else if state.ingame_menus.memo_reader.is_open {
        super::render_memo::render_memo_overlay(state, encoder, surface_view, font);
    } else if state.ingame_menus.inventory.is_open {
        super::render_inventory::render_inventory_overlay(state, encoder, surface_view, font);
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
