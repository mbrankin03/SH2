//! Interactive Main Menu overlay and options presenter.
//! Integrates `TitleStateMachine` and `OptionsMenu` into the interactive render loop.

mod input;
mod mouse;
mod options_flow;
mod overlay;
#[cfg(test)]
mod tests;

use sh2_core::config::{AppConfig, AudioPackDetectionStatus};
use sh2_ui::menu::{LaunchTarget, TitlePhase, TitleStateMachine};
use sh2_ui::options::OptionsMenu;
use sh2_ui::pause::PauseMenu;
use sh2_ui::LoadingScreen;
use std::path::{Path, PathBuf};

/// Outcome of advancing a single frame of the title-to-game [`LoadingScreen`] transition (`SH2-75`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LoadingTransitionStep {
    /// `true` once the loading screen has rendered at least one frame and the caller should
    /// preload target room assets (`.map`, `.cld`, `.cam`, GPU bind groups) before calling
    /// [`LoadingScreen::mark_completed`].
    pub needs_room_preload: bool,
    /// `Some(is_right)` when a new footstep print was stamped on this tick (`FUN_00406be0`).
    pub footstep_spawned: Option<bool>,
    /// `true` on the frame that transitions cleanly into `in_game_active = true`.
    pub entered_game: bool,
}

/// App-level menu manager coordinating title sequence, scenario selection, pause menu, and settings persistence.
#[derive(Debug)]
pub struct AppMenuController {
    pub title_sm: TitleStateMachine,
    pub options_menu: OptionsMenu,
    pub pause_menu: PauseMenu,
    pub config_path: PathBuf,
    /// Resolved save directory (`~/Documents/Silent Hill 2/saves`, Android app files dir, or override).
    pub save_dir: PathBuf,
    /// Has the user completed title sequence and transitioned to in-game world?
    pub in_game_active: bool,
    /// Flag indicating that configuration was committed and needs to be applied by the engine loop.
    pub config_applied_pending: Option<AppConfig>,
    /// Lightweight audio-only live preview pending from Audio tab / volume slider adjustments (`SH2-253`).
    /// Never triggers window, VSync, resolution, or texture reloads.
    pub audio_preview_pending: Option<sh2_core::config::AudioOptions>,
    /// Revision counter bumped whenever interactive menu selections or phases change.
    pub revision: u64,
    /// Detected filesystem status for SH2:EE Lossless (`sh2e/sound/`) and Original PS2/PC (`data/sound/`) audio packs (`SH2-59`).
    pub audio_pack_status: AudioPackDetectionStatus,
    /// Layered Virtual File System (`mods/ -> sh2e/ -> data/`) built from `config.mods` (`SH2-29`).
    pub mod_vfs: std::sync::Arc<sh2_assets::ModVfs>,
    /// One-shot boot auto-load arm (`SLUS_202.28` `Item/otn_option.c` `0x00210d50`, `DAT_0122b394`):
    /// when `game.auto_load` is `true` and a valid save exists on startup, entering `MainMenu`
    /// automatically triggers `Continue` once (`SH2-253`).
    pub auto_load_armed: bool,
    /// Pause -> Options fade-in / fade-out scrim alpha (`1.0` = solid black, `0.0` = visible;
    /// `SLUS_202.28` `Item/otn_option.c` `fade_in` `0x002170c0` / `fade_out` `0x00217120`, `1.0` s).
    pub pause_options_fade_alpha: f32,
    /// True while Pause -> Options is fading to black (`fade_out` `0x00217120`) before returning
    /// `pause_menu.sub_phase` to [`sh2_ui::pause::PauseSubPhase::Main`].
    pub pause_options_closing: bool,
    /// Held keyboard `[KeyQ, KeyE]` state (mirroring PS2 `L1` / `R1`) for unlocking Extra Options
    /// via simultaneous `Q + E` in strict `Ps2Authentic` mode (`SH2-288`).
    pub held_extra_chord_keys: [bool; 2],
}

