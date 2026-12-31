//! State machine & input navigation for [`InventoryScreen`] (`Item/otn_itemmain.c`).

mod input;
mod submenus;
mod tick;

#[cfg(test)]
mod carousel_nav_tests;
#[cfg(test)]
mod tests;

use crate::inventory::health_ecg::HealthEcgState;
use crate::inventory::widgets::{ITEM_ALLAY_MAX_FADE, ITEM_ALLAY_PULSE_MIN};
use crate::inventory::{
    CornerButton, ExaminePhase, InventoryFadeTransition, InventoryFocus, InventoryPlayerSnapshot,
    ItemCommand, CAROUSEL_UNSELECTED_SCALE, DEFAULT_RADIO_VOLUME,
};
use sh2_core::inventory::{
    ammo_for_firearm, firearm_for_ammo, is_equippable_weapon_item, item_metadata, InventoryManager,
    ItemCategory, CATALOG_ITEM_COUNT, ITEM_ID_RADIO,
};
use sh2_core::lighting::darkness::ITEM_ID_FLASHLIGHT;

/// Inline examine open rect in `512x448` PS2 space (`sh2pc.exe` `FUN_0046af30` `case 0xc`:
/// `(-100, -150) .. (+100, +50)` centered -> `(156, 74) .. (356, 274)`).
pub const EXAMINE_POPUP_OPEN_RECT: [f32; 4] = [156.0, 74.0, 356.0, 274.0];

/// Inline examine dismiss flip-collapse slit rect in `512x448` PS2 space (`sh2pc.exe` `FUN_0046af30`
/// `case 0xd`: `(-55, -52) .. (+55, -48)` centered -> `(201, 172) .. (311, 176)`, 4 px tall).
pub const EXAMINE_POPUP_DISMISS_SLIT_RECT: [f32; 4] = [201.0, 172.0, 311.0, 176.0];

/// Command Window focus rect in `512x448` PS2 space (`sh2pc.exe` `FUN_0046af30` `case 5`:
/// `(336, 21) .. (496, 144)`), used as the starting quad when opening an inline examine popup.
pub const EXAMINE_POPUP_CMD_START_RECT: [f32; 4] = [336.0, 21.0, 496.0, 144.0];

/// Column center spacing in `512x448` PS2 space (`sprite` `0x001d8c80..0x001d8c84`:
/// `186.0 - 26.0 = 160.0`), matching the exact `FUN_0046af30` reticle center delta between
/// `Center` (`256`) and `Option` (`96`) / `Map` (`416`) so cross-anchor easing shares the
/// identical `move_near(2.0, 1.0)` curve (`SH2-512`).
pub const FOCUS_ANCHOR_COL_STEP_512: f32 = 160.0;

