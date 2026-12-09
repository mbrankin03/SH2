//! Frame rendering, room hot-swapping, and 2D menu/pause HUD presentation (`redraw_frame`).

pub(crate) mod capture;
mod present;
mod room_loader;
mod title_overlay;

use std::time::Instant;

use crate::menu_events::apply_pending_engine_config;
use crate::rooms;
use crate::rooms::fmv_player::{lookup_retail_fmv_meta, open_fmv_session};
use crate::state::AppState;
use sh2_ui::menu::{LaunchTarget, TestRoomKind, TitlePhase};

use present::present_to_surface;
use room_loader::{load_test_room_into_state, sync_active_room_and_viewers};

/// Computes whether background music, Pocket Radio static, and spatial/looping SFX should be
/// hard-paused for the current frame (`SH2-261`).
///
/// # Retail Ground Truth (`SLUS_202.28` & `sh2pc.exe`)
/// - `SLUS_202.28` `sd_call` (`0x00190cc0`, `sd_call.c:38-95`) and `sh2pc.exe` `FUN_00515110`
///   (`0x00515110`, `sh2pc_00510000.c:3805-3923`) have no IOP/ADX BGM pause command (only
///   `_BinkPause@8` at `0x0056fc7c` for FMVs).
/// - `SLUS_202.28` `SeBgmManager` (`0x00194300`, `sound/sh_sound.c:1406, 1485-1514`) and
///   `sh2pc.exe` `FUN_00516430` (`0x00516430`, `sh2pc_00510000.c:4756-4762, 4854-4910`) keep BGM
///   playing during in-game subscreens (`game_mode` `5..=9`: Map, Inventory, Options, Memo, Save)
///   and ramp volume toward `0.5` at `±dt / 2.0`.
///
/// Returns `true` when Bug Reporter (`F10`), Dev Console, or the in-game Pause Menu is open
/// (excluding standalone `FmvViewer` where `fmv_viewer.is_paused` owns playback unless Bug
/// Reporter or Dev Console is open), and `false` during normal gameplay or in-game subscreens
/// (`Inventory`, `Map`, `Memo`, `Options`, `Save`) so retail `0.5` ducking ramps cleanly.
#[inline]
pub(crate) fn compute_hard_audio_pause(
    bug_reporter_open: bool,
    dev_console_open: bool,
    is_in_game: bool,
    pause_menu_open: bool,
    is_fmv_viewer_room: bool,
) -> bool {
    if bug_reporter_open || dev_console_open {
        return true;
    }
    if is_fmv_viewer_room {
        return false;
    }
    is_in_game && pause_menu_open
}

/// Returns `true` when the frame should tick and render the active 3D gameplay/test room.
///
/// While on the Title Screen / Main Menu (`!is_in_game`), `present_to_surface` renders only
/// 2D title overlays (`title_overlay.rs`) and never reads the 3D offscreen target, so skipping
/// 3D simulation prevents stale background locomotion, footsteps, and wasted GPU passes (`SH2-277`).
#[inline]
pub(crate) const fn should_tick_3d_room(is_in_game: bool) -> bool {
    is_in_game
}