impl AppMenuController {
    fn build_mod_vfs(
        resolver: &sh2_assets::AssetPathResolver,
        cfg: &AppConfig,
    ) -> (std::sync::Arc<sh2_assets::ModVfs>, Vec<sh2_ui::ModUiEntry>) {
        let discovered = sh2_assets::discover_mods(
            &resolver.resolve_mods_dir(),
            &cfg.mods.as_discovery_tuples(),
        );
        let mod_entries: Vec<sh2_ui::ModUiEntry> = discovered
            .iter()
            .map(|m| sh2_ui::ModUiEntry {
                id: m.id.clone(),
                name: m.metadata.name.clone(),
                author: m.metadata.author.clone(),
                version: m.metadata.version.clone(),
                description: m.metadata.description.clone(),
                override_count: m.overrides.len(),
                enabled: m.enabled,
                priority: m.priority,
                is_zip: m.source.is_zip(),
            })
            .collect();
        let sh2ee_active = cfg.sh2ee_effectively_enabled(resolver.has_sh2ee_install());
        let vfs = std::sync::Arc::new(
            sh2_assets::ModVfs::from_packages(
                &discovered,
                resolver.sh2e_dir.clone(),
                resolver.data_dir.clone(),
            )
            .with_sh2ee_enabled(sh2ee_active),
        );
        (vfs, mod_entries)
    }

    /// Rebuilds [`Self::mod_vfs`] from the active `mods/` directory and `cfg.mods` state.
    pub fn rebuild_mod_vfs(&mut self, cfg: &AppConfig) {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        let (vfs, _) = Self::build_mod_vfs(&resolver, cfg);
        self.mod_vfs = vfs;
    }

    /// Loads `etc/message/option_msg_<lang>.mes` for `cfg.game.language` and binds it to
    /// [`OptionsMenu::localized_messages`] (and [`PauseMenu`] for non-English languages) (`SH2-263`).
    pub fn refresh_option_messages(&mut self, cfg: &AppConfig) {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        let fallback_root =
            PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
        let roots = [resolver.game_root.as_path(), fallback_root.as_path()];
        let prefer_sh2ee = cfg.game.enable_sh2ee_world_fixes;
        let table = sh2_assets::formats::mes::load_localized_mes_table(
            &roots,
            "etc/message/option_msg_e.mes",
            cfg.game.language.code(),
            prefer_sh2ee,
        )
        .map(std::sync::Arc::new);
        self.options_menu.set_localized_messages(table.clone());
        if cfg.game.language == sh2_core::config::GameLanguage::English {
            self.pause_menu.localized_option_messages = None;
            self.pause_menu.localized_mc_messages = None;
        } else {
            self.pause_menu.localized_option_messages = table;
            self.pause_menu.localized_mc_messages =
                sh2_assets::formats::mes::load_localized_mes_table(
                    &roots,
                    "etc/message/m_card_x_msg_e.mes",
                    cfg.game.language.code(),
                    prefer_sh2ee,
                )
                .map(std::sync::Arc::new);
        }
    }
    /// Initialize with a configuration file path (e.g. `config.json`), scanning the active game root for audio packs.
    pub fn new<P: AsRef<Path>>(config_path: P) -> Self {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        let status = AudioPackDetectionStatus::detect_from_root(&resolver.game_root);
        // In test environments where no retail/sh2e assets exist on disk at `resolver.game_root`,
        // default to both packs present unless explicitly overridden via `new_with_audio_packs`.
        let effective_status = if !status.sh2ee_lossless_present && !status.ps2_original_present {
            AudioPackDetectionStatus::default()
        } else {
            status
        };
        Self::new_with_audio_packs(config_path, effective_status)
    }

