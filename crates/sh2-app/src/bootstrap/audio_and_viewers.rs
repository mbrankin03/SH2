//! Audio engine, menu controller, BGM manager, and dev-tools viewer bootstrap helpers.

#[cfg(feature = "dev-tools")]
use crate::assets::{load_viewer_entry_asset, CharacterAsset};
use crate::cli::CliArgs;
#[cfg(feature = "dev-tools")]
use crate::rooms;
#[cfg(feature = "dev-tools")]
use crate::rooms::fmv_player::{ActiveFmvSession, FmvPlaybackSource, FmvPlaybackState};
#[cfg(feature = "dev-tools")]
use crate::rooms::fmv_room::open_viewer_fmv_session;
use crate::AppMenuController;
use sh2_audio::{AudioEngine, BgmManager, MenuAudioBank};
use sh2_core::SimulationCore;
#[cfg(feature = "dev-tools")]
use sh2_debug::{FmvVideoSource, FmvViewerState, ModelViewerState};
#[cfg(feature = "dev-tools")]
use sh2_renderer::{FmvVideoPipeline, RenderContext};
#[cfg(feature = "dev-tools")]
use sh2_ui::menu::{TestRoomKind, TitlePhase};

pub(super) struct AudioAndMenuBootstrap {
    pub(super) menu_ctrl: AppMenuController,
    pub(super) audio_bank: Option<MenuAudioBank>,
    pub(super) audio_engine: Option<AudioEngine>,
    pub(super) bgm_manager: BgmManager,
    pub(super) target_audio_device: Option<String>,
    pub(super) initial_audio_pack: sh2_core::AudioPackPreference,
}

