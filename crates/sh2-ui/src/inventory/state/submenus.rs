//! Sub-focus navigation handlers (carousel, corner tabs, command window, radio volume, combine).

use super::{InventoryScreen, EXAMINE_POPUP_CMD_START_RECT};
use crate::inventory::widgets::RADIO_VOLUME_BARS;
use crate::inventory::{
    CornerButton, ExaminePhase, InventoryAction, InventoryFadeTransition, InventoryFocus,
    InventoryPlayerSnapshot, ItemCommand, CAROUSEL_UNSELECTED_SCALE,
};
use crate::menu::{MenuNavAction, MenuSoundCue};
use sh2_core::inventory::{
    ammo_for_firearm, combine_items, firearm_for_ammo, InventoryManager, ITEM_COMBOS,
};
use sh2_core::lighting::darkness::ITEM_ID_FLASHLIGHT;

/// Discrete single-slot carousel rotation direction (`SLUS_202.28` `cur_step` `0x001cec30`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CarouselStep {
    Left,
    Right,
}

impl InventoryScreen {
    /// Steps the inventory carousel by one slot in `dir`, enforcing the 1:1 PS2/PC
    /// scroll-in-flight lock (`SLUS_202.28` `cur_step` `0x001cec30`, `otn_itemmain.c:432-467`,
    /// `DAT_0116e3e7`; `sh2pc.exe` `FUN_00473f60` `0x00473f60`, `DAT_009417c3`).
    fn step_carousel(&mut self, dir: CarouselStep) -> (MenuSoundCue, InventoryAction) {
        if self.carousel_scroll_locked || self.owned_items.len() <= 1 {
            return (MenuSoundCue::None, InventoryAction::None);
        }
        let len = self.owned_items.len() as isize;
        let delta = match dir {
            CarouselStep::Left => -1,
            CarouselStep::Right => 1,
        };
        self.selected_index = (self.selected_index as isize + delta).rem_euclid(len) as usize;
        self.selected_scale = CAROUSEL_UNSELECTED_SCALE;
        // `panels.rs` projects each slot at `ofs + carousel_anim_offset`:
        // - Stepping Left (`-1`) promotes the previous `-1` item to `ofs = 0`, so it must start
        //   at `-1.0` and glide rightward to `0.0`.
        // - Stepping Right (`+1`) promotes the previous `+1` item to `ofs = 0`, so it must start
        //   at `+1.0` and glide leftward to `0.0`.
        self.carousel_anim_offset = delta as f32;
        self.carousel_scroll_locked = true;
        (MenuSoundCue::CursorMove, InventoryAction::None)
    }

    pub(super) fn handle_carousel_nav(
        &mut self,
        nav: MenuNavAction,
        inventory: &InventoryManager,
        snapshot: &InventoryPlayerSnapshot,
    ) -> (MenuSoundCue, InventoryAction) {
        match nav {
            MenuNavAction::Left => self.step_carousel(CarouselStep::Left),
            MenuNavAction::Right => self.step_carousel(CarouselStep::Right),
            MenuNavAction::Up | MenuNavAction::Down => {
                // Retail PC `sh2pc.exe` (`0x00473fc2..0x00473fd9`, `sh2pc_00470000.c:2957-2978`):
                // pressing Up/Down from Carousel (`DAT_009417a9 == 1`) enters the center bottom-row
                // button (`DAT_009417a9 = 3` = `CornerButton::Memo`, `x = 176..336`).
                self.focus = InventoryFocus::Corner(CornerButton::Memo);
                (MenuSoundCue::CursorMove, InventoryAction::None)
            }
            MenuNavAction::Confirm => {
                if let Some(item_id) = self.selected_item_id() {
                    self.active_commands = self.commands_for_item(item_id, inventory, snapshot);
                    self.command_index = 0;
                    self.focus = InventoryFocus::CommandWindow;
                    (MenuSoundCue::Confirm, InventoryAction::None)
                } else {
                    (MenuSoundCue::Cancel, InventoryAction::None)
                }
            }
            MenuNavAction::Cancel => {
                // `SLUS_202.28` `cur_step` (`0x001cec30`, `otn_itemmain.c:469`): closing Inventory
                // via Cancel is gated on `DAT_0116e3e7 == 0` (carousel settled).
                if self.carousel_scroll_locked {
                    return (MenuSoundCue::None, InventoryAction::None);
                }
                // `item_fade_out` (`0x001db0e0`): smoothly fade Inventory to black over `0.5` s;
                // `tick()` emits `Some(InventoryAction::Close)` once opaque black is reached so
                // gameplay starts its `PlayableMain` `case 3` (`gamemain.c:448`) fade-in from black.
                self.fade_transition = InventoryFadeTransition::ClosingToGameplay;
                (MenuSoundCue::Cancel, InventoryAction::None)
            }
        }
    }