    /// Initialize with a configuration file path and an explicit [`AudioPackDetectionStatus`].
    pub fn new_with_audio_packs<P: AsRef<Path>>(
        config_path: P,
        audio_pack_status: AudioPackDetectionStatus,
    ) -> Self {
        let path = config_path.as_ref().to_path_buf();
        let loaded_config = AppConfig::load_from_file(&path);
        let mut options_menu =
            OptionsMenu::new_with_audio_packs(loaded_config.clone(), audio_pack_status);
        let resolver = sh2_assets::AssetPathResolver::resolve();
        let (mod_vfs, mod_entries) = Self::build_mod_vfs(&resolver, &loaded_config);
        options_menu.set_mods(mod_entries);
        let mut title_sm = TitleStateMachine::new();
        title_sm.action_difficulty = loaded_config.game.action_difficulty;
        title_sm.riddle_difficulty = loaded_config.game.riddle_difficulty;
        let save_dir = crate::save_paths::resolve_save_dir(&path, &loaded_config);
        let repo = sh2_core::campaign::SaveSlotRepository::new(&save_dir);
        let has_saves = !repo
            .scan_slots(
                loaded_config.game.enable_unlimited_save_slots,
                loaded_config.game.enable_quicksave_autosave,
            )
            .is_empty();
        if has_saves {
            title_sm.set_save_availability(sh2_ui::menu::SaveAvailability::LoadAndContinue);
        }
        let pause_menu = PauseMenu::new();

        let mut ctrl = Self {
            title_sm,
            options_menu,
            pause_menu,
            config_path: path,
            save_dir,
            in_game_active: false,
            config_applied_pending: None,
            audio_preview_pending: None,
            revision: 0,
            audio_pack_status,
            mod_vfs,
            auto_load_armed: loaded_config.game.auto_load && has_saves,
            pause_options_fade_alpha: 0.0,
            pause_options_closing: false,
            held_extra_chord_keys: [false; 2],
        };
        ctrl.refresh_option_messages(&loaded_config);
        ctrl
    }

    /// Re-resolves [`Self::save_dir`] from `cfg` and `self.config_path`.
    pub fn refresh_save_dir(&mut self, cfg: &AppConfig) {
        self.save_dir = crate::save_paths::resolve_save_dir(&self.config_path, cfg);
    }

    /// Returns the path of the primary campaign save slot file inside [`Self::save_dir`].
    #[must_use]
    pub fn save_slot_path(&self) -> PathBuf {
        sh2_core::campaign::SaveSlotRepository::new(&self.save_dir).slot_path(0, 0)
    }

    /// Updates the detected audio pack status on both the controller and the nested `OptionsMenu`.
    pub fn set_audio_pack_status(&mut self, status: AudioPackDetectionStatus) {
        self.audio_pack_status = status;
        self.options_menu.set_audio_pack_status(status);
    }

    /// Resolves the active concrete [`sh2_core::AudioPackPreference`] (`Sh2eeLossless` or `Ps2Original`)
    /// based on the user's configured preference (`Auto`, `Sh2eeLossless`, `Ps2Original`) and detected packs.
    pub fn resolved_audio_pack_source(&self) -> sh2_core::AudioPackPreference {
        self.audio_pack_status
            .resolve_source(self.options_menu.original_config.audio.audio_pack_source)
    }