/// Authentic PS2 / SH2:EE Single-Screen Status & Inventory state machine (`Item/otn_itemmain.c`).
#[derive(Debug, Clone)]
pub struct InventoryScreen {
    /// Whether the Status / Inventory screen is currently open.
    pub is_open: bool,
    /// Ordered list of currently owned item IDs (`1..=85`) shown in the carousel.
    pub owned_items: Vec<u8>,
    /// Currently selected index in `owned_items`.
    pub selected_index: usize,
    /// Active input focus zone.
    pub focus: InventoryFocus,
    /// Available commands in the open command pop-up window.
    pub active_commands: Vec<ItemCommand>,
    /// Highlighted row index in `active_commands`.
    pub command_index: usize,
    /// First item ID chosen when `focus == InventoryFocus::CombineTarget`.
    pub combine_first_item_id: Option<u8>,
    /// Up to 3 staged combine preview slots (`_DAT_0116e644.._DAT_0116e648`, `look_combine` `0x001da490`).
    pub combine_slots: [Option<u8>; 3],
    /// Combine overlay fade (`0.0..=1.0`, `_DAT_0116e64c`, `±4.0/s`).
    pub combine_fade: f32,
    /// Most recently combined pseudo-item (`86..=96`) ready for contextual `Use`.
    pub active_combo_id: Option<u8>,
    /// 3D carousel turntable yaw angle in radians (`item_screen_obj.c`).
    pub item_yaw_rad: f32,
    /// Selected carousel item scale (`0.8..=1.0`, `itemmainmain` `0x001ce188`).
    pub selected_scale: f32,
    /// `item_allay` (`0x001d7640`) brightness triangle-wave phase (`_DAT_0116e614`, `0..350`, wraps to `50`).
    pub arrow_pulse: f32,
    /// `item_allay` (`0x001d7640`) fade alpha (`_DAT_0116e618`, `0.0..=32.0`, `±4.0` per 30 Hz tick).
    pub arrow_fade: f32,
    /// `sprite` (`0x001d8890`) active-tab pulse phase (`_DAT_0116e61c`, `0.0..2.0`, `+0.04` per 30 Hz tick).
    pub tab_pulse: f32,
    /// `look_command` (`0x001d8f50`) smoothly eased command row index (`_DAT_0116e3dc`, via `move_near`).
    pub command_cursor_y: f32,
    /// `look_command` (`0x001d8f50`) green-teal glow intensity (`_DAT_0116e3d8`, `0.0..=40.0`, `±6` per 30 Hz tick).
    pub command_glow: f32,
    /// Pocket Radio volume level (`0..=15`, `DAT_01126900`, default `0xc = 12` from `ItemDataInit` `0x001ad860`).
    pub radio_volume: u8,
    /// Top-left Health ECG Status Box animation state (`look_hp` `0x001d9660`).
    pub health_ecg: HealthEcgState,
    /// Optional status feedback toast message shown briefly in the footer.
    pub status_toast: Option<String>,
    /// Remaining duration in seconds for `status_toast`.
    pub status_toast_timer: f32,
    /// Active retail inventory system message ID (`SLUS_202.28` `DAT_0116e620` in `font_print`
    /// `0x001d4c00`, `Item/otn_itemmain.c:2018-2053`): e.g. `Some(0x10)` =
    /// `"It looks like I can't use that here."` (`item_msg_e.mes[0x10]`), held in the description
    /// box until Confirm or Cancel is pressed.
    pub system_message_id: Option<usize>,
    /// Active retail PC map-too-dark inline inventory message (`sh2pc.exe` `cur_step` `0x00473fc0`
    /// `sh2pc_00470000.c:3528` `DAT_009419f4 = 9` -> `font_print` `0x00472a20`
    /// `sh2pc_00470000.c:2242-2246`: `kage_font(&common_msg, 2, 0x2d, 0x154)`).
    ///
    /// Drawn in white `kage_font` at `(45, 340)` in the `512x448` PS2 canvas while focus stays on
    /// [`CornerButton::Map`] (`DAT_009417a9 == 4`), and cleared automatically as soon as focus
    /// leaves `Map` (`if (DAT_009417a9 != 4) DAT_009419f4 = 0`).
    /// Note: `SLUS_202.28` prototype `otn_itemmain.c:565-570` lacked this dark check; retail
    /// `sh2pc.exe` added `DAT_009419f4 = 9` so dark-room map rejection stays on Inventory.
    pub map_too_dark_message: Option<String>,
    /// True when the player's current room is too dark to read the map (`sh2pc.exe` `0x00473fc0`
    /// `sh2pc_00470000.c:3516-3534`), so confirming [`CornerButton::Map`] immediately emits
    /// `InventoryAction::OpenMap` without starting a `0.5` s fade-to-black transition.
    pub map_too_dark: bool,
    /// Native-upgrade toggle: allow free 3D item orbit & zoom in `ExamineOverlay` (`false` = 1:1 PS2).
    pub enable_free_item_orbit: bool,
    /// Free-orbit yaw in radians when `enable_free_item_orbit` is enabled.
    pub examine_yaw_rad: f32,
    /// Free-orbit pitch in radians when `enable_free_item_orbit` is enabled.
    pub examine_pitch_rad: f32,
    /// Free-orbit zoom multiplier `[0.5, 2.5]` when `enable_free_item_orbit` is enabled.
    pub examine_zoom: f32,
    /// Active page index in multi-page `\x0c`-delimited `examine_text` (`EvSubMessage` pagination).
    pub examine_page: usize,
    /// Active `ExamineOverlay` phase (`InlinePopup` vs 2-phase `examine_main` `0x001d3a00`).
    pub examine_phase: ExaminePhase,
    /// Fullscreen examine image brightness `_examine_rgb` (`0x80 = 128.0` -> `0x45 = 69.0` at `-300.0 * dt`,
    /// `SLUS_202.28` `examine_main` `0x001d3a00` lines 1678–1681).
    pub examine_rgb: f32,
    /// Animated 4-edge quad `[x0, y0, x1, y1]` in `512x448` PS2 space for `InlinePopup` /
    /// `InlineClosing` (`sh2pc.exe` `FUN_0046af30` `case 0xc <-> case 0xd` via `move_near(2.0, 1.0)`).
    pub examine_popup_rect: [f32; 4],
    /// Front (`0`) vs back (`1`) side during 2-sided Wood Side coin examine (`sh2pc.exe`
    /// `sh2pc_00460000.c:4874-4876`: retail PC IDs `0x32..=0x34` = Snake / Old Man / Prisoner,
    /// shifted `+3` from `SLUS_202.28` `otn_itemmain.c:646-666` `0x2f..=0x31`).
    pub examine_coin_side: u8,
    /// Smooth carousel angular scroll offset in slots (`SLUS_202.28` `item_position` `0x001d3270` /
    /// `sh2pc.exe` `FUN_0046bcf0`, eased to `0.0` via `move_near(20.0, 174.0)`).
    /// Positive (`+1.0` after stepping Right) means items are gliding leftward into center;
    /// negative (`-1.0` after stepping Left) means items are gliding rightward into center.
    pub carousel_anim_offset: f32,
    /// Carousel scroll-in-flight lock (`SLUS_202.28` `DAT_0116e3e7` in `cur_step` `0x001cec30` /
    /// `sh2pc.exe` `DAT_009417c3` in `FUN_00473f60` `0x00473f60`): set to `true` when stepping
    /// Left/Right and cleared only once `item_position` (`0x001d3270:1493-1495`) settles to `0.0`.
    /// Prevents rapid repeat, OS key-repeat, or analog stick snapback from skipping items.
    pub carousel_scroll_locked: bool,
    /// Animated 4-edge focus reticle `[x0, y0, x1, y1]` in `512x448` PS2 space (`FUN_0046af30`).
    pub focus_rect: [f32; 4],
    /// Previous frame's `focus_rect` for `look_zanzo` (`0x001daab0`) motion-trail rendering.
    pub prev_focus_rect: [f32; 4],
    /// Continuous horizontal anchor factor (`-1.0` = `Left`, `0.0` = `Center`, `+1.0` = `Right`)
    /// easing in lockstep with `focus_rect` so cross-anchor transitions never teleport (`SH2-512`).
    pub focus_anchor_t: f32,
    /// Previous frame's `focus_anchor_t` for origin-anchored `look_zanzo` motion trails (`SH2-512`).
    pub prev_focus_anchor_t: f32,
    /// Inventory screen fade-to-black alpha (`1.0` = solid black, `0.0` = fully visible;
    /// `SLUS_202.28` `itemmain` `0x001cdb40:86` & `item_fade_out` `0x001db0e0:3740`: `0.5` s).
    pub screen_fade_alpha: f32,
    /// Pending fade-to-black screen transition (`DAT_0116e65c` in `otn_itemmain.c`).
    pub fade_transition: InventoryFadeTransition,
    /// Optional localized `item_x_msg_<lang>.mes` / `item_msg_<lang>.mes` message table (`SH2-263`).
    pub localized_messages: Option<std::sync::Arc<sh2_assets::formats::mes::MessageTable>>,
    /// Active UI aspect-ratio layout mode (`SH2-512`, default `Authentic4x3Pillarbox`).
    pub ui_layout_mode: crate::layout::UiAspectLayoutMode,
}

