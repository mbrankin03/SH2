//! In-engine 3D cutscene (`DramaDemoPlayer`) stepping, voice sync, and sequence chaining.

use std::time::Duration;

use crate::assets::{load_cutscene_voice_wav_for_source, open_drama_demo_session};
use crate::state::AppState;
use sh2_core::{
    drama_demo_catalog_position_for_stage, CutsceneCameraSnapshot, CutsceneSequenceStep,
};

/// Returns `true` when `step_cutscene_player` should mirror the active `.dds` player actor's
/// root transform into `sim_core.scenario.player_position` during playback.
///
/// In retail PS2 (`SLUS_202.28` `DramaDemoInit` `0x001b1130`, `DdsPlay` `0x001b1980`) and PC
/// (`sh2pc.exe` `DramaDemoMain` `0x004a2110`, Stage 7 `ev_prog[12]` `0x0059b130..0x0059b1ef`),
/// `.dds` cutscenes animate a separate demo character (`0x102`/`0x103`) while gameplay James
/// (`0x1fb7c80`) is hidden (`0x00538990(player, 1)`) and left at his pre-cutscene gameplay pose
/// unless the stage `ev_prog` explicitly calls `CharaSetPos` (`0x005396c0` -> `post_pos: Some`).
/// Campaign mode (`is_campaign == true`) therefore never overwrites `sim_core.scenario.player_position`
/// with `.dds` actor root coordinates (such as `kao.dds` `hhl_jms_pos` at elevated `Y = -557.7 mm`),
/// while standalone debug cutscene preview (`is_campaign == false`) still mirrors the demo actor.
#[must_use]
pub(crate) const fn should_mirror_demo_actor_to_sim_player(is_campaign: bool) -> bool {
    !is_campaign
}

