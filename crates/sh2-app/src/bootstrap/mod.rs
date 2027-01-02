//! Application initialization and asset bootstrap for `AppState` (`bootstrap_app_state`).

mod audio_and_viewers;
pub(crate) mod gpu_init;
mod scene_init;
mod ui_and_fx;
mod vfx_textures;
// Public driver package-manager, boot-guard, and Android FFI APIs consumed by bootstrap,
// unit tests, and upcoming Android Options UI integration (`SH2-299`).
#[allow(dead_code)]
pub(crate) mod vulkan_driver;

use std::time::Instant;
use winit::event_loop::ActiveEventLoop;

use crate::cli::CliArgs;
use crate::gamepad::GilrsGamepadPoller;
use crate::rooms;
use crate::state::{ActiveMapSource, AppState};
#[cfg(feature = "dev-tools")]
use sh2_debug::GrappleViewerState;
use sh2_renderer::{FmvVideoPipeline, RenderContext};
use sh2_ui::menu::TestRoomKind;

#[cfg(feature = "dev-tools")]
use audio_and_viewers::init_dev_viewers;
use audio_and_viewers::init_menu_and_audio;
use gpu_init::init_window_and_gpu;
use scene_init::init_initial_scene_and_fx;
use ui_and_fx::init_ui_overlay_resources;

