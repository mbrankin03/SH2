//! Title screen and main menu state machine (`SLUS_202.28` `Event/title.c` `0x001c0b00..0x001c4740`
//! and retail PC `sh2pc.exe` `0x00495520..0x00498d80`).

mod input;
mod mouse;

use super::boot::{BootProfile, BootSequenceState};
use super::types::{
    LaunchTarget, MainMenuOption, MenuSoundCue, SaveAvailability, TestRoomKind, TitlePhase,
};
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::scenario::ScenarioKind;

/// Attract-mode idle timeout in seconds (`titleInit` `0x001c1260` / `sh2pc` `0x00496f62`,
/// `0x42700000` = `60.0f`).
pub const TITLE_ATTRACT_TIMEOUT_SECS: f32 = 60.0;

/// Title screen fade-in and fade-out duration in seconds (`titleFadeIn` `0x001c1880`,
/// `titleFadeOut` `0x001c30d0`, `titleFadeOutNewGame` `0x001c2ec0`, `0x40000000` = `2.0f`).
pub const TITLE_FADE_DURATION_SECS: f32 = 2.0;

/// Idle selection pulse phase increment per 30 Hz frame (`Event/title.c` `_DAT_0116d964`,
/// `sh2pc` `0x006ad7b0` = `0.06981317f` = `4°` = `π/45` rad/frame).
pub const TITLE_IDLE_PULSE_RAD_PER_30HZ: f32 = 0.069_813_17;

/// Confirm-blink phase increment per 30 Hz frame during `titleFadeOut` (`0x001c30d0` /
/// `sh2pc` `0x00498bd8`, `0x006a14e4` = `1.5707964f` = `π/2` rad/frame).
pub const TITLE_CONFIRM_BLINK_RAD_PER_30HZ: f32 = std::f32::consts::FRAC_PI_2;

/// Ordered Action difficulty rows matching `sh2pc.exe` `titleGetBattleLevelFromCursor`
/// (`0x00495b70`: cursor 1 = Hard, 2 = Normal, 3 = Easy, 4 = Beginner).
pub const ACTION_DIFFICULTY_ROWS: [ActionDifficulty; 4] = [
    ActionDifficulty::Hard,
    ActionDifficulty::Normal,
    ActionDifficulty::Easy,
    ActionDifficulty::Beginner,
];

/// Ordered visible Riddle difficulty rows matching `SLUS_202.28` `titleGetRiddleLevelFromCursor`
/// (`0x001c2e30`) & `sh2pc.exe` (`0x00495bf0`: cursor 1 = Hard, 2 = Normal, 3 = Easy).
/// Extra Riddle is unlocked silently on New Game start via [`super::types::resolve_effective_riddle`] (`0x0048aa20`).
pub const RIDDLE_DIFFICULTY_ROWS: [RiddleDifficulty; 3] = [
    RiddleDifficulty::Hard,
    RiddleDifficulty::Normal,
    RiddleDifficulty::Easy,
];