    /// Process per-frame animations and fade transitions.
    pub fn tick(&mut self, dt: f32) {
        if !self.in_game_active {
            let prev_phase = self.title_sm.phase;
            self.title_sm.tick(dt);
            if self.title_sm.phase == TitlePhase::OptionsMenu {
                self.options_menu.tick_frame();
            }
            if self.title_sm.phase != prev_phase {
                self.revision = self.revision.wrapping_add(1);
            }
            // `SLUS_202.28` `Item/otn_option.c` `0x00210d50` (`DAT_0122b394` Auto Load):
            // on first entry to `MainMenu` with `game.auto_load == true` and valid save slots,
            // automatically select `Continue` and transition to loading the latest save (`SH2-253`).
            if self.auto_load_armed && self.title_sm.phase == TitlePhase::MainMenu {
                self.auto_load_armed = false;
                if matches!(
                    self.title_sm.save_availability,
                    sh2_ui::menu::SaveAvailability::LoadAndContinue
                ) {
                    self.title_sm.launch_target = LaunchTarget::Campaign {
                        scenario: self.title_sm.selected_scenario,
                        is_continue: true,
                    };
                    self.title_sm.phase = TitlePhase::TransitionToGame;
                    self.title_sm.start_fade_out();
                    self.revision = self.revision.wrapping_add(1);
                }
            }
            if self.title_sm.phase == TitlePhase::TransitionToGame
                && (self.title_sm.fade_alpha <= 0.05 || !self.title_sm.is_fading_out)
            {
                self.complete_game_transition();
            }
        }
    }

    /// Immediately completes an active [`TitlePhase::TransitionToGame`] handoff into gameplay
    /// once [`sh2_ui::LoadingScreen::transition_ready`] is `true` (or when instant transitions are
    /// enabled), clearing title fade state so the loading screen cannot re-instantiate in a loop.
    pub fn complete_game_transition(&mut self) {
        if !self.in_game_active && self.title_sm.phase == TitlePhase::TransitionToGame {
            self.in_game_active = true;
            self.title_sm.fade_alpha = 0.0;
            self.title_sm.is_fading_out = false;
            self.title_sm.is_fading_in = false;
            self.revision = self.revision.wrapping_add(1);
            tracing::info!(
                "Title sequence complete. Launching scenario: {:?}, Action: {:?}, Riddle: {:?}",
                self.title_sm.selected_scenario,
                self.title_sm.action_difficulty,
                self.title_sm.riddle_difficulty
            );
        }
    }

    /// Advances Pause -> Options `1.0` s fade-in/fade-out (`fade_in` `0x002170c0` / `fade_out`
    /// `0x00217120`) and the 40-frame `allow_l`/`allow_r` arrow pulse counter while Pause -> Options
    /// is active.
    pub fn tick_in_game_options(&mut self, dt: f32) {
        if !self.pause_menu.is_open
            || self.pause_menu.sub_phase != sh2_ui::pause::PauseSubPhase::InOptionsMenu
        {
            return;
        }
        self.options_menu.tick_frame();
        let dt_clamped = dt.clamp(0.0, 0.1);
        if self.pause_options_closing {
            self.pause_options_fade_alpha = (self.pause_options_fade_alpha + dt_clamped).min(1.0);
            if self.pause_options_fade_alpha >= 1.0 {
                self.pause_options_closing = false;
                self.pause_options_fade_alpha = 0.0;
                self.pause_menu.sub_phase = sh2_ui::pause::PauseSubPhase::Main;
                self.revision = self.revision.wrapping_add(1);
            }
        } else if self.pause_options_fade_alpha > 0.0 {
            self.pause_options_fade_alpha = (self.pause_options_fade_alpha - dt_clamped).max(0.0);
        }
    }