    pub(super) fn handle_corner_nav(
        &mut self,
        btn: CornerButton,
        nav: MenuNavAction,
        snapshot: &InventoryPlayerSnapshot,
    ) -> (MenuSoundCue, InventoryAction) {
        match nav {
            MenuNavAction::Left => {
                // Retail PC `sh2pc.exe` (`0x00472c20..0x00472c50`) order: `Options | Memo | Map`
                let next = match btn {
                    CornerButton::Option => CornerButton::Map,
                    CornerButton::Memo => CornerButton::Option,
                    CornerButton::Map => CornerButton::Memo,
                };
                self.focus = InventoryFocus::Corner(next);
                if next != CornerButton::Map {
                    self.map_too_dark_message = None;
                }
                (MenuSoundCue::CursorMove, InventoryAction::None)
            }
            MenuNavAction::Right => {
                let next = match btn {
                    CornerButton::Option => CornerButton::Memo,
                    CornerButton::Memo => CornerButton::Map,
                    CornerButton::Map => CornerButton::Option,
                };
                self.focus = InventoryFocus::Corner(next);
                if next != CornerButton::Map {
                    self.map_too_dark_message = None;
                }
                (MenuSoundCue::CursorMove, InventoryAction::None)
            }
            MenuNavAction::Up | MenuNavAction::Down => {
                self.focus = InventoryFocus::Carousel;
                self.map_too_dark_message = None;
                (MenuSoundCue::CursorMove, InventoryAction::None)
            }
            MenuNavAction::Confirm => match btn {
                CornerButton::Memo => {
                    // Retail PC `sh2pc.exe` `FUN_00473f60` `case 3` (`0x004746c7..0x004746ee`,
                    // `sh2pc_00470000.c:3443-3456`): bottom row is `Options | Memo | Map` (unlike
                    // `SLUS_202.28` `otn_itemmain.c:529,556` `Options | Map | Memo` which blocked
                    // navigating right onto Memo). Confirming dimmed `Memo` when `MemoCommandCheck`
                    // (`0x00230570` / `0x00498de0`) returns `0` plays only Cancel/error SFX `0x2713`
                    // with NO toast text (`SH2-368`).
                    if snapshot.has_any_memo {
                        self.fade_transition =
                            InventoryFadeTransition::OpeningSubscreen(CornerButton::Memo);
                        (MenuSoundCue::Confirm, InventoryAction::None)
                    } else {
                        (MenuSoundCue::Cancel, InventoryAction::None)
                    }
                }
                CornerButton::Map => {
                    if self.map_too_dark {
                        // Retail PC `sh2pc.exe` `cur_step` `case 4` (`0x00473fc0`,
                        // `sh2pc_00470000.c:3516-3534`): dark room rejects inline without fading
                        // to black; `open_map_direct` emits the single Cancel SFX `0x2713` and
                        // displays `common_msg[2]` at `(0x2d, 0x154)`.
                        (MenuSoundCue::None, InventoryAction::OpenMap)
                    } else {
                        // `otn_itemmain.c:567` (`DAT_0116e65c = 1; DAT_0116e65d = 5`): `0.5` s fade out
                        self.fade_transition =
                            InventoryFadeTransition::OpeningSubscreen(CornerButton::Map);
                        (MenuSoundCue::Confirm, InventoryAction::None)
                    }
                }
                CornerButton::Option => {
                    // `otn_itemmain.c:497` (`DAT_0116e65c = 1; DAT_0116e65d = 7`): `0.5` s fade out
                    self.fade_transition =
                        InventoryFadeTransition::OpeningSubscreen(CornerButton::Option);
                    (MenuSoundCue::Confirm, InventoryAction::None)
                }
            },
            MenuNavAction::Cancel => {
                self.focus = InventoryFocus::Carousel;
                self.map_too_dark_message = None;
                (MenuSoundCue::Cancel, InventoryAction::None)
            }
        }
    }

