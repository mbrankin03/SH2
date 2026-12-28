//! PS2 & retail PC shadow suppression worklists (`SLUS_202.28` `sh2shd/sh2shd_shadow_model.c`
//! `0x001a57e0..0x001a5f60`, `sh2shd_shadow_env.c`; retail PC `sh2pc.exe` `FUN_005ab700`,
//! `FUN_005ade90`, `FUN_005ae9c0`, `FUN_005a7ac0`, `SH2-268`, `SH2-440`).

mod demo;
mod gameplay;
#[cfg(test)]
mod tests;

use super::draw_order::{JAMES_HEAD_EXCLUDED_PARTS, JAMES_UPPER_BODY_EXCLUDED_PARTS};

pub use demo::{is_drop_shadow_caster_allowed, is_pc_demo_char_shadow_suppressed};

/// Sentinel part ID written by `sh2shd_off_char_all_parts` (`0x001a5d10` / `0x001a5d70`).
pub const SHADOW_OFF_ALL_PARTS_SENTINEL: i16 = 999;

/// Maximum simultaneous map rooms tracked in `shadow_off_work_bg` (`0x001a58f8`: `4` slots).
pub const SHADOW_OFF_MAX_BG_SLOTS: usize = 4;

/// Maximum excluded object IDs per map slot (`0x001a5960`: `0x20` = 32 entries).
pub const SHADOW_OFF_MAX_BG_OBJS: usize = 32;

/// Maximum simultaneous characters tracked in `shadow_off_work_char` (`0x001a5b40`: `2` slots).
pub const SHADOW_OFF_MAX_CHAR_SLOTS: usize = 2;

/// Maximum excluded part IDs per character slot (`0x001a5c20`: `0x16` = 22 entries).
pub const SHADOW_OFF_MAX_CHAR_PARTS: usize = 22;

/// Retail PC `FUN_005ade90` (`0x005ade90:6654`) demo `0x52` all-parts cutoff (`2249.0`;
/// prototype `SLUS_202.28` `tmp_time$1450` `0x00375dd8` was `2252.0` on demo `0x4e`).
pub const DEMO_4E_ALL_PARTS_CUTOFF_FRAME: f32 = 2249.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct BgShadowOffSlot {
    room_id: i16,
    obj_ids: [i16; SHADOW_OFF_MAX_BG_OBJS],
    count: usize,
}

