//! Director voice-resync and SH2-474 closet-audio / piston-retraction helpers extracted from `cutscene.rs`.

#[cfg(feature = "dev-tools")]
use std::time::Duration;

#[cfg(feature = "dev-tools")]
use crate::assets::load_cutscene_voice_wav_for_source;
#[cfg(feature = "dev-tools")]
use crate::state::AppState;
#[cfg(feature = "dev-tools")]
use sh2_core::CLOSET_BONUS_AUDIO_TRIGGER_FRAME;
#[cfg(any(test, feature = "dev-tools"))]
use sh2_core::CS_APT_RPT_CLOSET_DEMO_NO;

/// Action emitted by [`evaluate_closet_bonus_audio_action`] (`PlayWavSound.cpp:321..346`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ClosetBonusAudioAction {
    None,
    Start,
    Stop,
}

/// Evaluates whether `sankaku_toujyou_2.wav` should start, stop, or remain unchanged
/// (`PlayWavSound.cpp:321..346`: requires `ClosetRoomEnhanced`, `b_doo.glb` present on disk,
/// `demo_no == 14`, and `scene_frame > 1900.0`; stops immediately when any gate clears).
#[must_use]
pub(crate) const fn evaluate_closet_bonus_audio_action(
    enable_sh2ee_world_fixes: bool,
    has_b_doo_glb: bool,
    bonus_audio_triggered: bool,
    already_played: bool,
) -> ClosetBonusAudioAction {
    let should_play = enable_sh2ee_world_fixes && has_b_doo_glb && bonus_audio_triggered;
    if should_play && !already_played {
        ClosetBonusAudioAction::Start
    } else if !should_play && already_played {
        ClosetBonusAudioAction::Stop
    } else {
        ClosetBonusAudioAction::None
    }
}

/// Returns `true` when a Director timeline scrub should update `closet_bonus_audio_played`
/// (strictly gated to `CS_APT_RPT_CLOSET_DEMO_NO`).
#[cfg(any(test, feature = "dev-tools"))]
#[must_use]
pub(crate) const fn should_reset_closet_bonus_audio_on_scrub(demo_no: u16) -> bool {
    demo_no == CS_APT_RPT_CLOSET_DEMO_NO
}

/// Returns `true` when `piston_fix.doorway_piston_culled` latched on this tick and
/// `campaign_stage_models` should immediately resync Stage 35 bone `1` (`PistonRoom.cpp:50..56`)
/// with zero 1-frame lag before `evaluate_transforms` and `submit_scene_draw`.
#[must_use]
pub(crate) const fn should_sync_piston_retraction_now(
    was_culled: bool,
    now_culled: bool,
    enable_sh2ee_world_fixes: bool,
) -> bool {
    !was_culled && now_culled && enable_sh2ee_world_fixes
}

/// Resynchronizes the active `voice.afs` cutscene audio stream when resuming from a Director
/// Inspector timeline step or scrub (`SH2-89`, `SH2-474`).
#[cfg(feature = "dev-tools")]
pub(super) fn apply_director_voice_resync_on_resume(state: &mut AppState) {
    let pending_sync = state
        .drama_demo_session
        .as_ref()
        .and_then(|s| state.photo_mode.director.take_pending_voice_sync(&s.player));

    if pending_sync.is_some() {
        if let Some(ref mut session) = state.drama_demo_session {
            session
                .closet_gunshot_tracker
                .sync_for_scrub(session.player.scene_frame);
            session.clock_push_se_fired = session.player.scene_frame > 30.0;
            if should_reset_closet_bonus_audio_on_scrub(session.player.info.demo_no) {
                if session.player.scene_frame <= CLOSET_BONUS_AUDIO_TRIGGER_FRAME {
                    session.stop_closet_bonus_audio();
                } else {
                    session.closet_bonus_audio_played = true;
                }
            }
        }
    }
    match pending_sync {
        None | Some(sh2_debug::DirectorVoiceSync::NoVoiceStream) => {
            if let Some(ref mut eng) = state.audio_engine {
                eng.resume_voice();
            }
        }
        Some(sh2_debug::DirectorVoiceSync::StopBeforeStreamStart) => {
            if let Some(ref mut eng) = state.audio_engine {
                eng.stop_voice(Duration::ZERO);
            }
            if let Some(ref mut session) = state.drama_demo_session {
                session.player.voice_started = false;
                session.player.pending_voice_trigger = false;
                session.player.pending_voice_stop = false;
            }
        }
        Some(sh2_debug::DirectorVoiceSync::SeekToSeconds(target_secs)) => {
            let sought_live_handle = state
                .audio_engine
                .as_mut()
                .is_some_and(|eng| eng.seek_voice(target_secs));
            if sought_live_handle {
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
                if let Some((demo_no, afs_idx, preloaded)) = start_info {
                    let loaded_on_demand = preloaded.is_none();
                    let wav_opt = preloaded.or_else(|| {
                        load_cutscene_voice_wav_for_source(
                            afs_idx,
                            state.bgm_manager.audio_pack_source,
                        )
                    });
                    if let Some(wav) = wav_opt {
                        if let Some(ref mut eng) = state.audio_engine {
                            if let Err(e) = eng.play_cutscene_voice_at(&wav, target_secs) {
                                tracing::warn!(
                                    "[Cutscene Voice] Failed to seek-start DramaDemo #{} voice.afs[{}] at {:.2}s: {}",
                                    demo_no,
                                    afs_idx,
                                    target_secs,
                                    e
                                );
                            }
                        }
                        if loaded_on_demand {
                            state.last_frame = std::time::Instant::now();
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