impl Default for InventoryScreen {
    fn default() -> Self {
        Self::new()
    }
}

impl InventoryScreen {
    /// Creates a closed `InventoryScreen`.
    pub fn new() -> Self {
        Self {
            is_open: false,
            owned_items: Vec::new(),
            selected_index: 0,
            focus: InventoryFocus::Carousel,
            active_commands: Vec::new(),
            command_index: 0,
            combine_first_item_id: None,
            combine_slots: [None; 3],
            combine_fade: 0.0,
            active_combo_id: None,
            item_yaw_rad: 0.0,
            selected_scale: CAROUSEL_UNSELECTED_SCALE,
            arrow_pulse: ITEM_ALLAY_PULSE_MIN,
            arrow_fade: ITEM_ALLAY_MAX_FADE,
            tab_pulse: 0.0,
            command_cursor_y: 0.0,
            command_glow: 0.0,
            radio_volume: DEFAULT_RADIO_VOLUME,
            health_ecg: HealthEcgState::new(),
            status_toast: None,
            status_toast_timer: 0.0,
            system_message_id: None,
            map_too_dark_message: None,
            map_too_dark: false,
            enable_free_item_orbit: false,
            examine_yaw_rad: 0.0,
            examine_pitch_rad: 0.0,
            examine_zoom: 1.0,
            examine_page: 0,
            examine_phase: ExaminePhase::InlinePopup,
            examine_rgb: 128.0,
            examine_popup_rect: EXAMINE_POPUP_DISMISS_SLIT_RECT,
            examine_coin_side: 0,
            carousel_anim_offset: 0.0,
            carousel_scroll_locked: false,
            focus_rect: [201.0, 159.0, 311.0, 289.0],
            prev_focus_rect: [201.0, 159.0, 311.0, 289.0],
            focus_anchor_t: 0.0,
            prev_focus_anchor_t: 0.0,
            screen_fade_alpha: 0.0,
            fade_transition: InventoryFadeTransition::None,
            localized_messages: None,
            ui_layout_mode: crate::layout::UiAspectLayoutMode::Authentic4x3Pillarbox,
        }
    }

