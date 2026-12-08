//! Keyboard and gamepad navigation handlers for [`AppMenuController`].

use super::AppMenuController;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue, TitlePhase};
use sh2_ui::options::OptionsSoundCue;
use sh2_ui::pause::{PauseAction, PauseSubPhase};

impl AppMenuController {
    /// Handle unified navigation input across Title and Options screens.
    pub fn handle_nav(&mut self, action: MenuNavAction) -> MenuSoundCue {
        self.revision = self.revision.wrapping_add(1);
        if self.title_sm.phase == TitlePhase::OptionsMenu {
            match action {
                MenuNavAction::Up => {
                    self.options_menu.navigate_vertical(-1);
                    MenuSoundCue::CursorMove
                }
                MenuNavAction::Down => {
                    self.options_menu.navigate_vertical(1);
                    MenuSoundCue::CursorMove
                }
                MenuNavAction::Left => {
                    let cue = self.options_menu.adjust_value(-1);
                    self.queue_audio_preview_if_needed();
                    if cue == OptionsSoundCue::LaunchFmvViewer {
                        #[cfg(feature = "dev-tools")]
                        {
                            self.title_sm.selected_test_room =
                                sh2_ui::menu::TestRoomKind::FmvCutsceneViewer;
                            self.title_sm.launch_target = sh2_ui::menu::LaunchTarget::TestRoom(
                                sh2_ui::menu::TestRoomKind::FmvCutsceneViewer,
                            );
                            self.title_sm.phase = TitlePhase::TransitionToGame;
                            self.title_sm.start_fade_out();
                            MenuSoundCue::GameStartTransition
                        }
                        #[cfg(not(feature = "dev-tools"))]
                        {
                            tracing::warn!("FMV Cutscene Viewer requires the 'dev-tools' feature.");
                            MenuSoundCue::Cancel
                        }
                    } else if cue == OptionsSoundCue::LaunchTestRooms {
                        #[cfg(feature = "dev-tools")]
                        {
                            self.title_sm.phase = TitlePhase::TestRoomsSelect;
                            self.title_sm.test_room_index = 0;
                            MenuSoundCue::Confirm
                        }
                        #[cfg(not(feature = "dev-tools"))]
                        {
                            tracing::warn!("Test Rooms menu requires the 'dev-tools' feature.");
                            MenuSoundCue::Cancel
                        }
                    } else if cue == OptionsSoundCue::LaunchLoadingTest {
                        #[cfg(feature = "dev-tools")]
                        {
                            self.title_sm.selected_test_room =
                                sh2_ui::menu::TestRoomKind::LoadingScreenTest;
                            self.title_sm.launch_target = sh2_ui::menu::LaunchTarget::TestRoom(
                                sh2_ui::menu::TestRoomKind::LoadingScreenTest,
                            );
                            self.title_sm.phase = TitlePhase::TransitionToGame;
                            self.title_sm.start_fade_out();
                            MenuSoundCue::GameStartTransition
                        }
                        #[cfg(not(feature = "dev-tools"))]
                        {
                            tracing::warn!(
                                "Loading Screen Preview requires the 'dev-tools' feature."
                            );
                            MenuSoundCue::Cancel
                        }
                    } else {
                        MenuSoundCue::CursorMove
                    }
                }
                MenuNavAction::Right => {
                    let cue = self.options_menu.adjust_value(1);
                    self.queue_audio_preview_if_needed();
                    if cue == OptionsSoundCue::LaunchFmvViewer {
                        #[cfg(feature = "dev-tools")]
                        {
                            self.title_sm.selected_test_room =
                                sh2_ui::menu::TestRoomKind::FmvCutsceneViewer;
                            self.title_sm.launch_target = sh2_ui::menu::LaunchTarget::TestRoom(
                                sh2_ui::menu::TestRoomKind::FmvCutsceneViewer,
                            );
                            self.title_sm.phase = TitlePhase::TransitionToGame;
                            self.title_sm.start_fade_out();
                            MenuSoundCue::GameStartTransition
                        }
                        #[cfg(not(feature = "dev-tools"))]
                        {
                            tracing::warn!("FMV Cutscene Viewer requires the 'dev-tools' feature.");
                            MenuSoundCue::Cancel
                        }
                    } else if cue == OptionsSoundCue::LaunchTestRooms {
                        #[cfg(feature = "dev-tools")]
                        {
                            self.title_sm.phase = TitlePhase::TestRoomsSelect;
                            self.title_sm.test_room_index = 0;
                            MenuSoundCue::Confirm
                        }
                        #[cfg(not(feature = "dev-tools"))]
                        {
                            tracing::warn!("Test Rooms menu requires the 'dev-tools' feature.");
                            MenuSoundCue::Cancel
                        }
                    } else if cue == OptionsSoundCue::LaunchLoadingTest {
                        #[cfg(feature = "dev-tools")]
                        {
                            self.title_sm.selected_test_room =
                                sh2_ui::menu::TestRoomKind::LoadingScreenTest;
                            self.title_sm.launch_target = sh2_ui::menu::LaunchTarget::TestRoom(
                                sh2_ui::menu::TestRoomKind::LoadingScreenTest,
                            );
                            self.title_sm.phase = TitlePhase::TransitionToGame;
                            self.title_sm.start_fade_out();
                            MenuSoundCue::GameStartTransition
                        }
                        #[cfg(not(feature = "dev-tools"))]
                        {
                            tracing::warn!(
                                "Loading Screen Preview requires the 'dev-tools' feature."
                            );
                            MenuSoundCue::Cancel
                        }
                    } else {
                        MenuSoundCue::CursorMove
                    }
                }
                MenuNavAction::Confirm => {
                    if let Some(choice) = self.options_menu.confirm_unsaved_prompt() {
                        return self.resolve_unsaved_prompt_choice(choice, false);
                    }
                    if let Some(sub_cue) = self.options_menu.handle_subscreen_confirm() {
                        return if sub_cue == OptionsSoundCue::None {
                            MenuSoundCue::None
                        } else {
                            MenuSoundCue::Confirm
                        };
                    }
                    if self.options_menu.enter_submenu() {
                        return MenuSoundCue::Confirm;
                    }
                    if self.options_menu.is_fmv_viewer_selected() {
                        #[cfg(feature = "dev-tools")]
                        {
                            self.title_sm.selected_test_room =
                                sh2_ui::menu::TestRoomKind::FmvCutsceneViewer;
                            self.title_sm.launch_target = sh2_ui::menu::LaunchTarget::TestRoom(
                                sh2_ui::menu::TestRoomKind::FmvCutsceneViewer,
                            );
                            self.title_sm.phase = TitlePhase::TransitionToGame;
                            self.title_sm.start_fade_out();
                            return MenuSoundCue::GameStartTransition;
                        }
                        #[cfg(not(feature = "dev-tools"))]
                        {
                            tracing::warn!("FMV Cutscene Viewer requires the 'dev-tools' feature.");
                            return MenuSoundCue::Cancel;
                        }
                    }
                    if self.options_menu.is_loading_test_selected() {
                        #[cfg(feature = "dev-tools")]
                        {
                            self.title_sm.selected_test_room =
                                sh2_ui::menu::TestRoomKind::LoadingScreenTest;
                            self.title_sm.launch_target = sh2_ui::menu::LaunchTarget::TestRoom(
                                sh2_ui::menu::TestRoomKind::LoadingScreenTest,
                            );
                            self.title_sm.phase = TitlePhase::TransitionToGame;
                            self.title_sm.start_fade_out();
                            return MenuSoundCue::GameStartTransition;
                        }
                        #[cfg(not(feature = "dev-tools"))]
                        {
                            tracing::warn!(
                                "Loading Screen Preview requires the 'dev-tools' feature."
                            );
                            return MenuSoundCue::Cancel;
                        }
                    }
                    if self.options_menu.is_test_rooms_selected() {
                        #[cfg(feature = "dev-tools")]
                        {
                            self.title_sm.phase = TitlePhase::TestRoomsSelect;
                            self.title_sm.test_room_index = 0;
                            return MenuSoundCue::Confirm;
                        }
                        #[cfg(not(feature = "dev-tools"))]
                        {
                            tracing::warn!("Test Rooms menu requires the 'dev-tools' feature.");
                            return MenuSoundCue::Cancel;
                        }
                    }
                    self.commit_options_and_save()
                }
                MenuNavAction::Cancel => {
                    if self.options_menu.close_sub_screen() {
                        return MenuSoundCue::Cancel;
                    }
                    if self.options_menu.exit_to_root() {
                        return MenuSoundCue::Cancel;
                    }
                    if self.options_menu.request_exit_with_prompt() {
                        return MenuSoundCue::CursorMove;
                    }
                    self.discard_options_and_restore_audio();
                    self.exit_options_surface(false);
                    MenuSoundCue::Cancel
                }
            }
        } else {
            let cue = self.title_sm.handle_input(action);
            if self.title_sm.phase == TitlePhase::OptionsMenu {
                self.reopen_options_menu();
            }
            cue
        }
    }

