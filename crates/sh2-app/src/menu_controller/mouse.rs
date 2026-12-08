//! Mouse hover, click, and scroll-wheel handlers for [`AppMenuController`].

use super::AppMenuController;
use sh2_ui::menu::{MenuNavAction, MenuSoundCue, TitlePhase};
use sh2_ui::options::{OptionsSoundCue, OptionsSubScreen};
use sh2_ui::pause::{PauseAction, PauseSubPhase};

impl AppMenuController {
    fn route_options_mouse_move(
        &mut self,
        mouse_x: f32,
        mouse_y: f32,
        win_w: f32,
        win_h: f32,
        ps2_x: f32,
        ps2_y: f32,
    ) -> bool {
        if self.options_menu.sub_screen == OptionsSubScreen::HdrCalibrationWizard {
            sh2_ui::options::handle_hdr_wizard_mouse_move(
                &mut self.options_menu,
                mouse_x / win_w.max(1.0),
                mouse_y / win_h.max(1.0),
            )
        } else {
            self.options_menu.handle_mouse_move(ps2_x, ps2_y)
        }
    }

    fn handle_hdr_wizard_click(
        &mut self,
        mouse_x: f32,
        mouse_y: f32,
        win_w: f32,
        win_h: f32,
    ) -> MenuSoundCue {
        match sh2_ui::options::handle_hdr_wizard_mouse_click(
            &mut self.options_menu,
            mouse_x / win_w.max(1.0),
            mouse_y / win_h.max(1.0),
        ) {
            Some(OptionsSoundCue::ValueChange) => MenuSoundCue::CursorMove,
            Some(_) => MenuSoundCue::Confirm,
            None => MenuSoundCue::None,
        }
    }

    /// Routes mouse cursor hover `(mouse_x, mouse_y)` in window pixels across Title, Options, and Pause menus.
    pub fn handle_mouse_move(
        &mut self,
        mouse_x: f32,
        mouse_y: f32,
        win_w: f32,
        win_h: f32,
    ) -> MenuSoundCue {
        let (ox, oy, cw, ch) = sh2_ui::inventory::ps2_ui_canvas_rect(win_w, win_h);
        if cw <= 0.0 || ch <= 0.0 {
            return MenuSoundCue::None;
        }
        let ps2_x = (mouse_x - ox) * 512.0 / cw;
        let ps2_y = (mouse_y - oy) * 448.0 / ch;

        if self.in_game_active {
            if self.pause_menu.is_open {
                let moved = if self.pause_menu.sub_phase == PauseSubPhase::InOptionsMenu {
                    if self.pause_options_closing {
                        false
                    } else {
                        self.route_options_mouse_move(mouse_x, mouse_y, win_w, win_h, ps2_x, ps2_y)
                    }
                } else {
                    self.pause_menu
                        .handle_mouse_move(mouse_x, mouse_y, win_w, win_h)
                };
                if moved {
                    self.revision = self.revision.wrapping_add(1);
                    return MenuSoundCue::CursorMove;
                }
            }
            return MenuSoundCue::None;
        }

        if self.title_sm.phase == TitlePhase::OptionsMenu {
            if self.route_options_mouse_move(mouse_x, mouse_y, win_w, win_h, ps2_x, ps2_y) {
                self.revision = self.revision.wrapping_add(1);
                return MenuSoundCue::CursorMove;
            }
            MenuSoundCue::None
        } else if self.title_sm.phase == TitlePhase::TestRoomsSelect {
            if self
                .title_sm
                .handle_test_rooms_mouse_move(mouse_x, mouse_y, win_w, win_h)
            {
                self.revision = self.revision.wrapping_add(1);
                return MenuSoundCue::CursorMove;
            }
            MenuSoundCue::None
        } else if self
            .title_sm
            .handle_mouse_move(ps2_x - 256.0, ps2_y - 224.0)
        {
            self.revision = self.revision.wrapping_add(1);
            MenuSoundCue::CursorMove
        } else {
            MenuSoundCue::None
        }
    }

