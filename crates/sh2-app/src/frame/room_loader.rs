//! Test room loading and live viewer asset synchronization.

#[cfg(feature = "dev-tools")]
use crate::assets::load_viewer_entry_asset;
use crate::assets::{
    find_cld_file_for_room, find_map_file_for_room_for_quality_with_fixes, open_drama_demo_session,
    room_cam_id_for_test_room,
};
use crate::rooms;
use crate::state::{ActiveMapSource, AppState};
use sh2_ui::menu::{LaunchTarget, TestRoomKind};

pub(super) fn sync_active_room_and_viewers(state: &mut AppState) {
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
        && (state.active_test_room != state.menu_ctrl.title_sm.selected_test_room
            || state.active_map_source == ActiveMapSource::None)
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
pub(super) fn load_test_room_into_state(state: &mut AppState, new_room: TestRoomKind) {
    tracing::info!("Switching test environment to: {:?}", new_room);
    #[cfg(feature = "dev-tools")]
    state.story_progression_room.cutaway_cache.clear();
    state.native_cutaway_surface = None;
    state.sh2ee_ty3_glb = None;
    state.sh2ee_mon_glb = None;
    state.sh2ee_dmr_glb = None;
    state.sh2ee_b_doo_glb = None;
    let active_tex_quality = state
        .menu_ctrl
        .options_menu
        .original_config
        .video
        .texture_quality;
    let enable_sh2ee_world_fixes = state.configured_sh2ee_world_fixes();
    let (new_map, new_pos, new_yaw, new_fog) = find_map_file_for_room_for_quality_with_fixes(
        new_room,
        active_tex_quality,
        enable_sh2ee_world_fixes,
    );
    let build_contact_bvh = crate::state::contact_bvh::is_indoor_test_room(new_room)
        && sh2_core::presentation::needs_static_contact_bvh(
            &state.menu_ctrl.options_menu.original_config.game,
        );
    state.static_contact_bvh =
        build_contact_bvh.then(|| sh2_core::presentation::StaticMapContactBvh::from_map(&new_map));
    state.companion_contact_bvhs.clear();
    state.active_map_visibility_filter = None;
    state.last_map_geo_vis_key = None;
    state.enemy_foot_ik_solvers.clear();
    state.enemy_pose_ik_scratch.clear();
    let active_assets = crate::assets::MapTierAssets::from_map_for_quality(
        &state.render_ctx,
        new_map,
        active_tex_quality,
    );
    state.gpu_map = active_assets.gpu_map;
    state.map_texture_bind_groups = active_assets.texture_bind_groups;
    state.companion_gpu_maps.clear();
    state.active_map_source = ActiveMapSource::TestRoom(new_room);
    state.enemy_assets.evict_all();
    state.apply_texture_quality(active_tex_quality);
    state.fog_uniforms = new_fog;
    state.render_ctx.update_fog(&state.fog_uniforms);
    state.sim_core.collision = find_cld_file_for_room(new_room);
    if let Some(room_id) = room_cam_id_for_test_room(new_room) {
        // Strict 1:1 retail PC/PS2 `.cam` rail resolution (`SH2-273`).
        state
            .sim_core
            .transition_to_room(room_id, new_pos, new_yaw, false);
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
        .original_config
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
        bank.stop_all_gameplay_se();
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
        let cfg = state.menu_ctrl.committed_config();
        let viewport_aspect =
            state.surface_config.width.max(1) as f32 / state.surface_config.height.max(1) as f32;
        state.drama_demo_session = open_drama_demo_session(
            &state.render_ctx,
            0,
            viewport_aspect,
            cfg.video.cutscene_widescreen_mode,
            cfg.video.cutscene_border_mode,
            active_tex_quality,
            enable_sh2ee_world_fixes,
            state.bgm_manager.audio_pack_source,
            cfg.game.language,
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
                rooms::loading_screen_room::LoadingScreenTestState::from_config(
                    &state.menu_ctrl.options_menu.original_config,
                );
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
