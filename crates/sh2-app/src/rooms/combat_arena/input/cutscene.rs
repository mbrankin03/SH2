//! `DramaDemo` cutscene input locking, skip routing, and test-room cutscene preview controls.

use std::time::Duration;
use winit::keyboard::KeyCode;

use crate::assets::open_drama_demo_session;
use crate::state::AppState;
use sh2_core::{drama_demo_catalog_get, drama_demo_catalog_len};

use super::debug_hotkeys::cycle_world_texture_quality;

/// Returns `true` while a `DramaDemo` cutscene locks gameplay input — including the async load
/// window where `CampaignPhase::DramaDemo` is active while `pending_cutscene.is_some()` and
/// `drama_demo_session` is still `None` (`SH2-340`).
#[must_use]
pub(crate) fn is_cutscene_input_locked(
    drama_demo_locks_input: bool,
    campaign_phase: Option<&sh2_core::campaign::CampaignPhase>,
) -> bool {
    drama_demo_locks_input
        || matches!(
            campaign_phase,
            Some(sh2_core::campaign::CampaignPhase::DramaDemo { .. })
        )
}

pub(super) fn handle_cutscene_locked_input(
    state: &mut AppState,
    key_code: KeyCode,
    pressed: bool,
    repeat: bool,
) {
    state.clear_held_gameplay_keys();
    let is_campaign = state.campaign_orchestrator.is_some();

    if pressed {
        match key_code {
            KeyCode::Escape | KeyCode::Backspace | KeyCode::Enter if !repeat => {
                if is_campaign {
                    // Route campaign cutscene skip through `CampaignOrchestrator` so
                    // `apply_post_demo_stage_flags_with_rng` and exact `sh2pc.exe`
                    // `CharaSetPos` (`post_pos`/`post_yaw`) execute atomically (`SH2-207`).
                    state.campaign_pending_input.cancel_pressed = true;
                    if let Some(ref mut eng) = state.audio_engine {
                        eng.stop_voice(Duration::from_millis(40));
                    }
                } else {
                    skip_active_drama_demo(state);
                }
            }
            KeyCode::KeyG if !repeat && !is_campaign => {
                skip_active_drama_demo(state);
            }
            KeyCode::Period | KeyCode::Comma if !repeat && !is_campaign => {
                step_selected_drama_demo(state, key_code == KeyCode::Period, true);
            }
            KeyCode::KeyT if !repeat => {
                cycle_world_texture_quality(state);
            }
            KeyCode::KeyV if !repeat && !is_campaign => {
                if let Some(ref mut session) = state.drama_demo_session {
                    let next_mode = session.player.widescreen_mode.next();
                    let aspect = session.player.viewport_aspect;
                    session.player.set_widescreen_config(aspect, next_mode);
                    tracing::info!(
                        "[Cutscene Widescreen] Switched CutsceneWidescreenMode -> {:?} ({})",
                        next_mode,
                        next_mode.label()
                    );
                }
            }
            KeyCode::ArrowRight | KeyCode::BracketRight if !is_campaign => {
                let subs = state.menu_ctrl.options_menu.original_config.game.subtitles;
                if let Some(ref mut session) = state.drama_demo_session {
                    let target = (session.player.scene_frame + 150.0)
                        .min(session.player.total_frames() as f32 - 1.0);
                    session.player.seek_to_frame(target, subs);
                }
            }
            KeyCode::ArrowLeft | KeyCode::BracketLeft if !is_campaign => {
                let subs = state.menu_ctrl.options_menu.original_config.game.subtitles;
                if let Some(ref mut session) = state.drama_demo_session {
                    let target = (session.player.scene_frame - 150.0).max(0.0);
                    session.player.seek_to_frame(target, subs);
                }
            }
            _ => {}
        }
    }
}

fn skip_active_drama_demo(state: &mut AppState) {
    if let Some(mut session) = state.drama_demo_session.take() {
        session.player.skip();
        if let Some((final_pos, final_yaw)) = session.player.player_handoff_transform() {
            state
                .sim_core
                .handoff_player_after_cutscene(final_pos, final_yaw);
        } else {
            state.sim_core.sync_cutscene_handoff(None);
        }
        if let Some(ref mut eng) = state.audio_engine {
            eng.stop_voice(Duration::from_millis(40));
        }
        tracing::info!(
            "[Cutscene Player] Skipped DramaDemo #{}: '{}' -> returned control to gameplay.",
            session.player.info.demo_no,
            session.player.info.title
        );
    }
}

pub(super) fn open_current_drama_demo(state: &mut AppState) {
    if let Some(ref mut eng) = state.audio_engine {
        eng.stop_voice(Duration::from_millis(30));
    }
    let cfg = state.menu_ctrl.committed_config();
    let q = cfg.video.texture_quality;
    let cutscene_widescreen = cfg.video.cutscene_widescreen_mode;
    let cutscene_border = cfg.video.cutscene_border_mode;
    let language = cfg.game.language;
    let viewport_aspect =
        state.surface_config.width.max(1) as f32 / state.surface_config.height.max(1) as f32;
    let enable_sh2ee_world_fixes = state.configured_sh2ee_world_fixes();
    state.drama_demo_session = open_drama_demo_session(
        &state.render_ctx,
        state.selected_drama_demo_idx,
        viewport_aspect,
        cutscene_widescreen,
        cutscene_border,
        q,
        enable_sh2ee_world_fixes,
        state.bgm_manager.audio_pack_source,
        language,
    );
}

pub(super) fn step_selected_drama_demo(state: &mut AppState, forward: bool, reopen_now: bool) {
    let len = drama_demo_catalog_len();
    state.selected_drama_demo_idx = if forward {
        (state.selected_drama_demo_idx + 1) % len
    } else if state.selected_drama_demo_idx == 0 {
        len - 1
    } else {
        state.selected_drama_demo_idx - 1
    };
    if reopen_now {
        open_current_drama_demo(state);
    } else if let Some(entry) = drama_demo_catalog_get(state.selected_drama_demo_idx) {
        tracing::info!(
            "[Cutscene Player] Selected DramaDemo [{}/{}]: {} (Press [G] to Play)",
            state.selected_drama_demo_idx + 1,
            len,
            entry.title
        );
    }
}
