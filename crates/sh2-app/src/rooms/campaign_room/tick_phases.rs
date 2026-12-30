//! Phase-specific UI/credits overlay synchronization helpers extracted from `campaign_room/tick.rs`.

use crate::state::AppState;
use sh2_core::campaign::{CampaignPhase, OverlayMenuKind};

use super::should_clear_save_load_on_active_gameplay;

/// Synchronizes Game Over, Active Gameplay red cross, Overlay Menus, and Ending Credits overlays
/// for the current [`CampaignPhase`].
pub(super) fn sync_campaign_phase_ui(
    state: &mut AppState,
    dt_sec: f32,
    was_game_over: bool,
    was_save_menu_fade_out: bool,
) {
    match state.campaign_orchestrator.as_ref().map(|o| &o.phase) {
        Some(CampaignPhase::GameOver) => {
            if !was_game_over {
                state.ingame_menus.gameover = sh2_ui::GameOverScreen::new();
                // `sh2pc.exe` `FUN_00497ad0` (`0x00497ad0`, `0x3f4` + `0xeaef`):
                // silence active stage BGM and looping/spatial SEs when entering Game Over.
                state.bgm_manager.stop_all(state.audio_engine.as_mut());
                state.se_pool.reset();
                state.chainsaw_sfx.stop();
                state.standalone_stage_audio.reset();
                if let Some(ref mut eng) = state.audio_engine {
                    eng.stop_radio_tracks();
                }
                if let Some(ref mut bank) = state.audio_bank {
                    bank.stop_all_gameplay_se();
                }
            }
            state.ingame_menus.gameover.tick(dt_sec);
        }
        Some(CampaignPhase::ActiveGameplay) => {
            if should_clear_save_load_on_active_gameplay(was_save_menu_fade_out) {
                state.ingame_menus.save_load = None;
                state.ingame_menus.pending_save_thumbnail_capture = false;
                state.ingame_menus.cached_save_thumbnail = None;
            }
            state.ingame_menus.red_cross.tick(
                dt_sec,
                state.sim_core.scenario.health,
                state.sim_core.scenario.max_health,
            );
        }
        Some(CampaignPhase::SaveMenuFadeOut) => {
            // `frame/mod.rs` -> `state.ingame_menus.tick(real_dt)` already ticks `save_load`
            // once per frame with real `dt` (`SH2-335`).
        }
        Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Save)) => {
            if state.ingame_menus.save_load.is_none() {
                state.clear_held_gameplay_keys();
                state.ingame_menus.save_load = Some(crate::ingame_menus::build_save_load_screen(
                    state,
                    sh2_ui::SaveLoadMode::Save,
                ));
            }
        }
        Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Map)) => {
            if !state.ingame_menus.map_viewer.is_open {
                let program_map_id = state
                    .campaign_orchestrator
                    .as_ref()
                    .and_then(|o| o.active_program_map_id);
                if let Some(map_id) = program_map_id {
                    crate::ingame_menus::open_map_by_id(state, map_id, false);
                } else {
                    crate::ingame_menus::open_map_direct(state, false);
                }
            }
        }
        Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)) => {
            if !state.ingame_menus.inventory.is_open {
                crate::ingame_menus::open_inventory(state);
            }
        }
        Some(CampaignPhase::OverlayMenu(OverlayMenuKind::Memo)) => {
            if !state.ingame_menus.memo_reader.is_open {
                crate::ingame_menus::open_memo_reader(state, false);
            }
        }
        Some(CampaignPhase::EndingCredits {
            ending_stage,
            showing_results: false,
        }) => {
            let stage = *ending_stage;
            let seq = state.campaign_credits_seq.get_or_insert_with(|| {
                let ending = match stage {
                    48 => sh2_core::endings::GameEnding::Leave,
                    49 => sh2_core::endings::GameEnding::Maria,
                    50 => sh2_core::endings::GameEnding::InWater,
                    51 => sh2_core::endings::GameEnding::Rebirth,
                    52 => sh2_core::endings::GameEnding::Dog,
                    53 => sh2_core::endings::GameEnding::Ufo,
                    54 => sh2_core::endings::GameEnding::BornFromAWish,
                    _ => sh2_core::endings::GameEnding::Leave,
                };
                let sh2ee_installed = state.menu_ctrl.options_menu.sh2ee_installed;
                let sh2ee_enabled = state
                    .menu_ctrl
                    .options_menu
                    .original_config
                    .sh2ee_effectively_enabled(sh2ee_installed);
                let sh2ee_credits_active = sh2ee_enabled
                    && sh2_assets::AssetPathResolver::resolve()
                        .resolve_credits_bik(true)
                        .is_some_and(|(_, src)| {
                            src == sh2_assets::MovieResolutionSource::Sh2eeOverride
                        });
                sh2_ui::credits::EndingCreditsSequence::start_for_sh2ee(
                    ending,
                    sh2ee_credits_active,
                )
            });
            seq.tick(dt_sec, false);
            let prefer_sh2ee = state
                .menu_ctrl
                .options_menu
                .original_config
                .sh2ee_effectively_enabled(state.menu_ctrl.options_menu.sh2ee_installed);
            seq.prepare_ufo_slide_from_disk(&state.bgm_manager.game_root, prefer_sh2ee);
        }
        _ => {}
    }
}