    /// Advances the title menu and [`LoadingScreen`] transition lifecycle cleanly without looping
    /// (`SH2-75`).
    ///
    /// - When `self.in_game_active` is already `true`, this is a no-op so in-game campaign loading
    ///   screens are never overwritten or re-instantiated.
    /// - On Frame 1 of [`TitlePhase::TransitionToGame`], instantiates [`LoadingScreen`] with
    ///   `load_completed = false` and ticks once so the first footstep renders immediately.
    /// - On Frame 2 (while `!ls.load_completed`), signals `needs_room_preload = true` so the host
    ///   preloads `.map`/`.cld`/`.cam` + GPU bind groups before calling `ls.mark_completed()`.
    /// - Once `ls.transition_ready` becomes `true`, clears `*loading_screen` and calls
    ///   [`Self::complete_game_transition`] immediately so the screen never loops.
    pub fn tick_with_loading(
        &mut self,
        loading_screen: &mut Option<LoadingScreen>,
        dt: f32,
    ) -> LoadingTransitionStep {
        if self.in_game_active {
            self.tick_in_game_options(dt);
            return LoadingTransitionStep::default();
        }

        if self.title_sm.phase != TitlePhase::TransitionToGame {
            *loading_screen = None;
            self.tick(dt);
            return LoadingTransitionStep::default();
        }

        let cfg = &self.options_menu.original_config;

        let is_new_game_campaign = matches!(
            self.title_sm.launch_target,
            LaunchTarget::Campaign {
                is_continue: false,
                ..
            }
        );

        // Retail PS2/PC `titleFadeOutNewGame` (`SLUS_202.28` `0x001c2ec0`, `Event/title.c:935-980`):
        // New Game fades the title + difficulty submenu smoothly to black over `2.0f` seconds
        // (`ScreenEffectFadeStart(0x40000000, 2)`) and then enters gameplay / opening FMV directly
        // without showing the `NOW LOADING...` footstep screen (`SH2-150`, `SH2-219`).
        if cfg.effective_loading_screen_style() == sh2_core::LoadingScreenStyle::Instant {
            *loading_screen = None;
            self.complete_game_transition();
            return LoadingTransitionStep {
                needs_room_preload: false,
                footstep_spawned: None,
                entered_game: self.in_game_active,
            };
        }
        if is_new_game_campaign {
            *loading_screen = None;
            if self.title_sm.is_fading_out && self.title_sm.fade_alpha > 0.0 {
                self.title_sm.tick(dt);
                if self.title_sm.fade_alpha > 0.0 {
                    return LoadingTransitionStep {
                        needs_room_preload: false,
                        footstep_spawned: None,
                        entered_game: false,
                    };
                }
            }
            self.complete_game_transition();
            return LoadingTransitionStep {
                needs_room_preload: false,
                footstep_spawned: None,
                entered_game: self.in_game_active,
            };
        }

        let just_created = if loading_screen.is_none() {
            let label = match self.title_sm.launch_target {
                LaunchTarget::Campaign { scenario, .. } => match scenario {
                    sh2_core::ScenarioKind::LetterFromSilentHeaven => "Letter from Silent Heaven",
                    sh2_core::ScenarioKind::BornFromAWish => "Born from a Wish",
                },
                LaunchTarget::TestRoom(room) => room.label(),
            };
            *loading_screen = LoadingScreen::from_config(label, cfg);
            true
        } else {
            false
        };

        let mut step = LoadingTransitionStep::default();
        if let Some(ref mut ls) = loading_screen {
            // Signal preload on Frame 2 (after Frame 1 has presented the loading screen visibly).
            if !just_created && !ls.load_completed {
                step.needs_room_preload = true;
            }
            ls.tick(dt);
            step.footstep_spawned = ls.spawned_step_this_tick();
            if ls.transition_ready {
                *loading_screen = None;
                self.complete_game_transition();
                step.entered_game = self.in_game_active;
            }
        }
        step
    }

    /// Cleanly exits an active in-game session or debug room and returns to `target_phase`
    /// with full menu opacity (`fade_alpha = 1.0`) and cleared fade state.
    pub fn return_to_menu(&mut self, target_phase: TitlePhase) {
        self.in_game_active = false;
        self.pause_menu.close();
        self.pause_options_closing = false;
        self.pause_options_fade_alpha = 0.0;
        self.title_sm.show_phase_immediately(target_phase);
        if let Some(idx) = sh2_ui::menu::TestRoomKind::ALL
            .iter()
            .position(|&r| r == self.title_sm.selected_test_room)
        {
            self.title_sm.test_room_index = idx;
        }
        self.revision = self.revision.wrapping_add(1);
    }
}