pub(super) fn step_cutscene_player(
    state: &mut AppState,
    dt: Duration,
    is_paused: bool,
) -> Option<CutsceneCameraSnapshot> {
    let mut cutscene_camera_override = None;

    #[cfg(feature = "dev-tools")]
    let photo_director_paused =
        state.photo_mode.active && state.photo_mode.director.cutscene_paused;
    #[cfg(not(feature = "dev-tools"))]
    let photo_director_paused = false;

    if is_paused || photo_director_paused {
        if let Some(ref mut eng) = state.audio_engine {
            eng.pause_voice();
        }
        if let Some(ref session) = state.drama_demo_session {
            if session.player.locks_gameplay_input() {
                cutscene_camera_override = Some(session.player.camera);
            }
        }
        return cutscene_camera_override;
    }

    #[cfg(feature = "dev-tools")]
    apply_director_voice_resync_on_resume(state);
    #[cfg(not(feature = "dev-tools"))]
    if let Some(ref mut eng) = state.audio_engine {
        eng.resume_voice();
    }

    {
        let is_campaign = state.campaign_orchestrator.is_some();
        let subs_enabled = state.menu_ctrl.options_menu.original_config.game.subtitles;
        let enable_sh2ee_world_fixes = state.configured_sh2ee_world_fixes();
        #[cfg(feature = "dev-tools")]
        let (dev_fast_forward, resynced_voice_this_frame) = {
            let is_ff = state
                .dev_assists
                .effective_time_scale(state.dev_console.enabled)
                > 1.01;
            let mut resynced = false;
            if state.drama_demo_session.is_some() {
                if crate::dev_console_hud::assists::should_resync_cutscene_voice_after_fast_forward(
                    state.cutscene_ff_was_active,
                    is_ff,
                ) {
                    crate::dev_console_hud::assists::resync_active_cutscene_voice_to_scene_frame(
                        state,
                    );
                    resynced = true;
                }
                state.cutscene_ff_was_active = is_ff;
            } else {
                state.cutscene_ff_was_active = false;
            }
            (is_ff, resynced)
        };
        #[cfg(not(feature = "dev-tools"))]
        let (dev_fast_forward, resynced_voice_this_frame) = (false, false);
        let voice_pos_secs = if dev_fast_forward || resynced_voice_this_frame {
            None
        } else {
            state
                .audio_engine
                .as_ref()
                .and_then(|eng| eng.voice_playback_position_secs())
        };
        let mut voice_to_play: Option<(u16, usize, f64, Option<sh2_assets::WavEntry>)> = None;
        let mut stop_voice_now = false;
        let mut finished_handoff = None;
        let mut closet_gunshot_ray: Option<(glam::Vec3, glam::Vec3)> = None;
        let mut clock_push_se_to_play: Option<u32> = None;
        let mut play_closet_bonus_audio = false;
        let mut demo_is_active = false;

        if let Some(ref mut session) = state.drama_demo_session {
            demo_is_active = true;
            let mode = session.player.widescreen_mode;
            session.player.set_viewport_dimensions(
                state.surface_config.width as f32,
                state.surface_config.height as f32,
                mode,
            );
            session
                .player
                .tick_with_voice_sync(dt.as_secs_f32(), subs_enabled, voice_pos_secs);
            // Fire Stage 9 `ev_prog[1]` (`0x005990ca..0x005990fe`, table `0x008e0f60`) 8-shot
            // closet handgun muzzle flash (`FUN_00545bc0` -> `FUN_004f0200` + `FUN_0050a2f0`).
            if session
                .closet_gunshot_tracker
                .advance(session.player.info.demo_no, session.player.scene_frame)
                > 0
            {
                let fallback_pos = session
                    .player
                    .player_handoff_transform()
                    .map(|(p, _)| p + glam::Vec3::new(0.0, -1200.0, 0.0))
                    .unwrap_or(state.sim_core.scenario.player_position);
                closet_gunshot_ray = Some(
                    session
                        .cached_handgun_muzzle_ray
                        .unwrap_or((fallback_pos, glam::Vec3::Z)),
                );
            }
            // Stage 7 `ev_prog[6]` (`sh2pc.exe` `0x0059a6c4..0x0059a6f6`): during `DramaDemo #12`
            // (`clock_push.dds`), fire `SeCallPos(0x3e84, 1.0f, 0x8e3028, 0)` once `scene_frame > 30.0`
            // (`0x6388a8 = 30.0f`, `sddata.bin[32]`, `SH2-369`).
            if session.player.info.demo_no == 12
                && !session.clock_push_se_fired
                && session.player.scene_frame > 30.0
            {
                session.clock_push_se_fired = true;
                clock_push_se_to_play = Some(0x3e84);
            }
            // SH2:EE `PlayWavSound.cpp:334..339` (`ClosetRoomEnhanced` + `ClosetCutsceneBonusAudio`):
            // trigger `sankaku_toujyou_2.wav` once past frame `1900.0` in `demo_no == 14`, strictly
            // gated on `enable_sh2ee_world_fixes` (`SH2-474`).
            if enable_sh2ee_world_fixes
                && session.player.closet_door.bonus_audio_triggered
                && !session.closet_bonus_audio_played
            {
                session.closet_bonus_audio_played = true;
                play_closet_bonus_audio = true;
            }
            // Fire mid-cutscene stage hooks (e.g. `stg_ovservation.c` `0x005a0936..0x005a0955`:
            // sets `flag(517)` / `flag_620 |= 0x20` once `tenbou` passes frame `1400.0`, switching
            // `EvBgmControl` `0x005a1390` from Situation `4` to `14` Mute so `forest/bgm_114_b.aix`
            // Track 1 fades out instead of overlapping `voice.afs[118]` narration/music, `SH2-160`).
            sh2_core::campaign::cutscene_handoff::tick_demo_stage_hooks(
                u32::from(session.player.info.demo_no),
                Some(session.player.msg_frame.max(session.player.scene_frame)),
                &mut state.sim_core.scenario.flags,
            );
            if session.player.pending_voice_trigger {
                session.player.pending_voice_trigger = false;
                if let Some(afs_idx) = session.player.info.voice_afs_index() {
                    voice_to_play = Some((
                        session.player.info.demo_no,
                        afs_idx,
                        session.player.info.stream_seek_secs(),
                        session.preloaded_voice_wav.take(),
                    ));
                }
            }
            if session.player.pending_voice_stop {
                session.player.pending_voice_stop = false;
                stop_voice_now = true;
            }
            if should_mirror_demo_actor_to_sim_player(is_campaign) {
                if let Some((mut actor_pos, actor_yaw)) = session.player.player_handoff_transform()
                {
                    actor_pos.y = state
                        .sim_core
                        .collision
                        .sample_floor_height(actor_pos.x, actor_pos.z, actor_pos.y, 1500.0, 1500.0)
                        .unwrap_or(actor_pos.y);
                    state.sim_core.snap_player_transform(actor_pos, actor_yaw);
                }
            }
            if !session.player.locks_gameplay_input() {
                if is_campaign {
                    // In unified Campaign mode, `CampaignOrchestrator` owns the atomic
                    // post-cutscene handoff (`flag(36)`/`flag(37)`, exact `CharaSetPos`
                    // `post_pos`/`post_yaw`, NPC pose/clock reset, and clearing
                    // `drama_demo_session`). Hold the final cutscene frame & camera for this
                    // single terminal tick so there is zero 1-frame flash of pre-handoff
                    // gameplay state (`SH2-207`).
                    cutscene_camera_override = Some(session.player.camera);
                } else {
                    finished_handoff = session.player.player_handoff_transform();
                }
            } else {
                cutscene_camera_override = Some(session.player.camera);
            }
        }

        if demo_is_active {
            state.gun_fx_system.step(dt.as_secs_f32());
            state.jms_spot_man.propagate_gun_light();
            if let Some((muzzle_pos, muzzle_dir)) = closet_gunshot_ray {
                let flashlight_lit = state.sim_core.scenario.has_flashlight()
                    && state.sim_core.scenario.flashlight_on;
                state.gun_fx_system.spawn_gunshot(
                    muzzle_pos,
                    muzzle_dir,
                    sh2_core::effects::GunFxWeaponKind::Handgun,
                    false,
                    flashlight_lit,
                    &mut state.fx_rng,
                );
                state.jms_spot_man.trigger_gun_light();
            }
        }
        if let Some(se_id) = clock_push_se_to_play {
            // `sh2pc.exe` Stage 7 `ev_prog[6]` (`0x0059a6d7..0x0059a6e7`):
            // `SeCallPos(0x3e84, 1.0f, 0x8e3028, 0)` at exact world coordinates
            // `(-58722.55, 0.0, 23009.68)` mm (`SH2-369`).
            let se_listener = sh2_audio::SeListenerContext {
                camera_pos: state.sim_core.active_camera_eye(1.0),
                player_pos: state.sim_core.scenario.player_position,
                wvs_matrix: state.sim_core.active_ps2_wvs_matrix(1.0),
                room_id: state.bgm_manager.room_id as u16,
            };
            let mut pool_actions = Vec::new();
            state.se_pool.call_pos(
                1.0,
                se_id,
                Some(glam::Vec3::new(-58_722.55, 0.0, 23_009.68)),
                0,
                &se_listener,
                &mut pool_actions,
            );
            crate::audio_dispatch::dispatch_se_pool_actions(state, &pool_actions);
        }
        if play_closet_bonus_audio {
            if let (Some(ref mut eng), Some(ref bank)) =
                (&mut state.audio_engine, &state.audio_bank)
            {
                if let Some(ref wav) = bank.closet_bonus_audio {
                    if let Err(err) = eng.play_sfx_2d(wav, 1.0) {
                        tracing::warn!(
                            "[Cutscene Audio] Failed to play closet bonus audio (sankaku_toujyou_2.wav): {}",
                            err
                        );
                    }
                }
            }
        }
        if let Some((demo_no, afs_idx, seek_secs, preloaded)) = voice_to_play {
            let loaded_on_demand = preloaded.is_none();
            let wav_opt = preloaded.or_else(|| {
                load_cutscene_voice_wav_for_source(afs_idx, state.bgm_manager.audio_pack_source)
            });
            if let Some(wav) = wav_opt {
                if let Some(ref mut eng) = state.audio_engine {
                    match eng.play_cutscene_voice_at(&wav, seek_secs) {
                        Ok(()) => {
                            tracing::info!(
                                "[Cutscene Voice] Started DramaDemo #{} voice.afs[{}] ({} Hz, {} ch, {} bytes, seek={:.2}s, preloaded={})",
                                demo_no,
                                afs_idx,
                                wav.sample_rate,
                                wav.channels,
                                wav.data.len(),
                                seek_secs,
                                !loaded_on_demand,
                            );
                        }
                        Err(e) => {
                            tracing::warn!(
                                "[Cutscene Voice] Failed to play DramaDemo #{} voice.afs[{}]: {}",
                                demo_no,
                                afs_idx,
                                e
                            );
                        }
                    }
                }
                // `DramaDemoMain` (`SLUS_202.28` `0x001b0f00` line 108 / `sh2pc.exe` `0x004a2110`
                // line 1418): reset delta-frame timer (`shResetDF`) after synchronous stream load
                // so any disk-read latency never leaks into the next frame's `dt`.
                if loaded_on_demand {
                    state.last_frame = std::time::Instant::now();
                }
            }
        }
        if stop_voice_now {
            if let Some(ref mut eng) = state.audio_engine {
                eng.stop_voice(Duration::from_millis(50));
            }
        }
        if let Some((final_pos, final_yaw)) = finished_handoff {
            state
                .sim_core
                .handoff_player_after_cutscene(final_pos, final_yaw);
            // If this cutscene is part of a multi-segment `.dds` sequence chain (e.g. `papa_agl_a` -> `papa_agl`,
            // `piano_lau_b` -> `piano_lau_e`, `bp_edi_1` -> `bp_edi_2`), automatically chain into the next in-engine step!
            let next_catalog_idx = state.drama_demo_session.as_ref().and_then(|s| {
                let cur_no = s.player.info.demo_no;
                let chain = s.player.info.sequence_chain;
                let pos_in_chain = chain.iter().position(|step| {
                    matches!(step, CutsceneSequenceStep::InEngineDemo { demo_no } if *demo_no == cur_no)
                })?;
                if let Some(CutsceneSequenceStep::InEngineDemo { demo_no: next_no }) =
                    chain.get(pos_in_chain + 1)
                {
                    drama_demo_catalog_position_for_stage(
                        state.sim_core.scenario.current_stage,
                        *next_no,
                    )
                } else {
                    None
                }
            });
            if let Some(next_idx) = next_catalog_idx {
                state.selected_drama_demo_idx = next_idx;
                let enable_sh2ee_world_fixes = state.configured_sh2ee_world_fixes();
                let cfg = state.menu_ctrl.committed_config();
                let viewport_aspect = state.surface_config.width.max(1) as f32
                    / state.surface_config.height.max(1) as f32;
                state.drama_demo_session = open_drama_demo_session(
                    &state.render_ctx,
                    next_idx,
                    viewport_aspect,
                    cfg.video.cutscene_widescreen_mode,
                    cfg.video.cutscene_border_mode,
                    state.loaded_texture_quality,
                    enable_sh2ee_world_fixes,
                    state.bgm_manager.audio_pack_source,
                    cfg.game.language,
                );
                if let Some(ref s) = state.drama_demo_session {
                    cutscene_camera_override = Some(s.player.camera);
                }
            } else {
                state.drama_demo_session = None;
            }
        } else if !is_campaign
            && state
                .drama_demo_session
                .as_ref()
                .is_some_and(|s| !s.player.locks_gameplay_input())
        {
            state.drama_demo_session = None;
            state.sim_core.sync_cutscene_handoff(None);
        }
    }

    cutscene_camera_override
}

/// Resynchronizes the active `voice.afs` cutscene audio stream when resuming from a Director
/// Inspector timeline step or scrub (`SH2-89`).
#[cfg(feature = "dev-tools")]
fn apply_director_voice_resync_on_resume(state: &mut AppState) {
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
            session.closet_bonus_audio_played =
                session.player.scene_frame > sh2_core::CLOSET_BONUS_AUDIO_TRIGGER_FRAME;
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

#[cfg(test)]
mod tests {
    use super::should_mirror_demo_actor_to_sim_player;

    #[test]
    fn sh2_354_campaign_cutscenes_never_mirror_demo_actor_root_into_sim_player() {
        // Retail `SLUS_202.28` `DramaDemoInit` (`0x001b1130`) / `sh2pc.exe` Stage 7 `ev_prog[12]`
        // (`0x0059b130`): Campaign cutscenes leave gameplay James (`0x1fb7c80`) untouched unless
        // `CharaSetPos` (`post_pos: Some`) is explicitly invoked on exit.
        assert!(!should_mirror_demo_actor_to_sim_player(true));
        // Standalone Debug Cutscene Viewer (non-Campaign) still mirrors the demo actor pose.
        assert!(should_mirror_demo_actor_to_sim_player(false));
    }
}
