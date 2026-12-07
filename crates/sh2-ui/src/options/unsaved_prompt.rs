//! Unsaved-changes confirmation modal & dirty-row tracking for [`OptionsMenu`] (`SH2-253`).
//!
//! Styled to match `SLUS_202.28` `Item/otn_option.c` (`look_board` `0x002171a0`, `look_cur` `0x002184e0`)
//! while providing a clear 3-choice confirmation prompt (`Save & Apply`, `Discard`, `Cancel`)
//! whenever the user attempts to leave Options with modified settings.

use super::render::draw_polygon;
use super::subscreens::{viewport_512_448, OptionsSubScreen};
use super::{OptionsMenu, OptionsSoundCue, OptionsTab};
use crate::atlas_font::{AtlasFont, Sh2TextColor};
use crate::font::TextRasterizer;
use sh2_core::config::AppConfig;

/// Three-way confirmation choice presented when exiting Options with unsaved changes (`SH2-253`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UnsavedPromptChoice {
    /// Commit `draft_config` to `original_config`, persist to disk, apply to engine, and exit Options.
    #[default]
    SaveAndApply = 0,
    /// Revert `draft_config` back to `original_config`, restore live-previewed audio, and exit Options.
    Discard = 1,
    /// Close the prompt and remain in the Options menu to continue editing.
    Cancel = 2,
}

impl UnsavedPromptChoice {
    pub const ALL: [UnsavedPromptChoice; 3] = [
        UnsavedPromptChoice::SaveAndApply,
        UnsavedPromptChoice::Discard,
        UnsavedPromptChoice::Cancel,
    ];

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::SaveAndApply => "Save & Apply",
            Self::Discard => "Discard Changes",
            Self::Cancel => "Cancel (Keep Editing)",
        }
    }

    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::SaveAndApply => Self::Discard,
            Self::Discard => Self::Cancel,
            Self::Cancel => Self::SaveAndApply,
        }
    }

    #[must_use]
    pub const fn prev(self) -> Self {
        match self {
            Self::SaveAndApply => Self::Cancel,
            Self::Discard => Self::SaveAndApply,
            Self::Cancel => Self::Discard,
        }
    }
}

/// Virtual `512×448` top-left button geometry for the 3-row Unsaved Changes modal.
const MODAL_BTN_LEFT_X: f32 = 112.0;
const MODAL_BTN_RIGHT_X: f32 = 400.0;
const MODAL_BTN_BASE_Y: f32 = 210.0;
const MODAL_BTN_STEP_Y: f32 = 34.0;
const MODAL_BTN_HEIGHT: f32 = 28.0;

impl OptionsMenu {
    /// Returns the committed configuration baseline (`original_config`) used by runtime systems.
    #[must_use]
    pub fn committed_config(&self) -> &AppConfig {
        &self.original_config
    }

    /// Returns `true` if `draft_config` currently differs from the committed `original_config`.
    #[must_use]
    pub fn has_unsaved_changes(&self) -> bool {
        self.draft_config != self.original_config
    }

    /// Returns `true` if the row at `index` in `self.active_tab` represents a heavy engine option
    /// that takes effect on `Save & Apply` (swapchain/window modeset or async 4K texture reload).
    #[must_use]
    pub fn is_heavy_option_row(&self, index: usize) -> bool {
        let Some((label, _)) = self.item_display(index) else {
            return false;
        };
        matches!(
            label,
            "Resolution" | "Display Mode" | "World & Character Textures" | "Texture Quality"
        )
    }

