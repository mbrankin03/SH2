//! Deterministic 64-bit state fingerprint for [`super::draw_options_screen`] (`SH2-177`).

use super::super::subscreens::OptionsSubScreen;
use super::super::{OptionsMenu, OptionsTab};
use crate::fingerprint::UiFingerprintHasher;
use sh2_core::config::volume_gain_to_ps2_level;

/// Computes a deterministic 64-bit state fingerprint for [`super::draw_options_screen`] (`SH2-177`).
///
/// Includes active tab, cursor/scroll state, active subscreen & animation phase (`anim_frame % 40`
/// for `allow_l`/`allow_r` `0x002196c0`/`0x00219bd0` 40-frame lavender pulse), visible option
/// values, volume slider levels, and viewport dimensions.
#[must_use]
pub fn options_render_fingerprint(menu: &OptionsMenu, viewport: (usize, usize)) -> u64 {
    options_render_fingerprint_inner(menu, viewport, true)
}

/// Computes a deterministic 64-bit state fingerprint for [`super::draw_options_screen_without_arrows`]
/// (`SH2-530`).
///
/// Identical to [`options_render_fingerprint`] except it omits the 40-frame `allow_l`/`allow_r`
/// (`SLUS_202.28` `0x002196c0`/`0x00219bd0`, `sh2pc.exe` `FUN_00460a00`/`FUN_00460e80`) pulse
/// phase (`anim_frame % 40`) so GPU-composited arrows achieve zero CPU rasterization and zero
/// PCIe texture uploads on steady-state idle frames.
#[must_use]
pub fn options_static_render_fingerprint(menu: &OptionsMenu, viewport: (usize, usize)) -> u64 {
    options_render_fingerprint_inner(menu, viewport, false)
}

fn options_render_fingerprint_inner(
    menu: &OptionsMenu,
    viewport: (usize, usize),
    include_arrow_pulse: bool,
) -> u64 {
    let mut h = UiFingerprintHasher::with_tag(0x4F50_5449_4F4E_5331);
    h.write_usize(viewport.0);
    h.write_usize(viewport.1);
    h.write_u8(menu.active_tab as u8);
    h.write_usize(menu.selected_index);
    h.write_usize(menu.scroll_offset);
    h.write_bool(menu.is_dirty);
    h.write_u8(menu.draft_config.controls.glyph_style as u8);
    h.write_u8(menu.sub_screen as u8);
    match menu.sub_screen {
        OptionsSubScreen::BrightnessCalibration => {
            h.write_u8(menu.draft_config.game.brightness_level);
            if include_arrow_pulse {
                h.write_u32(menu.anim_frame % 40);
            }
        }
        OptionsSubScreen::ControllerConfig => {
            h.write_usize(menu.config_row);
            h.write_usize(menu.config_preset_col);
            h.write_u8(menu.draft_config.controls.ps2_bindings.preset as u8);
            for &mask in &menu.draft_config.controls.ps2_bindings.actions {
                h.write_u32(mask);
            }
        }
        OptionsSubScreen::HdrCalibrationWizard => {
            h.write_usize(menu.hdr_wizard_row);
            h.write_u8(menu.draft_config.game.brightness_level);
            h.write_bool(menu.draft_config.video.hdr_output);
            h.write_u32(menu.draft_config.video.hdr_peak_nits);
            h.write_u32(menu.draft_config.video.hdr_paper_white_nits);
            h.write_bool(menu.draft_config.video.oled_care_mode);
            return h.finish();
        }
        OptionsSubScreen::UnsavedChangesPrompt => {
            h.write_u8(menu.unsaved_choice as u8);
        }
        OptionsSubScreen::CreditsAttribution => {
            h.write_bool(menu.sh2ee_installed);
            h.write_bool(menu.sh2ee_credits_bik_present);
            return h.finish();
        }
        OptionsSubScreen::None => {
            if include_arrow_pulse {
                // `allow_l`/`allow_r` (`0x002196c0`/`0x00219bd0`) 40-frame lavender pulse cycle
                h.write_u32(menu.anim_frame % 40);
            }
            h.write_usize(
                menu.localized_messages
                    .as_ref()
                    .map_or(0, |m| std::sync::Arc::as_ptr(m) as usize),
            );
            h.write_bool(menu.audio_pack_status.sh2ee_lossless_present);
            h.write_bool(menu.audio_pack_status.ps2_original_present);
            let item_count = menu.item_count();
            h.write_usize(item_count);
            let max_visible_rows = if menu.active_tab == OptionsTab::Root {
                11usize
            } else {
                10usize
            };
            let visible_start = menu.scroll_offset.min(item_count.saturating_sub(1));
            let visible_end = (visible_start + max_visible_rows).min(item_count);
            for idx in visible_start..visible_end {
                if let Some((label, val)) = menu.item_display_cow(idx) {
                    h.write_str(label.as_ref());
                    h.write_str(val.as_ref());
                }
            }
            if matches!(menu.active_tab, OptionsTab::Root | OptionsTab::Audio) {
                h.write_u8(volume_gain_to_ps2_level(
                    menu.draft_config.audio.master_volume,
                ));
                h.write_u8(volume_gain_to_ps2_level(menu.draft_config.audio.bgm_volume));
                h.write_u8(volume_gain_to_ps2_level(menu.draft_config.audio.sfx_volume));
                h.write_u8(volume_gain_to_ps2_level(
                    menu.draft_config.audio.dialogue_volume,
                ));
            }
            if menu.active_tab == OptionsTab::Mods {
                h.write_usize(menu.mods.len());
                if let Some(m) = menu.mods.get(menu.selected_index) {
                    h.write_str(&m.version);
                    h.write_str(&m.author);
                    h.write_str(&m.description);
                }
            }
        }
    }
    h.finish()
}
