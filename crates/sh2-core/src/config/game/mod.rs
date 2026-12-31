//! Gameplay difficulty, language, debug overlays, loading screen style, and master enhanced preset options.

pub mod enums;
pub mod loading;

pub use enums::{
    ActionDifficulty, BloodColor, BulletMultiplier, EndingTrackerMode, GameLanguage,
    RetreatTurnMode, RiddleDifficulty, ViewControlMode, WalkRunControlMode,
    PS2_BRIGHTNESS_MULTIPLIERS, PS2_DEFAULT_BRIGHTNESS_LEVEL, PS2_MAX_BRIGHTNESS_LEVEL,
};
pub use loading::LoadingScreenStyle;

use serde::{Deserialize, Serialize};

fn default_true() -> bool {
    true
}

fn default_brightness_level() -> u8 {
    PS2_DEFAULT_BRIGHTNESS_LEVEL
}

/// Gameplay and puzzle difficulty preferences.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameOptions {
    pub action_difficulty: ActionDifficulty,
    pub riddle_difficulty: RiddleDifficulty,
    pub subtitles: bool,
    pub language: GameLanguage,
    pub bullet_multiplier: BulletMultiplier,
    /// Allow saving anywhere from the pause menu (Retail PC behavior) vs Red Squares only (PS2 original behavior).
    pub save_anywhere: bool,
    /// SH2:EE `DelayedFadeIn.cpp` (`-0.133334f` black pre-roll on room fade-in) vs 1:1 vanilla PS2 fade-in (`0.0`).
    #[serde(default = "default_true")]
    pub enable_delayed_fade_in: bool,
    /// PS2 Main Options Auto Load (`SLUS_202.28` `0x0122b38a`, default `false`).
    #[serde(default)]
    pub auto_load: bool,
    /// PS2 Extra Options Blood Color (`SLUS_202.28` `0x0122b38f`, default `Normal`).
    #[serde(default)]
    pub blood_color: BloodColor,
    /// PS2 Extra Options View Control (`SLUS_202.28` `0x0122b390`, default `Normal`).
    #[serde(default)]
    pub view_control: ViewControlMode,
    /// PS2 Extra Options Retreat Turn (`SLUS_202.28` `0x0122b391`, default `Normal`).
    #[serde(default)]
    pub retreat_turn: RetreatTurnMode,
    /// PS2/PC Extra Options Walk/Run Control (`SLUS_202.28` `0x0122b392` / `sh2pc` `0x01dbc002`, default `Normal`).
    #[serde(default)]
    pub walk_run_control: WalkRunControlMode,
    /// PS2 Brightness calibration level `0..=7` (`bright_main` `0x00212ec0`, `DAT_0122b386`, default `3`).
    #[serde(default = "default_brightness_level")]
    pub brightness_level: u8,
    /// Native-upgrade procedural secondary bone spring-damper cloth/jacket/skirt physics
    /// (`secondary_physics.rs`). Default `false` for strict 1:1 original PS2 parity (AGENTS.md Rule 3.4).
    #[serde(default)]
    pub enable_secondary_physics: bool,
    /// SH2:EE world & event bugfixes (`FlashlightClockPush`, `ElevatorCursorColorFix`,
    /// `HospitalChase`, `CreatureVehicleSpawn`). `false` in strict 1:1 Vanilla PS2 mode.
    #[serde(default = "default_true")]
    pub enable_sh2ee_world_fixes: bool,
    /// Native-upgrade unlimited save slots + JSON/bincode export (`false` = 1:1 PS2 2 cards × 15 slots).
    #[serde(default)]
    pub enable_unlimited_save_slots: bool,
    /// Native-upgrade quicksave / autosave slots (`false` = 1:1 PS2 manual save only).
    #[serde(default)]
    pub enable_quicksave_autosave: bool,
    /// Native-upgrade live 3D save thumbnails & Ending Tracker snapshot (`false` = 1:1 PS2 `savebg`).
    #[serde(default)]
    pub enable_save_thumbnails: bool,
    /// Native-upgrade free 3D item orbit & zoom in inventory Examine (`false` = 1:1 PS2 examine).
    #[serde(default)]
    pub enable_free_item_orbit: bool,
    /// SH2:EE `CutsceneUnequip` (`Patches/RemoveWeaponFromCutscene.cpp`): auto-hide James's equipped
    /// right-hand weapon mesh during `.dds` cutscenes (`false` in strict 1:1 Vanilla PS2 mode).
    #[serde(default = "default_true")]
    pub enable_cutscene_unequip: bool,
    /// Native-upgrade analytical 2-bone Foot IK on stairs and slopes (`animation::foot_ik`).
    /// Default `false` for strict 1:1 original PS2 parity (AGENTS.md Rule 3.4).
    #[serde(default)]
    pub enable_foot_ik: bool,
    /// Native-upgrade presentation-only per-bone hit-reaction springs (`presentation::hit_react`).
    /// Default `false` across all presets until visual sign-off (hard-off in `Ps2Authentic`/`Sh2ee`).
    #[serde(default)]
    pub enable_hit_reaction_springs: bool,
    /// Native-upgrade opt-in clean-room XPBD ragdoll settling strictly for permanently dead
    /// `nse`, `xoo`, `scu`, and `mkn` corpses (`presentation::ragdoll`).
    /// Default `false` across **all** presets (`Ps2Authentic`, `Sh2ee`, and `NativeEnhanced`).
    #[serde(default)]
    pub enable_corpse_ragdoll: bool,
    /// Native-upgrade Persistent Room Decals & Coagulation (`effects::blood`): preserves floor
    /// blood pools, splatters, and bloody footprints across room transitions with gradual
    /// coagulation darkening, vs strict 1:1 PS2 `blood_clear()` on room exit (`false`).
    #[serde(default)]
    pub enable_persistent_blood_decals: bool,
    /// Retail PC low-health bottom-right Red Cross warning icon (`sh2pc.exe` `FUN_00476280`
    /// `0x00476280` & `FUN_004f66d0` `0x004f66d0`, `pic/etc/RedCrossIcon.png`, `SH2-236`).
    /// Absent on PS2 (`SLUS_202.28`), so defaults to `false` for strict 1:1 Vanilla PS2 parity.
    #[serde(default)]
    pub show_low_health_cross: bool,
    /// Loading screen style (`SH2-76`: Retail 64x64, SH2:EE HD 256x256, PS2 Prototype text, or Instant).
    #[serde(default)]
    pub loading_screen_style: LoadingScreenStyle,
    /// Optional custom save directory override (`SH2-143`). When `None`, `sh2-app` resolves
    /// `~/Documents/Silent Hill 2/saves` (or Android app files dir), unless `SH2_SAVE_DIR` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub save_dir_override: Option<String>,
}

