//! In-Game Options Menu replicating SH2:EE (Enhanced Edition) advanced options architecture.
//! References: `Patches/CustomAdvancedOptions.cpp`, `Patches/OptionsMenuTweaks.cpp`.
//!
//! Modularized into:
//! - `tabs`: Per-tab item display formatting and value adjustment logic (`Video`, `Audio`, `Controls`, `Game`, `Debug`).
//! - `render`: Authentic PS2 `optmenu.c` (`0x45e750`, `0x461600`, `0x45bf10`) screen rasterization and polygon drawing.

mod controller_remap;
pub mod hdr_wizard;
mod hdr_wizard_input;
mod localized_strings;
mod navigation;
mod render;
mod sh2ee_gate;
pub mod subscreens;
mod tabs;
pub mod unsaved_prompt;

pub use hdr_wizard::{
    clear_hdr_wizard_caches, draw_hdr_calibration_wizard, has_custom_wizard_scenes,
    set_custom_wizard_scenes, WizardSceneImage, WizardSceneTriptych, HDR_WIZARD_ROW_COUNT,
};
pub use hdr_wizard_input::{
    handle_hdr_wizard_mouse_click, handle_hdr_wizard_mouse_move, hit_test_hdr_wizard_row,
};
pub use render::{
    draw_options_screen, draw_options_screen_with_options, draw_options_screen_without_arrows,
    draw_polygon, options_pulsing_arrows, options_render_fingerprint,
    options_static_render_fingerprint, OptionsPulsingArrow, OptionsRenderOptions,
};
pub use subscreens::{
    arrow_pulse_alpha, draw_brightness_subscreen, draw_controller_config_subscreen,
    draw_option_arrow, format_ps2_button_mask, format_ps2_button_mask_for_style,
    glyph_prompt_labels, ArrowDir, OptionsSubScreen,
};
pub use unsaved_prompt::{draw_unsaved_changes_prompt, UnsavedPromptChoice};

use sh2_core::config::{AppConfig, AudioPackDetectionStatus, ControllerPreset, EnhancedPreset};

/// PS2 normalized pad bit for `L1` (`SLUS_202.28` `option_mainmain` `0x00210d50`,
/// `Item/otn_option.c:206`, `shPadTrigger(0, 0x10000)`).
pub const PS2_EXTRA_OPTIONS_L1_BIT: u32 = 0x10000;

/// PS2 normalized pad bit for `R1` (`SLUS_202.28` `option_mainmain` `0x00210d50`,
/// `Item/otn_option.c:207`, `shPadTrigger(0, 0x20000)`).
pub const PS2_EXTRA_OPTIONS_R1_BIT: u32 = 0x20000;

/// Simultaneous PS2 `L1 + R1` Extra Options shoulder chord (`0x10000 | 0x20000`) used to unlock
/// Extra Options (`Auto Load`, `Blood Color`, `View Control`, `Retreat Turn`, `Walk/Run Control`)
/// in strict Vanilla PS2 mode.
///
/// Note: `SLUS_202.28` `option_mainmain` (`0x00210d50`, `Item/otn_option.c:206-207`) triggers
/// Extra Options on `L1 || R1` in its original single-column menu; requiring simultaneous
/// `L1 + R1` is an intentional adaptation for this port's tabbed Options UI where single `L1`/`R1`
/// presses switch category tabs.
pub const PS2_EXTRA_OPTIONS_CHORD_MASK: u32 = PS2_EXTRA_OPTIONS_L1_BIT | PS2_EXTRA_OPTIONS_R1_BIT;

/// Lightweight UI representation of a discovered mod package in `mods/` (`SH2-29`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModUiEntry {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub description: String,
    pub override_count: usize,
    pub enabled: bool,
    pub priority: i32,
    pub is_zip: bool,
}

/// High-level Options category tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OptionsTab {
    /// Authentic 10-row SH2/SH2:EE root `O P T I O N S` screen (`Game/Advanced/Control Options` + core settings).
    #[default]
    Root = 7,
    Video = 0,
    Audio = 1,
    Controls = 2,
    Game = 3,
    /// Dedicated collated tab for all enhanced graphics, audio, and camera toggles + 1-click Version Preset.
    Enhanced = 4,
    /// Drag-and-drop mod manager (`SH2-29`).
    Mods = 5,
    Debug = 6,
}