    /// Tracks held keyboard `Q` / `E` keys (mirroring PS2 `L1` / `R1`) and unlocks Extra Options
    /// in strict `Ps2Authentic` mode when both are held simultaneously (`SH2-288`).
    ///
    /// Returns `Some(MenuSoundCue::Confirm)` when the `Q + E` chord unlocks Extra Options
    /// (consuming the key press so it does not also switch category tabs).
    pub fn handle_options_extra_chord_key(
        &mut self,
        is_q: bool,
        is_e: bool,
        pressed: bool,
        options_open: bool,
    ) -> Option<MenuSoundCue> {
        if is_q {
            self.held_extra_chord_keys[0] = pressed;
        }
        if is_e {
            self.held_extra_chord_keys[1] = pressed;
        }
        if !pressed || !options_open {
            return None;
        }
        if self.held_extra_chord_keys[0] && self.held_extra_chord_keys[1] {
            let cue = self
                .options_menu
                .try_unlock_extra_options_chord(sh2_ui::options::PS2_EXTRA_OPTIONS_CHORD_MASK);
            if cue != sh2_ui::OptionsSoundCue::None {
                self.revision = self.revision.wrapping_add(1);
                return Some(MenuSoundCue::Confirm);
            }
        }
        None
    }

    /// Cycle tabs in Options Menu using shoulder triggers / Q & E keys.
    pub fn switch_options_tab(&mut self, forward: bool) -> MenuSoundCue {
        self.revision = self.revision.wrapping_add(1);
        if self.title_sm.phase == TitlePhase::OptionsMenu
            || (self.pause_menu.is_open
                && self.pause_menu.sub_phase == PauseSubPhase::InOptionsMenu
                && !self.pause_options_closing)
        {
            // If switching into Audio tab and no audio devices have been populated yet, merge live discovered devices
            if ((!forward && self.options_menu.active_tab == sh2_ui::options::OptionsTab::Controls)
                || (forward && self.options_menu.active_tab == sh2_ui::options::OptionsTab::Video))
                && self.options_menu.audio_devices.len() <= 1
            {
                let fresh_devices = sh2_audio::AudioEngine::enumerate_output_devices();
                for dev in fresh_devices {
                    if !self.options_menu.audio_devices.contains(&dev) {
                        self.options_menu.audio_devices.push(dev);
                    }
                }
            }
            self.options_menu.switch_tab(forward);
            MenuSoundCue::CursorMove
        } else {
            MenuSoundCue::None
        }
    }