    pub(super) fn handle_command_window_nav(
        &mut self,
        nav: MenuNavAction,
        inventory: &InventoryManager,
        from_mouse: bool,
    ) -> (MenuSoundCue, InventoryAction) {
        match nav {
            MenuNavAction::Up => {
                if !self.active_commands.is_empty() {
                    let len = self.active_commands.len();
                    self.command_index = (self.command_index + len - 1) % len;
                }
                (MenuSoundCue::CursorMove, InventoryAction::None)
            }
            MenuNavAction::Down => {
                if !self.active_commands.is_empty() {
                    self.command_index = (self.command_index + 1) % self.active_commands.len();
                }
                (MenuSoundCue::CursorMove, InventoryAction::None)
            }
            MenuNavAction::Left | MenuNavAction::Right => {
                (MenuSoundCue::None, InventoryAction::None)
            }
            MenuNavAction::Cancel => {
                self.focus = InventoryFocus::Carousel;
                self.map_too_dark_message = None;
                (MenuSoundCue::Cancel, InventoryAction::None)
            }
            MenuNavAction::Confirm => {
                let Some(item_id) = self.selected_item_id() else {
                    self.focus = InventoryFocus::Carousel;
                    return (MenuSoundCue::Cancel, InventoryAction::None);
                };
                let Some(&cmd) = self.active_commands.get(self.command_index) else {
                    self.focus = InventoryFocus::Carousel;
                    return (MenuSoundCue::Cancel, InventoryAction::None);
                };
                match cmd {
                    ItemCommand::Use => {
                        self.focus = InventoryFocus::Carousel;
                        if matches!(item_id, 1..=3) {
                            (MenuSoundCue::Confirm, InventoryAction::UseHealing(item_id))
                        } else {
                            (
                                MenuSoundCue::Confirm,
                                InventoryAction::UseKeyOrPuzzleItem(item_id),
                            )
                        }
                    }
                    ItemCommand::Equip => {
                        self.focus = InventoryFocus::Carousel;
                        (MenuSoundCue::Confirm, InventoryAction::EquipWeapon(item_id))
                    }
                    ItemCommand::Unequip => {
                        self.focus = InventoryFocus::Carousel;
                        (MenuSoundCue::Confirm, InventoryAction::UnequipWeapon)
                    }
                    ItemCommand::Reload => {
                        self.focus = InventoryFocus::Carousel;
                        if let Some(firearm_id) = firearm_for_ammo(item_id) {
                            (
                                MenuSoundCue::Confirm,
                                InventoryAction::ReloadFirearm {
                                    ammo_id: item_id,
                                    firearm_id,
                                },
                            )
                        } else if let Some(ammo_id) = ammo_for_firearm(item_id) {
                            if inventory.count(ammo_id) > 0 {
                                (
                                    MenuSoundCue::Confirm,
                                    InventoryAction::ReloadFirearm {
                                        ammo_id,
                                        firearm_id: item_id,
                                    },
                                )
                            } else {
                                self.show_toast("No ammunition remaining.");
                                (MenuSoundCue::Cancel, InventoryAction::None)
                            }
                        } else {
                            (MenuSoundCue::Cancel, InventoryAction::None)
                        }
                    }
                    ItemCommand::Look => {
                        self.examine_page = 0;
                        self.examine_rgb = 128.0;
                        self.examine_coin_side = 0;
                        self.examine_popup_rect = EXAMINE_POPUP_CMD_START_RECT;
                        // `sh2pc.exe` `FUN_0046a110` (`0x0046a110`) `case 9`: fullscreen `examine_main`
                        // (`0x001d3a00`) items fade out over `0.5` s (`command_main` `0x001cf9e0:1053`)
                        // then fade back in on `FullscreenInspect` (`item_examine_fade_out` `0x001db170:3769`).
                        // All other examinable items (`Photo of Mary` `0x14`, etc.) use the inline `200x200` popup.
                        let is_fullscreen_examine = matches!(
                            item_id,
                            0x15 | 0x16 | 0x4a | 0x4b | 0x4f | 0x50 | 0x51 | 0x54
                        );
                        if is_fullscreen_examine {
                            self.fade_transition =
                                InventoryFadeTransition::EnteringFullscreenExamine;
                        } else {
                            self.examine_phase = ExaminePhase::InlinePopup;
                            self.focus = InventoryFocus::ExamineOverlay;
                        }
                        (MenuSoundCue::Confirm, InventoryAction::ExamineItem(item_id))
                    }
                    ItemCommand::Combine => {
                        self.combine_first_item_id = Some(item_id);
                        self.combine_slots = [Some(item_id), None, None];
                        if !from_mouse {
                            self.command_index = 0;
                        }
                        self.focus = InventoryFocus::CombineTarget;
                        self.show_toast("Select another item to combine.");
                        (MenuSoundCue::Confirm, InventoryAction::None)
                    }
                    ItemCommand::TurnOn | ItemCommand::TurnOff => {
                        self.focus = InventoryFocus::Carousel;
                        if item_id == ITEM_ID_FLASHLIGHT {
                            (MenuSoundCue::Confirm, InventoryAction::ToggleFlashlight)
                        } else {
                            (MenuSoundCue::Confirm, InventoryAction::ToggleRadio)
                        }
                    }
                    ItemCommand::Volume => {
                        self.focus = InventoryFocus::RadioVolume;
                        self.command_glow = 0.0;
                        (MenuSoundCue::Confirm, InventoryAction::None)
                    }
                }
            }
        }
    }

