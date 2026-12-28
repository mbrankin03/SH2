//! Runtime wiring for `--dev` speed-playtest assists (`SH2-380`):
//! - Safe time-scaled frame delta resolution (strictly 1.0x when `!dev_enabled`)
//! - God Mode and 1-Hit Kill synchronization into `sh2-core`
//! - Active `DramaDemo` cutscene scrubbing (`cutscene_end` / `cutscene_seek <0..100>`)
//!   with voice stream & stage-effect resynchronization.

use std::time::Duration;

use sh2_debug::{
    compute_cutscene_end_frame, compute_cutscene_seek_frame, compute_director_voice_sync_with_seek,
    scale_frame_dt_secs, DevPlaytestAssists, DirectorVoiceSync,
};

use crate::assets::load_cutscene_voice_wav_for_source;
use crate::state::AppState;

/// Resolves the effective `(dt, dt_sec, time_scale)` for a single 3D gameplay/cutscene frame.
///
/// **Vanilla Baseline Guarantee:** When `!dev_enabled`, returns `(raw_dt, raw_dt.as_secs_f32(), 1.0)`
/// untouched regardless of any fields on `assists`.
#[must_use]
pub(crate) fn resolve_dev_frame_dt(
    raw_dt: Duration,
    dev_enabled: bool,
    assists: &DevPlaytestAssists,
) -> (Duration, f32, f32) {
    let time_scale = assists.effective_time_scale(dev_enabled);
    if !dev_enabled || time_scale <= 1.0 {
        return (raw_dt, raw_dt.as_secs_f32(), 1.0);
    }
    let scaled_sec = scale_frame_dt_secs(raw_dt.as_secs_f32(), time_scale);
    (Duration::from_secs_f32(scaled_sec), scaled_sec, time_scale)
}

/// Synchronizes `god_mode` and `one_hit_kill` flags into `sh2-core`'s combat & AI subsystems.
///
/// When `!dev_enabled`, forces both runtime flags to `false` so normal Vanilla PS2 gameplay is
/// guaranteed unaffected.
pub(crate) fn sync_dev_assists_to_combat(
    dev_enabled: bool,
    assists: &DevPlaytestAssists,
    combat_arena: &mut sh2_core::combat::CombatArena,
) {
    combat_arena.player.god_mode = assists.god_mode_active(dev_enabled);
    combat_arena.ai.dev_one_hit_kill = assists.one_hit_kill_active(dev_enabled);
}

/// Returns `true` when a `--dev` cutscene fast-forward (`> 1.0x`) has just transitioned back to
/// `1.0x` so the active cutscene voice stream must be seek-resynced to `scene_frame` before
/// `tick_with_voice_buffer_sync` compares against the hardware audio clock (`SH2-380`).
#[must_use]
pub(crate) const fn should_resync_cutscene_voice_after_fast_forward(
    was_fast_forwarding: bool,
    is_fast_forwarding: bool,
) -> bool {
    was_fast_forwarding && !is_fast_forwarding
}

/// Resynchronizes the active `DramaDemo` voice stream to the player's current `scene_frame`
/// (used when releasing fast-forward so voiced cutscenes do not snap backwards to the 1.0x clock).
pub(crate) fn resync_active_cutscene_voice_to_scene_frame(state: &mut AppState) {
    let Some(voice_sync) = state.drama_demo_session.as_ref().map(|session| {
        compute_director_voice_sync_with_seek(
            session.player.info.stream_no,
            session.player.info.stream_start,
            session.player.info.stream_seek_frames,
            session.player.scene_frame,
        )
    }) else {
        return;
    };
    apply_cutscene_voice_sync(state, voice_sync);
}

