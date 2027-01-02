//! 64-bit state fingerprinting for title/menu 2D overlays (`SH2-177`, `SH2-296`).

use sh2_ui::menu::TitlePhase;

/// Inputs governing 2D title/menu overlay rasterization for dirty-checking (`SH2-177`, `SH2-296`).
pub(super) struct TitleOverlayFingerprintInput<'a> {
    pub title_sm: &'a sh2_ui::menu::TitleStateMachine,
    pub options_menu: &'a sh2_ui::OptionsMenu,
    pub rast_vp: (usize, usize),
    pub ui_vp: (f32, f32, f32, f32),
    pub enhanced_title: bool,
    pub has_active_title_bg: bool,
    pub has_button_sprites: bool,
}

/// Writes viewport and pulsing-button parameters shared by title screens (`SH2-385`).
///
/// The pulsing Title Logo (`TitleSpr[0]`) and PC software mouse cursor are composited directly
/// on the GPU via `title_overlay::gpu_layers`, so neither invalidates the CPU overlay buffer.
#[inline]
fn hash_pulsing_title_common(
    h: &mut sh2_ui::UiFingerprintHasher,
    inp: &TitleOverlayFingerprintInput<'_>,
) {
    h.write_usize(inp.rast_vp.0);
    h.write_usize(inp.rast_vp.1);
    h.write_u8(inp.title_sm.ui_layout_mode as u8);
    h.write_f32(inp.ui_vp.0);
    h.write_f32(inp.ui_vp.1);
    h.write_f32(inp.ui_vp.2);
    h.write_f32(inp.ui_vp.3);
    h.write_bool(inp.enhanced_title);
    h.write_bool(inp.has_active_title_bg);
    h.write_bool(inp.has_button_sprites);
    // Quantize the gentle selection glow pulse to 64 levels (`>> 2`) so 4K/240Hz menus stay
    // silky smooth without uploading 23 MB on every 4 ms frame (`SH2-385`).
    h.write_u8(inp.title_sm.selection_pulse_u8() >> 2);
}