    /// Handles Left/Right volume adjustments (`0..=15`) in `command_main` case 7 (`0x001d0790`).
    pub(super) fn handle_radio_volume_nav(
        &mut self,
        nav: MenuNavAction,
    ) -> (MenuSoundCue, InventoryAction) {
        let max_vol = (RADIO_VOLUME_BARS - 1) as u8;
        match nav {
            MenuNavAction::Left => {
                if self.radio_volume > 0 {
                    self.radio_volume -= 1;
                    (
                        MenuSoundCue::CursorMove,
                        InventoryAction::SetRadioVolume(self.radio_volume),
                    )
                } else {
                    (MenuSoundCue::None, InventoryAction::None)
                }
            }
            MenuNavAction::Right => {
                if self.radio_volume < max_vol {
                    self.radio_volume += 1;
                    (
                        MenuSoundCue::CursorMove,
                        InventoryAction::SetRadioVolume(self.radio_volume),
                    )
                } else {
                    (MenuSoundCue::None, InventoryAction::None)
                }
            }
            MenuNavAction::Confirm | MenuNavAction::Cancel => {
                self.focus = InventoryFocus::Carousel;
                (MenuSoundCue::Confirm, InventoryAction::None)
            }
            _ => (MenuSoundCue::None, InventoryAction::None),
        }
    }

