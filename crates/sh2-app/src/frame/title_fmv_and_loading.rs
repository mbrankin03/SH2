//! Title-screen attract/credits FMV playback and menu/loading-screen pre-warming helpers.

use crate::rooms;
use crate::rooms::fmv_player::{lookup_retail_fmv_meta, open_fmv_session, FmvPlaybackSource};
use crate::state::{ActiveMapSource, AppState};
use sh2_ui::menu::{CreditsMenuOption, CreditsSubView, LaunchTarget, TitlePhase};

use super::room_loader::load_test_room_into_state;

/// Drives Title Screen attract-movie (`open.bik`) and `CREDITS` chooser movie playback.
///
/// Returns `true` when an attract or credits FMV consumed the frame's 3D/video pass.
pub(super) fn tick_title_screen_fmv_if_active(
    state: &mut AppState,
    is_in_game: bool,
    dt_sec: f32,
    aspect: f32,
    grain_pct: u32,
) -> bool {
    let is_attract_fmv = !is_in_game
        && state.menu_ctrl.title_sm.attract_movie_requested
        && !state.menu_ctrl.title_sm.is_fading_out;
    let title_credits_play = if !is_in_game && state.menu_ctrl.title_sm.phase == TitlePhase::Credits
    {
        match state.menu_ctrl.title_sm.credits_sub_view {
            CreditsSubView::PlayingMovie { choice } => Some(choice),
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
        tick_attract_fmv(state, dt_sec, aspect, grain_pct);
        return true;
    }

    if let Some(choice) = title_credits_play {
        tick_credits_movie(state, choice, dt_sec, aspect, grain_pct);
        return true;
    }

    false
}

fn tick_attract_fmv(state: &mut AppState, dt_sec: f32, aspect: f32, grain_pct: u32) {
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
    let eof = rooms::fmv_player::tick_and_render_fmv_frame(state, dt_sec, aspect, grain_pct, false);
    if eof || state.fmv_session.is_none() {
        state.menu_ctrl.title_sm.attract_movie_requested = false;
        state.menu_ctrl.title_sm.attract_timer = sh2_ui::menu::TITLE_ATTRACT_TIMEOUT_SECS;
        state.menu_ctrl.title_sm.phase = TitlePhase::TitleLogo;
        state.menu_ctrl.title_sm.start_fade_in();
    }
}

fn tick_credits_movie(
    state: &mut AppState,
    choice: CreditsMenuOption,
    dt_sec: f32,
    aspect: f32,
    grain_pct: u32,
) {
    // Title Screen `CREDITS` chooser playback (`SH2-256`): play ONLY the exact credits
    // or ending FMV selected by the player, then fade cleanly back to the `CREDITS` modal.
    let (movie_id, track, source) = match choice {
        CreditsMenuOption::Sh2eeCredits4k => ("credits", None, FmvPlaybackSource::Upscaled4kMp4),
        CreditsMenuOption::Sh2eeCredits1080p => {
            ("credits", None, FmvPlaybackSource::Enhanced1080p60)
        }
        CreditsMenuOption::CreatureLabsCredits => ("credits", None, FmvPlaybackSource::VanillaPc),
        CreditsMenuOption::LeaveEnding4k => ("end", Some(3usize), FmvPlaybackSource::Upscaled4kMp4),
        CreditsMenuOption::LeaveEndingOriginal => {
            ("end", Some(3usize), FmvPlaybackSource::VanillaPc)
        }
        CreditsMenuOption::MariaEnding4k => ("end", Some(0usize), FmvPlaybackSource::Upscaled4kMp4),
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
    let eof = rooms::fmv_player::tick_and_render_fmv_frame(state, dt_sec, aspect, grain_pct, false);
    if eof || state.fmv_session.is_none() {
        rooms::fmv_player::stop_active_fmv_session(state);
        rooms::fmv_player::clear_ldr_output_black(state);
        state.menu_ctrl.title_sm.credits_movie_step = 0;
        state.menu_ctrl.title_sm.pending_credits_movie = None;
        state.menu_ctrl.title_sm.credits_sub_view = CreditsSubView::ChooserMenu;
        state.menu_ctrl.title_sm.start_fade_in_duration(0.5);
    }
}

/// Advances menu transitions, New Game pre-warming (`SH2-219`), and loading-screen room preload.
pub(super) fn tick_menu_and_loading_screen(state: &mut AppState, dt_sec: f32) {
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
                    [0.0; 3],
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
            if state.active_map_source == ActiveMapSource::None || state.active_test_room != room {
                load_test_room_into_state(state, room);
            }
        }
    }
}
