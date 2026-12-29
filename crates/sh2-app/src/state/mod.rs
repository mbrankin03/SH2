//! Shared desktop application runtime state (`AppState`).

mod assets_cache;
mod bgm_routing;
mod hud_and_cursor;
pub(crate) mod menu_cursor;
mod room_exit;
mod texture_and_audio;
mod ui_overlay_resize;

#[cfg(test)]
pub(crate) use bgm_routing::compute_campaign_event_mode_active;
pub(crate) use ui_overlay_resize::compute_ui_overlay_sizes;

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;
use winit::window::Window;

use crate::assets::{ActiveDramaDemoSession, CharacterAsset, EnemyAssetCache};
use crate::gamepad::GilrsGamepadPoller;
#[cfg(feature = "dev-tools")]
use crate::rooms::audio_room::AudioDebugState;
use crate::rooms::fmv_player::{ActiveFmvSession, FmvPlaybackState};
#[cfg(feature = "dev-tools")]
use crate::rooms::horror_triggers_room::HorrorTriggersRoomState;
#[cfg(feature = "dev-tools")]
use crate::rooms::inventory_room::InventoryDebugRoomState;
#[cfg(feature = "dev-tools")]
use crate::rooms::loading_screen_room::LoadingScreenTestState;
#[cfg(feature = "dev-tools")]
use crate::rooms::puzzle_cutaway_room::PuzzleCutawayRoomState;
#[cfg(feature = "dev-tools")]
use crate::rooms::story_progression_room::StoryProgressionRoomState;
#[cfg(feature = "dev-tools")]
use crate::rooms::surface_sfx_room::SurfaceSfxRoomState;
use crate::AppMenuController;
use sh2_assets::formats::anm::AnimationFile;
use sh2_audio::{AudioEngine, BgmManager, ChainsawSoundController, MenuAudioBank, SePoolManager};
use sh2_core::campaign::{CampaignOrchestrator, CampaignTickInput};
use sh2_core::{FramePacer, SimulationCore};
#[cfg(feature = "dev-tools")]
use sh2_debug::{FmvVideoSource, FmvViewerState, GrappleViewerState, ModelViewerState};
use sh2_renderer::{FmvVideoPipeline, GpuMap, RenderContext, SurfaceBlitter};
use sh2_ui::menu::{LaunchTarget, TestRoomKind};
use sh2_ui::{ButtonSpriteSheet, LoadingScreen, TextRasterizer};

/// Identifies which map source is currently resident in `AppState::gpu_map` so
/// [`AppState::apply_texture_quality`] can reload ONLY the active tier on demand (`SH2-181`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ActiveMapSource {
    /// No map is currently loaded (e.g. after returning to Title / Main Menu; `SH2-294`).
    None,
    TestRoom(TestRoomKind),
    #[cfg(feature = "dev-tools")]
    StoryCheckpoint(usize),
    Campaign,
}