/// Title state machine coordinator (`Event/title.c` + `logo.c` + `sh2pc.exe` `0x00498d80`).
#[derive(Debug, Clone)]
pub struct TitleStateMachine {
    pub phase: TitlePhase,
    pub main_menu_index: usize,
    pub scenario_index: usize,
    pub action_difficulty: ActionDifficulty,
    pub riddle_difficulty: RiddleDifficulty,
    pub selected_scenario: ScenarioKind,
    /// Currently selected test room / sandbox stage.
    pub selected_test_room: TestRoomKind,
    /// Target session mode (`Campaign` vs `TestRoom`) resolved when entering `TransitionToGame` (`SH2-112`).
    pub launch_target: LaunchTarget,
    pub test_room_index: usize,
    /// Visual fade opacity: `0.0` (fully black) to `1.0` (fully visible).
    pub fade_alpha: f32,
    /// Fade rate in alpha/second (`1.0 / TITLE_FADE_DURATION_SECS` = `0.5` for 2.0s fade).
    pub fade_speed: f32,
    pub is_fading_in: bool,
    pub is_fading_out: bool,
    /// Boot logo sequence state (`logo.c` `0x0020c910..0x0020d220` / `sh2pc` `0x00405e80`).
    pub boot_sequence: BootSequenceState,
    /// Optional override allowing skip input during `BootProfile::Ps2Original` (`false` = strict 1:1 `logo.c`).
    pub allow_ps2_boot_skip: bool,
    /// Legacy timer for splash screen duration in seconds.
    pub splash_timer: f32,
    /// Continuous elapsed time in seconds across all title phases (drives `StartPrompt` pulse).
    pub elapsed_timer: f32,
    /// Attract-mode idle countdown in seconds (`_DAT_0116d95c`, initialized to `60.0f`).
    pub attract_timer: f32,
    /// Set to `true` when `attract_timer` reaches `0.0` in `MainMenu` (`titleExit` -> OP movie).
    pub attract_movie_requested: bool,
    /// Selection pulse / confirm-blink angle in radians (`_DAT_0116d964` / `DAT_0094d554`).
    pub pulse_phase_rad: f32,
    /// Save-data availability governing `LOAD` / `CONTINUE` slot visibility (`titleCreateMainMenu`).
    pub save_availability: SaveAvailability,
    /// Whether to append retail PC `MOVIES` (`0x16`) and `EXIT` (`0x15`) main-menu slots.
    pub include_pc_menu_slots: bool,
    /// Riddle clear bitmask (`bit 0 = Easy, bit 1 = Normal, bit 2 = Hard, bit 3 = Extra`) for
    /// `sh2pc.exe` `0x0048aa20` Extra Riddle unlock.
    pub riddle_clear_mask: u8,
    /// Alternate Extra Riddle toggle bit (`DAT_01dbbf85 & 1` at `0x0048aa20`).
    pub extra_riddle_toggle_bit: bool,
    /// Cursor index in [`TitlePhase::ExitConfirm`]: `0 = Yes`, `1 = No` (defaults to `1 = No`).
    pub exit_confirm_index: usize,
    /// Set to `true` when the user confirms `Yes` on [`TitlePhase::ExitConfirm`]; `sh2-app` exits cleanly.
    pub exit_requested: bool,
    /// Active FMV step inside [`TitlePhase::Credits`] (`SH2-256`).
    pub credits_movie_step: u8,
    /// Highlighted row index inside [`TitlePhase::Credits`] chooser (`0..CreditsMenuOption::ALL.len()`).
    pub credits_menu_index: usize,
    /// Active sub-view inside [`TitlePhase::Credits`] (chooser menu, attribution text, or FMV playback).
    pub credits_sub_view: super::types::CreditsSubView,
    /// Queued credits/ending FMV launched once the `CREDITS` modal finishes fading out (`SH2-256`).
    pub pending_credits_movie: Option<super::types::CreditsMenuOption>,
    /// `true` when `sh2e/movie/credits.bik` is detected on disk (`SH2-256`).
    pub sh2ee_credits_available: bool,
    /// `true` when a 4K VSR upscaled `credits` MP4 is detected on disk (`SH2-256`).
    pub vsr_4k_credits_available: bool,
    /// Last audio cue emitted by state change.
    pub pending_audio_cue: MenuSoundCue,
    /// Active UI aspect-ratio layout mode (`SH2-512`, default `Authentic4x3Pillarbox`).
    pub ui_layout_mode: crate::layout::UiAspectLayoutMode,
}

impl Default for TitleStateMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl TitleStateMachine {
    /// Initialize title screen matching retail PC `sh2pc.exe` (`0x00405e80` boot logos) + `titleInit` (`0x001c1260`).
    pub fn new() -> Self {
        Self {
            phase: TitlePhase::SplashIntro,
            main_menu_index: 0,
            scenario_index: 0,
            action_difficulty: ActionDifficulty::Normal,
            riddle_difficulty: RiddleDifficulty::Normal,
            selected_scenario: ScenarioKind::LetterFromSilentHeaven,
            selected_test_room: TestRoomKind::ObservationDeck,
            launch_target: LaunchTarget::TestRoom(TestRoomKind::ObservationDeck),
            test_room_index: 0,
            fade_alpha: 0.0,
            fade_speed: 1.0 / TITLE_FADE_DURATION_SECS,
            is_fading_in: true,
            is_fading_out: false,
            boot_sequence: BootSequenceState::new(BootProfile::RetailPc),
            allow_ps2_boot_skip: false,
            splash_timer: 0.0,
            elapsed_timer: 0.0,
            attract_timer: TITLE_ATTRACT_TIMEOUT_SECS,
            attract_movie_requested: false,
            pulse_phase_rad: 0.0,
            save_availability: SaveAvailability::None,
            include_pc_menu_slots: true,
            riddle_clear_mask: 0,
            extra_riddle_toggle_bit: false,
            exit_confirm_index: 1,
            exit_requested: false,
            credits_movie_step: 0,
            credits_menu_index: 0,
            credits_sub_view: super::types::CreditsSubView::ChooserMenu,
            pending_credits_movie: None,
            sh2ee_credits_available: false,
            vsr_4k_credits_available: false,
            pending_audio_cue: MenuSoundCue::None,
            ui_layout_mode: crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
        }
    }