    /// Returns `true` when a fullscreen `examine_main` (`0x001d3a00`) overlay (`Letter from Mary`,
    /// `Laura's Letter`, Rebirth books) is active and the top-left 3D `Status` snapshot must be hidden.
    pub fn is_fullscreen_examine(&self) -> bool {
        self.focus == InventoryFocus::ExamineOverlay
            && matches!(
                self.examine_phase,
                ExaminePhase::FullscreenInspect | ExaminePhase::FullscreenReading
            )
    }

    /// Opens the Status / Inventory screen, refreshing the owned item carousel from `inventory`.
    /// Per `PatchInventoryBGM.cpp` (`0x005166e8`), opening Inventory freezes world simulation
    /// while preserving ambient room BGM playback.
    pub fn open(&mut self, inventory: &InventoryManager) {
        self.is_open = true;
        self.fade_transition = InventoryFadeTransition::None;
        self.screen_fade_alpha = 1.0;
        self.examine_popup_rect = EXAMINE_POPUP_DISMISS_SLIT_RECT;
        self.examine_coin_side = 0;
        self.carousel_anim_offset = 0.0;
        self.carousel_scroll_locked = false;
        self.focus_rect = [201.0, 159.0, 311.0, 289.0];
        self.prev_focus_rect = self.focus_rect;
        self.focus_anchor_t = 0.0;
        self.prev_focus_anchor_t = 0.0;
        self.focus = InventoryFocus::Carousel;
        self.active_commands.clear();
        self.command_index = 0;
        self.combine_first_item_id = None;
        self.combine_slots = [None; 3];
        self.combine_fade = 0.0;
        self.selected_scale = CAROUSEL_UNSELECTED_SCALE;
        self.arrow_pulse = ITEM_ALLAY_PULSE_MIN;
        self.arrow_fade = ITEM_ALLAY_MAX_FADE;
        self.tab_pulse = 0.0;
        self.command_cursor_y = 0.0;
        self.command_glow = 0.0;
        self.status_toast = None;
        self.status_toast_timer = 0.0;
        self.system_message_id = None;
        self.map_too_dark_message = None;
        self.refresh_owned_items(inventory);
    }

    /// Closes the Status / Inventory screen.
    pub fn close(&mut self) {
        self.is_open = false;
        self.carousel_anim_offset = 0.0;
        self.carousel_scroll_locked = false;
        self.focus = InventoryFocus::Carousel;
        self.active_commands.clear();
        self.combine_first_item_id = None;
        self.combine_slots = [None; 3];
        self.combine_fade = 0.0;
        self.system_message_id = None;
        self.map_too_dark_message = None;
    }

