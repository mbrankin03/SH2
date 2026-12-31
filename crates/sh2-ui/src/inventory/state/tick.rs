//! Per-frame animation, fade transition, and pulse update for [`InventoryScreen`].

use super::{
    InventoryScreen, EXAMINE_POPUP_DISMISS_SLIT_RECT, EXAMINE_POPUP_OPEN_RECT,
    FOCUS_ANCHOR_COL_STEP_512,
};
use crate::inventory::widgets::{
    move_near, ITEM_ALLAY_FADE_STEP, ITEM_ALLAY_MAX_FADE, ITEM_ALLAY_PULSE_MAX,
    ITEM_ALLAY_PULSE_MIN, ITEM_ALLAY_PULSE_RATE, LOOK_COMBINE_FADE_RATE, LOOK_COMMAND_GLOW_STEP,
    LOOK_COMMAND_MAX_GLOW,
};
use crate::inventory::{
    CornerButton, ExaminePhase, InventoryAction, InventoryFadeTransition, InventoryFocus,
    InventoryPlayerSnapshot, CAROUSEL_SCALE_STEP, CAROUSEL_SELECTED_SCALE,
    INVENTORY_FADE_DURATION_SEC,
};

impl InventoryScreen {
    /// Advances ECG animation, 3D carousel rotation, scale lerp, `item_allay` pulse/fade,
    /// `sprite` tab pulse, `look_command` eased cursor/glow, `look_combine` fade, and `0.5` s
    /// `ScreenEffectFadeStart` transitions (`SLUS_202.28` `itemmainmain` `0x001cddd0`).
    ///
    /// Returns a deferred [`InventoryAction`] (e.g. `OpenOptions` / `OpenMemo` / `OpenMap`) once a
    /// `0.5` s fade-to-black subscreen transition finishes (`otn_itemmain.c:497, 530, 567`).
    pub fn tick(&mut self, dt: f32, snapshot: &InventoryPlayerSnapshot) -> Option<InventoryAction> {
        if !self.is_open {
            return None;
        }
        let dt = dt.clamp(0.0, 0.1);
        let ticks_30hz = dt * 30.0;
        self.health_ecg.tick(dt, snapshot.hp, snapshot.max_hp);
        // 30 Hz PS2 step: `CAROUSEL_SCALE_STEP` (`0.1`) per 1/30s frame (`itemmainmain` `0x001ce1a4`)
        self.item_yaw_rad = (self.item_yaw_rad + dt * 0.9) % std::f32::consts::TAU;
        if self.selected_scale < CAROUSEL_SELECTED_SCALE {
            self.selected_scale = (self.selected_scale + CAROUSEL_SCALE_STEP * ticks_30hz)
                .min(CAROUSEL_SELECTED_SCALE);
        }

        // `sprite` (`0x001d8890`) active tab pulse (`_DAT_0116e61c`: `+0.04` per 30 Hz tick, wraps at `2.0`)
        self.tab_pulse += 0.04 * ticks_30hz;
        if self.tab_pulse >= 2.0 {
            self.tab_pulse -= 2.0;
        }

        // `item_allay` (`0x001d7640`) arrow brightness triangle-wave (`50..350` at `180/s`) & fade (`0..32`)
        self.arrow_pulse += dt * ITEM_ALLAY_PULSE_RATE;
        if self.arrow_pulse > ITEM_ALLAY_PULSE_MAX {
            self.arrow_pulse = ITEM_ALLAY_PULSE_MIN;
        }
        if self.focus == InventoryFocus::Carousel {
            self.arrow_fade =
                (self.arrow_fade + ITEM_ALLAY_FADE_STEP * ticks_30hz).min(ITEM_ALLAY_MAX_FADE);
        } else {
            self.arrow_fade = (self.arrow_fade - ITEM_ALLAY_FADE_STEP * ticks_30hz).max(0.0);
        }

        // `look_command` (`0x001d8f50`) eased cursor Y via `move_near(2.0, 0.2, ...)` & glow (`0..40`)
        let cur_scaled = self.command_cursor_y * 1000.0;
        let tgt_scaled = (self.command_index as f32) * 1000.0;
        let next_scaled = move_near(2.0, 0.2, cur_scaled, tgt_scaled, dt);
        self.command_cursor_y = (next_scaled as i32) as f32 / 1000.0;

        if self.focus == InventoryFocus::CommandWindow {
            self.command_glow = (self.command_glow + LOOK_COMMAND_GLOW_STEP * ticks_30hz)
                .min(LOOK_COMMAND_MAX_GLOW);
        } else if self.focus == InventoryFocus::RadioVolume {
            self.command_glow = 0.0;
        } else {
            self.command_glow = (self.command_glow - LOOK_COMMAND_GLOW_STEP * ticks_30hz).max(0.0);
        }

        // `look_combine` (`0x001da490`) 3-slot green overlay fade (`±4.0/s`)
        self.combine_slots[0] = self.combine_first_item_id;
        let has_combine = self.combine_slots.iter().any(Option::is_some);
        if has_combine {
            self.combine_fade = (self.combine_fade + dt * LOOK_COMBINE_FADE_RATE).min(1.0);
        } else {
            self.combine_fade = (self.combine_fade - dt * LOOK_COMBINE_FADE_RATE).max(0.0);
        }

        // Inventory & fullscreen Examine fade-in / fade-out (`SLUS_202.28` `itemmain` `0x001cdb40:86`,
        // `item_fade_out` `0x001db0e0:3740`, `item_examine_fade_out` `0x001db170:3769`: `0.5` s).
        let fade_rate = 1.0 / INVENTORY_FADE_DURATION_SEC;
        match self.fade_transition {
            InventoryFadeTransition::None => {
                if self.screen_fade_alpha > 0.0 {
                    self.screen_fade_alpha = (self.screen_fade_alpha - dt * fade_rate).max(0.0);
                }
            }
            InventoryFadeTransition::ClosingToGameplay => {
                self.screen_fade_alpha = (self.screen_fade_alpha + dt * fade_rate).min(1.0);
                if self.screen_fade_alpha >= 1.0 {
                    self.fade_transition = InventoryFadeTransition::None;
                    self.close();
                    return Some(InventoryAction::Close);
                }
            }
            InventoryFadeTransition::OpeningSubscreen(btn) => {
                self.screen_fade_alpha = (self.screen_fade_alpha + dt * fade_rate).min(1.0);
                if self.screen_fade_alpha >= 1.0 {
                    self.fade_transition = InventoryFadeTransition::None;
                    return Some(match btn {
                        CornerButton::Option => InventoryAction::OpenOptions,
                        CornerButton::Memo => InventoryAction::OpenMemo,
                        CornerButton::Map => InventoryAction::OpenMap,
                    });
                }
            }
            InventoryFadeTransition::EnteringFullscreenExamine => {
                self.screen_fade_alpha = (self.screen_fade_alpha + dt * fade_rate).min(1.0);
                if self.screen_fade_alpha >= 1.0 {
                    self.fade_transition = InventoryFadeTransition::None;
                    self.examine_page = 0;
                    self.examine_rgb = 128.0;
                    self.examine_phase = ExaminePhase::FullscreenInspect;
                    self.focus = InventoryFocus::ExamineOverlay;
                }
            }
            InventoryFadeTransition::ExitingFullscreenExamine => {
                self.screen_fade_alpha = (self.screen_fade_alpha + dt * fade_rate).min(1.0);
                if self.screen_fade_alpha >= 1.0 {
                    self.fade_transition = InventoryFadeTransition::None;
                    self.examine_page = 0;
                    self.examine_rgb = 128.0;
                    self.focus = InventoryFocus::Carousel;
                }
            }
        }

        // `SLUS_202.28` `item_position` (`0x001d3270`, `otn_itemmain.c:1482-1495`) & `sh2pc.exe`
        // `FUN_0046bcf0` (`0x0046bcf0:5847`): smooth carousel angular scroll easing via
        // `move_near(div = 20.0, speed = 64.0 + 110.0 = 174.0, cur * 1000.0, 0.0) * 0.001`
        // (`_DAT_0116e3d4 = 0x40` for digital/discrete step in `cur_step` `0x001cec30:447,464`).
        // Clears `carousel_scroll_locked` (`DAT_0116e3e7 = 0`) only once settled to `0.0`.
        if self.carousel_anim_offset.abs() > 0.001 {
            let next_milli = move_near(20.0, 174.0, self.carousel_anim_offset * 1000.0, 0.0, dt);
            self.carousel_anim_offset = next_milli * 0.001;
            if self.carousel_anim_offset.abs() < 0.002 {
                self.carousel_anim_offset = 0.0;
                self.carousel_scroll_locked = false;
            }
        } else {
            self.carousel_anim_offset = 0.0;
            self.carousel_scroll_locked = false;
        }

        // `sh2pc.exe` `FUN_0046af30` (`0x0046af30`) + `look_zanzo` (`0x001daab0`): glide the 4-edge
        // blue focus reticle and continuous `focus_anchor_t` toward the active target via the
        // identical `move_near(2.0, 1.0)` curve (`FOCUS_ANCHOR_COL_STEP_512 = 160.0` column step).
        self.prev_focus_rect = self.focus_rect;
        self.prev_focus_anchor_t = self.focus_anchor_t;
        if self.focus != InventoryFocus::ExamineOverlay {
            let tgt = self.target_focus_rect();
            for (cur, &t) in self.focus_rect.iter_mut().zip(tgt.iter()) {
                *cur = move_near(2.0, 1.0, *cur, t, dt);
            }
            let tgt_anchor_px = crate::inventory::inventory_focus_anchor(self.focus).horiz_factor()
                * FOCUS_ANCHOR_COL_STEP_512;
            let cur_anchor_px = self.focus_anchor_t * FOCUS_ANCHOR_COL_STEP_512;
            self.focus_anchor_t =
                move_near(2.0, 1.0, cur_anchor_px, tgt_anchor_px, dt) / FOCUS_ANCHOR_COL_STEP_512;
        }

        // `InlinePopup` open/dismiss vertical flip-collapse animation (`sh2pc.exe` `FUN_0046af30`
        // `case 0xc` `(156, 74)..(356, 274)` <-> `case 0xd` `(201, 172)..(311, 176)` 4 px slit,
        // `move_near(div = 2.0, min_step = 1.0)` at 30 Hz).
        if self.focus == InventoryFocus::ExamineOverlay {
            match self.examine_phase {
                ExaminePhase::InlinePopup => {
                    for (cur, &tgt) in self
                        .examine_popup_rect
                        .iter_mut()
                        .zip(EXAMINE_POPUP_OPEN_RECT.iter())
                    {
                        *cur = move_near(2.0, 1.0, *cur, tgt, dt);
                    }
                }
                ExaminePhase::InlineClosing => {
                    let mut settled = true;
                    for (cur, &tgt) in self
                        .examine_popup_rect
                        .iter_mut()
                        .zip(EXAMINE_POPUP_DISMISS_SLIT_RECT.iter())
                    {
                        *cur = move_near(2.0, 1.0, *cur, tgt, dt);
                        if (*cur - tgt).abs() > 0.5 {
                            settled = false;
                        }
                    }
                    if settled {
                        self.examine_popup_rect = EXAMINE_POPUP_DISMISS_SLIT_RECT;
                        // `sh2pc.exe` `sh2pc_00460000.c:4874-4876` (shifted `+3` from `SLUS_202.28`
                        // `otn_itemmain.c:660-666` `0x2f..=0x31`): 2-sided Wood Side Apartments coins
                        // (`0x32` Snake, `0x33` Old Man, `0x34` Prisoner) flip from front (`0`) to back (`1`).
                        let is_two_sided_coin =
                            matches!(self.selected_item_id(), Some(0x32..=0x34));
                        if is_two_sided_coin && self.examine_coin_side == 0 {
                            self.examine_coin_side = 1;
                            self.examine_phase = ExaminePhase::InlinePopup;
                        } else {
                            self.examine_coin_side = 0;
                            self.examine_phase = ExaminePhase::InlinePopup;
                            self.focus = InventoryFocus::Carousel;
                            self.focus_rect = EXAMINE_POPUP_DISMISS_SLIT_RECT;
                            self.focus_anchor_t = 0.0;
                            self.prev_focus_anchor_t = 0.0;
                        }
                    }
                }
                ExaminePhase::FullscreenInspect | ExaminePhase::FullscreenReading => {}
            }
        }

        // `examine_main` (`0x001d3a00` lines 1678–1681): dim `_examine_rgb` from `0x80` (128) down
        // to `0x45` (69) at `-300.0 * dt` while reading fullscreen text over the examine image.
        if self.focus == InventoryFocus::ExamineOverlay
            && self.examine_phase == ExaminePhase::FullscreenReading
            && self.examine_rgb > 69.0
        {
            self.examine_rgb = (self.examine_rgb - dt * 300.0).max(69.0);
        }

        // `sh2pc.exe` `font_print` (`0x00472a20`, `sh2pc_00470000.c:2244-2246`):
        // `if (DAT_009417a9 != 4) DAT_009419f4 = 0;` — clear inline map-too-dark message as soon
        // as focus leaves `CornerButton::Map`.
        if self.map_too_dark_message.is_some()
            && self.focus != InventoryFocus::Corner(CornerButton::Map)
        {
            self.map_too_dark_message = None;
        }

        if self.status_toast_timer > 0.0 {
            self.status_toast_timer = (self.status_toast_timer - dt).max(0.0);
            if self.status_toast_timer == 0.0 {
                self.status_toast = None;
            }
        }
        None
    }
}