/// Advances a single frame of simulation, room switching, 3D/FMV rendering, and 2D swapchain presentation.
pub(crate) fn redraw_frame(state: &mut AppState) {
    let now = Instant::now();
    let dt = now.duration_since(state.last_frame);
    state.last_frame = now;
    state.frame_pacer.begin_frame(now);
    state.render_ctx.begin_frame_post_tracking();
    #[cfg(feature = "dev-tools")]
    state.frame_phase_telemetry.begin_frame(now);

    // 1. Check and apply committed options configuration, sync live font renderer, and poll loaders (`SH2-219`, `SH2-124`)
    apply_pending_engine_config(state);
    state.sync_ui_font_renderer();
    state.poll_async_loaders();

    // 1b. Poll active gamepad backend once per frame and route menu/UI/gameplay inputs (`SH2-279`)
    crate::gamepad_routing::poll_and_route_gamepad(state, dt.as_secs_f32());

    #[cfg(feature = "dev-tools")]
    let bug_reporter_open = state.bug_reporter.is_open;
    #[cfg(not(feature = "dev-tools"))]
    let bug_reporter_open = false;

    #[cfg(feature = "dev-tools")]
    let dev_console_open = state.dev_console.is_open;
    #[cfg(not(feature = "dev-tools"))]
    let dev_console_open = false;

    // 2. Advance menu transitions and loading screen fade state (paused while Bug Reporter is open)
    if !bug_reporter_open {
        tick_menu_and_loading_screen(state, dt.as_secs_f32());
    }

    // 3. Synchronize active test room, model viewer selection, FMV stream, and camera cursor grab
    sync_active_room_and_viewers(state);
    state.sync_cursor_grab_for_camera();

    // 4. Log menu HUD changes when menu revision updates
    if !state.menu_ctrl.in_game_active && state.last_menu_revision != state.menu_ctrl.revision {
        state.last_menu_revision = state.menu_ctrl.revision;
        let current_text = state.menu_ctrl.overlay_text().join(" | ");
        tracing::info!("[SH2 MENU HUD] {}", current_text);
        state.last_menu_state_log = current_text;
    }

    #[cfg(feature = "dev-tools")]
    {
        state.bug_reporter.tick_toast(dt.as_secs_f32());
        crate::photo_mode_hud::step_photo_mode_frame(state, dt.as_secs_f32());
        crate::bug_reporter_hud::maybe_refresh_crash_telemetry_cache(state);
    }

    #[cfg(feature = "dev-tools")]
    let photo_mode_pauses_gameplay = state.photo_mode.active
        && (!state.photo_mode.in_cutscene || state.photo_mode.director.cutscene_paused);
    #[cfg(not(feature = "dev-tools"))]
    let photo_mode_pauses_gameplay = false;

    let is_in_game = state.menu_ctrl.in_game_active;
    let is_viewer = is_in_game && state.active_test_room == TestRoomKind::ModelAndTextureViewer;
    let is_grapple_room =
        is_in_game && state.active_test_room == TestRoomKind::GrappleAnimationRoom;
    let is_loading_test = is_in_game && state.active_test_room == TestRoomKind::LoadingScreenTest;
    let is_paused = bug_reporter_open
        || dev_console_open
        || photo_mode_pauses_gameplay
        || (is_in_game && (state.menu_ctrl.pause_menu.is_open || state.ingame_menus.is_any_open()));

    let is_fmv_viewer_room = is_in_game
        && matches!(
            state.active_launch_target,
            LaunchTarget::TestRoom(TestRoomKind::FmvCutsceneViewer)
        );
    let hard_audio_pause = compute_hard_audio_pause(
        bug_reporter_open,
        dev_console_open,
        is_in_game,
        state.menu_ctrl.pause_menu.is_open,
        is_fmv_viewer_room,
    );
    if let Some(ref mut engine) = state.audio_engine {
        #[cfg(feature = "dev-tools")]
        let bgm_paused = if is_fmv_viewer_room {
            hard_audio_pause || state.fmv_viewer.is_paused
        } else {
            hard_audio_pause
        };
        #[cfg(not(feature = "dev-tools"))]
        let bgm_paused = if is_fmv_viewer_room {
            hard_audio_pause || state.fmv_playback.is_paused
        } else {
            hard_audio_pause
        };
        engine.set_bgm_paused(bgm_paused);
        engine.set_radio_paused(hard_audio_pause);
    }
    if let Some(ref mut bank) = state.audio_bank {
        bank.set_spatial_handles_paused(hard_audio_pause);
    }

    if !bug_reporter_open && is_in_game && state.ingame_menus.is_any_open() {
        if state.ingame_menus.options_from_inventory {
            state.menu_ctrl.options_menu.tick_frame();
        }
        let snapshot = crate::ingame_menus::build_player_snapshot(state);
        let (deferred_action, return_to_inventory) =
            state.ingame_menus.tick(dt.as_secs_f32(), &snapshot);
        if let Some(action) = deferred_action {
            crate::ingame_menus::apply_inventory_action(state, action);
        }
        if return_to_inventory {
            state.menu_ctrl.options_menu.discard_changes();
            crate::ingame_menus::ensure_item_atlas_loaded(state);
            state
                .ingame_menus
                .inventory
                .open(&state.sim_core.scenario.inventory_mgr);
        }
    }

    // 5. Advance simulation time and frame counter for animated post-processing
    let dt_sec = if is_paused { 0.0 } else { dt.as_secs_f32() };
    if !is_paused {
        state.frame_counter = state.frame_counter.wrapping_add(1);
        state.sim_time += dt_sec;
    }

    let grain_pct = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .grain_intensity;
    let grain_intensity = if is_viewer || is_grapple_room || is_loading_test {
        0.0
    } else {
        (grain_pct as f32) / 100.0
    };

    let aspect = state.surface_config.width as f32 / state.surface_config.height.max(1) as f32;

    let shadow_quality = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .shadow_quality;
    state.render_ctx.set_soft_shadow_blur_enabled(
        shadow_quality != sh2_core::config::ShadowQualityMode::NativePcss,
    );

    // 6. Dispatch 3D scene or video pass into a single unified per-frame CommandEncoder (`SH2-182`)
    #[cfg(feature = "dev-tools")]
    let t_dispatch_start = Instant::now();
    state.frame_encoder = Some(state.render_ctx.device.create_command_encoder(
        &wgpu::CommandEncoderDescriptor {
            label: Some("Unified Frame Command Encoder"),
        },
    ));
    let is_attract_fmv = !is_in_game
        && state.menu_ctrl.title_sm.attract_movie_requested
        && !state.menu_ctrl.title_sm.is_fading_out;
    let title_credits_play = if !is_in_game && state.menu_ctrl.title_sm.phase == TitlePhase::Credits
    {
        match state.menu_ctrl.title_sm.credits_sub_view {
            sh2_ui::menu::CreditsSubView::PlayingMovie { choice } => Some(choice),
            _ => None,
        }
    } else {
        None
    };
    // Tear down any finished `CREDITS` FMV session once the fade-out returned to `ChooserMenu`.
    if !is_in_game && !is_attract_fmv && title_credits_play.is_none() && state.fmv_session.is_some()
    {
        rooms::fmv_player::stop_active_fmv_session(state);
        rooms::fmv_player::clear_ldr_output_black(state);
    }
    if is_attract_fmv {
        if state.fmv_session.is_none() {
            if let Some(meta) = lookup_retail_fmv_meta("open") {
                state.fmv_playback.audio_track = None;
                state.fmv_playback.is_paused = false;
                let source = state.fmv_playback.video_source;
                let audio_pack = state.bgm_manager.audio_pack_source;
                state.fmv_session = open_fmv_session(
                    &state.render_ctx.device,
                    &state.render_ctx.queue,
                    &state.fmv_pipeline,
                    &mut state.audio_engine,
                    &mut state.fmv_playback,
                    meta,
                    source,
                    audio_pack,
                );
                #[cfg(feature = "dev-tools")]
                if let Some(ref s) = state.fmv_session {
                    if let Some(idx) = sh2_debug::FMV_CATALOG
                        .iter()
                        .position(|m| m.id.eq_ignore_ascii_case("open"))
                    {
                        state.fmv_viewer.selected_movie_index = idx;
                        state.loaded_fmv_movie_idx = idx;
                    }
                    state.fmv_viewer.is_paused = false;
                    state.fmv_viewer.configure_stream_meta(
                        s.header.width,
                        s.header.height,
                        s.header.frame_count,
                        s.header.fps(),
                    );
                }
            }
        }
        let eof =
            rooms::fmv_player::tick_and_render_fmv_frame(state, dt_sec, aspect, grain_pct, false);
        if eof || state.fmv_session.is_none() {
            state.menu_ctrl.title_sm.attract_movie_requested = false;
            state.menu_ctrl.title_sm.phase = TitlePhase::TitleLogo;
            state.menu_ctrl.title_sm.start_fade_in();
        }
    } else if let Some(choice) = title_credits_play {
        // Title Screen `CREDITS` chooser playback (`SH2-256`): play ONLY the exact credits
        // or ending FMV selected by the player, then fade cleanly back to the `CREDITS` modal.
        use crate::rooms::fmv_player::FmvPlaybackSource;
        use sh2_ui::menu::{CreditsMenuOption, CreditsSubView};
        let (movie_id, track, source) = match choice {
            CreditsMenuOption::Sh2eeCredits4k => {
                ("credits", None, FmvPlaybackSource::Upscaled4kMp4)
            }
            CreditsMenuOption::Sh2eeCredits1080p => {
                ("credits", None, FmvPlaybackSource::Enhanced1080p60)
            }
            CreditsMenuOption::CreatureLabsCredits => {
                ("credits", None, FmvPlaybackSource::VanillaPc)
            }
            CreditsMenuOption::LeaveEnding4k => {
                ("end", Some(3usize), FmvPlaybackSource::Upscaled4kMp4)
            }
            CreditsMenuOption::LeaveEndingOriginal => {
                ("end", Some(3usize), FmvPlaybackSource::VanillaPc)
            }
            CreditsMenuOption::MariaEnding4k => {
                ("end", Some(0usize), FmvPlaybackSource::Upscaled4kMp4)
            }
            CreditsMenuOption::MariaEndingOriginal => {
                ("end", Some(0usize), FmvPlaybackSource::VanillaPc)
            }
            CreditsMenuOption::InWaterEnding4k => {
                ("end", Some(2usize), FmvPlaybackSource::Upscaled4kMp4)
            }
            CreditsMenuOption::InWaterEndingOriginal => {
                ("end", Some(2usize), FmvPlaybackSource::VanillaPc)
            }
            CreditsMenuOption::RebirthEnding4k => {
                ("end", Some(1usize), FmvPlaybackSource::Upscaled4kMp4)
            }
            CreditsMenuOption::RebirthEndingOriginal => {
                ("end", Some(1usize), FmvPlaybackSource::VanillaPc)
            }
            CreditsMenuOption::DogEnding4k => ("end_dog", None, FmvPlaybackSource::Upscaled4kMp4),
            CreditsMenuOption::DogEndingOriginal => ("end_dog", None, FmvPlaybackSource::VanillaPc),
            CreditsMenuOption::BornFromAWishEnding4k => {
                ("end_wish", None, FmvPlaybackSource::Upscaled4kMp4)
            }
            CreditsMenuOption::BornFromAWishEndingOriginal => {
                ("end_wish", None, FmvPlaybackSource::VanillaPc)
            }
        };
        if state
            .fmv_session
            .as_ref()
            .is_some_and(|s| !s.meta.id.eq_ignore_ascii_case(movie_id))
        {
            rooms::fmv_player::stop_active_fmv_session(state);
        }
        if state.fmv_session.is_none() {
            if let Some(meta) = lookup_retail_fmv_meta(movie_id) {
                state.fmv_playback.audio_track = track;
                state.fmv_playback.is_paused = false;
                let audio_pack = state.bgm_manager.audio_pack_source;
                state.fmv_session = open_fmv_session(
                    &state.render_ctx.device,
                    &state.render_ctx.queue,
                    &state.fmv_pipeline,
                    &mut state.audio_engine,
                    &mut state.fmv_playback,
                    meta,
                    source,
                    audio_pack,
                );
            }
        }
        let eof =
            rooms::fmv_player::tick_and_render_fmv_frame(state, dt_sec, aspect, grain_pct, false);
        if eof || state.fmv_session.is_none() {
            rooms::fmv_player::stop_active_fmv_session(state);
            rooms::fmv_player::clear_ldr_output_black(state);
            state.menu_ctrl.title_sm.credits_movie_step = 0;
            state.menu_ctrl.title_sm.pending_credits_movie = None;
            state.menu_ctrl.title_sm.credits_sub_view = CreditsSubView::ChooserMenu;
            state.menu_ctrl.title_sm.start_fade_in_duration(0.5);
        }
    } else if should_tick_3d_room(is_in_game) {
        #[cfg(feature = "dev-tools")]
        let prev_player_pos = state.sim_core.scenario.player_position;
        let effective_dt = if bug_reporter_open || dev_console_open {
            std::time::Duration::ZERO
        } else {
            dt
        };
        rooms::dispatch_tick_and_render_3d(
            state,
            effective_dt,
            dt_sec,
            aspect,
            grain_pct,
            is_paused,
            is_in_game,
        );
        #[cfg(feature = "dev-tools")]
        if is_in_game && !is_paused {
            crate::dev_console_hud::apply_dev_cheats_tick(state, prev_player_pos, dt_sec);
        }
    }

    // 7. Update post-processing uniforms for rooms that did not already upload them pre-encode
    //    (`combat_arena` updates post uniforms right before `submit_scene_draw`, `SH2-225`).
    if is_in_game && !state.render_ctx.was_post_updated_this_frame() {
        rooms::combat_arena::render::update_post_process_uniforms(
            state,
            grain_intensity,
            is_viewer,
            is_grapple_room,
        );
    }

    // 8. Present to window surface swapchain
    #[cfg(feature = "dev-tools")]
    let (sim_ms, encode_3d_ms) = state
        .frame_phase_telemetry
        .elapsed_sim_and_encode_ms(t_dispatch_start, Instant::now());
    let present_timings = present_to_surface(state, is_in_game);
    #[cfg(feature = "dev-tools")]
    if let Some((hud_ui_ms, submit_present_ms)) = present_timings {
        state.frame_phase_telemetry.record_sample(
            sim_ms,
            encode_3d_ms,
            hud_ui_ms,
            submit_present_ms,
        );
    }
    #[cfg(not(feature = "dev-tools"))]
    let _ = present_timings;

    // 9. Enforce zero-jitter frame rate cap (30 / 60 / 120 / 144 / 240 FPS / Uncapped VRR)
    state.frame_pacer.wait_for_deadline();
    state.window.request_redraw();
}

