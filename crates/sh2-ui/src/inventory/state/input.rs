//! Top-level gamepad, keyboard, and mouse input routing for [`InventoryScreen`].

use super::InventoryScreen;
use crate::inventory::widgets::{LOOK_COMMAND_X0, LOOK_COMMAND_X1};
use crate::inventory::{
    corner_button_anchor, CornerButton, ExaminePhase, InventoryAction, InventoryFadeTransition,
    InventoryFocus, InventoryPlayerSnapshot, CMD_WIN_MOUSE_Y_MAX, CMD_WIN_MOUSE_Y_MIN,
    CMD_WIN_ROW_0_MAX_Y, CMD_WIN_ROW_1_MAX_Y,
};
use crate::layout::{UiAnchor, UiViewport};
use crate::menu::{MenuNavAction, MenuSoundCue};
use sh2_core::inventory::{item_metadata, InventoryManager};

/// Center carousel focus reticle X bounds in `512x448` PS2 space (`sh2pc.exe` `FUN_0046af30`:
/// `[201.0, 159.0, 311.0, 289.0]`).
const CAROUSEL_RETICLE_X_MIN: f32 = 201.0;
const CAROUSEL_RETICLE_X_MAX: f32 = 311.0;

/// Resolves a `512x448` PS2 cursor position inside the rendered Command column
/// (`LOOK_COMMAND_X0..=LOOK_COMMAND_X1` = `346..=486`, `CMD_WIN_MOUSE_Y_MIN..=CMD_WIN_MOUSE_Y_MAX`
/// = `63..=139`) to its 0-based command row (`0..=2`).
#[inline]
fn command_window_row(ps2_x: f32, ps2_y: f32) -> Option<usize> {
    if !(LOOK_COMMAND_X0..=LOOK_COMMAND_X1).contains(&ps2_x)
        || !(CMD_WIN_MOUSE_Y_MIN..=CMD_WIN_MOUSE_Y_MAX).contains(&ps2_y)
    {
        return None;
    }
    Some(if ps2_y < CMD_WIN_ROW_0_MAX_Y {
        0
    } else if ps2_y < CMD_WIN_ROW_1_MAX_Y {
        1
    } else {
        2
    })
}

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

        // `SLUS_202.28` `font_print` (`0x001d4c00`, `Item/otn_itemmain.c:2018-2053`):
        // while `DAT_0116e620 != 0` (`item_msg_e[0x10..=0x12]`), Confirm or Cancel dismisses the
        // message, clears staged combine slots, and returns focus to `Carousel` (`DAT_0116e3d1 = 1`).
        if self.system_message_id.is_some() {
            return match nav {
                MenuNavAction::Confirm | MenuNavAction::Cancel => {
                    self.system_message_id = None;
                    self.combine_first_item_id = None;
                    self.combine_slots = [None; 3];
                    self.focus = InventoryFocus::Carousel;
                    (MenuSoundCue::Cancel, InventoryAction::None)
                }
                _ => (MenuSoundCue::None, InventoryAction::None),
            };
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
                                let fallback = m.examine_text.unwrap_or(m.description);
                                crate::inventory::localized_strings::item_examine_page_count(
                                    self.localized_messages.as_deref(),
                                    m.id,
                                    fallback,
                                )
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
        let vp = UiViewport::ps2_512x480(viewport_w, viewport_h, self.ui_layout_mode);
        if vp.core_w <= 0.0 || vp.core_h <= 0.0 {
            return;
        }

        if self.focus == InventoryFocus::CommandWindow {
            if let Some((ps2_x, ps2_y)) =
                vp.window_to_virtual_anchored(UiAnchor::Right, mouse_x, mouse_y)
            {
                if let Some(row) = command_window_row(ps2_x, ps2_y) {
                    if row < self.active_commands.len() {
                        self.command_index = row;
                    }
                }
            }
            return;
        }

        if matches!(
            self.focus,
            InventoryFocus::Carousel | InventoryFocus::Corner(_)
        ) {
            for btn in CornerButton::ALL {
                let anchor = corner_button_anchor(btn);
                let Some((ps2_x, ps2_y)) = vp.window_to_virtual_anchored(anchor, mouse_x, mouse_y)
                else {
                    continue;
                };
                let (x0, y0, x1, y1) = btn.hitbox_512x448();
                if ps2_x >= x0 && ps2_x <= x1 && ps2_y >= y0 && ps2_y <= y1 {
                    self.focus = InventoryFocus::Corner(btn);
                    if btn != CornerButton::Map {
                        self.map_too_dark_message = None;
                    }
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
        if !self.is_open
            || self.fade_transition != InventoryFadeTransition::None
            || viewport_w <= 0.0
            || viewport_h <= 0.0
        {
            return (MenuSoundCue::None, InventoryAction::None);
        }
        if self.system_message_id.is_some() {
            self.system_message_id = None;
            self.combine_first_item_id = None;
            self.combine_slots = [None; 3];
            self.focus = InventoryFocus::Carousel;
            return (MenuSoundCue::Cancel, InventoryAction::None);
        }
        self.handle_mouse_move(mouse_x, mouse_y, viewport_w, viewport_h);
        let vp = UiViewport::ps2_512x480(viewport_w, viewport_h, self.ui_layout_mode);
        let Some((center_x, center_y)) = vp.window_to_virtual(mouse_x, mouse_y) else {
            return (MenuSoundCue::None, InventoryAction::None);
        };

        if self.focus == InventoryFocus::ExamineOverlay {
            return self.handle_nav(MenuNavAction::Confirm, inventory, snapshot);
        }

        if self.focus == InventoryFocus::RadioVolume {
            self.focus = InventoryFocus::Carousel;
            return (MenuSoundCue::Confirm, InventoryAction::None);
        }

        if self.focus == InventoryFocus::CommandWindow {
            if let Some((cmd_x, cmd_y)) =
                vp.window_to_virtual_anchored(UiAnchor::Right, mouse_x, mouse_y)
            {
                if let Some(row) = command_window_row(cmd_x, cmd_y) {
                    if row < self.active_commands.len() {
                        self.command_index = row;
                        return self.handle_command_window_nav(
                            MenuNavAction::Confirm,
                            inventory,
                            true,
                        );
                    }
                    return (MenuSoundCue::None, InventoryAction::None);
                }
            }
            self.focus = InventoryFocus::Carousel;
            return (MenuSoundCue::Cancel, InventoryAction::None);
        }

        for btn in CornerButton::ALL {
            let anchor = corner_button_anchor(btn);
            if let Some((bx, by)) = vp.window_to_virtual_anchored(anchor, mouse_x, mouse_y) {
                let (x0, y0, x1, y1) = btn.hitbox_512x448();
                if bx >= x0 && bx <= x1 && by >= y0 && by <= y1 {
                    self.focus = InventoryFocus::Corner(btn);
                    return self.handle_corner_nav(btn, MenuNavAction::Confirm, snapshot);
                }
            }
        }

        if (154.0..=320.0).contains(&center_y) && !self.owned_items.is_empty() {
            let nav = if center_x < CAROUSEL_RETICLE_X_MIN {
                MenuNavAction::Left
            } else if center_x > CAROUSEL_RETICLE_X_MAX {
                MenuNavAction::Right
            } else {
                MenuNavAction::Confirm
            };
            if self.focus == InventoryFocus::CombineTarget {
                return self.handle_combine_nav(nav);
            }
            self.focus = InventoryFocus::Carousel;
            return self.handle_carousel_nav(nav, inventory, snapshot);
        }

        (MenuSoundCue::None, InventoryAction::None)
    }

    /// Handles mouse wheel scrolling while Inventory is open (`steps > 0` = scroll down/next,
    /// `steps < 0` = scroll up/previous).
    pub fn handle_mouse_wheel(
        &mut self,
        steps: i32,
        inventory: &InventoryManager,
        snapshot: &InventoryPlayerSnapshot,
    ) -> (MenuSoundCue, InventoryAction) {
        if !self.is_open || self.fade_transition != InventoryFadeTransition::None || steps == 0 {
            return (MenuSoundCue::None, InventoryAction::None);
        }
        match self.focus {
            InventoryFocus::Carousel | InventoryFocus::CombineTarget => {
                let nav = if steps > 0 {
                    MenuNavAction::Right
                } else {
                    MenuNavAction::Left
                };
                self.handle_nav(nav, inventory, snapshot)
            }
            InventoryFocus::CommandWindow => {
                let nav = if steps > 0 {
                    MenuNavAction::Down
                } else {
                    MenuNavAction::Up
                };
                self.handle_nav(nav, inventory, snapshot)
            }
            _ => (MenuSoundCue::None, InventoryAction::None),
        }
    }
}
