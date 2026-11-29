//! Top-level gamepad, keyboard, and mouse input routing for [`InventoryScreen`].

use super::InventoryScreen;
use crate::inventory::{
    ps2_ui_canvas_rect, CornerButton, ExaminePhase, InventoryAction, InventoryFadeTransition,
    InventoryFocus, InventoryPlayerSnapshot, CMD_WIN_MOUSE_X_MAX, CMD_WIN_MOUSE_X_MIN,
    CMD_WIN_MOUSE_Y_MAX, CMD_WIN_MOUSE_Y_MIN, CMD_WIN_ROW_0_MAX_Y, CMD_WIN_ROW_1_MAX_Y,
};
use crate::menu::{MenuNavAction, MenuSoundCue};
use sh2_core::inventory::{item_metadata, InventoryManager};

impl InventoryScreen {
    /// Handles directional / confirm / cancel navigation input from gamepad or keyboard.
    pub fn handle_nav(
        &mut self,
        nav: MenuNavAction,
        inventory: &InventoryManager,
        snapshot: &InventoryPlayerSnapshot,
    ) -> (MenuSoundCue, InventoryAction) {
        if !self.is_open || self.fade_transition != InventoryFadeTransition::None {
            return (MenuSoundCue::None, InventoryAction::None);
        }

        match self.focus {
            InventoryFocus::Carousel => self.handle_carousel_nav(nav, inventory, snapshot),
            InventoryFocus::Corner(btn) => self.handle_corner_nav(btn, nav, snapshot),
            InventoryFocus::CommandWindow => self.handle_command_window_nav(nav, inventory, false),
            InventoryFocus::RadioVolume => self.handle_radio_volume_nav(nav),
            InventoryFocus::CombineTarget => self.handle_combine_nav(nav),
            InventoryFocus::ExamineOverlay => match nav {
                MenuNavAction::Confirm => match self.examine_phase {
                    ExaminePhase::InlinePopup => {
                        self.examine_page = 0;
                        self.examine_phase = ExaminePhase::InlineClosing;
                        (MenuSoundCue::Cancel, InventoryAction::None)
                    }
                    ExaminePhase::InlineClosing => (MenuSoundCue::None, InventoryAction::None),
                    ExaminePhase::FullscreenInspect => {
                        // `examine_main` (`0x001d3a00` lines 1731–1734): Confirm transitions from
                        // Phase 0 (clean full-brightness image) to Phase 1 (dim image + text pages).
                        self.examine_phase = ExaminePhase::FullscreenReading;
                        self.examine_page = 0;
                        (MenuSoundCue::Confirm, InventoryAction::None)
                    }
                    ExaminePhase::FullscreenReading => {
                        let page_count = self
                            .selected_item_id()
                            .and_then(item_metadata)
                            .map(|m| {
                                m.examine_text
                                    .unwrap_or(m.description)
                                    .split('\x0c')
                                    .count()
                            })
                            .unwrap_or(1)
                            .max(1);
                        if self.examine_page + 1 < page_count {
                            self.examine_page += 1;
                            (MenuSoundCue::Confirm, InventoryAction::None)
                        } else {
                            // `examine_main` (`0x001d3a00:1704`): fade to black, then return to Inventory
                            self.fade_transition =
                                InventoryFadeTransition::ExitingFullscreenExamine;
                            (MenuSoundCue::Cancel, InventoryAction::None)
                        }
                    }
                },
                MenuNavAction::Cancel => match self.examine_phase {
                    ExaminePhase::InlinePopup => {
                        self.examine_page = 0;
                        self.examine_phase = ExaminePhase::InlineClosing;
                        (MenuSoundCue::Cancel, InventoryAction::None)
                    }
                    ExaminePhase::InlineClosing => (MenuSoundCue::None, InventoryAction::None),
                    ExaminePhase::FullscreenInspect | ExaminePhase::FullscreenReading => {
                        self.fade_transition = InventoryFadeTransition::ExitingFullscreenExamine;
                        (MenuSoundCue::Cancel, InventoryAction::None)
                    }
                },
                MenuNavAction::Left if self.enable_free_item_orbit => {
                    self.examine_yaw_rad -= 0.25;
                    (MenuSoundCue::None, InventoryAction::None)
                }
                MenuNavAction::Right if self.enable_free_item_orbit => {
                    self.examine_yaw_rad += 0.25;
                    (MenuSoundCue::None, InventoryAction::None)
                }
                MenuNavAction::Up if self.enable_free_item_orbit => {
                    self.examine_pitch_rad = (self.examine_pitch_rad - 0.2).clamp(-1.2, 1.2);
                    (MenuSoundCue::None, InventoryAction::None)
                }
                MenuNavAction::Down if self.enable_free_item_orbit => {
                    self.examine_pitch_rad = (self.examine_pitch_rad + 0.2).clamp(-1.2, 1.2);
                    (MenuSoundCue::None, InventoryAction::None)
                }
                _ => (MenuSoundCue::None, InventoryAction::None),
            },
        }
    }