/// Computes a 64-bit state fingerprint for title overlay phases so unchanged 240 Hz frames skip
/// clearing, CPU rasterization, and uploading the 11.06 MB 1920x1440 RGBA8 overlay (`SH2-296`).
pub(super) fn compute_title_overlay_fingerprint(
    inp: &TitleOverlayFingerprintInput<'_>,
) -> Option<u64> {
    let sm = inp.title_sm;
    match sm.phase {
        TitlePhase::TitleLogo => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_454C_4F47);
            hash_pulsing_title_common(&mut h, inp);
            Some(h.finish())
        }
        TitlePhase::MainMenu => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_454D_4149);
            hash_pulsing_title_common(&mut h, inp);
            h.write_usize(sm.main_menu_index);
            h.write_u8(sm.save_availability as u8);
            h.write_bool(sm.include_pc_menu_slots);
            Some(h.finish())
        }
        TitlePhase::ScenarioSelect => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4553_434E);
            hash_pulsing_title_common(&mut h, inp);
            h.write_usize(sm.scenario_index);
            Some(h.finish())
        }
        TitlePhase::ActionDifficultySelect | TitlePhase::RiddleDifficultySelect => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4544_4946);
            h.write_bool(sm.phase == TitlePhase::ActionDifficultySelect);
            hash_pulsing_title_common(&mut h, inp);
            h.write_u8(sm.selected_scenario as u8);
            h.write_u8(sm.action_difficulty as u8);
            h.write_u8(sm.riddle_difficulty as u8);
            h.write_u8(sm.riddle_clear_mask);
            h.write_bool(sm.extra_riddle_toggle_bit);
            Some(h.finish())
        }
        TitlePhase::OptionsMenu => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_454F_5054);
            h.write_u64(sh2_ui::options_static_render_fingerprint(
                inp.options_menu,
                inp.rast_vp,
            ));
            h.write_u8(sm.ui_layout_mode as u8);
            h.write_f32(inp.ui_vp.0);
            h.write_f32(inp.ui_vp.1);
            h.write_f32(inp.ui_vp.2);
            h.write_f32(inp.ui_vp.3);
            Some(h.finish())
        }
        TitlePhase::TestRoomsSelect => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4554_524D);
            h.write_usize(inp.rast_vp.0);
            h.write_usize(inp.rast_vp.1);
            h.write_u8(sm.ui_layout_mode as u8);
            h.write_usize(sm.test_room_index);
            h.write_f32(inp.ui_vp.0);
            h.write_f32(inp.ui_vp.1);
            h.write_f32(inp.ui_vp.2);
            h.write_f32(inp.ui_vp.3);
            Some(h.finish())
        }
        TitlePhase::Credits => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4543_5244);
            h.write_usize(inp.rast_vp.0);
            h.write_usize(inp.rast_vp.1);
            h.write_u8(sm.ui_layout_mode as u8);
            h.write_usize(sm.credits_menu_index);
            h.write_bool(sm.sh2ee_credits_available);
            h.write_bool(sm.vsr_4k_credits_available);
            let sub_tag: u8 = match sm.credits_sub_view {
                sh2_ui::menu::CreditsSubView::ChooserMenu => 0,
                sh2_ui::menu::CreditsSubView::AttributionScreen => 1,
                sh2_ui::menu::CreditsSubView::PlayingMovie { .. } => 2,
            };
            h.write_u8(sub_tag);
            h.write_f32(inp.ui_vp.0);
            h.write_f32(inp.ui_vp.1);
            h.write_f32(inp.ui_vp.2);
            h.write_f32(inp.ui_vp.3);
            Some(h.finish())
        }
        TitlePhase::ExitConfirm => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4545_5854);
            h.write_usize(inp.rast_vp.0);
            h.write_usize(inp.rast_vp.1);
            h.write_u8(sm.ui_layout_mode as u8);
            h.write_usize(sm.exit_confirm_index);
            h.write_f32(inp.ui_vp.0);
            h.write_f32(inp.ui_vp.1);
            h.write_f32(inp.ui_vp.2);
            h.write_f32(inp.ui_vp.3);
            Some(h.finish())
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_input<'a>(
        title_sm: &'a sh2_ui::menu::TitleStateMachine,
        options_menu: &'a sh2_ui::OptionsMenu,
        enhanced_title: bool,
    ) -> TitleOverlayFingerprintInput<'a> {
        TitleOverlayFingerprintInput {
            title_sm,
            options_menu,
            rast_vp: (1920, 1440),
            ui_vp: (320.0, 0.0, 1920.0, 1440.0),
            enhanced_title,
            has_active_title_bg: true,
            has_button_sprites: true,
        }
    }

    #[test]
    fn sh2_296_title_main_menu_fingerprint_tracks_pulse_and_skips_plateaus() {
        let mut sm = sh2_ui::menu::TitleStateMachine::new();
        sm.phase = TitlePhase::MainMenu;
        sm.pulse_phase_rad = 0.01;
        let opts = sh2_ui::OptionsMenu::new(sh2_core::config::AppConfig::default());

        // Inside a cosine plateau, a 240 Hz step produces the exact same quantized
        // `selection_pulse_u8() >> 2` so idle frames skip redundant 23 MB 4K uploads.
        let fp_a = compute_title_overlay_fingerprint(&make_input(&sm, &opts, false));
        assert!(fp_a.is_some());
        sm.pulse_phase_rad = 0.05;
        let fp_b = compute_title_overlay_fingerprint(&make_input(&sm, &opts, false));
        assert_eq!(fp_a, fp_b);

        // Once pulse advances enough to change `selection_pulse_u8() >> 2`, fingerprint MUST change.
        sm.pulse_phase_rad = 1.0;
        let fp_c = compute_title_overlay_fingerprint(&make_input(&sm, &opts, false));
        assert_ne!(fp_a, fp_c);

        // Selection index change invalidates immediately.
        sm.main_menu_index = 1;
        let fp_d = compute_title_overlay_fingerprint(&make_input(&sm, &opts, false));
        assert_ne!(fp_c, fp_d);

        // Enhanced title logo pulse is composited on the GPU (`SH2-385`), so `elapsed_timer`
        // alone must NOT trigger a 23 MB CPU overlay re-rasterization.
        sm.elapsed_timer = 0.0;
        let fp_e1 = compute_title_overlay_fingerprint(&make_input(&sm, &opts, true));
        sm.elapsed_timer = 1.5;
        let fp_e2 = compute_title_overlay_fingerprint(&make_input(&sm, &opts, true));
        assert_eq!(fp_e1, fp_e2);

        // Changing `ui_layout_mode` invalidates cached title overlays immediately (`SH2-512`).
        sm.ui_layout_mode = sh2_ui::layout::UiAspectLayoutMode::ResponsiveWidescreen;
        let fp_wide = compute_title_overlay_fingerprint(&make_input(&sm, &opts, true));
        assert_ne!(fp_e2, fp_wide);
    }

    #[test]
    fn sh2_530_options_overlay_fingerprint_is_zero_upload_across_arrow_pulse() {
        let mut sm = sh2_ui::menu::TitleStateMachine::new();
        sm.phase = TitlePhase::OptionsMenu;
        let mut opts = sh2_ui::OptionsMenu::new(sh2_core::config::AppConfig::default());
        opts.active_tab = sh2_ui::OptionsTab::Video;
        opts.selected_index = 2;

        let fp0 = compute_title_overlay_fingerprint(&make_input(&sm, &opts, true));
        assert!(fp0.is_some());
        for f in 1..40 {
            opts.anim_frame = f;
            assert_eq!(
                compute_title_overlay_fingerprint(&make_input(&sm, &opts, true)),
                fp0,
                "OptionsMenu title overlay fingerprint must stay invariant at anim_frame={f}"
            );
        }
        opts.selected_index = 3;
        assert_ne!(
            compute_title_overlay_fingerprint(&make_input(&sm, &opts, true)),
            fp0,
            "OptionsMenu title overlay fingerprint must invalidate on cursor move"
        );
    }
}