pub(super) fn init_menu_and_audio(
    resolver: &sh2_assets::AssetPathResolver,
    sim_core: &mut SimulationCore,
    cli: &CliArgs,
) -> AudioAndMenuBootstrap {
    let data_dir = resolver.data_dir.clone();
    let ee_dir = resolver.sh2e_dir.clone();
    let detected_audio_packs =
        sh2_core::AudioPackDetectionStatus::detect_from_root(&resolver.game_root);
    tracing::info!(
        "[Audio Pack Detection] {} (SH2:EE Lossless: {}, PS2 Original: {}, SH2:EE Extra: {})",
        detected_audio_packs.status_label(),
        detected_audio_packs.sh2ee_lossless_present,
        detected_audio_packs.ps2_original_present,
        detected_audio_packs.sh2ee_extra_present
    );

    let host_devices = AudioEngine::enumerate_output_devices();
    let chosen_config_path = crate::save_paths::resolve_config_path(
        crate::save_paths::SavePlatform::current(),
        crate::save_paths::android_files_dir(),
    );
    let mut menu_ctrl =
        AppMenuController::new_with_audio_packs(&chosen_config_path, detected_audio_packs);
    let sh2ee_install = resolver.detect_sh2ee_install();
    let sh2ee_d3d8_prefs = if sh2ee_install.is_installed() {
        resolver.load_sh2ee_d3d8_ini()
    } else {
        None
    };
    tracing::info!(
        "[SH2:EE Detection] {} (credits.bik: {}, d3d8.ini: {})",
        sh2ee_install.status_label(),
        sh2ee_install.has_credits_bik,
        sh2ee_install.has_d3d8_ini()
    );
    menu_ctrl
        .options_menu
        .set_sh2ee_install_status(&sh2ee_install, sh2ee_d3d8_prefs);
    menu_ctrl.title_sm.sh2ee_credits_available = sh2ee_install.has_credits_bik;
    menu_ctrl.title_sm.vsr_4k_credits_available =
        resolver.resolve_4k_vsr_fmv_dir().is_some_and(|dir| {
            dir.join("credits_4k_master.mp4").is_file() || dir.join("credits.mp4").is_file()
        });
    tracing::info!(
        "Save directory resolved to {:?} (config: {:?})",
        menu_ctrl.save_dir,
        menu_ctrl.config_path
    );
    menu_ctrl
        .options_menu
        .set_audio_devices(host_devices.clone());
    let ui_layout_mode = menu_ctrl
        .options_menu
        .original_config
        .effective_ui_aspect_layout_mode();
    menu_ctrl.title_sm.ui_layout_mode = ui_layout_mode;
    menu_ctrl.pause_menu.ui_layout_mode = ui_layout_mode;
    sim_core.apply_control_options(&menu_ctrl.options_menu.original_config.controls);
    sim_core.apply_game_options(&menu_ctrl.options_menu.original_config.game);
    sim_core.modern_camera.reset_to_player(
        sim_core.scenario.character,
        sim_core.scenario.player_position,
        sim_core.scenario.player_yaw,
        &sim_core.camera.curr_snapshot,
    );

    let initial_audio_pack = menu_ctrl.resolved_audio_pack_source();
    let audio_bank = Some(MenuAudioBank::load_from_dirs_for_source(
        &data_dir,
        ee_dir.as_deref(),
        initial_audio_pack,
    ));

    let audio_cfg = &menu_ctrl.options_menu.original_config.audio;
    let target_audio_device = audio_cfg.selected_output_device.clone();

    let audio_engine = match AudioEngine::new_with_device(target_audio_device.as_deref()) {
        Ok(mut engine) => {
            engine.set_master_volume(audio_cfg.master_volume);
            engine.set_bgm_volume(audio_cfg.bgm_volume);
            engine.set_sfx_volume(audio_cfg.sfx_volume);
            engine.set_voice_volume(audio_cfg.dialogue_volume);
            engine.set_spatial_audio_mode(audio_cfg.spatial_audio_mode);
            engine.set_speaker_config(audio_cfg.speaker_config);
            engine.set_acoustic_occlusion_enabled(audio_cfg.enable_acoustic_occlusion);
            engine.set_dynamic_room_acoustics_enabled(audio_cfg.enable_dynamic_room_acoustics);
            tracing::info!(
                "Audio engine successfully initialized with Kira runtime (Device: {:?}, Spatial: {:?}, Occlusion: {}).",
                target_audio_device.as_deref().unwrap_or("Default"),
                audio_cfg.spatial_audio_mode,
                audio_cfg.enable_acoustic_occlusion,
            );
            Some(engine)
        }
        Err(e) => {
            tracing::warn!("Audio device initialization warning: {:?}", e);
            None
        }
    };

    tracing::info!(
        "Simulation, Character Models, and Renderer initialized successfully on Vulkan!"
    );
    tracing::info!(
        "Controls: WASD: Move | Shift: Run | V/R3: Camera Mode (PS2 Rail / OTS / FPS) | X/L3: OTS Shoulder | Mouse/IJKL: Look | Q: Quick Turn | F: Flashlight | C: James/Maria"
    );

    #[cfg(feature = "dev-tools")]
    {
        if let Some(room) = cli.initial_test_room {
            menu_ctrl.title_sm.selected_test_room = room;
            if let Some(idx) = TestRoomKind::ALL.iter().position(|r| *r == room) {
                menu_ctrl.title_sm.test_room_index = idx;
            }
        }
        if cli.initial_test_room.is_some() || cli.initial_fog_debug {
            // Immediate boot into the requested test room if specified via CLI
            menu_ctrl.in_game_active = true;
            menu_ctrl.title_sm.phase = TitlePhase::TransitionToGame;
            menu_ctrl.title_sm.fade_alpha = 0.0;
            menu_ctrl.title_sm.is_fading_in = false;
            menu_ctrl.title_sm.is_fading_out = false;
        }
    }
    #[cfg(not(feature = "dev-tools"))]
    if cli.initial_test_room.is_some() || cli.initial_fog_debug {
        tracing::warn!(
            "CLI test-room flag ignored in shipping build (compile with `--features dev-tools` to enable dev rooms); booting to Title Screen."
        );
    }

    let mut bgm_manager = BgmManager::new(&resolver.game_root, initial_audio_pack);
    bgm_manager.event_flags.enable_restored_cut_audio = menu_ctrl
        .options_menu
        .original_config
        .audio
        .enable_restored_cut_audio;

    AudioAndMenuBootstrap {
        menu_ctrl,
        audio_bank,
        audio_engine,
        bgm_manager,
        target_audio_device,
        initial_audio_pack,
    }
}