    /// Updates save-data availability (`mcStartCheck2()` -> `titleCreateMainMenu` `0x001c1a90`)
    /// and clamps `main_menu_index` to the valid slot range.
    pub fn set_save_availability(&mut self, availability: SaveAvailability) {
        self.save_availability = availability;
        let slots = self.visible_main_menu_options();
        if self.main_menu_index >= slots.len() {
            self.main_menu_index = availability
                .default_cursor_index()
                .min(slots.len().saturating_sub(1));
        }
    }

    /// Returns the ordered main-menu options currently visible for [`Self::save_availability`].
    #[must_use]
    pub fn visible_main_menu_options(&self) -> Vec<MainMenuOption> {
        self.save_availability
            .visible_slots(self.include_pc_menu_slots)
    }

    /// Returns the currently highlighted [`MainMenuOption`], defaulting to `NewGame`.
    #[must_use]
    pub fn selected_main_menu_option(&self) -> MainMenuOption {
        let slots = self.visible_main_menu_options();
        slots
            .get(self.main_menu_index)
            .copied()
            .unwrap_or(MainMenuOption::NewGame)
    }

    /// Computes the authentic PS2/PC cosine pulse intensity in `[128, 254]` (`_DAT_0116d960` =
    /// `cos(phase) * 63.0f + 191.0f`, `Event/title.c` `0x001c1e40` / `0x001c30d0`).
    #[must_use]
    pub fn selection_pulse_u8(&self) -> u8 {
        (self.pulse_phase_rad.cos() * 63.0 + 191.0).clamp(128.0, 254.0) as u8
    }

    /// Computes normalized selection pulse alpha in `[0.502, 1.0]`.
    #[must_use]
    pub fn selection_pulse_alpha(&self) -> f32 {
        self.selection_pulse_u8() as f32 / 255.0
    }

    /// Advance menu timers, boot logos, attract countdown, pulse/confirm-blink, and fades.
    pub fn tick(&mut self, dt: f32) {
        let dt = dt.max(0.0);
        self.pending_audio_cue = MenuSoundCue::None;
        self.elapsed_timer += dt;

        // Advance selection pulse (idle 4°/frame @ 30 Hz) or confirm blink (90°/frame @ 30 Hz).
        let frames_30hz = dt * 30.0;
        let phase_step = if self.phase == TitlePhase::TransitionToGame && self.is_fading_out {
            TITLE_CONFIRM_BLINK_RAD_PER_30HZ
        } else {
            TITLE_IDLE_PULSE_RAD_PER_30HZ
        };
        self.pulse_phase_rad =
            (self.pulse_phase_rad + phase_step * frames_30hz).rem_euclid(std::f32::consts::TAU);

        // Boot logo sequence (`logo.c` 0x0020c910..0x0020d220 / `sh2pc` 0x00405e80)
        if self.phase == TitlePhase::SplashIntro {
            self.splash_timer += dt;
            let done = self.boot_sequence.tick(dt);
            self.fade_alpha = self.boot_sequence.alpha;
            if done {
                self.phase = TitlePhase::TitleLogo;
                self.start_fade_in();
            }
            return;
        }

        // Standard 2.0s fade-in / fade-out (`titleFadeIn` 0x001c1880, `titleFadeOut` 0x001c30d0)
        if self.is_fading_in {
            self.fade_alpha = (self.fade_alpha + self.fade_speed * dt).min(1.0);
            if self.fade_alpha >= 1.0 {
                self.is_fading_in = false;
            }
        } else if self.is_fading_out {
            self.fade_alpha = (self.fade_alpha - self.fade_speed * dt).max(0.0);
            if self.fade_alpha <= 0.0 {
                self.is_fading_out = false;
                self.on_fade_out_complete();
            }
        } else if self.phase != TitlePhase::TransitionToGame {
            self.fade_alpha = 1.0;
        }

        // 60.0s attract-mode timeout (`_DAT_0116d95c` in `titleMainSelect`/`Scenario`/`Battle`/`Riddle`).
        // Guard with `!self.attract_movie_requested` so completing the `titleExit` (`0x001c3300`)
        // fade-out does not immediately re-trigger `start_fade_out()` in an infinite flicker loop.
        match self.phase {
            TitlePhase::MainMenu
            | TitlePhase::ScenarioSelect
            | TitlePhase::ActionDifficultySelect
            | TitlePhase::RiddleDifficultySelect
                if !self.is_fading_in && !self.is_fading_out && !self.attract_movie_requested =>
            {
                self.attract_timer -= dt;
                if self.attract_timer <= 0.0 {
                    if self.phase == TitlePhase::MainMenu {
                        self.attract_timer = 0.0;
                        self.attract_movie_requested = true;
                        self.start_fade_out();
                    } else {
                        // `titleBacktoMainMenuFromLevelMenu` (0x001c29a0)
                        self.phase = TitlePhase::MainMenu;
                        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                        self.pending_audio_cue = MenuSoundCue::Cancel;
                    }
                }
            }
            _ => {}
        }
    }