pub(crate) struct AppState {
    pub window: Arc<Window>,
    /// Active swapchain surface; `None` while suspended on Android (`ANativeWindow` destroyed, `SH2-7`).
    pub surface: Option<wgpu::Surface<'static>>,
    pub surface_config: wgpu::SurfaceConfiguration,
    pub render_ctx: RenderContext,
    pub blitter: SurfaceBlitter,
    pub blit_bind_group: wgpu::BindGroup,
    pub splash_konami_bg: Option<Arc<wgpu::BindGroup>>,
    pub splash_title_bg: Option<Arc<wgpu::BindGroup>>,
    pub splash_title_bg_original: Option<Arc<wgpu::BindGroup>>,
    /// Boot sequence logo textures `[CesaWarning, SceWarning, KonamiLogo, SplashLogo]`.
    pub boot_logo_bgs: [Option<Arc<wgpu::BindGroup>>; 4],
    pub menu_uniform_buffer: wgpu::Buffer,
    pub title_bg_uniform_buffer: wgpu::Buffer,
    /// Double-buffered uniform slots for the 1x1 GPU dim scrim so multiple scrims within the same
    /// `CommandEncoder` (e.g. `ExitConfirm` backdrop + title fade) never clobber each other (`SH2-175`).
    pub dim_scrim_uniform_buffers: [wgpu::Buffer; 2],
    /// Pre-bound 1x1 black GPU texture + uniform buffer slots for zero-CPU dim scrims (`SH2-175`).
    pub dim_scrim_bind_groups: [wgpu::BindGroup; 2],
    /// Next dim scrim uniform slot (`0` or `1`) for [`Self::draw_fullscreen_dim_scrim`] (`SH2-175`).
    pub dim_scrim_slot: usize,
    pub menu_text_texture: wgpu::Texture,
    pub menu_text_bind_group: wgpu::BindGroup,
    pub inventory_rasterizer: TextRasterizer,
    pub inventory_texture: wgpu::Texture,
    pub inventory_bind_group: wgpu::BindGroup,
    /// Last rasterized & uploaded 64-bit state fingerprint for `inventory_rasterizer` (`SH2-177`).
    /// When the next frame's fingerprint matches, clear + rasterize + 11.06 MB `write_texture` are skipped.
    pub inventory_overlay_fingerprint: Option<u64>,
    pub menu_rasterizer: TextRasterizer,
    /// Last rasterized & uploaded 64-bit state fingerprint for `menu_rasterizer` (`SH2-177`).
    pub menu_overlay_fingerprint: Option<u64>,
    /// QD-OLED Care Mode runtime controller (HUD auto-dim, `±2 px` pixel orbiting, pillarbar guard; `SH2-97`).
    pub oled_care: sh2_core::OledCareState,
    pub button_sprites: Option<ButtonSpriteSheet>,
    pub audio_bank: Option<MenuAudioBank>,
    pub audio_engine: Option<AudioEngine>,
    pub bgm_manager: BgmManager,
    pub se_pool: SePoolManager,
    /// Live campaign & combat arena Chainsaw audio controller (`0x2B24` / `0x1642` / `0x2B25` /
    /// `0x2B26`, `ChainsawSoundFix.cpp`, `SH2-282`).
    pub chainsaw_sfx: ChainsawSoundController,
    /// Stage ambient/horror SFX coordinator for non-campaign direct stage / checkpoint rooms (`ca11`).
    pub standalone_stage_audio: sh2_core::campaign::StageAudioCoordinator,
    /// Environmental horror trigger state for non-campaign direct stage / checkpoint rooms.
    pub standalone_horror_triggers: sh2_core::events::horror_triggers::StageEventDispatcher,
    /// Deterministic RNG for `standalone_stage_audio` / `standalone_horror_triggers`.
    pub standalone_stage_rng: sh2_core::events::Sh2Rng,
    pub bgm_stage_override: Option<u32>,
    #[cfg(feature = "dev-tools")]
    pub audio_debug: AudioDebugState,
    #[cfg(feature = "dev-tools")]
    pub surface_sfx_room: SurfaceSfxRoomState,
    #[cfg(feature = "dev-tools")]
    pub inventory_room: InventoryDebugRoomState,
    #[cfg(feature = "dev-tools")]
    pub puzzle_cutaway_room: PuzzleCutawayRoomState,
    #[cfg(feature = "dev-tools")]
    pub horror_triggers_room: HorrorTriggersRoomState,
    #[cfg(feature = "dev-tools")]
    pub story_progression_room: StoryProgressionRoomState,
    #[cfg(feature = "dev-tools")]
    pub loading_screen_test: LoadingScreenTestState,
    pub sim_core: SimulationCore,
    pub gamepad: GilrsGamepadPoller,
    /// 1:1 PS2 `shPadSet` (`0x001c5450`) `0.8 s` / `0.1 s` menu directional repeat tracker (`SH2-279`).
    pub pad_menu_repeat: crate::gamepad::menu_repeat::PadMenuRepeat,
    /// Per-frame cached [`sh2_core::GamepadSnapshot`] polled once per frame in `gamepad_routing`
    /// and handed to `CampaignRoomController` / `CombatArenaRoomController` without double-draining.
    pub frame_gamepad_snapshot: Option<sh2_core::GamepadSnapshot>,
    pub gpu_map: Arc<GpuMap>,
    pub map_texture_bind_groups: Vec<Arc<wgpu::BindGroup>>,
    /// Companion indoor `2x2` `.map` meshes loaded alongside `gpu_map` (`loadBgAll_ExecLoadRequestIndoor2x2`
    /// `SLUS_202.28` `0x002714b0`, e.g. `ru74.map` alongside `ru73.map`, `SH2-259`).
    pub companion_gpu_maps: Vec<(Arc<GpuMap>, Vec<Arc<wgpu::BindGroup>>)>,
    /// Multi-tile outdoor `.map` + `.cld` background streaming pool (`SH2-183`).
    pub outdoor_tile_pool: sh2_renderer::GpuOutdoorTilePool,
    /// Tracks which map source is currently loaded in `gpu_map` / `map_texture_bind_groups` (`SH2-181`).
    pub active_map_source: ActiveMapSource,
    /// Active [`sh2_core::config::WorldTextureQuality`] tier currently resident in VRAM (`SH2-181`).
    pub loaded_texture_quality: sh2_core::config::WorldTextureQuality,
    /// Whether native-resolution `sh2e/` parity texture fixes were active when the current map loaded (`SH2-270`).
    pub loaded_sh2ee_world_fixes: bool,
    /// Non-blocking background asset preparation coordinator (`SH2-219`).
    pub async_loader: crate::async_loader::AsyncLoadCoordinator,
    pub character: Option<CharacterAsset>,
    pub maria: Option<CharacterAsset>,
    /// Lazy-loaded live Maria companion asset (`0x0105`, `data/chr/mar/lll_mar.mdl` + `lll_mar.anm`).
    pub companion_maria: Option<CharacterAsset>,
    /// Lazy GPU texture + uniform tint for the pulsing Title Logo (`SH2-385`).
    pub title_logo_gpu: Option<crate::frame::title_overlay::TitleLogoGpuSurface>,
    /// Lazy 52×76 GPU texture for the PC software mouse cursor (`SH2-385`).
    pub software_cursor_gpu: Option<crate::frame::title_overlay::SoftwareCursorGpuSurface>,
    /// Lazy-loaded Stage 38 Toluca Lake rowboat asset (`0x010b`, `data/chr/boat/boat.mdl` + `boat.anm`).
    pub campaign_boat_asset: Option<CharacterAsset>,
    /// Latest Stage 38 rowboat render/lifecycle state emitted by `CampaignOrchestrator`.
    pub campaign_boat_render: Option<sh2_core::campaign::CampaignBoatRenderState>,
    /// Parked idle animation clock for `boat_anim[4]` (`450..=473`).
    pub campaign_boat_parked_clock: f32,
    /// On-demand cache of James stage & weapon `.anm` files (`None` = attempted and missing on disk, `SH2-181`, `SH2-216`).
    pub james_anm_cache: HashMap<&'static str, Option<AnimationFile>>,
    /// On-demand cache of James's equipped external weapon `.mdl` meshes (`data/chr/wp/wp_*.mdl`, `SH2-216`).
    pub weapon_assets: HashMap<sh2_core::combat::WeaponGrip, Option<CharacterAsset>>,
    /// Previous combat animation key `(weapon, mode, attack_id, shoulder_side)` for restart detection (`SH2-216`).
    pub last_combat_anim_key: Option<(
        sh2_core::combat::WeaponGrip,
        sh2_core::combat::CombatMode,
        Option<u32>,
        usize,
    )>,
    /// Previous `CombatController::anim_frame` to detect consecutive attack/shot restarts (`SH2-216`).
    pub last_combat_anim_frame: f32,
    /// Upper-body combat animation channel (`SLUS_202.28` `shCharacterPlayingExecAnimeOne`
    /// `0x0011e290`, `+0x1f0`) evaluated onto James's 26 upper-body bones (`sh_PJMS_SetUntouchUnder`
    /// `0x00103c10`) while `sim_core.animation` drives his 15 lower-body locomotion bones.
    pub upper_body_animation: sh2_core::animation::CharacterAnimationController,
    /// `true` when James is in a mobile armed combat state (`Raise`/`Ready`/`Lower`, mobile `Shot`,
    /// or light melee `Swing`) using split-body skeletal evaluation.
    pub upper_body_split_active: bool,
    /// Zero-allocation frame interpolation scratch buffers for `upper_body_animation`.
    pub upper_frame_scratch_a: sh2_assets::formats::anm::AnimationFrame,
    pub upper_frame_scratch_b: sh2_assets::formats::anm::AnimationFrame,
    pub active_maria: bool,
    pub active_test_room: TestRoomKind,
    /// Active session launch target (`Campaign` vs `TestRoom`, `SH2-112`).
    pub active_launch_target: LaunchTarget,
    /// Unified Campaign Game Loop orchestrator when `active_launch_target` is `LaunchTarget::Campaign`.
    pub campaign_orchestrator: Option<CampaignOrchestrator>,
    /// Active campaign room manifest + loaded texture tier for on-demand reload when Options change.
    pub campaign_loaded_room: Option<(
        sh2_core::campaign::RoomLoadManifest,
        sh2_core::config::WorldTextureQuality,
    )>,
    /// Per-frame campaign input latch consumed by `CampaignRoomController`.
    pub campaign_pending_input: CampaignTickInput,
    /// Previous-frame gamepad left-stick directional bitmask (`PROG_KEY_*`) for rising-edge
    /// detection during active interactive puzzles/elevators (`SH2-254`).
    pub campaign_gamepad_stick_mask: u32,
    /// Cached retail `.mes` tables and active event message HUD state for Campaign mode (`SH2-157`).
    pub campaign_messages: crate::rooms::campaign_room::messages::CampaignMessageState,
    /// Non-blocking in-gameplay ambient voice + 30 Hz subtitle driver (`SH2-259`).
    pub campaign_ambient_voice:
        crate::rooms::campaign_room::ambient_voice::CampaignAmbientVoiceState,
    /// Lazy-loaded GPU asset cache & skeletal pose driver for live campaign NPCs (`SH2-198`).
    pub campaign_npcs: crate::rooms::campaign_room::npcs::CampaignNpcAssetCache,
    /// Lazy-loaded GPU asset cache & world-transform driver for `Model_List` stage props (`SH2-200`).
    pub campaign_stage_props: crate::rooms::campaign_room::props::CampaignStagePropCache,
    /// Lazy-loaded GPU asset cache & per-bone driver for animated `stagemdl.c` props (`SH2-247`).
    pub campaign_stage_models: crate::rooms::campaign_room::stage_models::CampaignStageModelCache,
    /// Active dynamic `DrawEnvData` BG fake spotlight from `CampaignEffects` (`SH2-247`).
    pub campaign_room_fake_spot: Option<sh2_core::lighting::DrawEnvBgSpotlight>,
    /// Lazy-loaded GPU asset cache & world-transform driver for `Item_List` 3D pickups (`SH2-220`).
    pub campaign_pickups: crate::rooms::campaign_room::pickups::CampaignPickupCache,
    pub fog_uniforms: sh2_renderer::fog::FogUniforms,
    pub fog_particles: sh2_core::fog::FogParticleVolume,
    /// Cached active stage `.fcl` fog collision & area environment file (`fogSetAreaEnvironment` `0x0016e4a0`).
    pub cached_stage_fcl: Option<(String, Option<sh2_assets::FclFile>)>,
    pub fog_particle_scratch: Vec<sh2_renderer::fog::GpuFogParticle>,
    pub screen_fog_state: sh2_renderer::fog::ScreenFogState,
    pub last_screen_fog_cam: glam::Vec3,
    pub fog_blow_system: sh2_renderer::fog::FogBlowSystem,
    pub dust_system: sh2_core::lighting::DustSystem,
    pub dust_particle_scratch: Vec<sh2_renderer::effects::GpuDustParticle>,
    pub dust_spotlight: sh2_core::lighting::DustSpotlightParams,
    pub blood_system: sh2_core::effects::BloodEffectSystem,
    /// PS2 rain streak & ground splash simulation (`Effect/ef_rain.c`, `SH2-119`).
    pub rain_system: sh2_core::effects::RainDropSystem,
    /// Shattering glass simulation (`ef_broken_glass.c` + `hh_class_glass_piece_00.c`, `SH2-119`).
    pub glass_system: sh2_core::effects::GlassBreakSystem,
    /// `Effect/ef_stage.c` GunFire (12-vane) & GunSmoke (3-layer) runtime VFX (`SH2-268`).
    pub gun_fx_system: sh2_core::effects::GunFxSystem,
    /// Runtime Fire/Smoke, Shell Casing, Spark, and Water Ripple/Splash VFX (`SH2-283`).
    pub vfx: crate::rooms::combat_arena::render::RuntimeVfxState,
    /// Deterministic PRNG for rain, gun FX, and broken glass particle updates (`SH2-119`, `SH2-268`).
    pub fx_rng: sh2_core::effects::FxRng,
    pub rain_segment_scratch: Vec<sh2_core::effects::RainSegment>,
    pub gpu_rain_scratch: Vec<sh2_renderer::effects::GpuRainSegment>,
    pub glass_quad_scratch: Vec<sh2_renderer::effects::GpuFxQuad>,
    pub gun_fx_quad_scratch: Vec<sh2_renderer::effects::GpuFxQuad>,
    pub insect_quad_scratch: Vec<sh2_renderer::effects::GpuFxQuad>,
    pub lens_flare_scratch: Vec<sh2_core::lighting::LensFlareQuad>,
    pub gpu_lens_flare_scratch: Vec<sh2_renderer::effects::GpuLensFlareQuad>,
    /// Stage 4 Forest / Cemetery pond water surface simulation (`HH_Class_Water_90` `0x00297ce0`, `SH2-199`).
    pub forest_water_sim: sh2_core::effects::ForestPondWaterSim,
    /// Stage 38 Toluca Lake water surface simulation (`HH_Class_Water_80` `0x00296b90` / `sh2pc.exe` `0x004d56a0`, `SH2-394`).
    pub toluca_water_sim: sh2_core::effects::TolucaLakeWaterSim,
    /// Cached `(room_id, water_enhanced_render)` for lazy indoor water mesh & `.tbn2` upload (`SH2-394`).
    pub active_indoor_water_key: Option<(u32, bool)>,
    /// Blue Creek Stairwell (`ap88`, `HH_Class_Water_30`) water drain offset (`0..=1700` mm, `SH2-386`).
    pub ap88_water_drain: sh2_core::effects::StairwellWaterDrainState,
    pub blood_item_scratch: Vec<sh2_core::effects::BloodQuadRenderItem>,
    pub blood_quad_scratch: Vec<sh2_renderer::effects::GpuBloodQuad>,
    pub jms_spot_man: sh2_renderer::light::JmsSpotManager,
    pub char_light_pool: sh2_renderer::light::CharacterLightPool,
    /// Persistent state for retail `sh2pc.exe` per-stage `PreDraw`/`PostDraw` lighting & fog hooks (`SH2-393`).
    pub stage_draw_hooks: sh2_core::lighting::stage_draw_hooks::StageDrawHookState,
    /// Most recently evaluated per-stage `PreDraw`/`PostDraw` output shared across lighting, fog, and post-FX (`SH2-393`).
    pub last_stage_predraw: sh2_core::lighting::stage_draw_hooks::StagePreDrawOutput,
    /// Reusable per-frame PS2 `.kg1` stencil/drop shadow pass state & scratch (`SH2-268`).
    pub shadow_pass: crate::rooms::combat_arena::camera_wiring::RuntimeShadowPassState,
    pub last_fog_time: f32,
    pub last_fog_blow_tick: u64,
    pub fog_event_clock_accum_secs: f32,
    pub last_dust_tick: u64,
    pub last_blood_tick: u64,
    pub last_forest_water_tick: u64,
    pub last_toluca_water_tick: u64,
    pub menu_ctrl: AppMenuController,
    pub ingame_menus: crate::ingame_menus::InGameMenuState,
    /// Active campaign ending credits sequence (`EndingCreditsSequence`).
    pub campaign_credits_seq: Option<sh2_ui::credits::EndingCreditsSequence>,
    pub combat_arena: sh2_core::combat::CombatArena,
    /// Lazy-loaded enemy/boss models & animations evicted on stage transitions (`SH2-181`).
    pub enemy_assets: EnemyAssetCache,
    pub key_ready_held: bool,
    pub key_attack_pressed: bool,
    pub key_attack_held: bool,
    /// Rising-edge trigger for the Run / Guard key (`ShiftLeft`/`ShiftRight`; `_DAT_0116db3c` in
    /// `SLUS_202.28` `PlayerChectGuardSuccess` `0x001101d0`, `DAT_00932ca4` in `sh2pc.exe` `0x00534210`).
    pub key_guard_pressed: bool,
    pub combat_enemy_idx: usize,
    pub struggle_button_press_count: u32,
    /// Stateful edge detector for controller grab-escape struggle inputs (`SH2-408`).
    pub gamepad_struggle_tracker: crate::gamepad_routing::GamepadStruggleTracker,
    #[cfg(feature = "dev-tools")]
    pub model_viewer: ModelViewerState,
    #[cfg(feature = "dev-tools")]
    pub grapple_viewer: GrappleViewerState,
    #[cfg(feature = "dev-tools")]
    pub viewer_asset: Option<CharacterAsset>,
    #[cfg(feature = "dev-tools")]
    pub loaded_viewer_model_idx: usize,
    #[cfg(feature = "dev-tools")]
    pub loaded_viewer_anm_idx: usize,
    pub fmv_pipeline: FmvVideoPipeline,
    pub fmv_playback: FmvPlaybackState,
    #[cfg(feature = "dev-tools")]
    pub fmv_viewer: FmvViewerState,
    pub fmv_session: Option<ActiveFmvSession>,
    #[cfg(feature = "dev-tools")]
    pub loaded_fmv_movie_idx: usize,
    #[cfg(feature = "dev-tools")]
    pub loaded_fmv_source: FmvVideoSource,
    pub drama_demo_session: Option<ActiveDramaDemoSession>,
    pub selected_drama_demo_idx: usize,
    pub mouse_left_pressed: bool,
    pub mouse_right_pressed: bool,
    pub last_cursor_pos: Option<(f64, f64)>,
    /// Visibility state machine for the software menu mouse cursor (`SH2-336`).
    pub menu_cursor: menu_cursor::MenuCursorState,
    /// Tracks whether the most recent genuine user input came from a gamepad vs keyboard/mouse
    /// so UI prompts (e.g. Save/Load delete hint) show controller buttons dynamically (`SH2-335`).
    pub last_input_was_gamepad: bool,
    pub key_forward: bool,
    pub key_backward: bool,
    pub key_left: bool,
    pub key_right: bool,
    pub key_run_held: bool,
    pub key_look_up: bool,
    pub key_look_down: bool,
    pub key_look_left: bool,
    pub key_look_right: bool,
    pub key_zoom_in: bool,
    pub key_zoom_out: bool,
    pub key_pan_up: bool,
    pub key_pan_down: bool,
    /// Last `hdr_output` preference evaluated against the active `wgpu::Surface` (`SH2-311`).
    /// Cached so an SDR-only surface does not call `surface.get_capabilities()` every frame,
    /// and reset to `None` whenever the surface is suspended, recreated, or reconfigured.
    pub last_hdr_swapchain_request: Option<bool>,
    /// Last swapchain `(width, height)` reconfigured in response to `SurfaceTexture::suboptimal`
    /// (`SH2-404`), preventing a 240 Hz reconfigure loop on Wayland compositors that keep reporting
    /// `VK_SUBOPTIMAL_KHR` after a clean reconfigure.
    pub suboptimal_reconfigured_for_size: Option<(u32, u32)>,
    /// RAII OS display/idle sleep inhibitor held while the window is focused with an active
    /// surface so gamepad play does not trigger monitor sleep (`SH2-311`).
    pub wake_lock: crate::keep_awake::WakeLockGuard,
    pub window_focused: bool,
    pub cursor_grabbed_for_camera: bool,
    /// Last cursor visibility passed to `window.set_cursor_visible` so Wayland/X11 is only
    /// notified on actual state transitions (`SH2-175`).
    pub last_cursor_visible: Option<bool>,
    /// Native-resolution CPU/GPU cutaway surface allocated on demand while a cutaway is active
    /// and dropped (`None`) when cutaways close or rooms transition (`SH2-175`).
    pub native_cutaway_surface: Option<crate::rooms::campaign_room::cutaway::NativeCutawaySurface>,
    /// Bounded LRU cache of decoded cutaway `.tex` assets shared by Campaign mode (`SH2-175`).
    pub cutaway_cache: crate::rooms::cutaway_cache::CutawayLruCache,
    pub last_menu_state_log: String,
    pub last_menu_revision: u64,
    pub active_audio_device: Option<String>,
    pub loading_screen: Option<LoadingScreen>,
    pub debug_collision_overlay: bool,
    pub debug_camera_hud: bool,
    /// Togglable 1:1 PS2 Ending Tracker HUD mode (`F5` + Options → Debug, `Off` by default; `SH2-74`).
    pub ending_tracker_mode: sh2_core::config::EndingTrackerMode,
    /// Lazy GPU surface for the Ending Tracker HUD (`None` while `Off`).
    pub ending_tracker_surface: Option<crate::ending_tracker_hud::EndingTrackerSurface>,
    /// Toggleable Playtest Debug Overlay visibility (`F3` + Options, off by default; `SH2-201`).
    #[cfg(feature = "dev-tools")]
    pub playtest_overlay: sh2_debug::PlaytestOverlayState,
    /// Lazy GPU surface for the Playtest Debug Overlay (`None` while disabled).
    #[cfg(feature = "dev-tools")]
    pub playtest_overlay_surface: Option<crate::playtest_hud::PlaytestOverlaySurface>,
    /// Interactive Developer Console GUI state & playtest cheats (`Options -> Debug` or `--dev`).
    #[cfg(feature = "dev-tools")]
    pub dev_console: sh2_debug::DevConsoleState,
    /// `--dev` speed-playtest assists (Skeleton Key, Sim Speed / Fast-Forward, God Mode, 1-Hit Kill; `SH2-380`).
    /// Strictly inert unless `dev_console.enabled` is true.
    #[cfg(feature = "dev-tools")]
    pub dev_assists: sh2_debug::DevPlaytestAssists,
    /// Tracks whether the previous cutscene tick ran under `--dev` fast-forward (`> 1.0x`) so
    /// releasing fast-forward resyncs voice audio to `scene_frame` instead of snapping backwards.
    #[cfg(feature = "dev-tools")]
    pub cutscene_ff_was_active: bool,
    /// Preserves CLI `--dev` / `--checkpoint` / `--stage` override across unrelated Options saves.
    #[cfg(feature = "dev-tools")]
    pub cli_force_dev_console: bool,
    /// Lazy GPU surface for the Developer Console GUI (`None` while closed).
    #[cfg(feature = "dev-tools")]
    pub dev_console_surface: Option<crate::dev_console_hud::DevConsoleSurface>,
    /// In-game `--dev` QA Launcher state & background sweep worker channel (`SH2-383`).
    #[cfg(feature = "dev-tools")]
    pub qa_launcher: crate::dev_console_hud::QaLauncherRuntime,
    /// Live `.fcl` `FogEnv` zone index and effective depth-fog near/far recorded per frame.
    #[cfg(feature = "dev-tools")]
    pub active_fog_telemetry: crate::playtest_hud::ActiveFogTelemetry,
    /// EMA-smoothed per-phase frame-time breakdown (`sim`, `3D encode`, `HUD/UI`, `submit+present`) (`SH2-225`).
    #[cfg(feature = "dev-tools")]
    pub frame_phase_telemetry: crate::playtest_hud::FramePhaseTelemetry,
    /// Interactive Playtest Bug Reporter modal & toast state (`F10` / `F8` when Dev Mode off; `SH2-43`).
    #[cfg(feature = "dev-tools")]
    pub bug_reporter: sh2_debug::BugReporterModalState,
    /// Lazy GPU surfaces and captured screenshot buffer for the Playtest Bug Reporter (`SH2-43`).
    #[cfg(feature = "dev-tools")]
    pub bug_reporter_hud: crate::bug_reporter_hud::BugReporterHudState,
    /// Real-Time 6-DOF Photo Mode & `.dds` Cutscene Director Inspector state (`F11`; `SH2-89`).
    #[cfg(feature = "dev-tools")]
    pub photo_mode: sh2_debug::PhotoModeState,
    /// Lazy GPU overlay surface and held navigation keys for Photo Mode (`SH2-89`).
    #[cfg(feature = "dev-tools")]
    pub photo_mode_hud: crate::photo_mode_hud::PhotoModeHudState,
    /// E3 2001 Rosetta Stone (`SLPM_123.45`) live fog/light/gamma/noise tuners (`SH2-288`).
    #[cfg(feature = "dev-tools")]
    pub rosetta_tuner: sh2_debug::RosettaTunerState,
    /// Batch playtest/crash report reproduction queue & lazy banner surface (`--repro`; `SH2-378`).
    #[cfg(feature = "dev-tools")]
    pub repro_hud: crate::repro_hud::ReproHudState,
    /// Live Retail Shadow Mirror UDP receiver & parity mode state (`--mirror-retail`; `SH2-401`).
    #[cfg(feature = "dev-tools")]
    pub retail_mirror: Option<crate::retail_mirror_hud::RetailMirrorRuntime>,
    /// Active `--qa-tour` interactive guided QA playlist session (`None` during normal gameplay; `SH2-379`).
    #[cfg(feature = "dev-tools")]
    pub qa_tour: Option<sh2_debug::QaTourSession>,
    /// Deferred post-`RoomLoading` hook for `--qa-tour` boss spawns and `DramaDemo` start (`SH2-379`).
    #[cfg(feature = "dev-tools")]
    pub qa_tour_pending_post_load: bool,
    /// Holds `orch.fade` black while a `--qa-tour` cutscene or pre-demo FMV loads asynchronously,
    /// starting fade-in only once frame 0 attaches (`SH2-427`).
    #[cfg(feature = "dev-tools")]
    pub qa_tour_pending_cutscene_fade_in: bool,
    /// Lazy GPU texture surface for the `--qa-tour` corner HUD banner (`None` while inactive; `SH2-379`).
    #[cfg(feature = "dev-tools")]
    pub qa_tour_surface: Option<crate::qa_tour_hud::QaTourSurface>,
    pub skin_matrices_scratch: Vec<[[f32; 4]; 4]>,
    pub mirror_skin_matrices_scratch: Vec<[[f32; 4]; 4]>,
    /// Reusable per-frame enemy skinning snapshots and skinned matrix slots (`SH2-296`).
    pub(crate) enemy_skin_snapshots_scratch:
        Vec<crate::rooms::combat_arena::render::skinning::EnemySkinSnapshot>,
    pub(crate) skinned_enemies_scratch:
        Vec<crate::rooms::combat_arena::render::skinning::SkinnedEnemyDraw>,
    pub(crate) skinned_enemies_count: usize,
    /// Reusable per-frame scratch list for head-tracking look targets (`SH2-182`).
    pub look_candidates_scratch: Vec<sh2_core::LookTargetCandidate>,
    /// Dirty-check key `(cutscene_active, stage_id, room_id, flags_hash)` for
    /// `sync_map_geo_visibility_overrides` (`SH2-182`).
    pub last_map_geo_vis_key: Option<(bool, Option<u8>, u8, u64)>,
    /// Unified per-frame `CommandEncoder` shared between 3D scene/GLB passes and swapchain
    /// presentation so the entire frame submits in a single `queue.submit()` (`SH2-182`).
    pub frame_encoder: Option<wgpu::CommandEncoder>,
    pub frame_pacer: FramePacer,
    pub last_frame: Instant,
    pub frame_counter: u32,
    pub sim_time: f32,
    pub cockroach_swarm: sh2_core::CockroachSwarmState,
    pub dog_room_levers: sh2_core::DogRoomLeversState,
    pub sh2ee_ty3_glb: Option<sh2_renderer::GlbGpuModel>,
    pub sh2ee_mon_glb: Option<sh2_renderer::GlbGpuModel>,
    pub sh2ee_dmr_glb: Option<sh2_renderer::GlbGpuModel>,
    pub sh2ee_b_doo_glb: Option<sh2_renderer::GlbGpuModel>,
}