    /// Handles mouse hover movement in viewport pixel coordinates (`CommandWindowMouseFix.cpp`).
    pub fn handle_mouse_move(
        &mut self,
        mouse_x: f32,
        mouse_y: f32,
        viewport_w: f32,
        viewport_h: f32,
    ) {
        if !self.is_open || viewport_w <= 0.0 || viewport_h <= 0.0 {
            return;
        }
        // Authentic PS2/PC `512x448` logical coordinate space inside the centered 4:3 UI canvas
        // (`font_print` `0x001d4c00` & `CommandWindowMouseFix.cpp` `0x00472428`).
        let (ox, oy, cw, ch) = ps2_ui_canvas_rect(viewport_w, viewport_h);
        if cw <= 0.0 || ch <= 0.0 {
            return;
        }
        // Retail PC `sh2pc.exe` `512x480` space (`FUN_004707b0:525-526`): subtract `16.0` overscan
        // offset to obtain the `512x448` logical coordinates used by hitboxes.
        let ps2_x = (mouse_x - ox) * 512.0 / cw;
        let ps2_y = (mouse_y - oy) * 480.0 / ch - 16.0;

        if self.focus == InventoryFocus::CommandWindow {
            if (CMD_WIN_MOUSE_X_MIN..=CMD_WIN_MOUSE_X_MAX).contains(&ps2_x)
                && (CMD_WIN_MOUSE_Y_MIN..=CMD_WIN_MOUSE_Y_MAX).contains(&ps2_y)
            {
                let row = if ps2_y < CMD_WIN_ROW_0_MAX_Y {
                    0
                } else if ps2_y < CMD_WIN_ROW_1_MAX_Y {
                    1
                } else {
                    2
                };
                if row < self.active_commands.len() {
                    self.command_index = row;
                }
            }
            return;
        }

        if matches!(
            self.focus,
            InventoryFocus::Carousel | InventoryFocus::Corner(_)
        ) {
            for btn in CornerButton::ALL {
                let (x0, y0, x1, y1) = btn.hitbox_512x448();
                if ps2_x >= x0 && ps2_x <= x1 && ps2_y >= y0 && ps2_y <= y1 {
                    self.focus = InventoryFocus::Corner(btn);
                    return;
                }
            }
        }
    }

    /// Handles a left mouse click in viewport pixel coordinates.
    pub fn handle_mouse_click(
        &mut self,
        mouse_x: f32,
        mouse_y: f32,
        viewport_w: f32,
        viewport_h: f32,
        inventory: &InventoryManager,
        snapshot: &InventoryPlayerSnapshot,
    ) -> (MenuSoundCue, InventoryAction) {
        if !self.is_open || viewport_w <= 0.0 || viewport_h <= 0.0 {
            return (MenuSoundCue::None, InventoryAction::None);
        }
        self.handle_mouse_move(mouse_x, mouse_y, viewport_w, viewport_h);
        let (ox, oy, cw, ch) = ps2_ui_canvas_rect(viewport_w, viewport_h);
        if cw <= 0.0 || ch <= 0.0 {
            return (MenuSoundCue::None, InventoryAction::None);
        }
        // Retail PC `sh2pc.exe` `512x480` space (`FUN_004707b0:525-526`): subtract `16.0` overscan
        // offset to obtain the `512x448` logical coordinates used by hitboxes.
        let ps2_x = (mouse_x - ox) * 512.0 / cw;
        let ps2_y = (mouse_y - oy) * 480.0 / ch - 16.0;

        if self.focus == InventoryFocus::ExamineOverlay {
            return self.handle_nav(MenuNavAction::Confirm, inventory, snapshot);
        }

        if self.focus == InventoryFocus::RadioVolume {
            self.focus = InventoryFocus::Carousel;
            return (MenuSoundCue::Confirm, InventoryAction::None);
        }

        if self.focus == InventoryFocus::CommandWindow {
            if (CMD_WIN_MOUSE_X_MIN..=CMD_WIN_MOUSE_X_MAX).contains(&ps2_x)
                && (CMD_WIN_MOUSE_Y_MIN..=CMD_WIN_MOUSE_Y_MAX).contains(&ps2_y)
            {
                return self.handle_command_window_nav(MenuNavAction::Confirm, inventory, true);
            }
            self.focus = InventoryFocus::Carousel;
            return (MenuSoundCue::Cancel, InventoryAction::None);
        }

        for btn in CornerButton::ALL {
            let (x0, y0, x1, y1) = btn.hitbox_512x448();
            if ps2_x >= x0 && ps2_x <= x1 && ps2_y >= y0 && ps2_y <= y1 {
                self.focus = InventoryFocus::Corner(btn);
                return self.handle_corner_nav(btn, MenuNavAction::Confirm, snapshot);
            }
        }

        if (154.0..=320.0).contains(&ps2_y) && !self.owned_items.is_empty() {
            return self.handle_carousel_nav(MenuNavAction::Confirm, inventory, snapshot);
        }

        (MenuSoundCue::None, InventoryAction::None)
    }
}