impl OptionsTab {
    pub const ALL: [OptionsTab; 7] = [
        OptionsTab::Video,
        OptionsTab::Audio,
        OptionsTab::Controls,
        OptionsTab::Game,
        OptionsTab::Enhanced,
        OptionsTab::Mods,
        OptionsTab::Debug,
    ];

    pub fn label(&self) -> &'static str {
        match self {
            Self::Root => "OPTIONS",
            Self::Video => "VIDEO & GRAPHICS",
            Self::Audio => "AUDIO & SOUND",
            Self::Controls => "CONTROLS & INPUT",
            Self::Game => "GAMEPLAY & PUZZLES",
            Self::Enhanced => "ENHANCED MODE",
            Self::Mods => "MOD MANAGER",
            Self::Debug => "DEBUG & TESTING",
        }
    }

    pub fn next(&self) -> Self {
        match self {
            Self::Root => Self::Root,
            Self::Video => Self::Audio,
            Self::Audio => Self::Controls,
            Self::Controls => Self::Game,
            Self::Game => Self::Enhanced,
            Self::Enhanced => Self::Mods,
            Self::Mods => Self::Debug,
            Self::Debug => Self::Video,
        }
    }

    pub fn prev(&self) -> Self {
        match self {
            Self::Root => Self::Root,
            Self::Video => Self::Debug,
            Self::Audio => Self::Video,
            Self::Controls => Self::Audio,
            Self::Game => Self::Controls,
            Self::Enhanced => Self::Game,
            Self::Mods => Self::Enhanced,
            Self::Debug => Self::Mods,
        }
    }
}

/// Sound cue produced during options manipulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptionsSoundCue {
    None,
    CursorMove,
    ValueChange,
    ConfirmSave,
    CancelDiscard,
    /// Triggered when the user selects the interactive FMV Cutscene Viewer from the Options menu.
    LaunchFmvViewer,
    /// Triggered when the user selects the Test Rooms launcher from the Options menu.
    LaunchTestRooms,
    /// Triggered when the user selects the Loading Screen Preview from the Options menu.
    LaunchLoadingTest,
}

/// Interactive Options Menu controller.
#[derive(Debug, Clone)]
pub struct OptionsMenu {
    pub active_tab: OptionsTab,
    pub selected_index: usize,
    /// First visible row index when a tab has more than `10` items (`option_font` `0x0021a320`).
    pub scroll_offset: usize,
    /// Working copy of configuration being edited.
    pub draft_config: AppConfig,
    /// Clean copy before current modifications.
    pub original_config: AppConfig,
    /// Has any setting been modified compared to original?
    pub is_dirty: bool,
    /// Discovered host audio output devices (e.g. "Default", "Speakers", "Headphones").
    pub audio_devices: Vec<String>,
    /// Discovered host display monitors (`MonitorHandle::name()`, `SH2-370`).
    pub display_monitors: Vec<String>,
    /// Filesystem detection status for SH2:EE Lossless (`sh2e/sound/`) and Original PS2/PC (`data/sound/`) audio packs (`SH2-59`).
    pub audio_pack_status: AudioPackDetectionStatus,
    /// Active PS2 Options subscreen (`bright_main` / `config_main` / `UnsavedChangesPrompt` / `HdrCalibrationWizard`).
    pub sub_screen: OptionsSubScreen,
    /// Active slider row inside [`OptionsSubScreen::HdrCalibrationWizard`] (`0..=5`, `SH2-97`).
    pub hdr_wizard_row: usize,
    /// Highlighted button inside [`OptionsSubScreen::UnsavedChangesPrompt`] (`SH2-253`).
    pub unsaved_choice: UnsavedPromptChoice,
    /// Active row inside `config_main` (`0` = top preset bar, `1..=13` = 13 actions).
    pub config_row: usize,
    /// Active column on top preset bar of `config_main` (`0=EXIT, 1=Type 1, 2=Type 2, 3=Type 3, 4=RESET`).
    pub config_preset_col: usize,
    /// Frame counter driving pulsing `allow_u/d/l/r` arrows (`frame % 40`).
    pub anim_frame: u32,
    /// Sub-frame 60 Hz accumulator for [`Self::tick`] (`SLUS_202.28` `option_main` `0x002108c0`,
    /// `Item/otn_option.c:50-51`, `shGetDF()`).
    anim_accum: f32,
    /// Discovered mods in `mods/` displayed in the `MOD MANAGER` tab (`SH2-29`).
    pub mods: Vec<ModUiEntry>,
    /// `true` when an external SH2:EE (`sh2e/`) installation was detected on disk (`SH2-256`).
    pub sh2ee_installed: bool,
    /// `true` when `sh2e/movie/credits.bik` is present on disk (`SH2-256`).
    pub sh2ee_credits_bik_present: bool,
    /// `true` when `sh2e/effect/footmark.tbn2` is present on disk (`SH2-76`).
    pub sh2ee_footmark_present: bool,
    /// Optional parsed preferences from `<game_root>/d3d8.ini` (`SH2-256`).
    pub sh2ee_d3d8_ini_prefs: Option<sh2_assets::Sh2eeD3d8IniPrefs>,
    /// Dynamic summary of detected `sh2e/` sub-packs for Credits & Options UI (`SH2-302`).
    pub sh2ee_pack_summary: Option<String>,
    /// Optional localized `option_msg_<lang>.mes` table (`SH2-263`).
    pub localized_messages: Option<std::sync::Arc<sh2_assets::formats::mes::MessageTable>>,
    /// Whether the authentic PS2 `L1+R1` Extra Options chord (`option_mainmain` `0x00210d50`,
    /// `Item/otn_option.c:206-209`) has been triggered in strict Vanilla PS2 mode (`SH2-288`).
    pub extra_options_unlocked: bool,
}