/// Scrubs the currently active `DramaDemo` cutscene to `target_frame` (clamped to
/// `0.0..=max_scene_frame()`) and resyncs voice audio and stage-specific cutscene trackers.
///
/// Returns `Ok((landed_frame, max_frame))` on success or `Err(reason)` if no `DramaDemo` is active
/// or `--dev` is disabled.
pub(crate) fn scrub_active_cutscene_to_frame(
    state: &mut AppState,
    target_frame: f32,
) -> Result<(f32, f32), &'static str> {
    if !state.dev_console.enabled {
        return Err("Dev mode is disabled.");
    }
    let subs_enabled = state.menu_ctrl.options_menu.original_config.game.subtitles;
    let (landed_frame, max_frame, voice_sync) = {
        let Some(ref mut session) = state.drama_demo_session else {
            return Err("No active DramaDemo cutscene.");
        };
        let max_frame = session.player.max_scene_frame();
        let clamped = target_frame.clamp(0.0, max_frame);
        session.player.seek_to_frame(clamped, subs_enabled);
        session
            .closet_gunshot_tracker
            .sync_for_scrub(session.player.scene_frame);
        session.clock_push_se_fired = session.player.scene_frame > 30.0;
        let sync = compute_director_voice_sync_with_seek(
            session.player.info.stream_no,
            session.player.info.stream_start,
            session.player.info.stream_seek_frames,
            session.player.scene_frame,
        );
        (session.player.scene_frame, max_frame, sync)
    };

    apply_cutscene_voice_sync(state, voice_sync);
    Ok((landed_frame, max_frame))
}

/// Jumps an active `DramaDemo` cutscene to the final ~2 seconds so ending poses and post-cutscene
/// exit transitions can be verified immediately (`SH2-380`).
pub(crate) fn jump_active_cutscene_to_end(state: &mut AppState) {
    if !state.dev_console.enabled {
        return;
    }
    let Some(max_frame) = state
        .drama_demo_session
        .as_ref()
        .map(|s| s.player.max_scene_frame())
    else {
        state
            .dev_console
            .push_log("Cutscene End [End]: no active DramaDemo cutscene.");
        return;
    };
    let target = compute_cutscene_end_frame(max_frame);
    match scrub_active_cutscene_to_frame(state, target) {
        Ok((frame, max_f)) => {
            state.dev_console.push_log(format!(
                "Cutscene End [End]: jumped to frame {frame:.0}/{max_f:.0}"
            ));
        }
        Err(msg) => state.dev_console.push_log(format!("Cutscene End: {msg}")),
    }
}

/// Seeks an active `DramaDemo` cutscene to `pct` (`0.0..=100.0`) of its total duration (`SH2-380`).
pub(crate) fn seek_active_cutscene_percent(state: &mut AppState, pct: f32) {
    if !state.dev_console.enabled {
        return;
    }
    let Some(max_frame) = state
        .drama_demo_session
        .as_ref()
        .map(|s| s.player.max_scene_frame())
    else {
        state
            .dev_console
            .push_log("Cutscene Seek: no active DramaDemo cutscene.");
        return;
    };
    let clamped_pct = if pct.is_finite() {
        pct.clamp(0.0, 100.0)
    } else {
        0.0
    };
    let target = compute_cutscene_seek_frame(max_frame, clamped_pct);
    match scrub_active_cutscene_to_frame(state, target) {
        Ok((frame, max_f)) => {
            state.dev_console.push_log(format!(
                "Cutscene Seek: {clamped_pct:.1}% -> frame {frame:.0}/{max_f:.0}"
            ));
        }
        Err(msg) => state.dev_console.push_log(format!("Cutscene Seek: {msg}")),
    }
}

