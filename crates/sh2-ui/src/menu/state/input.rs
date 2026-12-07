use super::super::boot::BootLogoStage;
use super::super::types::{
    resolve_effective_riddle, LaunchTarget, MainMenuOption, MenuNavAction, MenuSoundCue,
    TestRoomKind, TitlePhase,
};
use super::{
    TitleStateMachine, ACTION_DIFFICULTY_ROWS, RIDDLE_DIFFICULTY_ROWS, TITLE_ATTRACT_TIMEOUT_SECS,
};
use sh2_core::scenario::ScenarioKind;

impl TitleStateMachine {
    /// Handle player navigation input (D-pad, sticks, Enter, Esc).
    pub fn handle_input(&mut self, action: MenuNavAction) -> MenuSoundCue {
        let mut sound = MenuSoundCue::None;

        match self.phase {
            TitlePhase::SplashIntro => {
                // Delegate to `BootSequenceState::handle_skip` (`SLUS_202.28` `logo.c`
                // `0x0020c910..0x0020d220` unskippable by default; retail PC `sh2pc.exe`
                // `0x00405e80` fast-skips fade/hold per logo).
                if matches!(action, MenuNavAction::Confirm | MenuNavAction::Cancel)
                    && self.boot_sequence.handle_skip(self.allow_ps2_boot_skip)
                {
                    self.fade_alpha = self.boot_sequence.alpha;
                    if self.boot_sequence.stage == BootLogoStage::Complete {
                        self.phase = TitlePhase::TitleLogo;
                        self.start_fade_in();
                        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    }
                    sound = MenuSoundCue::Confirm;
                }
            }
            TitlePhase::TitleLogo => {
                // Any confirm proceeds to Main Menu with save-aware default cursor.
                self.phase = TitlePhase::MainMenu;
                self.main_menu_index = self.save_availability.default_cursor_index();
                self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                sound = MenuSoundCue::Confirm;
            }
            TitlePhase::MainMenu => {
                let slots = self.visible_main_menu_options();
                let count = slots.len().max(1);
                if self.main_menu_index >= count {
                    self.main_menu_index = 0;
                }
                match action {
                    MenuNavAction::Up => {
                        self.main_menu_index = if self.main_menu_index == 0 {
                            count - 1
                        } else {
                            self.main_menu_index - 1
                        };
                        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                        sound = MenuSoundCue::CursorMove;
                    }
                    MenuNavAction::Down => {
                        self.main_menu_index = (self.main_menu_index + 1) % count;
                        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                        sound = MenuSoundCue::CursorMove;
                    }
                    MenuNavAction::Confirm => {
                        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                        match slots[self.main_menu_index] {
                            MainMenuOption::NewGame => {
                                self.phase = TitlePhase::ScenarioSelect;
                                self.scenario_index = 0;
                                sound = MenuSoundCue::Confirm;
                            }
                            MainMenuOption::Continue => {
                                self.launch_target = LaunchTarget::Campaign {
                                    scenario: self.selected_scenario,
                                    is_continue: true,
                                };
                                self.phase = TitlePhase::TransitionToGame;
                                self.start_fade_out();
                                sound = MenuSoundCue::GameStartTransition;
                            }
                            MainMenuOption::Load => {
                                // `SLUS_202.28` `titleFadeOut` (`0x001c30d0`) / `titleExit` (`0x001c3300`)
                                // -> `mcLoadMenu` (`0x00243e20`): open multi-slot `SaveLoadScreen` in Load mode.
                                self.phase = TitlePhase::LoadMenu;
                                self.start_fade_in_duration(0.5);
                                sound = MenuSoundCue::Confirm;
                            }
                            MainMenuOption::Options => {
                                self.phase = TitlePhase::OptionsMenu;
                                self.start_fade_in_duration(0.5);
                                sound = MenuSoundCue::Confirm;
                            }
                            MainMenuOption::Movies => {
                                self.selected_test_room = TestRoomKind::FmvCutsceneViewer;
                                self.launch_target =
                                    LaunchTarget::TestRoom(TestRoomKind::FmvCutsceneViewer);
                                self.phase = TitlePhase::TransitionToGame;
                                self.start_fade_out();
                                sound = MenuSoundCue::Confirm;
                            }
                            MainMenuOption::Credits => {
                                self.phase = TitlePhase::Credits;
                                self.credits_menu_index = 0;
                                self.credits_movie_step = 0;
                                self.pending_credits_movie = None;
                                self.credits_sub_view =
                                    crate::menu::types::CreditsSubView::ChooserMenu;
                                self.start_fade_in_duration(0.5);
                                sound = MenuSoundCue::Confirm;
                            }
                            MainMenuOption::Exit => {
                                self.phase = TitlePhase::ExitConfirm;
                                self.exit_confirm_index = 1; // Default to "No"
                                sound = MenuSoundCue::Confirm;
                            }
                        }
                    }
                    MenuNavAction::Cancel => {
                        self.phase = TitlePhase::TitleLogo;
                        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                        sound = MenuSoundCue::Cancel;
                    }
                    _ => {}
                }
            }
            TitlePhase::ScenarioSelect => match action {
                MenuNavAction::Up | MenuNavAction::Down => {
                    self.scenario_index ^= 1;
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::CursorMove;
                }
                MenuNavAction::Confirm => {
                    self.selected_scenario = if self.scenario_index == 0 {
                        ScenarioKind::LetterFromSilentHeaven
                    } else {
                        ScenarioKind::BornFromAWish
                    };
                    self.phase = TitlePhase::ActionDifficultySelect;
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::Confirm;
                }
                MenuNavAction::Cancel => {
                    self.phase = TitlePhase::MainMenu;
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::Cancel;
                }
                _ => {}
            },
            TitlePhase::ActionDifficultySelect => match action {
                MenuNavAction::Up => {
                    let idx = ACTION_DIFFICULTY_ROWS
                        .iter()
                        .position(|&d| d == self.action_difficulty)
                        .unwrap_or(1);
                    let next = if idx == 0 {
                        ACTION_DIFFICULTY_ROWS.len() - 1
                    } else {
                        idx - 1
                    };
                    self.action_difficulty = ACTION_DIFFICULTY_ROWS[next];
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::CursorMove;
                }
                MenuNavAction::Down => {
                    let idx = ACTION_DIFFICULTY_ROWS
                        .iter()
                        .position(|&d| d == self.action_difficulty)
                        .unwrap_or(1);
                    let next = (idx + 1) % ACTION_DIFFICULTY_ROWS.len();
                    self.action_difficulty = ACTION_DIFFICULTY_ROWS[next];
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::CursorMove;
                }
                MenuNavAction::Confirm => {
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    // Retail PC `sh2pc.exe` `0x004984c7`: Born From a Wish skips Riddle difficulty.
                    if self.selected_scenario == ScenarioKind::BornFromAWish {
                        self.selected_test_room = TestRoomKind::RestroomStart;
                        self.test_room_index = 1;
                        self.launch_target = LaunchTarget::Campaign {
                            scenario: self.selected_scenario,
                            is_continue: false,
                        };
                        self.phase = TitlePhase::TransitionToGame;
                        self.start_fade_out();
                        sound = MenuSoundCue::GameStartTransition;
                    } else {
                        self.phase = TitlePhase::RiddleDifficultySelect;
                        sound = MenuSoundCue::Confirm;
                    }
                }
                MenuNavAction::Cancel => {
                    self.phase = TitlePhase::ScenarioSelect;
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::Cancel;
                }
                _ => {}
            },
            TitlePhase::RiddleDifficultySelect => match action {
                MenuNavAction::Up => {
                    let idx = RIDDLE_DIFFICULTY_ROWS
                        .iter()
                        .position(|&d| d == self.riddle_difficulty)
                        .unwrap_or(1);
                    let next = if idx == 0 {
                        RIDDLE_DIFFICULTY_ROWS.len() - 1
                    } else {
                        idx - 1
                    };
                    self.riddle_difficulty = RIDDLE_DIFFICULTY_ROWS[next];
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::CursorMove;
                }
                MenuNavAction::Down => {
                    let idx = RIDDLE_DIFFICULTY_ROWS
                        .iter()
                        .position(|&d| d == self.riddle_difficulty)
                        .unwrap_or(1);
                    let next = (idx + 1) % RIDDLE_DIFFICULTY_ROWS.len();
                    self.riddle_difficulty = RIDDLE_DIFFICULTY_ROWS[next];
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::CursorMove;
                }
                MenuNavAction::Confirm => {
                    // Apply silent Extra Riddle upgrade (`sh2pc.exe` `0x0048aa20`) if unlocked.
                    self.riddle_difficulty = resolve_effective_riddle(
                        self.selected_scenario,
                        self.riddle_difficulty,
                        self.riddle_clear_mask,
                        self.extra_riddle_toggle_bit,
                    );
                    self.selected_test_room = TestRoomKind::RestroomStart;
                    self.test_room_index = 1;
                    self.launch_target = LaunchTarget::Campaign {
                        scenario: self.selected_scenario,
                        is_continue: false,
                    };
                    self.phase = TitlePhase::TransitionToGame;
                    self.start_fade_out();
                    sound = MenuSoundCue::GameStartTransition;
                }
                MenuNavAction::Cancel => {
                    self.phase = TitlePhase::ActionDifficultySelect;
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::Cancel;
                }
                _ => {}
            },
            TitlePhase::Credits => match self.credits_sub_view {
                crate::menu::types::CreditsSubView::ChooserMenu => match action {
                    MenuNavAction::Up | MenuNavAction::Down => {
                        use crate::menu::types::CreditsMenuOption;
                        let cur = CreditsMenuOption::ALL
                            .get(self.credits_menu_index)
                            .copied()
                            .unwrap_or(CreditsMenuOption::Sh2eeCredits4k);
                        let (row, col) = cur.grid_pos();
                        let pref_col = col.unwrap_or(0);
                        let next_row = if action == MenuNavAction::Up {
                            (row + CreditsMenuOption::GRID_ROWS - 1) % CreditsMenuOption::GRID_ROWS
                        } else {
                            (row + 1) % CreditsMenuOption::GRID_ROWS
                        };
                        if let Some(next_idx) = CreditsMenuOption::index_at_grid(next_row, pref_col)
                        {
                            self.credits_menu_index = next_idx;
                        }
                        sound = MenuSoundCue::CursorMove;
                    }
                    MenuNavAction::Left | MenuNavAction::Right => {
                        use crate::menu::types::CreditsMenuOption;
                        let cur = CreditsMenuOption::ALL
                            .get(self.credits_menu_index)
                            .copied()
                            .unwrap_or(CreditsMenuOption::Sh2eeCredits4k);
                        let (row, col) = cur.grid_pos();
                        if let Some(c) = col {
                            if let Some(next_idx) = CreditsMenuOption::index_at_grid(row, c ^ 1) {
                                if next_idx != self.credits_menu_index {
                                    self.credits_menu_index = next_idx;
                                    sound = MenuSoundCue::CursorMove;
                                }
                            }
                        }
                    }
                    MenuNavAction::Confirm => {
                        use crate::menu::types::CreditsMenuOption;
                        let choice = CreditsMenuOption::ALL
                            .get(self.credits_menu_index)
                            .copied()
                            .unwrap_or(CreditsMenuOption::Sh2eeCredits4k);
                        if (choice.requires_sh2ee() && !self.sh2ee_credits_available)
                            || (choice.requires_4k_vsr() && !self.vsr_4k_credits_available)
                        {
                            sound = MenuSoundCue::Cancel;
                        } else if !self.is_fading_out {
                            self.credits_movie_step = 0;
                            self.pending_credits_movie = Some(choice);
                            self.start_fade_out_duration(0.45);
                            sound = MenuSoundCue::Confirm;
                        }
                    }
                    MenuNavAction::Cancel => {
                        self.pending_credits_movie = None;
                        self.phase = TitlePhase::MainMenu;
                        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                        self.start_fade_in_duration(0.5);
                        sound = MenuSoundCue::Cancel;
                    }
                },
                crate::menu::types::CreditsSubView::AttributionScreen => {
                    if matches!(action, MenuNavAction::Confirm | MenuNavAction::Cancel) {
                        self.credits_sub_view = crate::menu::types::CreditsSubView::ChooserMenu;
                        sound = MenuSoundCue::Cancel;
                    }
                }
                crate::menu::types::CreditsSubView::PlayingMovie { .. } => {
                    if matches!(action, MenuNavAction::Confirm | MenuNavAction::Cancel)
                        && !self.is_fading_out
                    {
                        self.pending_credits_movie = None;
                        self.start_fade_out_duration(0.45);
                        sound = MenuSoundCue::Cancel;
                    }
                }
            },
            TitlePhase::ExitConfirm => match action {
                MenuNavAction::Left
                | MenuNavAction::Right
                | MenuNavAction::Up
                | MenuNavAction::Down => {
                    self.exit_confirm_index ^= 1;
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::CursorMove;
                }
                MenuNavAction::Confirm => {
                    if self.exit_confirm_index == 0 {
                        self.exit_requested = true;
                        sound = MenuSoundCue::Confirm;
                    } else {
                        self.phase = TitlePhase::MainMenu;
                        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                        sound = MenuSoundCue::Cancel;
                    }
                }
                MenuNavAction::Cancel => {
                    self.phase = TitlePhase::MainMenu;
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::Cancel;
                }
            },
            TitlePhase::TestRoomsSelect => match action {
                MenuNavAction::Up => {
                    if self.test_room_index == 0 {
                        self.test_room_index = TestRoomKind::ALL.len() - 1;
                    } else {
                        self.test_room_index -= 1;
                    }
                    sound = MenuSoundCue::CursorMove;
                }
                MenuNavAction::Down => {
                    self.test_room_index = (self.test_room_index + 1) % TestRoomKind::ALL.len();
                    sound = MenuSoundCue::CursorMove;
                }
                MenuNavAction::Confirm => {
                    self.selected_test_room = TestRoomKind::ALL[self.test_room_index];
                    self.launch_target = LaunchTarget::TestRoom(self.selected_test_room);
                    self.phase = TitlePhase::TransitionToGame;
                    self.start_fade_out();
                    sound = MenuSoundCue::GameStartTransition;
                }
                MenuNavAction::Cancel => {
                    self.phase = TitlePhase::MainMenu;
                    self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                    sound = MenuSoundCue::Cancel;
                }
                _ => {}
            },
            TitlePhase::OptionsMenu | TitlePhase::LoadMenu | TitlePhase::TransitionToGame => {}
        }

        self.pending_audio_cue = sound;
        sound
    }
}
