//! 1:1 PS2 `Item/otn_option.c` Controller Config button remapping & conflict resolution:
//! - `key_conf` (`SLUS_202.28` `0x002137f0`, `Item/otn_option.c:918-933`)
//! - `key_conf_check` (`SLUS_202.28` `0x00213840`, `Item/otn_option.c:936-972`)
//! - `config_main` remap switch (`SLUS_202.28` `0x00213a50`, `Item/otn_option.c:1180-1293`)

use super::{OptionsMenu, OptionsSoundCue, OptionsSubScreen};

/// 1:1 port of `SLUS_202.28` `key_conf` (`0x002137f0`, `Item/otn_option.c:920-933`).
///
/// Resolves overlapping button bits between `candidate` (being edited) and `other`:
/// - If `!protect_other_non_empty` or `other` still retains at least one bit after clearing
///   `*candidate`, strip `*candidate`'s bits from `*other`.
/// - Otherwise (`other` is a required action and stripping would leave it `0`), strip `*other`'s
///   bits from `*candidate` instead so the required action is never left unbound.
#[inline]
pub fn key_conf(candidate: &mut u32, other: &mut u32, protect_other_non_empty: bool) {
    let inv = !*candidate;
    if !protect_other_non_empty || (*other & inv) != 0 {
        *other &= inv;
    } else {
        *candidate &= !*other;
    }
}

/// 1:1 port of `SLUS_202.28` `key_conf_check` (`0x00213840`, `Item/otn_option.c:938-972`).
///
/// Checks gameplay rows `4..=13` (indices `3..=12`), skipping `active_row`, protecting required
/// actions `Action` (row `6`, idx `5`), `Item` (row `9`, idx `8`), and `Aim` (row `11`, idx `10`).
pub(super) fn key_conf_check_row(active_row: usize, candidate: &mut u32, actions: &mut [u32; 13]) {
    for row in 4..=13usize {
        if row == active_row {
            continue;
        }
        let protect_non_empty = matches!(row, 6 | 9 | 11);
        key_conf(candidate, &mut actions[row - 1], protect_non_empty);
    }
}

/// Canonical `SLUS_202.28` `key_conf_check` (`0x00213840`, `Item/otn_option.c:938-972`) helper for
/// direct slot assignment (`action_idx` in `0..13`), resolving conflicts across `actions` via
/// [`key_conf`] while protecting required non-empty actions (`0=Enter, 1=Cancel, 5=Action, 8=Item, 10=Aim`).
pub fn key_conf_check(action_idx: usize, new_mask: u32, actions: &mut [u32; 13]) -> bool {
    if action_idx >= actions.len() || new_mask == 0 {
        return false;
    }
    let mut candidate = new_mask;
    const REQUIRED_NON_EMPTY: [usize; 5] = [0, 1, 5, 8, 10];
    for (idx, slot) in actions.iter_mut().enumerate() {
        if idx == action_idx {
            continue;
        }
        let req = REQUIRED_NON_EMPTY.contains(&idx);
        key_conf(&mut candidate, slot, req);
    }
    if candidate == 0 {
        return false;
    }
    actions[action_idx] = candidate;
    true
}

impl OptionsMenu {
    /// Toggles a normalized PS2 button bit (`0x0001..0x80000`) on the currently selected action
    /// row (`config_row` in `1..=13`) inside [`OptionsSubScreen::ControllerConfig`] with exact
    /// `SLUS_202.28` `key_conf` (`0x002137f0`) / `key_conf_check` (`0x00213840`) conflict
    /// resolution (`config_main` `0x00213a50`, `Item/otn_option.c:1180-1293`, `SH2-279`).
    pub fn handle_controller_config_pad_bit(&mut self, ps2_bit: u32) -> OptionsSoundCue {
        if self.sub_screen != OptionsSubScreen::ControllerConfig
            || self.config_row == 0
            || self.config_row > 13
            || ps2_bit == 0
        {
            return OptionsSoundCue::None;
        }

        let row = self.config_row;
        let idx = row - 1;
        let before = self.draft_config.controls.ps2_bindings.actions;
        let mut actions = before;

        match row {
            // Row 1 (`Enter`, idx 0): conflicts with `Cancel` (idx 1), must remain non-empty.
            1 => {
                let mut cand = actions[0];
                if cand != ps2_bit {
                    cand ^= ps2_bit;
                }
                key_conf(&mut cand, &mut actions[1], true);
                if cand != 0 {
                    actions[0] = cand;
                }
            }
            // Row 2 (`Cancel`, idx 1): conflicts with `Enter` (idx 0), must remain non-empty.
            2 => {
                let mut cand = actions[1];
                if cand != ps2_bit {
                    cand ^= ps2_bit;
                }
                key_conf(&mut cand, &mut actions[0], true);
                if cand != 0 {
                    actions[1] = cand;
                }
            }
            // Row 3 (`Skip`, idx 2): toggles freely with no conflict check (`otn_option.c:1205-1208`).
            3 => {
                actions[2] ^= ps2_bit;
            }
            // Required gameplay rows: `Action` (6), `Item` (9), `Aim` (11).
            6 | 9 | 11 => {
                let mut cand = actions[idx];
                if cand != ps2_bit {
                    cand ^= ps2_bit;
                }
                key_conf_check_row(row, &mut cand, &mut actions);
                if cand != 0 {
                    actions[idx] = cand;
                }
            }
            // Optional gameplay rows: `StepRight` (4), `StepLeft` (5), `RunGuard` (7),
            // `Light` (8), `SearchView` (10), `Map` (12), `Pause` (13).
            4 | 5 | 7 | 8 | 10 | 12 | 13 => {
                let mut cand = actions[idx] ^ ps2_bit;
                key_conf_check_row(row, &mut cand, &mut actions);
                actions[idx] = cand;
            }
            _ => return OptionsSoundCue::None,
        }

        if actions == before {
            return OptionsSoundCue::None;
        }
        self.draft_config.controls.ps2_bindings.actions = actions;
        self.is_dirty = self.draft_config != self.original_config;
        OptionsSoundCue::ValueChange
    }
}