/// Plays a single synchronized footstep SFX for a spawned loading-screen footprint (`SH2-75`).
#[cfg(feature = "dev-tools")]
pub(crate) fn trigger_loading_footstep_sfx(
    state: &mut AppState,
    material: sh2_core::SurfaceMaterial,
) {
    if let Some(ref mut engine) = state.audio_engine {
        if let Some(ref mut bank) = state.audio_bank {
            let _ = bank.play_footstep(engine, state.active_maria, material, false, 0.85);
        } else {
            let _ = sh2_audio::play_menu_sound(engine, None, sh2_audio::SoundCueKind::Footstep);
        }
    }
}

fn tick_menu_and_loading_screen(state: &mut AppState, dt_sec: f32) {
    // During New Game's 2.0s `titleFadeOutNewGame` fade-out (`SLUS_202.28` `0x001c2ec0`),
    // pre-warm the starting room (`er01.map` / BFW start) and opening FMV (`toilet.bik`) on
    // background threads so the handoff into the FMV at fade completion is instant (`SH2-219`).
    if !state.menu_ctrl.in_game_active
        && state.menu_ctrl.title_sm.phase == TitlePhase::TransitionToGame
        && state.menu_ctrl.title_sm.is_fading_out
    {
        if let LaunchTarget::Campaign {
            scenario,
            is_continue: false,
        } = state.menu_ctrl.title_sm.launch_target
        {
            if state.async_loader.prewarm_room.is_none() {
                let start_stage = match scenario {
                    sh2_core::ScenarioKind::LetterFromSilentHeaven => {
                        sh2_core::campaign::MAIN_SCENARIO_START_STAGE
                    }
                    sh2_core::ScenarioKind::BornFromAWish => {
                        sh2_core::campaign::WISH_SCENARIO_START_STAGE
                    }
                };
                let manifest =
                    sh2_core::campaign::resolve_stage_manifest(start_stage, None, false, false);
                let quality = state.target_texture_quality();
                let prefer_sh2ee = quality != sh2_core::config::WorldTextureQuality::OriginalPs2;
                let enable_sh2ee_world_fixes = state.configured_sh2ee_world_fixes();
                let supports_bc = state.render_ctx.supports_bc_compression();
                let room_id = manifest.room_id.clone();
                let gen = state.async_loader.next_generation();
                let pending = crate::async_loader::spawn_room_load(
                    gen,
                    manifest,
                    quality,
                    prefer_sh2ee,
                    enable_sh2ee_world_fixes,
                    supports_bc,
                    Vec::new(),
                    Vec::new(),
                );
                state.async_loader.prewarm_room = Some(crate::async_loader::PrewarmRoom {
                    stage_id: start_stage,
                    room_id,
                    quality,
                    enable_sh2ee_world_fixes,
                    pending,
                });
            }
            if scenario == sh2_core::ScenarioKind::LetterFromSilentHeaven
                && state.async_loader.prewarm_fmv.is_none()
            {
                if let Some(meta) = lookup_retail_fmv_meta("toilet") {
                    let source = state.fmv_playback.video_source;
                    let audio_pack = state.bgm_manager.audio_pack_source;
                    let default_track = state.fmv_playback.default_audio_track_for(meta.filename);
                    let gen = state.async_loader.next_generation();
                    let pending = crate::async_loader::spawn_fmv_open(
                        gen,
                        meta,
                        source,
                        audio_pack,
                        None,
                        default_track,
                    );
                    state.async_loader.prewarm_fmv = Some(crate::async_loader::PrewarmFmv {
                        movie_id: "toilet",
                        audio_track: None,
                        pending,
                    });
                }
            }
        }
    }

    let step = state
        .menu_ctrl
        .tick_with_loading(&mut state.loading_screen, dt_sec);

    // 1:1 Retail Parity (`SLUS_202.28` `now_loading.c` & `sh2pc.exe` `FUN_00406be0` /
    // `FUN_004c8bc0`): neither PS2 nor PC retail plays footstep SFX during loading screens.
    let _ = step.footstep_spawned;

    if step.needs_room_preload {
        preload_launch_target_for_loading_screen(state);
        if let Some(ref mut ls) = state.loading_screen {
            ls.mark_completed();
        }
    }
}

/// Preloads target room `.map`, `.cld`, `.cam`, and GPU bind groups while the loading screen is
/// visible (`SH2-75`), eliminating the post-loading-screen freeze.
fn preload_launch_target_for_loading_screen(state: &mut AppState) {
    match state.menu_ctrl.title_sm.launch_target {
        LaunchTarget::Campaign { is_continue, .. } => {
            let requested_target = state.menu_ctrl.title_sm.launch_target;
            if state.active_launch_target != requested_target
                || state.campaign_orchestrator.is_none()
            {
                state.active_launch_target = requested_target;
                rooms::campaign_room::CampaignRoomController::start_session(state, is_continue);
            }
        }
        LaunchTarget::TestRoom(room) => {
            if state.active_test_room != room {
                load_test_room_into_state(state, room);
            }
        }
    }
}

#[cfg(test)]
mod tests;
