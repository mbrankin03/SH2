//! Frame rendering, room hot-swapping, and 2D menu/pause HUD presentation (`redraw_frame`).

use std::time::Instant;

#[cfg(feature = "dev-tools")]
use crate::assets::load_viewer_entry_asset;
use crate::assets::{
    find_cld_file_for_room, find_map_file_for_room_for_quality, open_drama_demo_session,
    room_cam_id_for_test_room,
};
use crate::menu_events::apply_pending_engine_config;
use crate::rooms;
use crate::rooms::fmv_player::{lookup_retail_fmv_meta, open_fmv_session};
use crate::state::{ActiveMapSource, AppState};
use sh2_ui::menu::{LaunchTarget, TestRoomKind, TitlePhase};
use sh2_ui::pause::PauseSubPhase;

/// Advances a single frame of simulation, room switching, 3D/FMV rendering, and 2D swapchain presentation.
pub(crate) fn redraw_frame(state: &mut AppState) {
    let now = Instant::now();
    let dt = now.duration_since(state.last_frame);
    state.last_frame = now;
    state.frame_pacer.begin_frame(now);
    state.render_ctx.begin_frame_post_tracking();
    #[cfg(feature = "dev-tools")]
    state.frame_phase_telemetry.begin_frame(now);

    // 1. Check and apply committed options configuration, and poll non-blocking background loaders (`SH2-219`)
    apply_pending_engine_config(state);
    state.poll_async_loaders();

    #[cfg(feature = "dev-tools")]
    let bug_reporter_open = state.bug_reporter.is_open;
    #[cfg(not(feature = "dev-tools"))]
    let bug_reporter_open = false;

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
        crate::bug_reporter_hud::maybe_refresh_crash_telemetry_cache(state);
    }

    let is_in_game = state.menu_ctrl.in_game_active;
    let is_viewer = is_in_game && state.active_test_room == TestRoomKind::ModelAndTextureViewer;
    let is_grapple_room =
        is_in_game && state.active_test_room == TestRoomKind::GrappleAnimationRoom;
    let is_loading_test = is_in_game && state.active_test_room == TestRoomKind::LoadingScreenTest;
    let is_paused = bug_reporter_open
        || (is_in_game && (state.menu_ctrl.pause_menu.is_open || state.ingame_menus.is_any_open()));

    if !bug_reporter_open && is_in_game && state.ingame_menus.is_any_open() {
        let snapshot = crate::ingame_menus::build_player_snapshot(state);
        let (deferred_action, return_to_inventory) =
            state.ingame_menus.tick(dt.as_secs_f32(), &snapshot);
        if let Some(action) = deferred_action {
            crate::ingame_menus::apply_inventory_action(state, action);
        }
        if return_to_inventory {
            state.menu_ctrl.options_menu.discard_changes();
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
        .draft_config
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
        .draft_config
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
    } else {
        #[cfg(feature = "dev-tools")]
        let prev_player_pos = state.sim_core.scenario.player_position;
        let effective_dt = if bug_reporter_open {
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
    if !state.render_ctx.was_post_updated_this_frame() {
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
                let supports_bc = state.render_ctx.supports_bc_compression();
                let room_id = manifest.room_id.clone();
                let gen = state.async_loader.next_generation();
                let pending = crate::async_loader::spawn_room_load(
                    gen,
                    manifest,
                    quality,
                    prefer_sh2ee,
                    supports_bc,
                    Vec::new(),
                    Vec::new(),
                );
                state.async_loader.prewarm_room = Some(crate::async_loader::PrewarmRoom {
                    stage_id: start_stage,
                    room_id,
                    quality,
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

fn sync_active_room_and_viewers(state: &mut AppState) {
    if state.menu_ctrl.in_game_active {
        let requested_target = state.menu_ctrl.title_sm.launch_target;
        if let LaunchTarget::Campaign { is_continue, .. } = requested_target {
            if state.active_launch_target != requested_target
                || state.campaign_orchestrator.is_none()
            {
                state.active_launch_target = requested_target;
                rooms::campaign_room::CampaignRoomController::start_session(state, is_continue);
            }
            return;
        }
        state.active_launch_target = requested_target;
    }

    // If user transitioned into game from Test Rooms menu (e.g. instant cuts), switch level map if needed
    if state.menu_ctrl.in_game_active
        && state.active_test_room != state.menu_ctrl.title_sm.selected_test_room
    {
        let new_room = state.menu_ctrl.title_sm.selected_test_room;
        load_test_room_into_state(state, new_room);
    }

    // Texture quality reloads are triggered only on explicit Options Apply (`menu_events.rs`),
    // never eagerly while browsing `draft_config` (`SH2-219`, Bug #24).

    // Hot-swap model or animation clip in Model & Texture Viewer when selection changes
    #[cfg(feature = "dev-tools")]
    if state.menu_ctrl.in_game_active
        && state.active_test_room == TestRoomKind::ModelAndTextureViewer
        && (state.viewer_asset.is_none()
            || state.loaded_viewer_model_idx != state.model_viewer.selected_model_index
            || state.loaded_viewer_anm_idx != state.model_viewer.selected_anm_index)
    {
        let desired_viewer_quality = match state.model_viewer.texture_source {
            sh2_debug::TextureSourceMode::Ai4kNeuralPbr => {
                sh2_core::config::WorldTextureQuality::Ai4kNeuralPbr
            }
            sh2_debug::TextureSourceMode::Ai4kMaster => {
                sh2_core::config::WorldTextureQuality::Ai4kMaster
            }
            sh2_debug::TextureSourceMode::EnhancedHd => {
                sh2_core::config::WorldTextureQuality::Sh2eeHd
            }
            sh2_debug::TextureSourceMode::VanillaPs2 => {
                sh2_core::config::WorldTextureQuality::OriginalPs2
            }
        };
        let mut asset = load_viewer_entry_asset(
            &state.render_ctx,
            state.model_viewer.current_entry(),
            state.model_viewer.selected_anm_index,
            desired_viewer_quality,
        );
        if let Some(ref mut a) = asset {
            state.model_viewer.set_total_frames(a.anm.frames.len());
            let presets = sh2_renderer::discover_pose_presets(&a.model);
            if let Some(preset) = presets.get(state.model_viewer.selected_pose_preset_index) {
                a.gpu_mesh.apply_pose_preset(preset);
            }
        }
        state.viewer_asset = asset;
        state.loaded_viewer_model_idx = state.model_viewer.selected_model_index;
        state.loaded_viewer_anm_idx = state.model_viewer.selected_anm_index;
    }

    // Hot-swap or initialize FMV cutscene stream when entering FMV Cutscene Viewer or changing movie / HD preference
    #[cfg(feature = "dev-tools")]
    if state.menu_ctrl.in_game_active
        && state.active_test_room == TestRoomKind::FmvCutsceneViewer
        && (state.fmv_session.is_none()
            || state.loaded_fmv_movie_idx != state.fmv_viewer.selected_movie_index
            || state.loaded_fmv_source != state.fmv_viewer.video_source)
    {
        let entry = state.fmv_viewer.current_entry();
        let source_pref = state.fmv_viewer.video_source;
        let audio_pack = state.bgm_manager.audio_pack_source;
        state.fmv_session = rooms::fmv_room::open_viewer_fmv_session(
            &state.render_ctx.device,
            &state.render_ctx.queue,
            &state.fmv_pipeline,
            &mut state.audio_engine,
            &mut state.fmv_viewer,
            &mut state.fmv_playback,
            entry,
            source_pref,
            audio_pack,
        );
        state.loaded_fmv_movie_idx = state.fmv_viewer.selected_movie_index;
        state.loaded_fmv_source = state.fmv_viewer.video_source;
        state.fmv_viewer.is_paused = false;
        state.fmv_playback.is_paused = false;
    }
}

/// Loads a [`TestRoomKind`]'s `.map`, `.cld`, `.cam`, GPU bind groups, and room-specific state.
fn load_test_room_into_state(state: &mut AppState, new_room: TestRoomKind) {
    tracing::info!("Switching test environment to: {:?}", new_room);
    #[cfg(feature = "dev-tools")]
    state.story_progression_room.cutaway_cache.clear();
    state.native_cutaway_surface = None;
    state.sh2ee_ty3_glb = None;
    state.sh2ee_mon_glb = None;
    let active_tex_quality = state
        .menu_ctrl
        .options_menu
        .draft_config
        .video
        .texture_quality;
    let (new_map, new_pos, new_yaw, new_fog) =
        find_map_file_for_room_for_quality(new_room, active_tex_quality);
    let active_assets = crate::assets::MapTierAssets::from_map_for_quality(
        &state.render_ctx,
        new_map,
        active_tex_quality,
    );
    state.gpu_map = active_assets.gpu_map;
    state.map_texture_bind_groups = active_assets.texture_bind_groups;
    state.active_map_source = ActiveMapSource::TestRoom(new_room);
    state.enemy_assets.evict_all();
    state.apply_texture_quality(active_tex_quality);
    state.fog_uniforms = new_fog;
    state.render_ctx.update_fog(&state.fog_uniforms);
    state.sim_core.collision = find_cld_file_for_room(new_room);
    if let Some(room_id) = room_cam_id_for_test_room(new_room) {
        state
            .sim_core
            .transition_to_room(room_id, new_pos, new_yaw, true);
    } else {
        state.sim_core.camera.set_cam_file(None);
        state.sim_core.snap_player_transform(new_pos, new_yaw);
        state.sim_core.reset_cameras_to_player(new_pos, new_yaw);
    }
    let prev_room_key = format!("{:?}", state.active_test_room);
    let next_room_key = format!("{new_room:?}");
    let persistent_blood = state
        .menu_ctrl
        .options_menu
        .draft_config
        .game
        .enable_persistent_blood_decals;
    state
        .blood_system
        .on_room_change(&prev_room_key, &next_room_key, persistent_blood);
    state.active_test_room = new_room;
    #[cfg(feature = "dev-tools")]
    rooms::combat_arena::story_progression_3d::sync_checkpoint_with_room_entry(state, new_room);
    state.bgm_stage_override = None;
    state.bgm_manager.stop_all(state.audio_engine.as_mut());
    state.se_pool.reset();
    state.standalone_stage_audio.reset();
    crate::audio_dispatch::sync_se_pool_3d_bank(state);
    if let Some(ref mut bank) = state.audio_bank {
        bank.stop_all_looping_se();
        bank.stop_all_spatial_handles();
        bank.stop_active_cut_audio();
        bank.clear_non_core_voice_afs_cache();
    }
    state.drama_demo_session = None;
    if let Some(ref mut eng) = state.audio_engine {
        eng.stop_voice(std::time::Duration::from_millis(30));
    }
    state.selected_drama_demo_idx = match new_room {
        TestRoomKind::RestroomStart => 0,   // `first_toilet` (demo_no = 1)
        TestRoomKind::ObservationDeck => 1, // `tenbou` (demo_no = 2)
        _ => state.selected_drama_demo_idx,
    };
    #[cfg(feature = "dev-tools")]
    if new_room == TestRoomKind::RestroomStart
        && state.story_progression_room.checkpoint_3d_idx == 0
        && !state.story_progression_room.restroom_mirror_inspected
    {
        state.drama_demo_session = open_drama_demo_session(
            &state.render_ctx,
            0,
            false,
            active_tex_quality,
            state.bgm_manager.audio_pack_source,
        );
    }
    #[cfg(not(feature = "dev-tools"))]
    let _ = open_drama_demo_session;
    if new_room == TestRoomKind::CombatArena {
        state.combat_arena = sh2_core::combat::CombatArena::new();
        state.combat_arena.player.weapon = sh2_core::combat::WeaponGrip::WoodenPlank;
        state.combat_arena.player.hyper_spray_color = sh2_core::combat::HyperSprayColor::Green;
        crate::rooms::combat_arena::populate_combat_arena_inventory(
            &mut state.sim_core.scenario.inventory_mgr,
        );
        state.sim_core.scenario.sync_legacy_views();
        state
            .ingame_menus
            .inventory
            .refresh_owned_items(&state.sim_core.scenario.inventory_mgr);
    }
    #[cfg(feature = "dev-tools")]
    {
        if new_room == TestRoomKind::GrappleAnimationRoom {
            state.grapple_viewer.reset_for_current_entry();
        }
        if new_room == TestRoomKind::AudioDebugRoom {
            state.audio_debug = rooms::audio_room::AudioDebugState::default();
        }
        if new_room == TestRoomKind::SurfaceSfxTestRoom {
            state.surface_sfx_room = rooms::surface_sfx_room::SurfaceSfxRoomState::default();
        }
        if new_room == TestRoomKind::InventoryAndItemsRoom {
            state.inventory_room = rooms::inventory_room::InventoryDebugRoomState::default();
        }
        if new_room == TestRoomKind::PuzzleAndCutawayRoom {
            state.puzzle_cutaway_room =
                rooms::puzzle_cutaway_room::PuzzleCutawayRoomState::default();
        }
        if new_room == TestRoomKind::HorrorTriggersRoom {
            state.horror_triggers_room =
                rooms::horror_triggers_room::HorrorTriggersRoomState::default();
        }
        if new_room == TestRoomKind::StoryStagesAndEndingsRoom {
            state.story_progression_room =
                rooms::story_progression_room::StoryProgressionRoomState::default();
        }
        if new_room == TestRoomKind::LoadingScreenTest {
            state.loading_screen_test =
                rooms::loading_screen_room::LoadingScreenTestState::default();
        }
    }
    #[cfg(feature = "dev-tools")]
    if new_room == TestRoomKind::ModelAndTextureViewer && state.viewer_asset.is_none() {
        let desired_viewer_quality = match state.model_viewer.texture_source {
            sh2_debug::TextureSourceMode::Ai4kNeuralPbr => {
                sh2_core::config::WorldTextureQuality::Ai4kNeuralPbr
            }
            sh2_debug::TextureSourceMode::Ai4kMaster => {
                sh2_core::config::WorldTextureQuality::Ai4kMaster
            }
            sh2_debug::TextureSourceMode::EnhancedHd => {
                sh2_core::config::WorldTextureQuality::Sh2eeHd
            }
            sh2_debug::TextureSourceMode::VanillaPs2 => {
                sh2_core::config::WorldTextureQuality::OriginalPs2
            }
        };
        let mut asset = load_viewer_entry_asset(
            &state.render_ctx,
            state.model_viewer.current_entry(),
            state.model_viewer.selected_anm_index,
            desired_viewer_quality,
        );
        if let Some(ref mut a) = asset {
            state.model_viewer.set_total_frames(a.anm.frames.len());
            let presets = sh2_renderer::discover_pose_presets(&a.model);
            if let Some(preset) = presets.get(state.model_viewer.selected_pose_preset_index) {
                a.gpu_mesh.apply_pose_preset(preset);
            }
        }
        state.viewer_asset = asset;
        state.loaded_viewer_model_idx = state.model_viewer.selected_model_index;
        state.loaded_viewer_anm_idx = state.model_viewer.selected_anm_index;
    }
}

fn present_to_surface(state: &mut AppState, is_in_game: bool) -> Option<(f32, f32)> {
    #[cfg(feature = "dev-tools")]
    let t_acquire_start = Instant::now();
    let surface_texture = match state.surface.get_current_texture() {
        Ok(frame) => frame,
        Err(wgpu::SurfaceError::Outdated) => {
            state.frame_encoder = None;
            state
                .surface
                .configure(&state.render_ctx.device, &state.surface_config);
            return None;
        }
        Err(e) => {
            state.frame_encoder = None;
            tracing::error!("Surface error: {:?}", e);
            return None;
        }
    };
    #[cfg(feature = "dev-tools")]
    let (t_hud_start, acquire_ms) = {
        let t = Instant::now();
        (t, t.duration_since(t_acquire_start).as_secs_f32() * 1000.0)
    };

    let surface_view = surface_texture
        .texture
        .create_view(&wgpu::TextureViewDescriptor::default());
    let mut encoder = state.frame_encoder.take().unwrap_or_else(|| {
        state
            .render_ctx
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Surface Present Encoder"),
            })
    });

    if is_in_game {
        // 1:1 PS2 Status/Inventory (`look_hp` @ `0x001d9660`): pure black screen with the live
        // frozen 3D gameplay snapshot blitted strictly into the top-left `Status` box (omitted
        // during full-screen `ExamineOverlay` so nothing bleeds behind the examined item).
        if state.ingame_menus.inventory.is_open && !state.menu_ctrl.pause_menu.is_open {
            if state.ingame_menus.inventory.is_fullscreen_examine() {
                let _clear = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Inventory Examine Clear Pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &surface_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
            } else {
                let sw = state.surface_config.width;
                let sh = state.surface_config.height;
                let vp =
                    sh2_ui::inventory::HealthEcgState::snapshot_viewport_rect(sw as f32, sh as f32);
                let hp = state.sim_core.scenario.health;
                let max_hp = state.sim_core.scenario.max_health;
                let sx = vp.2 / sh2_ui::inventory::health_ecg::STATUS_SNAPSHOT_W_512;
                let sy = vp.3 / sh2_ui::inventory::health_ecg::STATUS_SNAPSHOT_H_448;
                let strips: Vec<(u32, u32, u32, u32)> = state
                    .ingame_menus
                    .inventory
                    .health_ecg
                    .glitch_strips(hp, max_hp)
                    .into_iter()
                    .map(|s| {
                        (
                            (vp.0 + s.x_off_512 * sx).round().max(0.0) as u32,
                            (vp.1 + s.y_off_448 * sy).round().max(0.0) as u32,
                            (s.width_512 * sx).round().max(1.0) as u32,
                            (s.height_448 * sy).round().max(1.0) as u32,
                        )
                    })
                    .collect();
                state
                    .blitter
                    .render_ldr_with_bind_group_in_viewport_with_strips(
                        &mut encoder,
                        &state.blit_bind_group,
                        (&surface_view, (sw, sh)),
                        wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        vp,
                        &strips,
                    );
            }
        } else {
            state.blitter.render_ldr_with_bind_group(
                &mut encoder,
                &state.blit_bind_group,
                &surface_view,
            );
        }

        // Render room-specific 2D HUD overlay (suppressed while single-screen menus or pause are open)
        if !state.ingame_menus.is_any_open() && !state.menu_ctrl.pause_menu.is_open {
            rooms::dispatch_render_hud(state, &mut encoder, &surface_view);
            #[cfg(feature = "dev-tools")]
            crate::playtest_hud::render_playtest_overlay_if_enabled(
                state,
                &mut encoder,
                &surface_view,
            );
        }

        // If single-screen Status/Inventory, Paper Map, or Memo Reader is active, render it
        if state.ingame_menus.is_any_open() && !state.menu_ctrl.pause_menu.is_open {
            crate::ingame_menus::render_overlay(state, &mut encoder, &surface_view);
        }

        // If in-game pause menu is active, dim the full widescreen window edge-to-edge, then
        // render the crisp 1920x1440 4:3 Pause/Options UI centered on top with 1:1 square pixels.
        if state.menu_ctrl.pause_menu.is_open {
            state.draw_fullscreen_dim_scrim(&mut encoder, &surface_view, 96);
            let vp = state.ps2_ui_viewport();
            let rast_vp = (
                state.inventory_rasterizer.width,
                state.inventory_rasterizer.height,
            );
            let mut fp_hash = sh2_ui::UiFingerprintHasher::with_tag(0x5041_5553_455F_5752);
            let screen_fp = if state.menu_ctrl.pause_menu.sub_phase == PauseSubPhase::InOptionsMenu
            {
                sh2_ui::options_render_fingerprint(&state.menu_ctrl.options_menu, rast_vp)
            } else {
                sh2_ui::pause_render_fingerprint(&state.menu_ctrl.pause_menu, false, rast_vp)
            };
            fp_hash.write_u64(screen_fp);
            fp_hash.write_f32(vp.0);
            fp_hash.write_f32(vp.1);
            fp_hash.write_f32(vp.2);
            fp_hash.write_f32(vp.3);
            fp_hash.write_opt_cursor(state.last_cursor_pos);
            let fp = fp_hash.finish();

            let needs_redraw = state.inventory_overlay_fingerprint != Some(fp);
            if needs_redraw {
                state.inventory_rasterizer.clear();
                let font = sh2_ui::AtlasFont::shared(None);

                if state.menu_ctrl.pause_menu.sub_phase == PauseSubPhase::InOptionsMenu {
                    sh2_ui::draw_options_screen(
                        &state.menu_ctrl.options_menu,
                        font,
                        &mut state.inventory_rasterizer,
                    );
                } else {
                    sh2_ui::pause::draw_pause_screen_with_scrim(
                        &state.menu_ctrl.pause_menu,
                        font,
                        &mut state.inventory_rasterizer,
                        false,
                    );
                }

                if let Some((mx, my)) = state.last_cursor_pos {
                    let norm_x = (mx as f32 - vp.0) / vp.2.max(1.0);
                    let norm_y = (my as f32 - vp.1) / vp.3.max(1.0);
                    sh2_ui::menu::draw_pc_mouse_cursor(
                        &mut state.inventory_rasterizer,
                        norm_x,
                        norm_y,
                    );
                }
                state.inventory_overlay_fingerprint = Some(fp);
            }
            state.present_inventory_overlay_in_viewport(
                &mut encoder,
                &surface_view,
                vp,
                needs_redraw,
            );
        }
    } else if state.menu_ctrl.title_sm.attract_movie_requested
        && !state.menu_ctrl.title_sm.is_fading_out
        && state.fmv_session.is_some()
    {
        state.blitter.render_ldr_with_bind_group(
            &mut encoder,
            &state.blit_bind_group,
            &surface_view,
        );
    } else {
        render_title_menu_overlay(state, &mut encoder, &surface_view);
    }

    #[cfg(feature = "dev-tools")]
    crate::dev_console_hud::render_dev_console_if_open(state, &mut encoder, &surface_view);

    #[cfg(feature = "dev-tools")]
    let pending_bug_screenshot = if state.bug_reporter.pending_screenshot {
        let capture = if state
            .surface_config
            .usage
            .contains(wgpu::TextureUsages::COPY_SRC)
        {
            crate::bug_reporter_hud::capture::encode_texture_capture(
                &state.render_ctx.device,
                &mut encoder,
                &surface_texture.texture,
                surface_texture.texture.width(),
                surface_texture.texture.height(),
                surface_texture.texture.format(),
            )
        } else {
            None
        };
        if capture.is_none() {
            state.bug_reporter.pending_screenshot = false;
            state.bug_reporter.mark_dirty();
        }
        capture
    } else {
        None
    };

    #[cfg(feature = "dev-tools")]
    crate::bug_reporter_hud::render_bug_reporter_if_active(state, &mut encoder, &surface_view);

    #[cfg(feature = "dev-tools")]
    let (t_submit_start, hud_ui_ms) = {
        let t = Instant::now();
        (t, t.duration_since(t_hud_start).as_secs_f32() * 1000.0)
    };
    state
        .render_ctx
        .queue
        .submit(std::iter::once(encoder.finish()));

    #[cfg(feature = "dev-tools")]
    if let Some(pending) = pending_bug_screenshot {
        if let Some(frame) = crate::bug_reporter_hud::capture::finish_texture_capture(
            &state.render_ctx.device,
            pending,
        ) {
            let (w, h) = (frame.width, frame.height);
            state.bug_reporter_hud.captured_frame = Some(frame);
            state.bug_reporter.set_screenshot_ready(w, h);
        } else {
            state.bug_reporter.pending_screenshot = false;
            state.bug_reporter.mark_dirty();
        }
    }

    surface_texture.present();
    #[cfg(feature = "dev-tools")]
    {
        let submit_present_ms = acquire_ms + t_submit_start.elapsed().as_secs_f32() * 1000.0;
        Some((hud_ui_ms, submit_present_ms))
    }
    #[cfg(not(feature = "dev-tools"))]
    {
        Some((0.0, 0.0))
    }
}

fn render_title_menu_overlay(
    state: &mut AppState,
    encoder: &mut wgpu::CommandEncoder,
    surface_view: &wgpu::TextureView,
) {
    let fade_alpha = state.menu_ctrl.title_sm.fade_alpha;
    let phase = state.menu_ctrl.title_sm.phase;

    // Update menu blit tint buffer: full brightness (`[1.0, 1.0, 1.0, ls.fade_alpha]`) while
    // rendering `LoadingScreen` so it is never dimmed by `title_sm.fade_alpha` (`SH2-75`).
    let tint = if phase == TitlePhase::TransitionToGame {
        if let Some(ref ls) = state.loading_screen {
            [1.0, 1.0, 1.0, ls.fade_alpha]
        } else {
            [fade_alpha, fade_alpha, fade_alpha, fade_alpha]
        }
    } else {
        [fade_alpha, fade_alpha, fade_alpha, fade_alpha]
    };
    state
        .render_ctx
        .queue
        .write_buffer(&state.menu_uniform_buffer, 0, bytemuck::cast_slice(&tint));

    let enhanced_title = state
        .menu_ctrl
        .options_menu
        .draft_config
        .video
        .enable_enhanced_title_screen;
    let active_title_bg = if enhanced_title {
        state
            .splash_title_bg
            .as_ref()
            .or(state.splash_title_bg_original.as_ref())
    } else {
        state
            .splash_title_bg_original
            .as_ref()
            .or(state.splash_title_bg.as_ref())
    };
    let has_active_title_bg = active_title_bg.is_some();
    let is_new_game_fade_out = phase == TitlePhase::TransitionToGame
        && state.loading_screen.is_none()
        && matches!(
            state.menu_ctrl.title_sm.launch_target,
            sh2_ui::menu::LaunchTarget::Campaign {
                is_continue: false,
                ..
            }
        );
    let bg_to_draw = match phase {
        TitlePhase::SplashIntro => state
            .menu_ctrl
            .title_sm
            .boot_sequence
            .current_logo()
            .and_then(|logo| {
                let idx = match logo {
                    sh2_ui::menu::BootLogoKind::CesaWarning => 0,
                    sh2_ui::menu::BootLogoKind::SceWarning => 1,
                    sh2_ui::menu::BootLogoKind::KonamiLogo => 2,
                    sh2_ui::menu::BootLogoKind::SplashLogo => 3,
                };
                state.boot_logo_bgs[idx].as_ref()
            }),
        TitlePhase::OptionsMenu | TitlePhase::LoadMenu | TitlePhase::TestRoomsSelect => {
            None // Authentic PS2 draws over pure black backdrop
        }
        TitlePhase::TransitionToGame if !is_new_game_fade_out => None,
        _ => active_title_bg.or(state.splash_konami_bg.as_ref()),
    };

    let ui_vp = state.ps2_ui_viewport();
    let win_w = state.surface_config.width.max(1) as f32;
    let win_h = state.surface_config.height.max(1) as f32;
    // Aspect-preserving UV crop for `sh2e/pic/etc/start00.tex` (`2732×2048` = 4:3) so it fills
    // 4:3, 16:9, and 21:9 natively without horizontal stretching or black bars.
    const TEX_ASPECT: f32 = 2732.0 / 2048.0;
    let win_aspect = win_w / win_h;
    let (u0, v0, u1, v1) = if win_aspect >= TEX_ASPECT {
        let clamped_aspect = win_aspect.min(2.15);
        let v_span = (TEX_ASPECT / clamped_aspect).clamp(0.62, 1.0);
        let pad = (1.0 - v_span) * 0.5;
        (0.0f32, pad, 1.0f32, 1.0 - pad)
    } else {
        let u_span = (win_aspect / TEX_ASPECT).clamp(0.45, 1.0);
        let pad = (1.0 - u_span) * 0.5;
        (pad, 0.0f32, 1.0 - pad, 1.0f32)
    };
    let bg_uniforms = [fade_alpha, fade_alpha, fade_alpha, 1.0, u0, v0, u1, v1];
    state.render_ctx.queue.write_buffer(
        &state.title_bg_uniform_buffer,
        0,
        bytemuck::cast_slice(&bg_uniforms),
    );

    let bg_w = if win_aspect > 2.15 {
        win_h * 2.15
    } else {
        win_w
    };
    let bg_x = (win_w - bg_w) * 0.5;
    let bg_vp = (bg_x, 0.0, bg_w, win_h);

    if let Some(bg) = bg_to_draw {
        if phase == TitlePhase::SplashIntro {
            state.blitter.render_with_bind_group_in_viewport(
                encoder,
                bg,
                surface_view,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                ui_vp,
            );
        } else {
            state.blitter.render_with_bind_group_in_viewport(
                encoder,
                bg,
                surface_view,
                wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                bg_vp,
            );
        }
    } else {
        let _clear_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Menu Clear Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: surface_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
    }

    // Render dynamic 2D overlay at 1920x1440 (exact 4:3) into centered `ps2_ui_viewport()`
    // so Title, Difficulty, Options, Credits, ExitConfirm, and Loading stay 4K-sharp with zero stretch on any monitor.
    // During `SplashIntro`, only render the 2D fallback text if the `.tex` logo is unavailable on disk.
    if phase != TitlePhase::SplashIntro || bg_to_draw.is_none() {
        if phase == TitlePhase::ExitConfirm {
            state.draw_fullscreen_dim_scrim(encoder, surface_view, 165);
        }

        // Compute state fingerprint for static/low-frequency title phases so unchanged frames skip
        // clearing, rasterizing, and uploading the 11.06 MB 1920x1440 inventory texture (`SH2-177`).
        let rast_vp = (
            state.inventory_rasterizer.width,
            state.inventory_rasterizer.height,
        );
        let static_fp: Option<u64> = match phase {
            TitlePhase::OptionsMenu => {
                let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_454F_5054);
                h.write_u64(sh2_ui::options_render_fingerprint(
                    &state.menu_ctrl.options_menu,
                    rast_vp,
                ));
                h.write_f32(ui_vp.0);
                h.write_f32(ui_vp.1);
                h.write_f32(ui_vp.2);
                h.write_f32(ui_vp.3);
                h.write_opt_cursor(state.last_cursor_pos);
                Some(h.finish())
            }
            TitlePhase::TestRoomsSelect => {
                let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4554_524D);
                h.write_usize(rast_vp.0);
                h.write_usize(rast_vp.1);
                h.write_usize(state.menu_ctrl.title_sm.test_room_index);
                h.write_f32(ui_vp.0);
                h.write_f32(ui_vp.1);
                h.write_f32(ui_vp.2);
                h.write_f32(ui_vp.3);
                h.write_opt_cursor(state.last_cursor_pos);
                Some(h.finish())
            }
            TitlePhase::Credits => {
                let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4543_5244);
                h.write_usize(rast_vp.0);
                h.write_usize(rast_vp.1);
                h.write_f32(ui_vp.0);
                h.write_f32(ui_vp.1);
                h.write_f32(ui_vp.2);
                h.write_f32(ui_vp.3);
                h.write_opt_cursor(state.last_cursor_pos);
                Some(h.finish())
            }
            TitlePhase::ExitConfirm => {
                let mut h = sh2_ui::UiFingerprintHasher::with_tag(0x5449_544C_4545_5854);
                h.write_usize(rast_vp.0);
                h.write_usize(rast_vp.1);
                h.write_usize(state.menu_ctrl.title_sm.exit_confirm_index);
                h.write_f32(ui_vp.0);
                h.write_f32(ui_vp.1);
                h.write_f32(ui_vp.2);
                h.write_f32(ui_vp.3);
                h.write_opt_cursor(state.last_cursor_pos);
                Some(h.finish())
            }
            _ => None,
        };

        let needs_redraw = match static_fp {
            Some(fp) => state.inventory_overlay_fingerprint != Some(fp),
            None => true,
        };

        if needs_redraw {
            state.inventory_rasterizer.clear();
            let font = sh2_ui::AtlasFont::shared(None);

            match phase {
                TitlePhase::TitleLogo
                | TitlePhase::MainMenu
                | TitlePhase::Credits
                | TitlePhase::ExitConfirm => {
                    if has_active_title_bg
                        && enhanced_title
                        && matches!(phase, TitlePhase::TitleLogo | TitlePhase::MainMenu)
                    {
                        if let Some(ref atlas) = state.button_sprites {
                            sh2_ui::menu::draw_pulsing_title_logo_with_style(
                                &state.menu_ctrl.title_sm,
                                atlas,
                                &mut state.inventory_rasterizer,
                                (u0, v0, u1, v1),
                                bg_vp,
                                ui_vp,
                                true,
                            );
                        }
                    }
                    sh2_ui::draw_title_screen(
                        &state.menu_ctrl.title_sm,
                        state.button_sprites.as_ref(),
                        font,
                        &mut state.inventory_rasterizer,
                    );
                }
                TitlePhase::ScenarioSelect => {
                    if has_active_title_bg && enhanced_title {
                        if let Some(ref atlas) = state.button_sprites {
                            sh2_ui::menu::draw_pulsing_title_logo_with_style(
                                &state.menu_ctrl.title_sm,
                                atlas,
                                &mut state.inventory_rasterizer,
                                (u0, v0, u1, v1),
                                bg_vp,
                                ui_vp,
                                true,
                            );
                        }
                    }
                    sh2_ui::draw_scenario_selection(
                        &state.menu_ctrl.title_sm,
                        state.button_sprites.as_ref(),
                        font,
                        &mut state.inventory_rasterizer,
                    );
                }
                TitlePhase::ActionDifficultySelect | TitlePhase::RiddleDifficultySelect => {
                    if has_active_title_bg && enhanced_title {
                        if let Some(ref atlas) = state.button_sprites {
                            sh2_ui::menu::draw_pulsing_title_logo_with_style(
                                &state.menu_ctrl.title_sm,
                                atlas,
                                &mut state.inventory_rasterizer,
                                (u0, v0, u1, v1),
                                bg_vp,
                                ui_vp,
                                true,
                            );
                        }
                    }
                    sh2_ui::draw_difficulty_selection(
                        &state.menu_ctrl.title_sm,
                        state.button_sprites.as_ref(),
                        font,
                        &mut state.inventory_rasterizer,
                    );
                }
                TitlePhase::OptionsMenu => {
                    sh2_ui::draw_options_screen(
                        &state.menu_ctrl.options_menu,
                        font,
                        &mut state.inventory_rasterizer,
                    );
                }
                TitlePhase::LoadMenu => {
                    if state.ingame_menus.save_load.is_none() {
                        crate::ingame_menus::open_save_load(state, sh2_ui::SaveLoadMode::Load);
                    }
                    let bg = state
                        .ingame_menus
                        .cached_savebg_tex
                        .as_ref()
                        .map(|(w, h, rgba)| (rgba.as_slice(), *w, *h));
                    if let Some(ref mut sl) = state.ingame_menus.save_load {
                        sl.tick(1.0 / 60.0);
                        sh2_ui::draw_save_load_screen(
                            sl,
                            bg,
                            font,
                            &mut state.inventory_rasterizer,
                        );
                    }
                }
                TitlePhase::TestRoomsSelect => {
                    sh2_ui::draw_test_rooms_screen(
                        &state.menu_ctrl.title_sm,
                        font,
                        &mut state.inventory_rasterizer,
                    );
                }
                TitlePhase::TransitionToGame => {
                    let quality = state
                        .menu_ctrl
                        .options_menu
                        .original_config
                        .video
                        .texture_quality;
                    let use_hd_footmark = quality != sh2_core::WorldTextureQuality::OriginalPs2;
                    let use_4k_footmark = quality.uses_4k_albedo();
                    if let Some(ref mut ls) = state.loading_screen {
                        ls.use_hd_footmark = use_hd_footmark;
                        ls.use_4k_footmark = use_4k_footmark;
                        ls.render(font, &mut state.inventory_rasterizer);
                    } else if is_new_game_fade_out {
                        // Retail PS2 `titleFadeOutNewGame` (`SLUS_202.28` `0x001c2ec0`,
                        // `Event/title.c:943-960`): keep drawing `titleDrawTitle()` +
                        // `titleDrawSubMenu()` while `fade_alpha` ramps smoothly to 0.0 over 2.0s.
                        if has_active_title_bg && enhanced_title {
                            if let Some(ref atlas) = state.button_sprites {
                                sh2_ui::menu::draw_pulsing_title_logo_with_style(
                                    &state.menu_ctrl.title_sm,
                                    atlas,
                                    &mut state.inventory_rasterizer,
                                    (u0, v0, u1, v1),
                                    bg_vp,
                                    ui_vp,
                                    true,
                                );
                            }
                        }
                        sh2_ui::draw_difficulty_selection(
                            &state.menu_ctrl.title_sm,
                            state.button_sprites.as_ref(),
                            font,
                            &mut state.inventory_rasterizer,
                        );
                    } else {
                        let label = state.menu_ctrl.title_sm.selected_test_room.label();
                        let center_x = state.inventory_rasterizer.width / 2;
                        let center_y = (state.inventory_rasterizer.height * 7) / 10;
                        let font_sz = (state.inventory_rasterizer.height / 30).max(16);
                        font.draw_line_centered(
                            &mut state.inventory_rasterizer,
                            &format!("LOADING STAGE: {}...", label),
                            (center_x, center_y),
                            font_sz,
                            sh2_ui::Sh2TextColor::White,
                            true,
                        );
                    }
                }
                _ => {}
            }
            if let Some((mx, my)) = state.last_cursor_pos {
                let norm_x = (mx as f32 - ui_vp.0) / ui_vp.2.max(1.0);
                let norm_y = (my as f32 - ui_vp.1) / ui_vp.3.max(1.0);
                sh2_ui::menu::draw_pc_mouse_cursor(&mut state.inventory_rasterizer, norm_x, norm_y);
            }
            state.inventory_overlay_fingerprint = static_fp;
        }

        state.present_inventory_overlay_in_viewport(encoder, surface_view, ui_vp, needs_redraw);
        let fade = state.menu_ctrl.title_sm.fade_alpha.clamp(0.0, 1.0);
        if fade < 0.999 && (phase != TitlePhase::TransitionToGame || is_new_game_fade_out) {
            let scrim_alpha = ((1.0 - fade) * 255.0).round() as u8;
            if scrim_alpha > 0 {
                state.draw_fullscreen_dim_scrim(encoder, surface_view, scrim_alpha);
            }
        }
    }
}