    /// Returns `true` if the row at `index` in `self.active_tab` has unapplied changes relative
    /// to `original_config`. Submenu entry rows (`Game Options`, `Advanced Options`, etc.) report
    /// dirty if any option inside that category has been modified.
    #[must_use]
    pub fn is_row_dirty(&self, index: usize) -> bool {
        if !self.has_unsaved_changes() {
            return false;
        }
        match (self.active_tab, index) {
            (OptionsTab::Root, 0) => self.draft_config.game != self.original_config.game,
            (OptionsTab::Root, 1) => {
                self.draft_config.video != self.original_config.video
                    || self.draft_config.mods != self.original_config.mods
            }
            (OptionsTab::Root, 2) => self.draft_config.audio != self.original_config.audio,
            (OptionsTab::Root, 3) => self.draft_config.controls != self.original_config.controls,
            (OptionsTab::Video, 15) => {
                self.draft_config.detect_enhanced_preset()
                    != self.original_config.detect_enhanced_preset()
                    || self.draft_config.video != self.original_config.video
                    || self.draft_config.audio != self.original_config.audio
                    || self.draft_config.controls != self.original_config.controls
                    || self.draft_config.game != self.original_config.game
            }
            (OptionsTab::Video, 17) => self.draft_config.mods != self.original_config.mods,
            (OptionsTab::Mods, idx) => {
                if self.mods.is_empty() {
                    return false;
                }
                self.draft_config.mods.entries.get(idx)
                    != self.original_config.mods.entries.get(idx)
            }
            _ => {
                let Some((_, draft_val)) = self.item_display_cow(index) else {
                    return false;
                };
                if draft_val.is_empty() {
                    return false;
                }
                let mut baseline = OptionsMenu::new_with_audio_packs(
                    self.original_config.clone(),
                    self.audio_pack_status,
                );
                baseline.active_tab = self.active_tab;
                baseline.audio_devices = self.audio_devices.clone();
                baseline.sh2ee_installed = self.sh2ee_installed;
                baseline.sh2ee_footmark_present = self.sh2ee_footmark_present;
                let Some((_, orig_val)) = baseline.item_display_cow(index) else {
                    return false;
                };
                draft_val != orig_val
            }
        }
    }

    /// Opens the Unsaved Changes confirmation prompt if `draft_config != original_config`.
    /// Returns `true` if the prompt was opened (caller must keep Options open), or `false` if
    /// there are no unsaved changes and the caller may exit Options immediately.
    pub fn request_exit_with_prompt(&mut self) -> bool {
        if self.has_unsaved_changes() {
            self.sub_screen = OptionsSubScreen::UnsavedChangesPrompt;
            self.unsaved_choice = UnsavedPromptChoice::SaveAndApply;
            true
        } else {
            false
        }
    }

    /// Moves selection within [`OptionsSubScreen::UnsavedChangesPrompt`].
    pub fn navigate_unsaved_prompt(&mut self, delta: i32) -> OptionsSoundCue {
        if self.sub_screen != OptionsSubScreen::UnsavedChangesPrompt || delta == 0 {
            return OptionsSoundCue::None;
        }
        self.unsaved_choice = if delta > 0 {
            self.unsaved_choice.next()
        } else {
            self.unsaved_choice.prev()
        };
        OptionsSoundCue::CursorMove
    }

    /// Resolves Confirm inside [`OptionsSubScreen::UnsavedChangesPrompt`], closing the modal
    /// and returning the chosen [`UnsavedPromptChoice`].
    pub fn confirm_unsaved_prompt(&mut self) -> Option<UnsavedPromptChoice> {
        if self.sub_screen != OptionsSubScreen::UnsavedChangesPrompt {
            return None;
        }
        let choice = self.unsaved_choice;
        self.sub_screen = OptionsSubScreen::None;
        Some(choice)
    }

    /// Updates `unsaved_choice` when hovering over the 3 modal buttons in `512×448` options space.
    pub fn handle_unsaved_prompt_mouse_move(&mut self, ps2_x: f32, ps2_y: f32) -> bool {
        if self.sub_screen != OptionsSubScreen::UnsavedChangesPrompt {
            return false;
        }
        if let Some(choice) = unsaved_prompt_hit_test(ps2_x, ps2_y) {
            if self.unsaved_choice != choice {
                self.unsaved_choice = choice;
                return true;
            }
        }
        false
    }

    /// Handles a left mouse click inside [`OptionsSubScreen::UnsavedChangesPrompt`].
    pub fn handle_unsaved_prompt_mouse_click(
        &mut self,
        ps2_x: f32,
        ps2_y: f32,
    ) -> Option<UnsavedPromptChoice> {
        if self.sub_screen != OptionsSubScreen::UnsavedChangesPrompt {
            return None;
        }
        let choice = unsaved_prompt_hit_test(ps2_x, ps2_y)?;
        self.unsaved_choice = choice;
        self.sub_screen = OptionsSubScreen::None;
        Some(choice)
    }
}

fn unsaved_prompt_hit_test(ps2_x: f32, ps2_y: f32) -> Option<UnsavedPromptChoice> {
    if !(MODAL_BTN_LEFT_X..=MODAL_BTN_RIGHT_X).contains(&ps2_x) {
        return None;
    }
    for (idx, choice) in UnsavedPromptChoice::ALL.iter().enumerate() {
        let top = MODAL_BTN_BASE_Y + (idx as f32) * MODAL_BTN_STEP_Y - 4.0;
        if (top..=(top + MODAL_BTN_HEIGHT)).contains(&ps2_y) {
            return Some(*choice);
        }
    }
    None
}