    /// Handle pause menu navigation inputs.
    pub fn handle_pause_nav(&mut self, action: MenuNavAction) -> (MenuSoundCue, PauseAction) {
        self.revision = self.revision.wrapping_add(1);
        if !self.pause_menu.is_open {
            return (MenuSoundCue::None, PauseAction::None);
        }

        if self.pause_menu.sub_phase == PauseSubPhase::InOptionsMenu {
            if self.pause_options_closing {
                return (MenuSoundCue::None, PauseAction::None);
            }
            match action {
                MenuNavAction::Up => {
                    self.options_menu.navigate_vertical(-1);
                    (MenuSoundCue::CursorMove, PauseAction::None)
                }
                MenuNavAction::Down => {
                    self.options_menu.navigate_vertical(1);
                    (MenuSoundCue::CursorMove, PauseAction::None)
                }
                MenuNavAction::Left => {
                    self.options_menu.adjust_value(-1);
                    self.queue_audio_preview_if_needed();
                    (MenuSoundCue::CursorMove, PauseAction::None)
                }
                MenuNavAction::Right => {
                    self.options_menu.adjust_value(1);
                    self.queue_audio_preview_if_needed();
                    (MenuSoundCue::CursorMove, PauseAction::None)
                }
                MenuNavAction::Confirm => {
                    if let Some(choice) = self.options_menu.confirm_unsaved_prompt() {
                        let cue = self.resolve_unsaved_prompt_choice(choice, true);
                        return (cue, PauseAction::None);
                    }
                    if let Some(sub_cue) = self.options_menu.handle_subscreen_confirm() {
                        let s = if sub_cue == OptionsSoundCue::None {
                            MenuSoundCue::None
                        } else {
                            MenuSoundCue::Confirm
                        };
                        return (s, PauseAction::None);
                    }
                    if self.options_menu.enter_submenu() {
                        return (MenuSoundCue::Confirm, PauseAction::None);
                    }
                    let sound = self.commit_options_and_save();
                    (sound, PauseAction::None)
                }
                MenuNavAction::Cancel => {
                    if self.options_menu.close_sub_screen() {
                        return (MenuSoundCue::Cancel, PauseAction::None);
                    }
                    if self.options_menu.exit_to_root() {
                        return (MenuSoundCue::Cancel, PauseAction::None);
                    }
                    if self.options_menu.request_exit_with_prompt() {
                        return (MenuSoundCue::CursorMove, PauseAction::None);
                    }
                    self.discard_options_and_restore_audio();
                    self.exit_options_surface(true);
                    (MenuSoundCue::Cancel, PauseAction::None)
                }
            }
        } else {
            let (cue, action) = self.pause_menu.handle_nav(action);
            if action == PauseAction::OpenOptions {
                self.enter_pause_options();
            } else if action == PauseAction::QuitToTitle {
                // Reset in_game_active flag and return to Main Menu
                self.in_game_active = false;
                self.title_sm.phase = TitlePhase::MainMenu;
                self.title_sm.fade_alpha = 1.0;
            }
            (cue, action)
        }
    }
}