    /// Routes left mouse click `(mouse_x, mouse_y)` in window pixels across Title and Options screens.
    pub fn handle_mouse_click(
        &mut self,
        mouse_x: f32,
        mouse_y: f32,
        win_w: f32,
        win_h: f32,
    ) -> MenuSoundCue {
        let (ox, oy, cw, ch) = sh2_ui::inventory::ps2_ui_canvas_rect(win_w, win_h);
        if cw <= 0.0 || ch <= 0.0 {
            return MenuSoundCue::None;
        }
        let ps2_x = (mouse_x - ox) * 512.0 / cw;
        let ps2_y = (mouse_y - oy) * 448.0 / ch;

        if self.title_sm.phase == TitlePhase::OptionsMenu {
            self.revision = self.revision.wrapping_add(1);
            if self.options_menu.sub_screen == OptionsSubScreen::UnsavedChangesPrompt {
                if let Some(choice) = self
                    .options_menu
                    .handle_unsaved_prompt_mouse_click(ps2_x, ps2_y)
                {
                    return self.resolve_unsaved_prompt_choice(choice, false);
                }
                return MenuSoundCue::None;
            }
            if self.options_menu.sub_screen == OptionsSubScreen::HdrCalibrationWizard {
                return self.handle_hdr_wizard_click(mouse_x, mouse_y, win_w, win_h);
            }
            if self.options_menu.is_fmv_viewer_selected()
                || self.options_menu.is_loading_test_selected()
                || self.options_menu.is_test_rooms_selected()
                || self.options_menu.sub_screen != OptionsSubScreen::None
            {
                return self.handle_nav(MenuNavAction::Confirm);
            }
            if let Some(cue) = self.options_menu.handle_mouse_click(ps2_x, ps2_y) {
                self.queue_audio_preview_if_needed();
                return match cue {
                    OptionsSoundCue::CursorMove => MenuSoundCue::Confirm,
                    OptionsSoundCue::ValueChange => MenuSoundCue::CursorMove,
                    _ => MenuSoundCue::Confirm,
                };
            }
            MenuSoundCue::None
        } else if self.title_sm.phase == TitlePhase::TestRoomsSelect {
            let cue = self
                .title_sm
                .handle_test_rooms_mouse_click(mouse_x, mouse_y, win_w, win_h);
            if cue != MenuSoundCue::None {
                self.revision = self.revision.wrapping_add(1);
            }
            cue
        } else if self.title_sm.phase == TitlePhase::Credits {
            if let Some(idx) = self.title_sm.credits_row_at(ps2_x - 256.0, ps2_y - 224.0) {
                self.title_sm.credits_menu_index = idx;
                self.revision = self.revision.wrapping_add(1);
                self.handle_nav(MenuNavAction::Confirm)
            } else {
                MenuSoundCue::None
            }
        } else {
            self.title_sm
                .handle_mouse_move(ps2_x - 256.0, ps2_y - 224.0);
            self.handle_nav(MenuNavAction::Confirm)
        }
    }