#[cfg(feature = "dev-tools")]
pub(super) struct DevViewersBootstrap {
    pub(super) model_viewer: ModelViewerState,
    pub(super) viewer_asset: Option<CharacterAsset>,
    pub(super) loaded_viewer_model_idx: usize,
    pub(super) loaded_viewer_anm_idx: usize,
    pub(super) fmv_viewer: FmvViewerState,
    pub(super) fmv_session: Option<ActiveFmvSession>,
    pub(super) loaded_fmv_movie_idx: usize,
    pub(super) loaded_fmv_source: FmvVideoSource,
}

#[cfg(feature = "dev-tools")]
#[allow(clippy::too_many_arguments)]
pub(super) fn init_dev_viewers(
    cli: &CliArgs,
    initial_room: TestRoomKind,
    initial_tex_quality: sh2_core::config::WorldTextureQuality,
    resolved_fmv_source: FmvPlaybackSource,
    initial_audio_pack: sh2_core::AudioPackPreference,
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    render_ctx: &RenderContext,
    fmv_pipeline: &FmvVideoPipeline,
    audio_engine: &mut Option<AudioEngine>,
    fmv_playback: &mut FmvPlaybackState,
) -> DevViewersBootstrap {
    let mut model_viewer = ModelViewerState::new();
    if let Some(ref model_query) = cli.initial_viewer_model {
        if model_viewer.select_by_name(model_query) {
            tracing::info!(
                "Model Viewer selected initial model from CLI: '{}' -> {}",
                model_query,
                model_viewer.current_entry().display_name
            );
        } else {
            tracing::warn!(
                "Model Viewer could not match '{}' in Bestiary catalog; defaulting to '{}'",
                model_query,
                model_viewer.current_entry().display_name
            );
        }
    }

    let viewer_asset = if initial_room == TestRoomKind::ModelAndTextureViewer {
        let asset = load_viewer_entry_asset(
            render_ctx,
            model_viewer.current_entry(),
            model_viewer.selected_anm_index,
            initial_tex_quality,
        );
        if let Some(ref a) = asset {
            model_viewer.set_total_frames(a.anm.frames.len());
        }
        asset
    } else {
        None
    };
    let loaded_viewer_model_idx = model_viewer.selected_model_index;
    let loaded_viewer_anm_idx = model_viewer.selected_anm_index;

    let mut fmv_viewer = FmvViewerState::new();
    fmv_viewer.enable_restored_cut_audio = fmv_playback.enable_restored_cut_audio;
    fmv_viewer.subtitles_enabled = fmv_playback.subtitles_enabled;
    fmv_viewer.film_grain_enabled = fmv_playback.film_grain_enabled;
    fmv_viewer.sharpen_level = fmv_playback.sharpen_level;
    if let Some(ref movie_query) = cli.initial_fmv_movie {
        if fmv_viewer.select_by_name(movie_query) {
            tracing::info!(
                "FMV Viewer selected initial movie from CLI: '{}' -> {}",
                movie_query,
                fmv_viewer.current_entry().display_name
            );
        } else {
            tracing::warn!(
                "FMV Viewer could not match '{}' in FMV catalog; defaulting to '{}'",
                movie_query,
                fmv_viewer.current_entry().display_name
            );
        }
    }
    fmv_viewer.video_source = resolved_fmv_source.to_debug_source();
    fmv_viewer.prefer_hd_source = !matches!(
        resolved_fmv_source,
        rooms::fmv_player::FmvPlaybackSource::VanillaPc
    );
    let current_fmv_entry = fmv_viewer.current_entry();
    let source_pref = fmv_viewer.video_source;
    let fmv_session = if initial_room == TestRoomKind::FmvCutsceneViewer {
        open_viewer_fmv_session(
            device,
            queue,
            fmv_pipeline,
            audio_engine,
            &mut fmv_viewer,
            fmv_playback,
            current_fmv_entry,
            source_pref,
            initial_audio_pack,
        )
    } else {
        None
    };
    let loaded_fmv_movie_idx = fmv_viewer.selected_movie_index;
    let loaded_fmv_source = fmv_viewer.video_source;

    DevViewersBootstrap {
        model_viewer,
        viewer_asset,
        loaded_viewer_model_idx,
        loaded_viewer_anm_idx,
        fmv_viewer,
        fmv_session,
        loaded_fmv_movie_idx,
        loaded_fmv_source,
    }
}