    /// Trigger smooth 2.0s fade out (`titleFadeOut` `0x001c30d0`).
    pub fn start_fade_out(&mut self) {
        self.start_fade_out_duration(TITLE_FADE_DURATION_SECS);
    }

    /// Trigger smooth fade out over `duration_secs` (e.g. `CREDITS` -> FMV transition).
    pub fn start_fade_out_duration(&mut self, duration_secs: f32) {
        self.is_fading_out = true;
        self.is_fading_in = false;
        self.fade_speed = 1.0 / duration_secs.max(0.05);
    }

    /// Trigger smooth 2.0s fade in (`titleFadeIn` `0x001c1880`).
    pub fn start_fade_in(&mut self) {
        self.start_fade_in_duration(TITLE_FADE_DURATION_SECS);
    }

    /// Trigger smooth fade in over `duration_secs` (e.g. `otn_option.c` `fade_in` `0x002170c0`).
    pub fn start_fade_in_duration(&mut self, duration_secs: f32) {
        self.is_fading_in = true;
        self.is_fading_out = false;
        self.fade_alpha = 0.0;
        self.fade_speed = 1.0 / duration_secs.max(0.05);
    }

    /// Transitions immediately to `phase` at full opacity (`fade_alpha = 1.0`), clearing any active fade flags.
    pub fn show_phase_immediately(&mut self, phase: TitlePhase) {
        self.phase = phase;
        self.fade_alpha = 1.0;
        self.is_fading_in = false;
        self.is_fading_out = false;
        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
        self.attract_movie_requested = false;
    }

    fn on_fade_out_complete(&mut self) {
        match self.phase {
            TitlePhase::SplashIntro => {
                self.phase = TitlePhase::TitleLogo;
                self.start_fade_in();
            }
            TitlePhase::MainMenu if self.attract_movie_requested => {
                // `titleExit` (`0x001c3300`) fade-out finished -> smoothly fade in `open.bik`
                // from black (no 1-frame bright menu flash and no stuck black scrim).
                self.start_fade_in_duration(0.6);
            }
            TitlePhase::Credits => {
                self.credits_movie_step = 0;
                if let Some(choice) = self.pending_credits_movie.take() {
                    self.credits_sub_view = super::types::CreditsSubView::PlayingMovie { choice };
                    self.start_fade_in_duration(0.6);
                } else {
                    self.credits_sub_view = super::types::CreditsSubView::ChooserMenu;
                    self.start_fade_in_duration(0.45);
                }
            }
            TitlePhase::TransitionToGame => {
                self.fade_alpha = 0.0;
            }
            _ => {
                self.fade_alpha = 1.0;
            }
        }
    }
}
