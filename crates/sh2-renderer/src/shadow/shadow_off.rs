//! PS2 shadow suppression worklists & per-room/cutscene exclusion rules (`SH2-268`).
//!
//! Ported 1:1 from `SLUS_202.28`:
//! - `sh2shd/sh2shd_shadow_model.c`: `sh2shd_reset_shadow_off_work` (`0x001a57e0`),
//!   `sh2shd_add_map_to_shadow_off_work` (`0x001a58a0`), `sh2shd_off_obj` (`0x001a5960`),
//!   `sh2shd_add_char_to_shadow_off_work` (`0x001a5af0`), `sh2shd_off_char_obj` (`0x001a5bc0`),
//!   `sh2shd_off_char_all_parts` (`0x001a5d10`), `sh2shd_bg_shadow_off` (`0x001a5de0`),
//!   `sh2shd_del_jms_upper_body` (`0x001a5e60`), `sh2shd_del_jms_head` (`0x001a5f60`).
//! - `sh2shd/sh2shd_shadow_env.c`: `sh2shd_shadow_off` (`0x002808f0`),
//!   `sh2shd_demo_shadow_off` (`0x0027fd60`), `tmp_time$1450` (`0x00375dd8` = `2252.0`).

use glam::Vec3;

use super::draw_order::{JAMES_HEAD_EXCLUDED_PARTS, JAMES_UPPER_BODY_EXCLUDED_PARTS};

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

/// `tmp_time$1450` (`SLUS_202.28` `0x00375dd8` = `2252.0`) used in `sh2shd_demo_shadow_off` (`0x4e`).
pub const DEMO_4E_ALL_PARTS_CUTOFF_FRAME: f32 = 2252.0;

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