impl OptionsMenu {
    pub fn new(config: AppConfig) -> Self {
        Self::new_with_audio_packs(config, AudioPackDetectionStatus::default())
    }

    pub fn new_with_audio_packs(
        config: AppConfig,
        audio_pack_status: AudioPackDetectionStatus,
    ) -> Self {
        Self {
            active_tab: OptionsTab::Root,
            selected_index: 0,
            scroll_offset: 0,
            draft_config: config.clone(),
            original_config: config,
            is_dirty: false,
            audio_devices: vec!["Default (System)".into()],
            display_monitors: vec!["Auto (Primary)".into()],
            audio_pack_status,
            sub_screen: OptionsSubScreen::None,
            hdr_wizard_row: 0,
            unsaved_choice: UnsavedPromptChoice::SaveAndApply,
            config_row: 0,
            config_preset_col: 1,
            anim_frame: 0,
            anim_accum: 0.0,
            mods: Vec::new(),
            sh2ee_installed: true,
            sh2ee_credits_bik_present: false,
            sh2ee_footmark_present: true,
            sh2ee_d3d8_ini_prefs: None,
            sh2ee_pack_summary: None,
            localized_messages: None,
            extra_options_unlocked: false,
        }
    }

    /// Returns `true` when the active draft config matches strict 1:1 Vanilla PS2 mode
    /// ([`EnhancedPreset::Ps2Authentic`]).
    #[must_use]
    pub fn is_strict_vanilla_ps2_mode(&self) -> bool {
        self.draft_config.detect_enhanced_preset() == EnhancedPreset::Ps2Authentic
    }

    /// Returns `true` when PS2 Extra Options (`Auto Load`, `Blood Color`, `View Control`,
    /// `Retreat Turn`, `Walk/Run Control`) are unlocked and editable in the `Game` options tab.
    ///
    /// In strict Vanilla PS2 mode, Extra Options are gated behind the authentic `L1+R1` chord
    /// (`SLUS_202.28` `option_mainmain` `0x00210d50`, `Item/otn_option.c:206-209, 455-471`).
    /// Outside strict Vanilla mode (`Sh2ee` / `NativeEnhanced` / `Custom`), they remain
    /// directly accessible.
    #[must_use]
    pub fn are_extra_options_visible(&self) -> bool {
        !self.is_strict_vanilla_ps2_mode() || self.extra_options_unlocked
    }