fn apply_cutscene_voice_sync(state: &mut AppState, voice_sync: DirectorVoiceSync) {
    match voice_sync {
        DirectorVoiceSync::NoVoiceStream => {}
        DirectorVoiceSync::StopBeforeStreamStart => {
            if let Some(ref mut eng) = state.audio_engine {
                eng.stop_voice(Duration::ZERO);
            }
            if let Some(ref mut session) = state.drama_demo_session {
                session.player.voice_started = false;
                session.player.pending_voice_trigger = false;
                session.player.pending_voice_stop = false;
            }
        }
        DirectorVoiceSync::SeekToSeconds(target_secs) => {
            let sought_live = state
                .audio_engine
                .as_mut()
                .is_some_and(|eng| eng.seek_voice(target_secs));
            if sought_live {
                if let Some(ref mut eng) = state.audio_engine {
                    eng.resume_voice();
                }
            } else {
                let start_info = state.drama_demo_session.as_mut().and_then(|session| {
                    let afs_idx = session.player.info.voice_afs_index()?;
                    Some((
                        session.player.info.demo_no,
                        afs_idx,
                        session.preloaded_voice_wav.take(),
                    ))
                });
                if let Some((_demo_no, afs_idx, preloaded)) = start_info {
                    let wav_opt = preloaded.or_else(|| {
                        load_cutscene_voice_wav_for_source(
                            afs_idx,
                            state.bgm_manager.audio_pack_source,
                        )
                    });
                    if let Some(wav) = wav_opt {
                        if let Some(ref mut eng) = state.audio_engine {
                            let _ = eng.play_cutscene_voice_at(&wav, target_secs);
                        }
                    }
                }
            }
            if let Some(ref mut session) = state.drama_demo_session {
                session.player.voice_started = true;
                session.player.pending_voice_trigger = false;
                session.player.pending_voice_stop = false;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assists_are_completely_inert_when_dev_disabled() {
        let assists = DevPlaytestAssists {
            skeleton_key: true,
            sim_speed_multiplier: 4.0,
            fast_forward_held: true,
            god_mode: true,
            one_hit_kill: true,
        };
        let raw_dt = Duration::from_secs_f32(1.0 / 60.0);
        let (dt, dt_sec, scale) = resolve_dev_frame_dt(raw_dt, false, &assists);
        assert_eq!(dt, raw_dt);
        assert!((dt_sec - 1.0 / 60.0).abs() < 1e-6);
        assert_eq!(scale, 1.0);

        let mut arena = sh2_core::combat::CombatArena::new();
        sync_dev_assists_to_combat(false, &assists, &mut arena);
        assert!(!arena.player.god_mode);
        assert!(!arena.ai.dev_one_hit_kill);
    }

    #[test]
    fn assists_activate_cleanly_when_dev_enabled() {
        let assists = DevPlaytestAssists {
            skeleton_key: true,
            sim_speed_multiplier: 3.0,
            fast_forward_held: false,
            god_mode: true,
            one_hit_kill: true,
        };
        let raw_dt = Duration::from_secs_f32(1.0 / 60.0);
        let (_dt, dt_sec, scale) = resolve_dev_frame_dt(raw_dt, true, &assists);
        assert_eq!(scale, 3.0);
        assert!((dt_sec - 3.0 / 60.0).abs() < 1e-5);

        let mut arena = sh2_core::combat::CombatArena::new();
        sync_dev_assists_to_combat(true, &assists, &mut arena);
        assert!(arena.player.god_mode);
        assert!(arena.ai.dev_one_hit_kill);
    }

    #[test]
    fn fast_forward_clamps_scaled_dt_and_overrides_sim_speed() {
        let assists = DevPlaytestAssists {
            sim_speed_multiplier: 2.0,
            fast_forward_held: true,
            ..Default::default()
        };
        let (_dt, dt_sec, scale) =
            resolve_dev_frame_dt(Duration::from_secs_f32(0.1), true, &assists);
        assert_eq!(scale, sh2_debug::DEV_FAST_FORWARD_MULTIPLIER);
        assert_eq!(dt_sec, sh2_debug::DEV_MAX_SCALED_FRAME_DT_SECS);
    }

    #[test]
    fn cutscene_voice_resync_triggers_only_on_fast_forward_release() {
        assert!(!should_resync_cutscene_voice_after_fast_forward(
            false, false
        ));
        assert!(!should_resync_cutscene_voice_after_fast_forward(
            false, true
        ));
        assert!(!should_resync_cutscene_voice_after_fast_forward(true, true));
        assert!(should_resync_cutscene_voice_after_fast_forward(true, false));
    }
}