#[cfg(test)]
mod tests {
    use super::hud_and_cursor::should_evaluate_hdr_swapchain;
    use super::AppState;

    #[test]
    fn test_sh2_236_should_show_os_cursor_only_for_dev_overlays() {
        assert!(!AppState::should_show_os_cursor(true, false, false));
        assert!(AppState::should_show_os_cursor(false, false, false));
        assert!(AppState::should_show_os_cursor(true, true, false));
        assert!(AppState::should_show_os_cursor(true, false, true));
        assert!(AppState::should_show_os_cursor(true, true, true));
    }

    #[test]
    fn test_sh2_311_hdr_swapchain_cache_evaluates_once_and_resets_on_toggle_or_recreate() {
        let mut cache: Option<bool> = None;

        // First frame requesting HDR on an SDR-only surface evaluates once and caches Some(true).
        assert!(should_evaluate_hdr_swapchain(&mut cache, true, false, true));
        assert_eq!(cache, Some(true));

        // Subsequent frames with the same request skip surface.get_capabilities().
        assert!(!should_evaluate_hdr_swapchain(
            &mut cache, true, false, true
        ));
        assert!(!should_evaluate_hdr_swapchain(
            &mut cache, true, false, true
        ));

        // Toggling HDR off updates the cache; already SDR so no capabilities query needed.
        assert!(!should_evaluate_hdr_swapchain(
            &mut cache, false, false, true
        ));
        assert_eq!(cache, Some(false));

        // Toggling HDR back on re-evaluates once.
        assert!(should_evaluate_hdr_swapchain(&mut cache, true, false, true));
        assert_eq!(cache, Some(true));
        assert!(!should_evaluate_hdr_swapchain(
            &mut cache, true, false, true
        ));

        // Surface recreation resets cache to None, causing a single re-evaluation.
        cache = None;
        assert!(should_evaluate_hdr_swapchain(&mut cache, true, false, true));
        assert_eq!(cache, Some(true));
    }

    #[test]
    fn test_sh2_311_hdr_swapchain_cache_skips_when_surface_missing() {
        let mut cache: Option<bool> = None;

        // Suspended / missing surface must neither evaluate nor poison the cache.
        assert!(!should_evaluate_hdr_swapchain(
            &mut cache, true, false, false
        ));
        assert_eq!(cache, None);

        // Once the surface is present, it evaluates cleanly.
        assert!(should_evaluate_hdr_swapchain(&mut cache, true, false, true));
        assert_eq!(cache, Some(true));
    }
}