/// Renders the centered Unsaved Changes confirmation dialog (`Save & Apply` / `Discard` / `Cancel`)
/// over the current Options screen (`SH2-253`).
pub fn draw_unsaved_changes_prompt(
    menu: &OptionsMenu,
    font: &AtlasFont,
    rast: &mut TextRasterizer,
) {
    // Darken the underlying Options panel so focus sits cleanly on the modal.
    rast.fill_rect(0, 0, rast.width, rast.height, [0, 0, 0, 175]);

    let (x_off, sx, sy) = viewport_512_448(rast);
    let to_centered = |cx: f32, cy: f32| -> (i32, i32) {
        (
            (x_off + (cx + 256.0) * sx).round() as i32,
            ((cy + 224.0) * sy).round() as i32,
        )
    };

    // Chamfered octagon modal box + outer border matching `look_board` (`0x002171a0`):
    // - `fill_color`: `[0x20, 0x20, 0x20, 0xd8]` (`0x20808080` dark charcoal)
    // - `border_color`: `[0x60, 0x60, 0xd0, 0x30]` (`0x30d06060` subtle octagon outline)
    let modal_pts = [
        to_centered(-158.0, -96.0),
        to_centered(158.0, -96.0),
        to_centered(174.0, -80.0),
        to_centered(174.0, 96.0),
        to_centered(158.0, 112.0),
        to_centered(-158.0, 112.0),
        to_centered(-174.0, 96.0),
        to_centered(-174.0, -80.0),
    ];
    let outer_pts = [
        to_centered(-160.0, -101.0),
        to_centered(160.0, -101.0),
        to_centered(179.0, -82.0),
        to_centered(179.0, 98.0),
        to_centered(160.0, 117.0),
        to_centered(-160.0, 117.0),
        to_centered(-179.0, 98.0),
        to_centered(-179.0, -82.0),
    ];
    let fill = [0x20, 0x20, 0x20, 0xd8];
    let border = [0x60, 0x60, 0xd0, 0x30];
    draw_polygon(rast, &modal_pts, Some(fill), Some(border));
    draw_polygon(rast, &outer_pts, None, Some(border));

    let cx = (x_off + 256.0 * sx).round() as usize;
    let title_y = (140.0 * sy).round() as usize;
    let sub_y = (172.0 * sy).round() as usize;
    let title_sz = (24.0 * sy).round().max(15.0) as usize;
    let sub_sz = (18.0 * sy).round().max(12.0) as usize;
    let btn_sz = (21.0 * sy).round().max(13.0) as usize;

    font.draw_line_centered(
        rast,
        "UNSAVED CHANGES",
        (cx, title_y),
        title_sz,
        Sh2TextColor::GoldSelected,
        true,
    );
    font.draw_line_centered(
        rast,
        "Apply and save modified settings?",
        (cx, sub_y),
        sub_sz,
        Sh2TextColor::SilverUnselected,
        true,
    );

    let btn_left = (x_off + MODAL_BTN_LEFT_X * sx).round().max(0.0) as usize;
    let btn_w = ((MODAL_BTN_RIGHT_X - MODAL_BTN_LEFT_X) * sx)
        .round()
        .max(1.0) as usize;
    let btn_h = (MODAL_BTN_HEIGHT * sy).round().max(1.0) as usize;

    for (idx, choice) in UnsavedPromptChoice::ALL.iter().enumerate() {
        let is_sel = menu.unsaved_choice == *choice;
        let row_y_v = MODAL_BTN_BASE_Y + (idx as f32) * MODAL_BTN_STEP_Y;
        let box_y = ((row_y_v - 4.0) * sy).round().max(0.0) as usize;
        if is_sel {
            // Neutral dark charcoal highlight matching `look_board` (`0x002171a0`) palette.
            rast.fill_rect(btn_left, box_y, btn_w, btn_h, [0x34, 0x34, 0x34, 0xd8]);
        } else {
            rast.fill_rect(btn_left, box_y, btn_w, btn_h, [0x18, 0x18, 0x18, 0x90]);
        }
        let color = if is_sel {
            Sh2TextColor::GoldSelected
        } else {
            Sh2TextColor::SilverUnselected
        };
        let text_y = (row_y_v * sy).round().max(0.0) as usize;
        font.draw_line_centered(rast, choice.label(), (cx, text_y), btn_sz, color, true);
    }
}