/// Initializes the Vulkan window surface, `RenderContext`, audio engine, character skeletons,
/// bestiary models, and UI pipelines into a ready-to-run [`AppState`].
pub(crate) fn bootstrap_app_state(event_loop: &ActiveEventLoop, cli: &CliArgs) -> AppState {
    let boot_resolver = sh2_assets::AssetPathResolver::resolve();
    let boot_sh2ee = boot_resolver.detect_sh2ee_install();
    let boot_config_path = crate::save_paths::resolve_config_path(
        crate::save_paths::SavePlatform::current(),
        crate::save_paths::android_files_dir(),
    );
    #[cfg_attr(not(feature = "dev-tools"), allow(unused_mut))]
    let mut startup_config = sh2_core::config::AppConfig::load_for_install(
        &boot_config_path.to_string_lossy(),
        boot_sh2ee.is_installed(),
    );
    #[cfg(feature = "dev-tools")]
    let retail_mirror =
        crate::retail_mirror_hud::init_retail_mirror(cli.mirror_retail_port, &mut startup_config);
    let gpu = init_window_and_gpu(event_loop, &startup_config);
    let window = gpu.window;
    let surface = gpu.surface;
    let surface_config = gpu.surface_config;
    let device = gpu.device;
    let queue = gpu.queue;
    let mut render_ctx = gpu.render_ctx;
    let blitter = gpu.blitter;
    let ui_2d = gpu.ui_2d;
    let blit_bind_group = gpu.blit_bind_group;

    let initial_room = cli
        .initial_test_room
        .unwrap_or(TestRoomKind::ObservationDeck);
    let initial_tex_quality = startup_config.video.texture_quality;
    let initial_sh2ee_world_fixes = startup_config.game.enable_sh2ee_world_fixes;
    let scene = init_initial_scene_and_fx(
        &mut render_ctx,
        &boot_resolver,
        boot_sh2ee.is_installed(),
        &startup_config,
        initial_room,
    );
    let gpu_map = scene.gpu_map;
    let map_texture_bind_groups = scene.map_texture_bind_groups;
    let static_contact_bvh = scene.static_contact_bvh;
    let character = scene.character;
    let maria = scene.maria;
    let james_anm_cache = scene.james_anm_cache;
    let enemy_assets = scene.enemy_assets;
    let combat_arena = scene.combat_arena;
    let mut sim_core = scene.sim_core;
    let fog_uniforms = scene.fog_uniforms;
    let tex_loader = scene.tex_loader;

    let resolver = sh2_assets::AssetPathResolver::resolve();
    let ui_res = init_ui_overlay_resources(
        &device,
        &queue,
        &render_ctx,
        &blitter,
        &tex_loader,
        &startup_config,
        &resolver,
        (surface_config.width, surface_config.height),
    );

    let audio_menu = init_menu_and_audio(&resolver, &mut sim_core, cli);
    let mut menu_ctrl = audio_menu.menu_ctrl;
    #[cfg(feature = "dev-tools")]
    crate::retail_mirror_hud::sync_retail_mirror_boot_config(
        retail_mirror.as_ref(),
        &mut menu_ctrl,
        &startup_config,
    );
    let init_aspect = surface_config.width.max(1) as f32 / surface_config.height.max(1) as f32;
    sim_core.set_viewport_aspect(
        init_aspect,
        &menu_ctrl.options_menu.original_config.controls,
    );
    let audio_bank = audio_menu.audio_bank;
    #[allow(unused_mut)]
    let mut audio_engine = audio_menu.audio_engine;
    let bgm_manager = audio_menu.bgm_manager;
    let target_audio_device = audio_menu.target_audio_device;
    #[allow(unused_variables)]
    let initial_audio_pack = audio_menu.initial_audio_pack;

    menu_ctrl
        .options_menu
        .set_display_monitors(gpu_init::enumerate_display_monitors_from_iter(
            event_loop.available_monitors(),
        ));
    let fmv_pipeline = FmvVideoPipeline::new_with_cache(
        &device,
        RenderContext::OUTPUT_FORMAT,
        render_ctx.pipeline_cache(),
    );
    render_ctx.flush_pipeline_cache_async();
    let frame_pacer =
        crate::frame::build_frame_pacer(&menu_ctrl.options_menu.original_config.video, &window);
    let initial_collision_wireframe = menu_ctrl
        .options_menu
        .original_config
        .debug
        .show_collision_wireframe;
    let resolved_fmv_source = rooms::fmv_player::FmvPlaybackSource::from_config(
        menu_ctrl.options_menu.original_config.video.fmv_source,
        resolver.has_4k_vsr_fmv_pack(),
    );
    #[allow(unused_mut)]
    let mut fmv_playback = rooms::fmv_player::FmvPlaybackState::default();
    fmv_playback.sync_from_config(&menu_ctrl.options_menu.original_config, resolved_fmv_source);

    #[cfg(feature = "dev-tools")]
    let viewers = init_dev_viewers(
        cli,
        initial_room,
        initial_tex_quality,
        resolved_fmv_source,
        initial_audio_pack,
        &device,
        &queue,
        &render_ctx,
        &fmv_pipeline,
        &mut audio_engine,
        &mut fmv_playback,
    );
    #[cfg(not(feature = "dev-tools"))]
    let fmv_session = None;

    let configured_tex_quality = menu_ctrl.options_menu.original_config.video.texture_quality;
    let initial_ending_tracker_mode = menu_ctrl
        .options_menu
        .original_config
        .debug
        .ending_tracker_mode;
    #[cfg(feature = "dev-tools")]
    let initial_playtest_overlay = menu_ctrl
        .options_menu
        .original_config
        .debug
        .show_playtest_overlay;
    #[cfg(feature = "dev-tools")]
    let initial_dev_console = menu_ctrl
        .options_menu
        .original_config
        .debug
        .enable_dev_console
        || cli.enable_dev_console;
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let outdoor_tile_pool = sh2_renderer::GpuOutdoorTilePool::with_roots(
        resolver.data_dir.clone(),
        resolver.sh2e_dir.clone(),
        initial_tex_quality,
        render_ctx.supports_bc_compression(),
    )
    .with_sh2ee_world_fixes(initial_sh2ee_world_fixes);
    let mut state = AppState {
        window,
        surface: Some(surface),
        surface_config,
        render_ctx,
        blitter,
        ui_2d,
        blit_bind_group,
        splash_konami_bg: ui_res.splash_konami_bg,
        splash_title_bg: ui_res.splash_title_bg,
        splash_title_bg_original: ui_res.splash_title_bg_original,
        boot_logo_bgs: ui_res.boot_logo_bgs,
        menu_uniform_buffer: ui_res.menu_uniform_buffer,
        title_bg_uniform_buffer: ui_res.title_bg_uniform_buffer,
        dim_scrim_uniform_buffers: ui_res.dim_scrim_uniform_buffers,
        dim_scrim_bind_groups: ui_res.dim_scrim_bind_groups,
        dim_scrim_slot: 0,
        menu_text_texture: ui_res.menu_text_texture,
        menu_text_bind_group: ui_res.menu_text_bind_group,
        inventory_rasterizer: ui_res.inventory_rasterizer,
        inventory_texture: ui_res.inventory_texture,
        inventory_bind_group: ui_res.inventory_bind_group,
        inventory_overlay_fingerprint: None,
        menu_rasterizer: ui_res.menu_rasterizer,
        menu_overlay_fingerprint: None,
        button_sprites: ui_res.button_sprites,
        audio_bank,
        audio_engine,
        bgm_manager,
        se_pool: sh2_audio::SePoolManager::with_retail_change_list(),
        chainsaw_sfx: sh2_audio::ChainsawSoundController::new(),
        standalone_stage_audio: sh2_core::campaign::StageAudioCoordinator::new(),
        standalone_horror_triggers: sh2_core::events::horror_triggers::StageEventDispatcher::new(),
        standalone_stage_rng: sh2_core::events::Sh2Rng::new(0x2001_0924),
        bgm_stage_override: None,
        #[cfg(feature = "dev-tools")]
        audio_debug: rooms::audio_room::AudioDebugState::default(),
        #[cfg(feature = "dev-tools")]
        surface_sfx_room: rooms::surface_sfx_room::SurfaceSfxRoomState::default(),
        #[cfg(feature = "dev-tools")]
        inventory_room: rooms::inventory_room::InventoryDebugRoomState::default(),
        #[cfg(feature = "dev-tools")]
        puzzle_cutaway_room: rooms::puzzle_cutaway_room::PuzzleCutawayRoomState::default(),
        #[cfg(feature = "dev-tools")]
        horror_triggers_room: rooms::horror_triggers_room::HorrorTriggersRoomState::default(),
        #[cfg(feature = "dev-tools")]
        story_progression_room: {
            let mut spr = rooms::story_progression_room::StoryProgressionRoomState::default();
            spr.cutaway_cache
                .set_low_ram_profile(startup_config.video.handheld_low_ram_mode);
            spr
        },
        #[cfg(feature = "dev-tools")]
        loading_screen_test: rooms::loading_screen_room::LoadingScreenTestState::from_config(
            &menu_ctrl.options_menu.original_config,
        ),
        sim_core,
        gamepad: {
            let mut gp = GilrsGamepadPoller::new();
            gp.set_bindings(
                menu_ctrl
                    .options_menu
                    .original_config
                    .controls
                    .ps2_bindings
                    .clone(),
            );
            gp
        },
        pad_menu_repeat: crate::gamepad::menu_repeat::PadMenuRepeat::default(),
        frame_gamepad_snapshot: None,
        gpu_map,
        map_texture_bind_groups,
        companion_gpu_maps: Vec::new(),
        outdoor_tile_pool,
        active_map_source: ActiveMapSource::TestRoom(initial_room),
        static_contact_bvh,
        companion_contact_bvhs: Vec::new(),
        active_map_visibility_filter: None,
        enemy_foot_ik_solvers: std::collections::HashMap::new(),
        enemy_corpse_settle_cache: sh2_core::presentation::CorpseSettleCache::new(),
        enemy_hit_react_system: sh2_core::presentation::HitReactSystem::new(),
        enemy_ragdoll_system: sh2_core::presentation::RagdollSystem::new(),
        enemy_pose_ik_scratch: Vec::new(),
        loaded_texture_quality: initial_tex_quality,
        loaded_sh2ee_world_fixes: initial_sh2ee_world_fixes,
        async_loader: crate::async_loader::AsyncLoadCoordinator::default(),
        character,
        maria,
        companion_maria: None,
        campaign_boat_asset: None,
        campaign_boat_render: None,
        campaign_boat_parked_clock: 0.0,
        james_anm_cache,
        weapon_assets: std::collections::HashMap::new(),
        last_combat_anim_key: None,
        last_combat_anim_frame: 0.0,
        upper_body_animation: sh2_core::animation::CharacterAnimationController::default(),
        upper_body_split_active: false,
        upper_frame_scratch_a: sh2_assets::formats::anm::AnimationFrame { bones: Vec::new() },
        upper_frame_scratch_b: sh2_assets::formats::anm::AnimationFrame { bones: Vec::new() },
        active_maria: false,
        active_test_room: initial_room,
        active_launch_target: sh2_ui::menu::LaunchTarget::TestRoom(initial_room),
        campaign_orchestrator: None,
        campaign_loaded_room: None,
        seamless_door: Default::default(),
        campaign_pending_input: sh2_core::campaign::CampaignTickInput::default(),
        campaign_gamepad_stick_mask: 0,
        campaign_messages: Default::default(),
        campaign_ambient_voice: Default::default(),
        campaign_npcs: crate::rooms::campaign_room::npcs::CampaignNpcAssetCache::new(),
        campaign_stage_props: crate::rooms::campaign_room::props::CampaignStagePropCache::new(),
        campaign_stage_models:
            crate::rooms::campaign_room::stage_models::CampaignStageModelCache::new(),
        campaign_room_fake_spot: None,
        campaign_pickups: crate::rooms::campaign_room::pickups::CampaignPickupCache::new(),
        fog_uniforms,
        fog_particles: sh2_core::fog::FogParticleVolume::new(
            sh2_core::fog::PS2_DEFAULT_FOG_PARTICLE_COUNT,
            sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM,
            sh2_core::fog::PS2_DEFAULT_FOG_VOLUME_HALF_EXTENT_MM,
        ),
        cached_stage_fcl: crate::rooms::combat_arena::render::StageFclCache::default(),
        fog_particle_scratch: Vec::with_capacity(sh2_renderer::fog::MAX_GPU_FOG_PARTICLES),
        screen_fog_state: sh2_renderer::fog::ScreenFogState::default(),
        last_screen_fog_cam: glam::Vec3::ZERO,
        fog_blow_system: sh2_renderer::fog::FogBlowSystem::new(),
        dust_system: sh2_core::lighting::DustSystem::new(),
        dust_particle_scratch: Vec::with_capacity(sh2_renderer::effects::MAX_GPU_DUST_PARTICLES),
        dust_spotlight: sh2_core::lighting::DustSpotlightParams::default(),
        blood_system: sh2_core::effects::BloodEffectSystem::new(),
        rain_system: sh2_core::effects::RainDropSystem::default(),
        hp170_rain_ramp_secs: 0.0,
        glass_system: sh2_core::effects::GlassBreakSystem::default(),
        gun_fx_system: sh2_core::effects::GunFxSystem::default(),
        vfx: crate::rooms::combat_arena::render::RuntimeVfxState::default(),
        fx_rng: sh2_core::effects::FxRng::new(0x5348_3201),
        rain_segment_scratch: Vec::with_capacity(sh2_renderer::effects::MAX_GPU_RAIN_SEGMENTS),
        gpu_rain_scratch: Vec::with_capacity(sh2_renderer::effects::MAX_GPU_RAIN_SEGMENTS),
        glass_quad_scratch: Vec::with_capacity(sh2_core::effects::BROKEN_GLASS_PARTICLE_COUNT),
        gun_fx_quad_scratch: Vec::with_capacity(64),
        insect_quad_scratch: Vec::with_capacity(64),
        lens_flare_scratch: Vec::with_capacity(sh2_core::lighting::LENS_FLARE_4LAYER_QUAD_COUNT),
        gpu_lens_flare_scratch: Vec::with_capacity(
            sh2_core::lighting::LENS_FLARE_4LAYER_QUAD_COUNT,
        ),
        forest_water_sim: sh2_core::effects::ForestPondWaterSim::new(),
        toluca_water_sim: sh2_core::effects::TolucaLakeWaterSim::new(),
        active_indoor_water_key: None,
        ap88_water_drain: sh2_core::effects::StairwellWaterDrainState::default(),
        blood_item_scratch: Vec::with_capacity(sh2_renderer::effects::MAX_GPU_BLOOD_QUADS),
        blood_quad_scratch: Vec::with_capacity(sh2_renderer::effects::MAX_GPU_BLOOD_QUADS),
        jms_spot_man: sh2_renderer::light::JmsSpotManager::new(),
        char_light_pool: sh2_renderer::light::CharacterLightPool::new(),
        stage_draw_hooks: sh2_core::lighting::stage_draw_hooks::StageDrawHookState::default(),
        last_stage_predraw: sh2_core::lighting::stage_draw_hooks::StagePreDrawOutput::default(),
        shadow_pass: crate::rooms::combat_arena::camera_wiring::RuntimeShadowPassState::default(),
        last_fog_time: 0.0,
        last_fog_blow_tick: 0,
        fog_event_clock_accum_secs: 0.0,
        last_dust_tick: 0,
        last_blood_tick: 0,
        last_forest_water_tick: 0,
        last_toluca_water_tick: 0,
        menu_ctrl,
        title_logo_gpu: None,
        software_cursor_gpu: None,
        options_arrows_gpu: None,
        ingame_menus: crate::ingame_menus::InGameMenuState::default(),
        campaign_credits_seq: None,
        combat_arena,
        combat_sim_scratch: crate::rooms::combat_arena::render::CombatSimScratch::default(),
        enemy_assets,
        key_ready_held: false,
        key_attack_pressed: false,
        key_attack_held: false,
        key_guard_pressed: false,
        combat_enemy_idx: 0,
        struggle_button_press_count: 0,
        gamepad_struggle_tracker: crate::gamepad_routing::GamepadStruggleTracker::default(),
        #[cfg(feature = "dev-tools")]
        model_viewer: viewers.model_viewer,
        #[cfg(feature = "dev-tools")]
        grapple_viewer: GrappleViewerState::new(),
        #[cfg(feature = "dev-tools")]
        viewer_asset: viewers.viewer_asset,
        #[cfg(feature = "dev-tools")]
        loaded_viewer_model_idx: viewers.loaded_viewer_model_idx,
        #[cfg(feature = "dev-tools")]
        loaded_viewer_anm_idx: viewers.loaded_viewer_anm_idx,
        fmv_pipeline,
        fmv_playback,
        #[cfg(feature = "dev-tools")]
        fmv_viewer: viewers.fmv_viewer,
        #[cfg(feature = "dev-tools")]
        fmv_session: viewers.fmv_session,
        #[cfg(not(feature = "dev-tools"))]
        fmv_session,
        #[cfg(feature = "dev-tools")]
        loaded_fmv_movie_idx: viewers.loaded_fmv_movie_idx,
        #[cfg(feature = "dev-tools")]
        loaded_fmv_source: viewers.loaded_fmv_source,
        drama_demo_session: None,
        selected_drama_demo_idx: 0,
        mouse_left_pressed: false,
        mouse_right_pressed: false,
        last_cursor_pos: None,
        menu_cursor: crate::state::menu_cursor::MenuCursorState::new(),
        last_input_was_gamepad: false,
        key_forward: false,
        key_backward: false,
        key_left: false,
        key_right: false,
        key_run_held: false,
        key_look_up: false,
        key_look_down: false,
        key_look_left: false,
        key_look_right: false,
        key_zoom_in: false,
        key_zoom_out: false,
        key_pan_up: false,
        key_pan_down: false,
        // `init_window_and_gpu` already evaluated `select_surface_format` for `startup_config.video.hdr_output`.
        last_hdr_swapchain_request: Some(startup_config.video.hdr_output),
        suboptimal_reconfigured_for_size: None,
        // Assume focused at startup: Wayland compositors often report `window.has_focus() == false`
        // immediately after window creation until the initial `Focused(true)` event arrives; if the
        // window starts unfocused, `WindowEvent::Focused(false)` releases the wake lock cleanly.
        wake_lock: crate::keep_awake::WakeLockGuard::new_for_focus(true),
        window_focused: true,
        cursor_grabbed_for_camera: false,
        last_cursor_visible: None,
        native_cutaway_surface: None,
        cutaway_cache: rooms::cutaway_cache::CutawayLruCache::for_low_ram_profile(
            startup_config.video.handheld_low_ram_mode,
        ),
        last_menu_state_log: String::new(),
        last_menu_revision: u64::MAX,
        active_audio_device: target_audio_device,
        loading_screen: None,
        debug_collision_overlay: initial_collision_wireframe,
        debug_camera_hud: true,
        ending_tracker_mode: initial_ending_tracker_mode,
        ending_tracker_surface: None,
        #[cfg(feature = "dev-tools")]
        playtest_overlay: sh2_debug::PlaytestOverlayState::new(initial_playtest_overlay),
        #[cfg(feature = "dev-tools")]
        playtest_overlay_surface: None,
        #[cfg(feature = "dev-tools")]
        dev_console: sh2_debug::DevConsoleState::new(initial_dev_console),
        #[cfg(feature = "dev-tools")]
        dev_assists: sh2_debug::DevPlaytestAssists::default(),
        #[cfg(feature = "dev-tools")]
        cutscene_ff_was_active: false,
        #[cfg(feature = "dev-tools")]
        cli_force_dev_console: cli.enable_dev_console,
        #[cfg(feature = "dev-tools")]
        dev_console_surface: None,
        #[cfg(feature = "dev-tools")]
        qa_launcher: crate::dev_console_hud::QaLauncherRuntime::default(),
        #[cfg(feature = "dev-tools")]
        active_fog_telemetry: crate::playtest_hud::ActiveFogTelemetry::default(),
        #[cfg(feature = "dev-tools")]
        frame_phase_telemetry: crate::playtest_hud::FramePhaseTelemetry::default(),
        #[cfg(feature = "dev-tools")]
        bug_reporter: sh2_debug::BugReporterModalState::new(),
        #[cfg(feature = "dev-tools")]
        bug_reporter_hud: crate::bug_reporter_hud::BugReporterHudState::default(),
        #[cfg(feature = "dev-tools")]
        photo_mode: sh2_debug::PhotoModeState::default(),
        #[cfg(feature = "dev-tools")]
        photo_mode_hud: crate::photo_mode_hud::PhotoModeHudState::default(),
        #[cfg(feature = "dev-tools")]
        rosetta_tuner: sh2_debug::RosettaTunerState::default(),
        #[cfg(feature = "dev-tools")]
        repro_hud: crate::repro_hud::ReproHudState::default(),
        #[cfg(feature = "dev-tools")]
        retail_mirror,
        #[cfg(feature = "dev-tools")]
        qa_tour: None,
        #[cfg(feature = "dev-tools")]
        qa_tour_pending_post_load: false,
        #[cfg(feature = "dev-tools")]
        qa_tour_pending_cutscene_fade_in: false,
        #[cfg(feature = "dev-tools")]
        qa_tour_surface: None,
        skin_matrices_scratch: Vec::with_capacity(128),
        mirror_skin_matrices_scratch: Vec::with_capacity(128),
        enemy_skin_snapshots_scratch: Vec::with_capacity(32),
        skinned_enemies_scratch: Vec::with_capacity(32),
        skinned_enemies_count: 0,
        look_candidates_scratch: Vec::with_capacity(16),
        last_map_geo_vis_key: None,
        frame_encoder: None,
        frame_pacer,
        last_frame: Instant::now(),
        frame_counter: 0,
        sim_time: 0.0,
        cockroach_swarm: sh2_core::CockroachSwarmState::default(),
        dog_room_levers: sh2_core::DogRoomLeversState::default(),
        oled_care: sh2_core::OledCareState::new(),
        sh2ee_ty3_glb: None,
        sh2ee_mon_glb: None,
        sh2ee_dmr_glb: None,
        sh2ee_b_doo_glb: None,
    };
    state.apply_texture_quality(configured_tex_quality);
    #[cfg(feature = "dev-tools")]
    {
        if crate::repro_hud::apply_cli_repro_boot(&mut state, cli) {
            // Repro queue booted directly into entry [1/N].
        } else if let Some(ref tour_playlist) = cli.qa_tour_playlist {
            crate::qa_tour_hud::start_qa_tour_from_cli(&mut state, tour_playlist);
        } else if let Some(ref cp_query) = cli.initial_checkpoint {
            crate::dev_console_hud::execute_dev_command(
                &mut state,
                sh2_debug::DevCommand::Checkpoint(cp_query.clone()),
            );
        } else if let Some(stage_id) = cli.initial_stage_id {
            crate::dev_console_hud::execute_dev_command(
                &mut state,
                sh2_debug::DevCommand::WarpStage {
                    stage_id,
                    pos_override: None,
                },
            );
        }
    }
    state
}