/// Per-frame PS2 shadow suppression worklists (`shadow_off_work_bg`, `shadow_off_work_char`,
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

    /// Collects excluded `.kg1` part IDs for `(chara_id, sub_id)` into `out` (`None` = all parts off).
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

    /// Populates gameplay room shadow suppressions (`sh2shd_shadow_off` `0x002808f0`).
    pub fn apply_gameplay_rules(
        &mut self,
        stage_id: i16,
        room_id: i16,
        view_pos_mm: Vec3,
        jms_pos_z_mm: f32,
    ) {
        match stage_id {
            0xc if room_id == 9 && view_pos_mm.y > -2000.0 => {
                self.add_map(9);
                self.off_obj(9, 0x52);
            }
            0xb if room_id == 0x71 && view_pos_mm.y > -1000.0 => {
                self.add_map(0x71);
                for obj in [2, 0x15, 0x17, 0x16, 0x18] {
                    self.off_obj(0x71, obj);
                }
            }
            10 if room_id == 0x2d => {
                self.add_char(0x104, 0);
                self.off_char_all_parts(0x104, 0);
            }
            10 if room_id == 0x96 && jms_pos_z_mm > -222_800.0 => {
                self.add_map(0x96);
                self.off_obj(0x96, 8);
            }
            9 if room_id == 0x58 => {
                self.add_char(0x200, 9);
                self.off_char_all_parts(0x200, 9);
            }
            _ => {}
        }
    }

    /// Populates cutscene shadow suppressions (`sh2shd_demo_shadow_off` `0x0027fd60`).
    pub fn apply_demo_rules(&mut self, demo_id: i32, demo_frame: f32, angela_0x104_z_mm: f32) {
        const ANGELA_0X104_PARTS: [i16; 12] =
            [0, 1, 0xb, 0xc, 0xf, 0x10, 3, 7, 0x12, 0x16, 0x1f, 0x25];
        const EDDIE_0X204_PARTS_A: [i16; 12] =
            [0, 3, 5, 7, 8, 9, 0x11, 0x12, 0x13, 0x17, 0x1b, 0x1c];
        const EDDIE_0X204_PARTS_B: [i16; 13] =
            [0, 3, 4, 5, 7, 8, 9, 0x11, 0x12, 0x13, 0x17, 0x1b, 0x1c];

        match demo_id {
            0x4e if demo_frame > 1750.0 => {
                self.add_char(0x103, 0);
                if demo_frame < DEMO_4E_ALL_PARTS_CUTOFF_FRAME {
                    self.off_char_all_parts(0x103, 0);
                } else if demo_frame < 3220.0 {
                    for p in [0x1a, 0x19, 0xe, 0xd, 5, 4, 1, 0x1b, 0x21] {
                        self.off_char_obj(0x103, 0, p);
                    }
                    self.add_char(0x104, 0);
                    for p in ANGELA_0X104_PARTS {
                        self.off_char_obj(0x104, 0, p);
                    }
                }
            }
            0x4a => {
                if angela_0x104_z_mm > 59_000.0 {
                    if demo_frame > 320.0 && demo_frame <= 962.0 {
                        self.add_char(0x104, 0);
                        self.off_char_all_parts(0x104, 0);
                    }
                } else if (782.0..1420.0).contains(&demo_frame) {
                    self.add_char(0x104, 0);
                    for p in ANGELA_0X104_PARTS {
                        self.off_char_obj(0x104, 0, p);
                    }
                }
            }
            0x42 => {
                if (135.0..=192.0).contains(&demo_frame) {
                    self.add_char(0x204, 0);
                    for p in EDDIE_0X204_PARTS_B {
                        self.off_char_obj(0x204, 0, p);
                    }
                } else if (518.0..=608.0).contains(&demo_frame) {
                    self.add_char(0x204, 0);
                    for p in EDDIE_0X204_PARTS_A {
                        self.off_char_obj(0x204, 0, p);
                    }
                    self.add_char(0x107, 0);
                    for p in [0x1f, 6, 2, 0] {
                        self.off_char_obj(0x107, 0, p);
                    }
                }
            }
            0x2e if demo_frame < 780.0 => {
                self.add_char(0x103, 0);
                for p in [0x21, 0x28, 3, 1, 0x1c, 0x22, 0x23, 0x1b] {
                    self.off_char_obj(0x103, 0, p);
                }
                if demo_frame > 510.0 {
                    self.off_char_obj(0x103, 0, 4);
                    self.off_char_obj(0x103, 0, 5);
                }
            }
            0x26 => {
                self.add_char(0x103, 0);
                self.off_char_obj(0x103, 0, 0x1a);
            }
            0x21 if demo_frame < 902.0 => {
                self.add_char(0x103, 0);
                self.off_char_all_parts(0x103, 0);
            }
            0x0e => {
                self.add_char(0x103, 0);
                if demo_frame <= 1699.0 {
                    self.off_char_all_parts(0x103, 0);
                } else {
                    for p in [0xf, 8, 1, 3, 0x1a, 0x19, 0xe, 0xd, 5, 4] {
                        self.off_char_obj(0x103, 0, p);
                    }
                }
                self.add_char(0x208, 0);
                if demo_frame < 190.0 {
                    self.off_char_obj(0x208, 0, 0x24);
                    self.off_char_obj(0x208, 0, 0x1d);
                } else if (360.0..=1699.0).contains(&demo_frame) {
                    self.off_char_all_parts(0x208, 0);
                }
            }
            0x0d => {
                self.add_char(0x103, 0);
                self.off_char_all_parts(0x103, 0);
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gameplay_shadow_off_matches_slus_002808f0() {
        let mut work = ShadowOffWork::default();
        work.apply_gameplay_rules(0xb, 0x71, Vec3::new(0.0, -500.0, 0.0), 0.0);
        for obj in [2, 0x15, 0x17, 0x16, 0x18] {
            assert!(work.is_map_obj_off(0x71, obj));
        }
        assert!(!work.is_map_obj_off(0x71, 3));

        work.reset();
        work.apply_gameplay_rules(10, 0x2d, Vec3::ZERO, 0.0);
        assert!(work.is_char_all_parts_off(0x104, 0));
        assert!(work.is_char_part_off(0x104, 0, 5));

        work.reset();
        work.apply_gameplay_rules(9, 0x58, Vec3::ZERO, 0.0);
        assert!(work.is_char_all_parts_off(0x200, 9));
        assert!(!work.is_char_all_parts_off(0x200, 0));
    }

    #[test]
    fn demo_shadow_off_matches_slus_0027fd60() {
        let mut work = ShadowOffWork::default();
        work.apply_demo_rules(0x4e, 2000.0, 0.0);
        assert!(work.is_char_all_parts_off(0x103, 0));

        work.reset();
        work.apply_demo_rules(0x4e, 2500.0, 0.0);
        assert!(!work.is_char_all_parts_off(0x103, 0));
        assert!(work.is_char_part_off(0x103, 0, 0x1a));
        assert!(work.is_char_part_off(0x104, 0, 0x25));

        work.reset();
        work.apply_demo_rules(0x0e, 1000.0, 0.0);
        assert!(work.is_char_all_parts_off(0x103, 0));
        assert!(work.is_char_all_parts_off(0x208, 0));
    }
}