    pub(super) fn handle_combine_nav(
        &mut self,
        nav: MenuNavAction,
    ) -> (MenuSoundCue, InventoryAction) {
        match nav {
            MenuNavAction::Left => self.step_carousel(CarouselStep::Left),
            MenuNavAction::Right => self.step_carousel(CarouselStep::Right),
            MenuNavAction::Cancel => {
                self.combine_first_item_id = None;
                self.combine_slots = [None; 3];
                self.focus = InventoryFocus::Carousel;
                (MenuSoundCue::Cancel, InventoryAction::None)
            }
            MenuNavAction::Confirm => {
                let Some(selected) = self.selected_item_id() else {
                    self.combine_first_item_id = None;
                    self.combine_slots = [None; 3];
                    self.focus = InventoryFocus::Carousel;
                    self.show_toast("These items cannot be combined.");
                    return (MenuSoundCue::Cancel, InventoryAction::None);
                };

                // Stage 2 -> 3 (`SLUS_202.28` `combine_item_use` `0x001d38d0`, `otn_itemmain.c:1624-1656`
                // & `command_main` `0x001cf9e0`, `otn_itemmain.c:722-727`): when two items are already
                // staged in `_DAT_0116e644`/`_DAT_0116e646`, evaluate the 3-item recipe (`#92` Prison
                // Tablets or `#96` Toluca Prison Hatch), or confirm the 2-item recipe (`#89..=91`) if
                // re-selecting an already-staged item.
                if let (Some(a), Some(b)) = (self.combine_slots[0], self.combine_slots[1]) {
                    self.combine_first_item_id = None;
                    self.combine_slots = [None; 3];
                    self.focus = InventoryFocus::Carousel;
                    if selected != a && selected != b {
                        if let Some(result_id) = combine_items(a, b, selected) {
                            self.active_combo_id = Some(result_id);
                            return (
                                MenuSoundCue::Confirm,
                                InventoryAction::CombinedItems {
                                    first_id: a,
                                    second_id: b,
                                    third_id: Some(selected),
                                    result_id,
                                },
                            );
                        }
                    } else if let Some(result_id) = combine_items(a, b, 0) {
                        let is_complete_two_item = ITEM_COMBOS
                            .iter()
                            .find(|c| c.result_id == result_id)
                            .is_some_and(|c| c.consumes_parts_on_use);
                        if is_complete_two_item {
                            self.active_combo_id = Some(result_id);
                            return (
                                MenuSoundCue::Confirm,
                                InventoryAction::CombinedItems {
                                    first_id: a,
                                    second_id: b,
                                    third_id: None,
                                    result_id,
                                },
                            );
                        }
                    }
                    self.show_toast("These items cannot be combined.");
                    return (MenuSoundCue::Cancel, InventoryAction::None);
                }

                // Stage 1 -> 2 (`SLUS_202.28` `command_main` `0x001cf9e0`, `otn_itemmain.c:734-749`):
                // stage `b` into `combine_slots[1]` (`_DAT_0116e646`) when `(a, b)` is a partial
                // 2-item match (`consumes_parts_on_use == false`, Toluca Prison Hatch `#93..=95`) OR
                // when a 3-item superset exists whose 3rd item is owned (e.g. 3 Prison Tablets `#92`).
                let first = self.combine_first_item_id.or(self.combine_slots[0]);
                if let Some(a) = first {
                    let b = selected;
                    if a != b {
                        if let Some(result_id) = combine_items(a, b, 0) {
                            let is_partial_for_third = ITEM_COMBOS
                                .iter()
                                .find(|c| c.result_id == result_id)
                                .is_some_and(|c| !c.consumes_parts_on_use);
                            let can_extend_to_owned_third = ITEM_COMBOS.iter().any(|c| {
                                c.parts[0] != 0
                                    && c.parts.contains(&a)
                                    && c.parts.contains(&b)
                                    && c.parts
                                        .iter()
                                        .find(|&&p| p != a && p != b)
                                        .is_some_and(|third| self.owned_items.contains(third))
                            });
                            if is_partial_for_third || can_extend_to_owned_third {
                                self.combine_first_item_id = Some(a);
                                self.combine_slots = [Some(a), Some(b), None];
                                self.show_toast("Select a third item to combine.");
                                return (MenuSoundCue::Confirm, InventoryAction::None);
                            }
                            self.combine_first_item_id = None;
                            self.combine_slots = [None; 3];
                            self.focus = InventoryFocus::Carousel;
                            self.active_combo_id = Some(result_id);
                            return (
                                MenuSoundCue::Confirm,
                                InventoryAction::CombinedItems {
                                    first_id: a,
                                    second_id: b,
                                    third_id: None,
                                    result_id,
                                },
                            );
                        }
                    }
                }
                self.combine_first_item_id = None;
                self.combine_slots = [None; 3];
                self.focus = InventoryFocus::Carousel;
                self.show_toast("These items cannot be combined.");
                (MenuSoundCue::Cancel, InventoryAction::None)
            }
            _ => (MenuSoundCue::None, InventoryAction::None),
        }
    }
}
