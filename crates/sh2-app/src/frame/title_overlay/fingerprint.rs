//! 64-bit state fingerprinting for title/menu 2D overlays (`SH2-177`, `SH2-296`).

use sh2_ui::menu::TitlePhase;

/// Inputs governing 2D title/menu overlay rasterization for dirty-checking (`SH2-177`, `SH2-296`).
pub(super) struct TitleOverlayFingerprintInput<'a> {
    pub title_sm: &'a sh2_ui::menu::TitleStateMachine,
    pub options_menu: &'a sh2_ui::OptionsMenu,
    pub save_load: Option<&'a sh2_ui::SaveLoadScreen>,
    pub savebg_tex: Option<(&'a [u8], usize, usize)>,
    pub rast_vp: (usize, usize),
    pub ui_vp: (f32, f32, f32, f32),
    pub bg_vp: (f32, f32, f32, f32),
    pub bg_uv_rect: (f32, f32, f32, f32),
    pub enhanced_title: bool,
    pub has_active_title_bg: bool,
    pub has_button_sprites: bool,
    pub last_cursor_pos: Option<(f64, f64)>,
}

/// Quantizes the 7.5s pulsing title logo alpha (`draw_pulsing_title_logo_with_style`,
/// `SLUS_202.28` `titleChangeColor` `0x001c4740`) to 8-bit `0..=255` for dirty-checking.
#[inline]
fn title_logo_pulse_u8(elapsed_timer: f32) -> u8 {
    const PERIOD_SECS: f32 = 7.5;
    let phase = (elapsed_timer % PERIOD_SECS) / PERIOD_SECS;
    let s = 0.5 - 0.5 * (phase * std::f32::consts::TAU).cos();
    ((1.0 - s) * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Writes viewport, cursor, and pulsing-logo parameters shared by pulsing title screens.
#[inline]
fn hash_pulsing_title_common(
    h: &mut sh2_ui::UiFingerprintHasher,
    inp: &TitleOverlayFingerprintInput<'_>,
) {
    h.write_usize(inp.rast_vp.0);
    h.write_usize(inp.rast_vp.1);
    h.write_f32(inp.ui_vp.0);
    h.write_f32(inp.ui_vp.1);
    h.write_f32(inp.ui_vp.2);
    h.write_f32(inp.ui_vp.3);
    h.write_bool(inp.enhanced_title);
    h.write_bool(inp.has_active_title_bg);
    h.write_bool(inp.has_button_sprites);
    h.write_u8(inp.title_sm.selection_pulse_u8());
    if inp.enhanced_title && inp.has_active_title_bg && inp.has_button_sprites {
        h.write_u8(title_logo_pulse_u8(inp.title_sm.elapsed_timer));
        h.write_f32(inp.bg_vp.0);
        h.write_f32(inp.bg_vp.1);
        h.write_f32(inp.bg_vp.2);
        h.write_f32(inp.bg_vp.3);
        h.write_f32(inp.bg_uv_rect.0);
        h.write_f32(inp.bg_uv_rect.1);
        h.write_f32(inp.bg_uv_rect.2);
        h.write_f32(inp.bg_uv_rect.3);
    }
    h.write_opt_cursor(inp.last_cursor_pos);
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
        TitlePhase::LoadMenu => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_454C_4F41);
            h.write_usize(inp.rast_vp.0);
            h.write_usize(inp.rast_vp.1);
            h.write_f32(inp.ui_vp.0);
            h.write_f32(inp.ui_vp.1);
            h.write_f32(inp.ui_vp.2);
            h.write_f32(inp.ui_vp.3);
            h.write_opt_texture(inp.savebg_tex);
            h.write_opt_cursor(inp.last_cursor_pos);
            if let Some(sl) = inp.save_load {
                h.write_u8(1);
                h.write_u8(sl.mode as u8);
                h.write_u8(sl.step as u8);
                h.write_usize(sl.active_card);
                h.write_usize(sl.cursor_row);
                h.write_usize(sl.scroll_top);
                h.write_u8(sl.add_info_mode as u8);
                h.write_u8(sl.yes_no as u8);
                h.write_u8(sl.scenario as u8);
                h.write_i32(sh2_ui::save_load::mc_get_blink_alpha(sl.blink_phase));
                h.write_i32((sl.scroll_anim * 255.0).round() as i32);
                h.write_i32(sl.status_timer_frames);
                if let Some(ref msg) = sl.status_message {
                    h.write_str(msg);
                }
                h.write_usize(sl.slots.len());
            } else {
                h.write_u8(0);
            }
            Some(h.finish())
        }
        TitlePhase::OptionsMenu => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_454F_5054);
            h.write_u64(sh2_ui::options_render_fingerprint(
                inp.options_menu,
                inp.rast_vp,
            ));
            h.write_f32(inp.ui_vp.0);
            h.write_f32(inp.ui_vp.1);
            h.write_f32(inp.ui_vp.2);
            h.write_f32(inp.ui_vp.3);
            h.write_opt_cursor(inp.last_cursor_pos);
            Some(h.finish())
        }
        TitlePhase::TestRoomsSelect => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4554_524D);
            h.write_usize(inp.rast_vp.0);
            h.write_usize(inp.rast_vp.1);
            h.write_usize(sm.test_room_index);
            h.write_f32(inp.ui_vp.0);
            h.write_f32(inp.ui_vp.1);
            h.write_f32(inp.ui_vp.2);
            h.write_f32(inp.ui_vp.3);
            h.write_opt_cursor(inp.last_cursor_pos);
            Some(h.finish())
        }
        TitlePhase::Credits => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4543_5244);
            h.write_usize(inp.rast_vp.0);
            h.write_usize(inp.rast_vp.1);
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
            h.write_opt_cursor(inp.last_cursor_pos);
            Some(h.finish())
        }
        TitlePhase::ExitConfirm => {
            let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4545_5854);
            h.write_usize(inp.rast_vp.0);
            h.write_usize(inp.rast_vp.1);
            h.write_usize(sm.exit_confirm_index);
            h.write_f32(inp.ui_vp.0);
            h.write_f32(inp.ui_vp.1);
            h.write_f32(inp.ui_vp.2);
            h.write_f32(inp.ui_vp.3);
            h.write_opt_cursor(inp.last_cursor_pos);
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
        save_load: Option<&'a sh2_ui::SaveLoadScreen>,
        enhanced_title: bool,
    ) -> TitleOverlayFingerprintInput<'a> {
        TitleOverlayFingerprintInput {
            title_sm,
            options_menu,
            save_load,
            savebg_tex: None,
            rast_vp: (1920, 1440),
            ui_vp: (320.0, 0.0, 1920.0, 1440.0),
            bg_vp: (0.0, 0.0, 2560.0, 1440.0),
            bg_uv_rect: (0.0, 0.1, 1.0, 0.9),
            enhanced_title,
            has_active_title_bg: true,
            has_button_sprites: true,
            last_cursor_pos: None,
        }
    }

    #[test]
    fn sh2_296_title_main_menu_fingerprint_tracks_pulse_and_skips_plateaus() {
        let mut sm = sh2_ui::menu::TitleStateMachine::new();
        sm.phase = TitlePhase::MainMenu;
        sm.pulse_phase_rad = 0.01;
        let opts = sh2_ui::OptionsMenu::new(sh2_core::config::AppConfig::default());

        // Inside a cosine plateau (`cos(0.01..0.05) * 63 + 191` truncates to `253`), a 240 Hz
        // step produces the exact same quantized `selection_pulse_u8()` so non-enhanced title
        // skips redundant 11 MB uploads.
        let fp_a = compute_title_overlay_fingerprint(&make_input(&sm, &opts, None, false));
        assert!(fp_a.is_some());
        sm.pulse_phase_rad = 0.05;
        let fp_b = compute_title_overlay_fingerprint(&make_input(&sm, &opts, None, false));
        assert_eq!(fp_a, fp_b);

        // Once pulse advances enough to change `selection_pulse_u8()`, fingerprint MUST change
        // even when `enhanced_title == false` so the pulse animation never freezes.
        sm.pulse_phase_rad = 1.0;
        let fp_c = compute_title_overlay_fingerprint(&make_input(&sm, &opts, None, false));
        assert_ne!(fp_a, fp_c);

        // Selection index change invalidates immediately.
        sm.main_menu_index = 1;
        let fp_d = compute_title_overlay_fingerprint(&make_input(&sm, &opts, None, false));
        assert_ne!(fp_c, fp_d);

        // Enhanced title logo pulse tracks `elapsed_timer` quantized to 8-bit alpha.
        sm.elapsed_timer = 0.0;
        let fp_e1 = compute_title_overlay_fingerprint(&make_input(&sm, &opts, None, true));
        sm.elapsed_timer = 1.5;
        let fp_e2 = compute_title_overlay_fingerprint(&make_input(&sm, &opts, None, true));
        assert_ne!(fp_e1, fp_e2);
    }

    #[test]
    fn sh2_296_load_menu_fingerprint_quantizes_blink_and_tracks_cursor() {
        let mut sm = sh2_ui::menu::TitleStateMachine::new();
        sm.phase = TitlePhase::LoadMenu;
        let opts = sh2_ui::OptionsMenu::new(sh2_core::config::AppConfig::default());
        let mut sl = sh2_ui::SaveLoadScreen::new(
            sh2_ui::SaveLoadMode::Load,
            sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven,
            sh2_ui::SaveLoadConfig::default(),
        );
        sl.blink_phase = 0.0;
        let fp_a = compute_title_overlay_fingerprint(&make_input(&sm, &opts, Some(&sl), false));
        assert!(fp_a.is_some());

        // Tiny blink phase increment within the same `mc_get_blink_alpha` bucket (`0..=32`) keeps
        // fingerprint stable.
        sl.blink_phase = 0.001;
        let fp_b = compute_title_overlay_fingerprint(&make_input(&sm, &opts, Some(&sl), false));
        assert_eq!(fp_a, fp_b);

        // Advancing blink phase into a new `mc_get_blink_alpha` bucket invalidates.
        sl.blink_phase = 0.5;
        let fp_c = compute_title_overlay_fingerprint(&make_input(&sm, &opts, Some(&sl), false));
        assert_ne!(fp_a, fp_c);
    }
}