    /// Evaluates the authentic PS2 `L1 + R1` (`0x10000 | 0x20000`) shoulder chord
    /// (`SLUS_202.28` `option_mainmain` `0x00210d50`, `Item/otn_option.c:206-209`).
    ///
    /// When both `L1` and `R1` are held simultaneously and Extra Options are not yet unlocked,
    /// unlocks Extra Options and returns [`OptionsSoundCue::ValueChange`].
    pub fn try_unlock_extra_options_chord(&mut self, held_ps2_bits: u32) -> OptionsSoundCue {
        if (held_ps2_bits & PS2_EXTRA_OPTIONS_CHORD_MASK) == PS2_EXTRA_OPTIONS_CHORD_MASK
            && !self.extra_options_unlocked
        {
            self.extra_options_unlocked = true;
            return OptionsSoundCue::ValueChange;
        }
        OptionsSoundCue::None
    }

    /// Sets the localized `option_msg_<lang>.mes` table used when rendering Options (`SH2-263`).
    pub fn set_localized_messages(
        &mut self,
        messages: Option<std::sync::Arc<sh2_assets::formats::mes::MessageTable>>,
    ) {
        self.localized_messages = messages;
    }

    /// Populates the discovered mod list for the `MOD MANAGER` tab (`SH2-29`).
    pub fn set_mods(&mut self, mods: Vec<ModUiEntry>) {
        self.mods = mods;
        if self.active_tab == OptionsTab::Mods {
            let count = self.item_count();
            if self.selected_index >= count {
                self.selected_index = count.saturating_sub(1);
            }
        }
    }

    /// Synchronizes current `self.mods` enabled states and load-order priorities into `draft_config.mods`.
    pub(crate) fn sync_mods_to_draft_config(&mut self) {
        let len = self.mods.len() as i32;
        self.draft_config.mods.entries.clear();
        for (idx, m) in self.mods.iter_mut().enumerate() {
            // Higher priority = earlier in list (top = highest)
            m.priority = len - idx as i32;
            self.draft_config
                .mods
                .set_mod_state(m.id.clone(), m.enabled, m.priority);
        }
        self.is_dirty = self.draft_config != self.original_config;
    }

    /// Moves the currently selected mod up (`delta < 0`) or down (`delta > 0`) in load order.
    pub fn move_selected_mod(&mut self, delta: i32) -> OptionsSoundCue {
        if self.active_tab != OptionsTab::Mods || self.mods.len() < 2 {
            return OptionsSoundCue::None;
        }
        let idx = self.selected_index;
        if idx >= self.mods.len() {
            return OptionsSoundCue::None;
        }
        if delta < 0 && idx > 0 {
            self.mods.swap(idx, idx - 1);
            self.selected_index = idx - 1;
            self.sync_mods_to_draft_config();
            return OptionsSoundCue::ValueChange;
        }
        if delta > 0 && idx + 1 < self.mods.len() {
            self.mods.swap(idx, idx + 1);
            self.selected_index = idx + 1;
            self.sync_mods_to_draft_config();
            return OptionsSoundCue::ValueChange;
        }
        OptionsSoundCue::None
    }

    /// Advances the options animation frame counter by one 60 Hz tick (for pulsing `allow_u/d/l/r`
    /// arrows in deterministic unit tests).
    pub fn tick_frame(&mut self) {
        self.anim_frame = self.anim_frame.wrapping_add(1);
    }

    /// Advances `anim_frame` at the authentic PS2 60 Hz rate (`SLUS_202.28` `option_main`
    /// `0x002108c0`, `Item/otn_option.c:50-51`, `_DAT_011b6a7c += (float)shGetDF()`) so the
    /// 40-frame `allow_l`/`allow_r` pulse runs at 1.5 Hz regardless of host display refresh rate.
    pub fn tick(&mut self, dt_sec: f32) {
        self.anim_accum += dt_sec.clamp(0.0, 0.1) * 60.0;
        let steps = self.anim_accum.floor() as u32;
        if steps > 0 {
            self.anim_accum -= steps as f32;
            self.anim_frame = self.anim_frame.wrapping_add(steps);
        }
    }

    /// Opens a PS2 Options subscreen (`bright_main`, `config_main`, or `position_main`).
    pub fn open_sub_screen(&mut self, sub: OptionsSubScreen) {
        self.sub_screen = sub;
        if sub == OptionsSubScreen::ControllerConfig {
            self.config_row = 0;
            self.config_preset_col = match self.draft_config.controls.ps2_bindings.preset {
                ControllerPreset::Type1 => 1,
                ControllerPreset::Type2 => 2,
                ControllerPreset::Type3 => 3,
            };
        }
    }
}

#[cfg(test)]
mod tests;