    /// Routes left mouse click `(mouse_x, mouse_y)` in window pixels when the in-game Pause Menu
    /// (Main, QuitConfirm, or Pause -> Options) is open.
    pub fn handle_pause_mouse_click(
        &mut self,
        mouse_x: f32,
        mouse_y: f32,
        win_w: f32,
        win_h: f32,
    ) -> (MenuSoundCue, PauseAction) {
        if !self.in_game_active || !self.pause_menu.is_open {
            return (MenuSoundCue::None, PauseAction::None);
        }
        if self.pause_menu.sub_phase == PauseSubPhase::InOptionsMenu {
            if self.pause_options_closing {
                return (MenuSoundCue::None, PauseAction::None);
            }
            let (ox, oy, cw, ch) = sh2_ui::inventory::ps2_ui_canvas_rect(win_w, win_h);
            if cw <= 0.0 || ch <= 0.0 {
                return (MenuSoundCue::None, PauseAction::None);
            }
            let ps2_x = (mouse_x - ox) * 512.0 / cw;
            let ps2_y = (mouse_y - oy) * 448.0 / ch;
            if self.options_menu.sub_screen == OptionsSubScreen::UnsavedChangesPrompt {
                if let Some(choice) = self
                    .options_menu
                    .handle_unsaved_prompt_mouse_click(ps2_x, ps2_y)
                {
                    self.revision = self.revision.wrapping_add(1);
                    let cue = self.resolve_unsaved_prompt_choice(choice, true);
                    return (cue, PauseAction::None);
                }
                return (MenuSoundCue::None, PauseAction::None);
            }
            if self.options_menu.sub_screen == OptionsSubScreen::HdrCalibrationWizard {
                let sound = self.handle_hdr_wizard_click(mouse_x, mouse_y, win_w, win_h);
                if sound != MenuSoundCue::None {
                    self.revision = self.revision.wrapping_add(1);
                }
                return (sound, PauseAction::None);
            }
            if let Some(cue) = self.options_menu.handle_mouse_click(ps2_x, ps2_y) {
                self.revision = self.revision.wrapping_add(1);
                self.queue_audio_preview_if_needed();
                let sound = match cue {
                    OptionsSoundCue::ValueChange => MenuSoundCue::CursorMove,
                    _ => MenuSoundCue::Confirm,
                };
                return (sound, PauseAction::None);
            }
            return (MenuSoundCue::None, PauseAction::None);
        }
        let (sound, action) = self
            .pause_menu
            .handle_mouse_click(mouse_x, mouse_y, win_w, win_h);
        if sound != MenuSoundCue::None || action != PauseAction::None {
            self.revision = self.revision.wrapping_add(1);
        }
        if action == PauseAction::OpenOptions {
            self.enter_pause_options();
        } else if action == PauseAction::QuitToTitle {
            self.in_game_active = false;
            self.title_sm.phase = TitlePhase::MainMenu;
            self.title_sm.fade_alpha = 1.0;
        }
        (sound, action)
    }

    /// Routes mouse scroll wheel (`steps > 0` = scroll down, `steps < 0` = scroll up) inside
    /// the Options, Credits, and Test Rooms menus.
    pub fn handle_mouse_wheel(
        &mut self,
        steps: i32,
        cursor_pos: Option<(f64, f64)>,
        win_w: f32,
        win_h: f32,
    ) -> MenuSoundCue {
        if !self.in_game_active
            && matches!(
                self.title_sm.phase,
                TitlePhase::TestRoomsSelect | TitlePhase::Credits
            )
            && steps != 0
        {
            let nav = if steps > 0 {
                MenuNavAction::Down
            } else {
                MenuNavAction::Up
            };
            let mut last_cue = MenuSoundCue::None;
            for _ in 0..steps.unsigned_abs().min(5) {
                last_cue = self.title_sm.handle_input(nav);
            }
            if last_cue != MenuSoundCue::None {
                self.revision = self.revision.wrapping_add(1);
            }
            return last_cue;
        }
        let in_options = (!self.in_game_active && self.title_sm.phase == TitlePhase::OptionsMenu)
            || (self.in_game_active
                && self.pause_menu.is_open
                && self.pause_menu.sub_phase == PauseSubPhase::InOptionsMenu
                && !self.pause_options_closing);
        if !in_options || steps == 0 {
            return MenuSoundCue::None;
        }
        let hover_ps2 = cursor_pos.and_then(|(mx, my)| {
            let (ox, oy, cw, ch) = sh2_ui::inventory::ps2_ui_canvas_rect(win_w, win_h);
            if cw > 0.0 && ch > 0.0 {
                Some(((mx as f32 - ox) * 512.0 / cw, (my as f32 - oy) * 448.0 / ch))
            } else {
                None
            }
        });
        let cue = self.options_menu.handle_mouse_wheel(steps, hover_ps2);
        if cue != OptionsSoundCue::None {
            self.revision = self.revision.wrapping_add(1);
            MenuSoundCue::CursorMove
        } else {
            MenuSoundCue::None
        }
    }
}
