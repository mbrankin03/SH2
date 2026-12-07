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
                                self.credits_sub_view =
                                    crate::menu::types::CreditsSubView::ChooserMenu;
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
                    MenuNavAction::Up => {
                        let n = crate::menu::types::CreditsMenuOption::ALL.len();
                        self.credits_menu_index = if self.credits_menu_index == 0 {
                            n - 1
                        } else {
                            self.credits_menu_index - 1
                        };
                        sound = MenuSoundCue::CursorMove;
                    }
                    MenuNavAction::Down => {
                        let n = crate::menu::types::CreditsMenuOption::ALL.len();
                        self.credits_menu_index = (self.credits_menu_index + 1) % n;
                        sound = MenuSoundCue::CursorMove;
                    }
                    MenuNavAction::Confirm => {
                        use crate::menu::types::{CreditsMenuOption, CreditsSubView};
                        let choice = CreditsMenuOption::ALL[self.credits_menu_index];
                        match choice {
                            CreditsMenuOption::Sh2eeCredits => {
                                if self.sh2ee_credits_available {
                                    self.credits_movie_step = 1;
                                    self.credits_sub_view =
                                        CreditsSubView::PlayingMovie { choice, step: 1 };
                                    sound = MenuSoundCue::Confirm;
                                } else {
                                    sound = MenuSoundCue::Cancel;
                                }
                            }
                            CreditsMenuOption::Upscaled4kCredits => {
                                if self.vsr_4k_credits_available {
                                    self.credits_movie_step = 1;
                                    self.credits_sub_view =
                                        CreditsSubView::PlayingMovie { choice, step: 1 };
                                    sound = MenuSoundCue::Confirm;
                                } else {
                                    sound = MenuSoundCue::Cancel;
                                }
                            }
                            CreditsMenuOption::VanillaCredits => {
                                self.credits_movie_step = 1;
                                self.credits_sub_view =
                                    CreditsSubView::PlayingMovie { choice, step: 1 };
                                sound = MenuSoundCue::Confirm;
                            }
                            CreditsMenuOption::EndingPlusCredits => {
                                self.credits_movie_step = 0;
                                self.credits_sub_view =
                                    CreditsSubView::PlayingMovie { choice, step: 0 };
                                sound = MenuSoundCue::Confirm;
                            }
                            CreditsMenuOption::AttributionAbout => {
                                self.credits_sub_view = CreditsSubView::AttributionScreen;
                                sound = MenuSoundCue::Confirm;
                            }
                            CreditsMenuOption::Back => {
                                self.phase = TitlePhase::MainMenu;
                                self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                                sound = MenuSoundCue::Cancel;
                            }
                        }
                    }
                    MenuNavAction::Cancel => {
                        self.phase = TitlePhase::MainMenu;
                        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
                        sound = MenuSoundCue::Cancel;
                    }
                    _ => {}
                },
                crate::menu::types::CreditsSubView::AttributionScreen => {
                    if matches!(action, MenuNavAction::Confirm | MenuNavAction::Cancel) {
                        self.credits_sub_view = crate::menu::types::CreditsSubView::ChooserMenu;
                        sound = MenuSoundCue::Cancel;
                    }
                }
                crate::menu::types::CreditsSubView::PlayingMovie { choice, step } => {
                    if matches!(action, MenuNavAction::Confirm | MenuNavAction::Cancel) {
                        if choice == crate::menu::types::CreditsMenuOption::EndingPlusCredits
                            && step == 0
                        {
                            self.credits_movie_step = 1;
                            self.credits_sub_view =
                                crate::menu::types::CreditsSubView::PlayingMovie {
                                    choice,
                                    step: 1,
                                };
                            sound = MenuSoundCue::Confirm;
                        } else {
                            self.credits_movie_step = 0;
                            self.credits_sub_view = crate::menu::types::CreditsSubView::ChooserMenu;
                            sound = MenuSoundCue::Cancel;
                        }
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

    /// Updates menu hover selection from centered PS2 512×448 coordinates `(cx, cy)` (`[-256..+256] × [-224..+224]`).
    /// Returns `true` if the selected index changed (so the caller can play `MenuSoundCue::CursorMove`).
    pub fn handle_mouse_move(&mut self, cx: f32, cy: f32) -> bool {
        if self.is_fading_out {
            return false;
        }
        self.attract_timer = TITLE_ATTRACT_TIMEOUT_SECS;
        match self.phase {
            TitlePhase::MainMenu => {
                if !(-110.0..=110.0).contains(&cx) {
                    return false;
                }
                let slots = self.visible_main_menu_options();
                let start_cy = if slots.len() >= 6 {
                    44.0
                } else if slots.len() > 4 {
                    52.0
                } else {
                    74.0
                };
                let step_cy = if slots.len() >= 6 { 21.0 } else { 22.0 };
                for idx in 0..slots.len() {
                    let row_top = start_cy + idx as f32 * step_cy - 4.0;
                    if (row_top..=row_top + step_cy).contains(&cy) {
                        if self.main_menu_index != idx {
                            self.main_menu_index = idx;
                            return true;
                        }
                        return false;
                    }
                }
                false
            }
            TitlePhase::ScenarioSelect => {
                if !(-190.0..=190.0).contains(&cx) {
                    return false;
                }
                for idx in 0..2 {
                    let row_top = 76.0 + idx as f32 * 32.0 - 4.0;
                    if (row_top..=row_top + 28.0).contains(&cy) {
                        let target = if idx == 0 {
                            ScenarioKind::LetterFromSilentHeaven
                        } else {
                            ScenarioKind::BornFromAWish
                        };
                        if self.scenario_index != idx {
                            self.scenario_index = idx;
                            self.selected_scenario = target;
                            return true;
                        }
                        return false;
                    }
                }
                false
            }
            TitlePhase::ActionDifficultySelect => {
                let is_bfaw = self.selected_scenario == ScenarioKind::BornFromAWish;
                let action_cx = if is_bfaw { 0.0 } else { -100.0 };
                if (cx - action_cx).abs() > 75.0 {
                    return false;
                }
                const ROW_CYS: [f32; 4] = [80.0, 98.0, 115.0, 134.0];
                for (idx, &diff) in ACTION_DIFFICULTY_ROWS.iter().enumerate() {
                    let row_top = ROW_CYS[idx] - 3.0;
                    if (row_top..=row_top + 18.0).contains(&cy) {
                        if self.action_difficulty != diff {
                            self.action_difficulty = diff;
                            return true;
                        }
                        return false;
                    }
                }
                false
            }
            TitlePhase::RiddleDifficultySelect => {
                if (cx - 107.0).abs() > 75.0 {
                    return false;
                }
                const ROW_CYS: [f32; 3] = [80.0, 98.0, 115.0];
                for (idx, &diff) in RIDDLE_DIFFICULTY_ROWS.iter().enumerate() {
                    let row_top = ROW_CYS[idx] - 3.0;
                    if (row_top..=row_top + 18.0).contains(&cy) {
                        if self.riddle_difficulty != diff {
                            self.riddle_difficulty = diff;
                            return true;
                        }
                        return false;
                    }
                }
                false
            }
            TitlePhase::ExitConfirm => {
                if (26.0..=58.0).contains(&cy) {
                    if (-60.0..=-4.0).contains(&cx) && self.exit_confirm_index != 0 {
                        self.exit_confirm_index = 0;
                        return true;
                    } else if (4.0..=60.0).contains(&cx) && self.exit_confirm_index != 1 {
                        self.exit_confirm_index = 1;
                        return true;
                    }
                }
                false
            }
            TitlePhase::TestRoomsSelect => {
                let (vx, vy) = super::super::test_rooms::centered_ps2_to_test_rooms_virtual(cx, cy);
                if let Some(super::super::test_rooms::TestRoomsHitTarget::Row(idx)) =
                    super::super::test_rooms::hit_test_test_rooms_virtual(vx, vy)
                {
                    if self.test_room_index != idx {
                        self.test_room_index = idx;
                        self.pending_audio_cue = MenuSoundCue::CursorMove;
                        return true;
                    }
                }
                false
            }
            _ => false,
        }
    }

    /// Updates Test Rooms hover selection from physical window coordinates `(mouse_x, mouse_y)`
    /// in a `win_w × win_h` viewport (`SH2-215`).
    ///
    /// Returns `true` if `test_room_index` changed (and sets `pending_audio_cue` to
    /// [`MenuSoundCue::CursorMove`]).
    pub fn handle_test_rooms_mouse_move(
        &mut self,
        mouse_x: f32,
        mouse_y: f32,
        win_w: f32,
        win_h: f32,
    ) -> bool {
        if self.phase != TitlePhase::TestRoomsSelect || self.is_fading_out {
            return false;
        }
        if let Some(super::super::test_rooms::TestRoomsHitTarget::Row(idx)) =
            super::super::test_rooms::hit_test_test_rooms(mouse_x, mouse_y, win_w, win_h)
        {
            if self.test_room_index != idx {
                self.test_room_index = idx;
                self.pending_audio_cue = MenuSoundCue::CursorMove;
                return true;
            }
        }
        false
    }

    /// Handles a left mouse click on the Test Rooms screen in physical window coordinates
    /// `(mouse_x, mouse_y)` (`SH2-215`):
    /// - Clicking a [`TestRoomKind`] row selects and launches that room ([`MenuSoundCue::GameStartTransition`]).
    /// - Clicking the `<` / `>` header arrows steps the active selection up/down ([`MenuSoundCue::CursorMove`]).
    /// - Clicking empty space or margins is a no-op ([`MenuSoundCue::None`]).
    pub fn handle_test_rooms_mouse_click(
        &mut self,
        mouse_x: f32,
        mouse_y: f32,
        win_w: f32,
        win_h: f32,
    ) -> MenuSoundCue {
        if self.phase != TitlePhase::TestRoomsSelect || self.is_fading_out {
            return MenuSoundCue::None;
        }
        match super::super::test_rooms::hit_test_test_rooms(mouse_x, mouse_y, win_w, win_h) {
            Some(super::super::test_rooms::TestRoomsHitTarget::Row(idx)) => {
                self.test_room_index = idx;
                self.handle_input(MenuNavAction::Confirm)
            }
            Some(super::super::test_rooms::TestRoomsHitTarget::HeaderPrev) => {
                self.handle_input(MenuNavAction::Up)
            }
            Some(super::super::test_rooms::TestRoomsHitTarget::HeaderNext) => {
                self.handle_input(MenuNavAction::Down)
            }
            None => MenuSoundCue::None,
        }
    }

    /// Handles a right-click / mouse Back button press on the Test Rooms screen (`SH2-215`),
    /// returning to the previous menu ([`TitlePhase::MainMenu`]).
    pub fn handle_test_rooms_right_click(&mut self) -> MenuSoundCue {
        if self.phase != TitlePhase::TestRoomsSelect || self.is_fading_out {
            return MenuSoundCue::None;
        }
        self.handle_input(MenuNavAction::Cancel)
    }
}