    /// Rebuilds `owned_items` in canonical Director's Cut catalog order (`1..=85`).
    pub fn refresh_owned_items(&mut self, inventory: &InventoryManager) {
        let prev_id = self.selected_item_id();
        self.owned_items.clear();
        for id in 1..=(CATALOG_ITEM_COUNT as u8) {
            if inventory.has_item(id) {
                self.owned_items.push(id);
            }
        }
        if self.owned_items.len() <= 1 {
            self.carousel_anim_offset = 0.0;
            self.carousel_scroll_locked = false;
        }
        if let Some(prev) = prev_id {
            if let Some(idx) = self.owned_items.iter().position(|&id| id == prev) {
                self.selected_index = idx;
                return;
            }
        }
        if self.selected_index >= self.owned_items.len() {
            self.selected_index = self.owned_items.len().saturating_sub(1);
        }
    }

    /// Returns the currently selected item ID in the carousel, if any.
    pub fn selected_item_id(&self) -> Option<u8> {
        self.owned_items.get(self.selected_index).copied()
    }

    /// Returns the exact `sh2pc.exe` `FUN_0046af30` target reticle rect `[x0, y0, x1, y1]` in
    /// `512x448` PS2 space for the current [`InventoryFocus`].
    #[must_use]
    pub fn target_focus_rect(&self) -> [f32; 4] {
        match self.focus {
            InventoryFocus::Carousel | InventoryFocus::CombineTarget => {
                [201.0, 159.0, 311.0, 289.0]
            }
            InventoryFocus::CommandWindow | InventoryFocus::RadioVolume => {
                [336.0, 21.0, 496.0, 144.0]
            }
            InventoryFocus::Corner(CornerButton::Option) => [16.0, 397.0, 176.0, 427.0],
            InventoryFocus::Corner(CornerButton::Memo) => [176.0, 397.0, 336.0, 427.0],
            InventoryFocus::Corner(CornerButton::Map) => [336.0, 397.0, 496.0, 427.0],
            InventoryFocus::ExamineOverlay => self.examine_popup_rect,
        }
    }

    /// Returns `true` when `focus_rect` and `focus_anchor_t` have settled on the active focus
    /// target (`DAT_0116e3e6 == 0` in `otn_itemmain.c:2611`), controlling outer L-bracket corners.
    #[must_use]
    pub fn is_focus_rect_settled(&self) -> bool {
        let tgt = self.target_focus_rect();
        let rect_settled = self
            .focus_rect
            .iter()
            .zip(tgt.iter())
            .all(|(cur, t)| (cur - t).abs() <= 0.5);
        let tgt_anchor = crate::inventory::inventory_focus_anchor(self.focus).horiz_factor();
        let anchor_settled =
            (self.focus_anchor_t - tgt_anchor).abs() * FOCUS_ANCHOR_COL_STEP_512 <= 0.5;
        rect_settled && anchor_settled
    }

    /// Displays a transient status message in the inventory footer.
    pub fn show_toast(&mut self, msg: impl Into<String>) {
        self.status_toast = Some(msg.into());
        self.status_toast_timer = 2.5;
    }

    /// Displays an authentic retail inventory system message (`item_msg_<lang>.mes[msg_id]`,
    /// `SLUS_202.28` `DAT_0116e620` in `event_item_use` `0x001d3840` / `font_print` `0x001d4c00`,
    /// `Item/otn_itemmain.c:1606, 2018-2053`) in the description box until Confirm or Cancel is pressed.
    pub fn show_system_message(&mut self, msg_id: usize) {
        self.system_message_id = Some(msg_id);
        self.map_too_dark_message = None;
        self.status_toast = None;
        self.status_toast_timer = 0.0;
    }

    /// Displays the retail PC `"It's too dark to read the map."` (`common_msg_<lang>.mes[2]`)
    /// inline inventory message (`sh2pc.exe` `0x00473fc0` `DAT_009419f4 = 9`, `font_print`
    /// `0x00472a20` `sh2pc_00470000.c:2242-2246`: `kage_font(&common_msg, 2, 0x2d, 0x154)`).
    ///
    /// Keeps focus on [`CornerButton::Map`], clears any fade-to-black scrim, and auto-clears
    /// when focus leaves `CornerButton::Map`.
    pub fn show_map_too_dark_message(&mut self, msg: impl Into<String>) {
        self.focus = InventoryFocus::Corner(CornerButton::Map);
        self.fade_transition = InventoryFadeTransition::None;
        self.screen_fade_alpha = 0.0;
        self.system_message_id = None;
        self.status_toast = None;
        self.status_toast_timer = 0.0;
        self.map_too_dark_message = Some(msg.into());
    }