/// Debug and development options.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DebugOptions {
    /// Legacy speedrun/debug toggle unified with [`LoadingScreenStyle::Instant`] (`SH2-76`).
    pub instant_room_transitions: bool,
    /// Minimum time in seconds to display loading screen footsteps (default: 2s).
    pub min_loading_screen_seconds: u32,
    /// Require user button press (Press to Continue) when room loading finishes.
    pub require_press_to_continue: bool,
    /// Render collision wireframes in 3D world.
    pub show_collision_wireframe: bool,
    /// Render camera raycast and occlusion debug overlay.
    pub show_camera_debug: bool,
    /// Render compact Playtest Debug Overlay corner HUD (`F3` hotkey; off by default so vanilla presentation is untouched).
    #[serde(default)]
    pub show_playtest_overlay: bool,
    /// Enable the interactive Developer Console GUI (`` ` ``) and playtest hotkeys
    /// (`F4` Noclip, `F6` God Mode, `F7` Speed, `F8` Stage Keys, `F9` Skip Cutscene/FMV).
    /// Off by default so strict 1:1 Vanilla PS2 play is completely untouched (`AGENTS.md` §3.4).
    #[serde(default)]
    pub enable_dev_console: bool,
    /// Live 1:1 PS2 Ending Tracker HUD overlay mode (`F5` hotkey; `Off` by default so strict
    /// 1:1 Vanilla PS2 presentation is completely untouched, `SH2-74`, `AGENTS.md` §3.4).
    #[serde(default)]
    pub ending_tracker_mode: EndingTrackerMode,
    /// Enable the Real-Time 6-DOF Photo Mode & `.dds` Cutscene Director Inspector (`F11` hotkey,
    /// `SH2-89`). Off by default for strict 1:1 Vanilla PS2 parity (`AGENTS.md` §3.4).
    #[serde(default)]
    pub enable_photo_mode: bool,
    /// Strict opt-in toggle for asynchronous E2E-encrypted upload of `F10` playtest bug reports
    /// (`SH2-313`). Default `false` (zero network traffic until explicitly enabled; forced `false`
    /// in `EnhancedPreset::Ps2Authentic`).
    #[serde(default)]
    pub report_upload_enabled: bool,
    /// Strict opt-in toggle for next-launch asynchronous upload of `.pending_upload` crash bundles
    /// (`SH2-313`, `panic = "abort"` safe). Default `false` (forced `false` in `Ps2Authentic`).
    #[serde(default)]
    pub crash_upload_enabled: bool,
    /// When `true` (default), local report bundles under `reports/` are kept on disk after a
    /// confirmed remote upload; when `false`, the local bundle folder is deleted after `201 Created`
    /// so disk usage never balloons (failed/offline uploads are always preserved locally, `SH2-313`).
    #[serde(default = "default_true")]
    pub keep_local_reports_after_upload: bool,
    /// Optional custom HTTPS ingest endpoint URL override (`SH2-313`). When `None`, defaults to
    /// `SH2_REPORT_ENDPOINT` env var or `https://sh2-reports.brankin.org/api/v1/ingest`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_endpoint_url: Option<String>,
    /// Optional `age` X25519 public key (`age1...`) override for E2E sealed-box encryption
    /// (`SH2-313`). When `None`, resolves `SH2_REPORT_PUBKEY` env var.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_public_key: Option<String>,
    /// Optional tester alias attached to uploaded reports (`SH2-313`). Blank/`None` = anonymous.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub report_tester_name: Option<String>,
}