impl Default for BgShadowOffSlot {
    fn default() -> Self {
        Self {
            room_id: -1,
            obj_ids: [-1; SHADOW_OFF_MAX_BG_OBJS],
            count: 0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CharShadowOffSlot {
    chara_id: i16,
    sub_id: i16,
    part_ids: [i16; SHADOW_OFF_MAX_CHAR_PARTS],
    count: usize,
}

impl Default for CharShadowOffSlot {
    fn default() -> Self {
        Self {
            chara_id: 0,
            sub_id: -1,
            part_ids: [-1; SHADOW_OFF_MAX_CHAR_PARTS],
            count: 0,
        }
    }
}

/// Per-frame PS2/PC shadow suppression worklists (`shadow_off_work_bg`, `shadow_off_work_char`,
/// and `_DAT_011254c6` BG shadow enable flag).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowOffWork {
    bg_slots: [BgShadowOffSlot; SHADOW_OFF_MAX_BG_SLOTS],
    char_slots: [CharShadowOffSlot; SHADOW_OFF_MAX_CHAR_SLOTS],
    /// Mirrors `_DAT_011254c6` (`1` = enabled, cleared to `0` by `sh2shd_bg_shadow_off` `0x001a5de0`).
    pub bg_shadow_enabled: bool,
}

impl Default for ShadowOffWork {
    fn default() -> Self {
        Self {
            bg_slots: [BgShadowOffSlot::default(); SHADOW_OFF_MAX_BG_SLOTS],
            char_slots: [CharShadowOffSlot::default(); SHADOW_OFF_MAX_CHAR_SLOTS],
            bg_shadow_enabled: true,
        }
    }
}

impl ShadowOffWork {
    /// Resets both worklists (`sh2shd_reset_shadow_off_work` `0x001a57e0`) and re-enables BG shadows.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// Disables all BG shadow volume rendering for the frame (`sh2shd_bg_shadow_off` `0x001a5de0`).
    pub fn bg_shadow_off(&mut self) {
        self.bg_shadow_enabled = false;
    }

    /// Registers `room_id` in `shadow_off_work_bg` (`sh2shd_add_map_to_shadow_off_work` `0x001a58a0`).
    pub fn add_map(&mut self, room_id: i16) -> bool {
        for slot in &mut self.bg_slots {
            if slot.room_id == room_id {
                return true;
            }
            if slot.room_id == -1 {
                slot.room_id = room_id;
                slot.count = 0;
                slot.obj_ids.fill(-1);
                return true;
            }
        }
        false
    }

    /// Suppresses static `.kg2` object `obj_id` in `room_id` (`sh2shd_off_obj` `0x001a5960`).
    pub fn off_obj(&mut self, room_id: i16, obj_id: i16) -> bool {
        let Some(slot) = self.bg_slots.iter_mut().find(|s| s.room_id == room_id) else {
            return false;
        };
        if slot.obj_ids[..slot.count].contains(&obj_id) {
            return true;
        }
        if slot.count >= SHADOW_OFF_MAX_BG_OBJS {
            return false;
        }
        slot.obj_ids[slot.count] = obj_id;
        slot.count += 1;
        true
    }

    /// Registers `(chara_id, sub_id)` in `shadow_off_work_char` (`sh2shd_add_char_to_shadow_off_work` `0x001a5af0`).
    pub fn add_char(&mut self, chara_id: i16, sub_id: i16) -> bool {
        if self
            .char_slots
            .iter()
            .any(|s| s.chara_id == chara_id && s.sub_id == sub_id)
        {
            return true;
        }
        for slot in &mut self.char_slots {
            if slot.chara_id == 0 || slot.sub_id == -1 {
                slot.chara_id = chara_id;
                slot.sub_id = sub_id;
                slot.count = 0;
                slot.part_ids.fill(-1);
                return true;
            }
        }
        false
    }

    /// Suppresses character `.kg1` part `part_id` (`sh2shd_off_char_obj` `0x001a5bc0`).
    pub fn off_char_obj(&mut self, chara_id: i16, sub_id: i16, part_id: i16) -> bool {
        let Some(slot) = self
            .char_slots
            .iter_mut()
            .find(|s| s.chara_id == chara_id && s.sub_id == sub_id)
        else {
            return false;
        };
        if slot.count >= SHADOW_OFF_MAX_CHAR_PARTS {
            return false;
        }
        slot.part_ids[slot.count] = part_id;
        slot.count += 1;
        true
    }

    /// Suppresses all parts for `(chara_id, sub_id)` by writing sentinel `999`
    /// (`sh2shd_off_char_all_parts` `0x001a5d10`).
    pub fn off_char_all_parts(&mut self, chara_id: i16, sub_id: i16) -> bool {
        let Some(slot) = self
            .char_slots
            .iter_mut()
            .find(|s| s.chara_id == chara_id && s.sub_id == sub_id)
        else {
            return false;
        };
        slot.part_ids.fill(-1);
        slot.part_ids[0] = SHADOW_OFF_ALL_PARTS_SENTINEL;
        slot.count = 1;
        true
    }

    /// Convenience helper mirroring `sh2shd_del_jms_upper_body` (`0x001a5e60`).
    pub fn del_jms_upper_body(&mut self, chara_id: i16, sub_id: i16) {
        self.add_char(chara_id, sub_id);
        for &p in &JAMES_UPPER_BODY_EXCLUDED_PARTS {
            self.off_char_obj(chara_id, sub_id, p as i16);
        }
    }

    /// Convenience helper mirroring `sh2shd_del_jms_head` (`0x001a5f60`).
    pub fn del_jms_head(&mut self, chara_id: i16, sub_id: i16) {
        self.add_char(chara_id, sub_id);
        for &p in &JAMES_HEAD_EXCLUDED_PARTS {
            self.off_char_obj(chara_id, sub_id, p as i16);
        }
    }

    /// Returns `true` if static `.kg2` object `obj_id` in `room_id` is suppressed.
    #[must_use]
    pub fn is_map_obj_off(&self, room_id: i16, obj_id: i16) -> bool {
        if !self.bg_shadow_enabled {
            return true;
        }
        self.bg_slots
            .iter()
            .find(|s| s.room_id == room_id)
            .is_some_and(|s| s.obj_ids[..s.count].contains(&obj_id))
    }

    /// Returns `true` if all parts of `(chara_id, sub_id)` are suppressed (`999`).
    #[must_use]
    pub fn is_char_all_parts_off(&self, chara_id: i16, sub_id: i16) -> bool {
        self.char_slots
            .iter()
            .find(|s| s.chara_id == chara_id && s.sub_id == sub_id)
            .is_some_and(|s| s.count > 0 && s.part_ids[0] == SHADOW_OFF_ALL_PARTS_SENTINEL)
    }

    /// Returns `true` if `.kg1` part `part_id` of `(chara_id, sub_id)` is suppressed.
    #[must_use]
    pub fn is_char_part_off(&self, chara_id: i16, sub_id: i16, part_id: i16) -> bool {
        self.char_slots
            .iter()
            .find(|s| s.chara_id == chara_id && s.sub_id == sub_id)
            .is_some_and(|s| {
                (s.count > 0 && s.part_ids[0] == SHADOW_OFF_ALL_PARTS_SENTINEL)
                    || s.part_ids[..s.count].contains(&part_id)
            })
    }

    /// Collects excluded `.kg1` part IDs for `(chara_id, sub_id)` into `out` (`true` = all parts off).
    pub fn collect_char_excluded_parts(
        &self,
        chara_id: i16,
        sub_id: i16,
        out: &mut Vec<u16>,
    ) -> bool {
        if self.is_char_all_parts_off(chara_id, sub_id) {
            return true;
        }
        if let Some(slot) = self
            .char_slots
            .iter()
            .find(|s| s.chara_id == chara_id && s.sub_id == sub_id)
        {
            for &p in &slot.part_ids[..slot.count] {
                if p >= 0 && !out.contains(&(p as u16)) {
                    out.push(p as u16);
                }
            }
        }
        false
    }
}