    /// Returns the localized (or English fallback) text for the currently active
    /// [`Self::system_message_id`], if any.
    #[must_use]
    pub fn active_system_message_text(&self) -> Option<&str> {
        let msg_id = self.system_message_id?;
        crate::inventory::localized_strings::system_message(
            self.localized_messages.as_deref(),
            msg_id,
        )
    }

    /// Builds the authentic command pop-up options for `item_id` (`command_kind` @ `0x001d3610`).
    pub fn commands_for_item(
        &self,
        item_id: u8,
        inventory: &InventoryManager,
        snapshot: &InventoryPlayerSnapshot,
    ) -> Vec<ItemCommand> {
        let Some(meta) = item_metadata(item_id) else {
            return vec![ItemCommand::Look];
        };
        let mut cmds = Vec::with_capacity(3);
        if is_equippable_weapon_item(item_id) {
            // Covers both standard weapons and secret weapons (`12` Hyper Spray, `16` Chainsaw)
            if snapshot.equipped_weapon_item_id == Some(item_id) {
                cmds.push(ItemCommand::Unequip);
            } else {
                cmds.push(ItemCommand::Equip);
            }
            if let Some(ammo_id) = ammo_for_firearm(item_id) {
                if inventory.count(ammo_id) > 0 {
                    cmds.push(ItemCommand::Reload);
                }
            }
            cmds.push(ItemCommand::Look);
            return cmds;
        }
        match meta.category {
            ItemCategory::Consumable => {
                // Exact 1:1 `sh2pc.exe` `FUN_0046a110` (`0x0046a110`, `command_kind`, items `1..=3`
                // -> command group `2`) & `SLUS_202.28` `command_main` `case 2` (`0x001cf9e0`,
                // `otn_itemmain.c:768-790`): consumables (Health Drink, First-Aid Kit, Ampoule)
                // expose `Use` only (no `Examine`).
                cmds.push(ItemCommand::Use);
            }
            ItemCategory::Ammunition => {
                if let Some(firearm_id) = firearm_for_ammo(item_id) {
                    if inventory.has_item(firearm_id) {
                        cmds.push(ItemCommand::Reload);
                    }
                }
                cmds.push(ItemCommand::Look);
            }
            ItemCategory::Equipment => {
                if item_id == ITEM_ID_FLASHLIGHT {
                    cmds.push(if snapshot.flashlight_on {
                        ItemCommand::TurnOff
                    } else {
                        ItemCommand::TurnOn
                    });
                } else if item_id == ITEM_ID_RADIO {
                    cmds.push(if snapshot.radio_on {
                        ItemCommand::TurnOff
                    } else {
                        ItemCommand::TurnOn
                    });
                    cmds.push(ItemCommand::Volume);
                } else {
                    cmds.push(ItemCommand::Use);
                }
                cmds.push(ItemCommand::Look);
            }
            ItemCategory::KeyItem | ItemCategory::PuzzleItem | ItemCategory::SubScenarioItem => {
                // Exact `sh2pc.exe` `FUN_0046a110` (`0x0046a110`, `command_kind`):
                // Only combinable puzzle items (`case 1`: `0x23, 0x35, 0x36, 0x3e, 0x3f, 0x40` and
                // `case 10`: `0x24, 0x38, 0x39, 0x3b, 0x3c, 0x3d`) expose `Combine`; non-combinable
                // items like `Photo of Mary` (`0x14`) and `Letter from Mary` (`0x15`) show only
                // `Use` + `Examine` (`case 0xb` / `case 9`).
                cmds.push(ItemCommand::Use);
                let is_combinable = matches!(
                    item_id,
                    0x23 | 0x24
                        | 0x35
                        | 0x36
                        | 0x38
                        | 0x39
                        | 0x3b
                        | 0x3c
                        | 0x3d
                        | 0x3e
                        | 0x3f
                        | 0x40
                );
                if is_combinable {
                    cmds.push(ItemCommand::Combine);
                }
                cmds.push(ItemCommand::Look);
            }
            ItemCategory::Weapon | ItemCategory::SecretItem => {
                cmds.push(ItemCommand::Look);
                cmds.push(ItemCommand::Use);
            }
        }
        cmds
    }
}