impl Default for DebugOptions {
    fn default() -> Self {
        Self {
            instant_room_transitions: false,
            min_loading_screen_seconds: 2,
            require_press_to_continue: false,
            show_collision_wireframe: false,
            show_camera_debug: false,
            show_playtest_overlay: false,
            enable_dev_console: false,
            ending_tracker_mode: EndingTrackerMode::Off,
            enable_photo_mode: false,
            report_upload_enabled: false,
            crash_upload_enabled: false,
            keep_local_reports_after_upload: true,
            report_endpoint_url: None,
            report_public_key: None,
            report_tester_name: None,
        }
    }
}

impl Default for GameOptions {
    fn default() -> Self {
        Self {
            action_difficulty: ActionDifficulty::default(),
            riddle_difficulty: RiddleDifficulty::default(),
            subtitles: true,
            language: GameLanguage::default(),
            bullet_multiplier: BulletMultiplier::default(),
            save_anywhere: true,
            enable_delayed_fade_in: true,
            auto_load: false,
            blood_color: BloodColor::default(),
            view_control: ViewControlMode::default(),
            retreat_turn: RetreatTurnMode::default(),
            walk_run_control: WalkRunControlMode::default(),
            brightness_level: PS2_DEFAULT_BRIGHTNESS_LEVEL,
            enable_secondary_physics: false,
            enable_sh2ee_world_fixes: true,
            enable_unlimited_save_slots: false,
            enable_quicksave_autosave: false,
            enable_save_thumbnails: false,
            enable_free_item_orbit: false,
            enable_cutscene_unequip: true,
            enable_foot_ik: false,
            enable_hit_reaction_springs: false,
            enable_corpse_ragdoll: false,
            enable_persistent_blood_decals: false,
            show_low_health_cross: false,
            loading_screen_style: LoadingScreenStyle::default(),
            save_dir_override: None,
        }
    }
}

/// Master version preset collating all enhanced graphics, audio, and camera toggles so players
/// can instantly swap between PS2 Authentic, SH2:EE, and Native Enhanced profiles to compare.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum EnhancedPreset {
    /// Strict 1:1 PlayStation 2 original visuals, audio, and camera behavior.
    Ps2Authentic,
    /// Silent Hill 2: Enhanced Edition (HD textures, soft stencil shadows, lighting fixes, lossless audio).
    Sh2ee,
    /// Full native Rust engine upgrades (4K AI textures, volumetric fog/lighting, PCSS self-shadows, HRTF, wall occlusion, OTS camera).
    #[default]
    NativeEnhanced,
    /// Mixed user-customized combination of individual enhanced toggles.
    Custom,
}

impl EnhancedPreset {
    /// User-facing label for the Enhanced Mode options tab.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Ps2Authentic => "PS2 Authentic (1:1 Original)",
            Self::Sh2ee => "SH2:EE (Enhanced Edition)",
            Self::NativeEnhanced => "Native Enhanced (All Upgrades)",
            Self::Custom => "Custom (Mixed)",
        }
    }

    /// Next selectable preset (skips `Custom`, snapping to the next full version profile).
    pub const fn next_selectable(self) -> Self {
        match self {
            Self::Ps2Authentic => Self::Sh2ee,
            Self::Sh2ee => Self::NativeEnhanced,
            Self::NativeEnhanced | Self::Custom => Self::Ps2Authentic,
        }
    }

    /// Previous selectable preset (skips `Custom`, snapping to the previous full version profile).
    pub const fn prev_selectable(self) -> Self {
        match self {
            Self::Ps2Authentic | Self::Custom => Self::NativeEnhanced,
            Self::Sh2ee => Self::Ps2Authentic,
            Self::NativeEnhanced => Self::Sh2ee,
        }
    }
}
