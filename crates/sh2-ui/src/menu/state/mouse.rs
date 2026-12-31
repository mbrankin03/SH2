//! Mouse hover, hit-testing, and click handlers for [`TitleStateMachine`].

use super::super::types::{MenuNavAction, MenuSoundCue, TitlePhase};
use super::{
    TitleStateMachine, ACTION_DIFFICULTY_ROWS, RIDDLE_DIFFICULTY_ROWS, TITLE_ATTRACT_TIMEOUT_SECS,
};
use sh2_core::scenario::ScenarioKind;

impl TitleStateMachine {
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
            TitlePhase::Credits => {
                if let Some(idx) = self.credits_row_at(cx, cy) {
                    if self.credits_menu_index != idx {
                        self.credits_menu_index = idx;
                        self.pending_audio_cue = MenuSoundCue::CursorMove;
                        return true;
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

    /// Returns the `CreditsMenuOption` index under centered PS2 coordinates `(cx, cy)` when
    /// `CreditsSubView::ChooserMenu` is active (8-row × 2-column grid at `y = 94 + row * 32`).
    #[must_use]
    pub fn credits_row_at(&self, cx: f32, cy: f32) -> Option<usize> {
        use crate::menu::types::CreditsMenuOption;
        if self.phase != TitlePhase::Credits
            || self.credits_sub_view != crate::menu::types::CreditsSubView::ChooserMenu
            || !(-215.0..=215.0).contains(&cx)
        {
            return None;
        }
        let y_448 = cy + 224.0;
        let col = usize::from(cx >= 0.0);
        for row in 0..CreditsMenuOption::GRID_ROWS {
            let row_top = 94.0 + row as f32 * 32.0 - 5.0;
            if (row_top..row_top + 32.0).contains(&y_448) {
                return CreditsMenuOption::index_at_grid(row, col);
            }
        }
        None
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
            super::super::test_rooms::hit_test_test_rooms_with_mode(
                mouse_x,
                mouse_y,
                win_w,
                win_h,
                self.ui_layout_mode,
            )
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
    /// - Clicking a [`super::super::types::TestRoomKind`] row selects and launches that room ([`MenuSoundCue::GameStartTransition`]).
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
        match super::super::test_rooms::hit_test_test_rooms_with_mode(
            mouse_x,
            mouse_y,
            win_w,
            win_h,
            self.ui_layout_mode,
        ) {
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
