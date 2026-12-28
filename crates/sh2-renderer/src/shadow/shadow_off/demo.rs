//! Retail PC cutscene shadow suppression rules (`sh2pc.exe` `FUN_005ade90` `0x005ade90:6466-6705`,
//! `FUN_005ae9c0` `0x005ae9c0:6707-6795`, and `FUN_005a7ac0` `0x005a7ac0:2365-2392`).

use super::{ShadowOffWork, DEMO_4E_ALL_PARTS_CUTOFF_FRAME};

impl ShadowOffWork {
    /// Populates cutscene shadow suppressions ported 1:1 from retail PC `sh2pc.exe` `FUN_005ade90`
    /// (`0x005ade90:6466-6705`, superseding prototype `SLUS_202.28` `0x0027fd60` where demo IDs
    /// shifted: `0x42->0x44`, `0x4a->0x4e`, `0x4e->0x52`, `0x26->0x27`, `0x2e->0x2f`).
    pub fn apply_demo_rules(&mut self, demo_id: i32, demo_frame: f32, angela_0x104_z_mm: f32) {
        const LAURA_0X104_PARTS: [i16; 12] =
            [0, 1, 0xb, 0xc, 0xf, 0x10, 3, 7, 0x12, 0x16, 0x1f, 0x25];
        const EDDIE_0X204_PARTS_A: [i16; 12] =
            [0, 3, 5, 7, 8, 9, 0x11, 0x12, 0x13, 0x16, 0x1a, 0x1b];
        const EDDIE_0X204_PARTS_B: [i16; 13] =
            [0, 3, 4, 5, 7, 8, 9, 0x11, 0x12, 0x13, 0x16, 0x1a, 0x1b];

        match demo_id {
            10 => {
                self.add_char(0x50e, 0);
                self.off_char_all_parts(0x50e, 0);
            }
            0x0d => {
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
            0x19 => {
                self.add_char(0x104, 0);
                self.off_char_obj(0x104, 0, 0x11);
                self.off_char_obj(0x104, 0, 0xd);
                self.add_char(0x108, 0);
                for p in [0xf, 0xe, 4, 3, 0, 6] {
                    self.off_char_obj(0x108, 0, p);
                }
            }
            0x1a if demo_frame > 1591.0 && demo_frame < 1929.0 => {
                self.add_char(0x108, 0);
                self.off_char_all_parts(0x108, 0);
            }
            0x22 => {
                self.add_char(0x103, 0);
                self.off_char_obj(0x103, 0, 0xf);
                self.off_char_obj(0x103, 0, 8);
            }
            0x27 => {
                self.add_char(0x103, 0);
                self.off_char_obj(0x103, 0, 0x1a);
            }
            0x2f => {
                if (498.0..=570.0).contains(&demo_frame) {
                    self.del_jms_upper_body(0x103, 0);
                } else if demo_frame > 758.0 {
                    self.add_char(0x106, 0);
                    for p in [0x10, 6, 0x27, 3, 10, 0x1b, 5, 0xf, 0x1e] {
                        self.off_char_obj(0x106, 0, p);
                    }
                }
            }
            0x32 if angela_0x104_z_mm > -222_800.0 => {
                self.add_map(0x96);
                self.off_obj(0x96, 8);
            }
            // Retail PC `FUN_005acd60:5931` (`case 0x3f: FUN_005a5690();`): `ikiteruka_1` disables BG shadows.
            0x3f => {
                self.bg_shadow_off();
            }
            0x44 => {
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
            0x4e => {
                if angela_0x104_z_mm > 59_000.0 {
                    if demo_frame > 320.0 && demo_frame <= 962.0 {
                        self.add_char(0x104, 0);
                        self.off_char_all_parts(0x104, 0);
                    }
                } else if (782.0..1420.0).contains(&demo_frame) {
                    self.add_char(0x104, 0);
                    for p in LAURA_0X104_PARTS {
                        self.off_char_obj(0x104, 0, p);
                    }
                }
            }
            0x52 if demo_frame > 1750.0 => {
                self.add_char(0x103, 0);
                if demo_frame < DEMO_4E_ALL_PARTS_CUTOFF_FRAME {
                    self.off_char_all_parts(0x103, 0);
                } else if demo_frame < 3220.0 {
                    for p in [0x1a, 0x19, 0xe, 0xd, 5, 4, 1, 0x1b, 0x21] {
                        self.off_char_obj(0x103, 0, p);
                    }
                    self.add_char(0x104, 0);
                    for p in LAURA_0X104_PARTS {
                        self.off_char_obj(0x104, 0, p);
                    }
                }
            }
            99 => {
                self.add_char(0x106, 0);
                self.off_char_obj(0x106, 0, 9);
            }
            0x66 if (f32::from_bits(0x457c_9000)..=f32::from_bits(0x4584_1000))
                .contains(&demo_frame) =>
            {
                self.add_char(0x106, 0);
                self.off_char_obj(0x106, 0, 1);
                self.off_char_obj(0x106, 0, 4);
            }
            0x68 => {
                if (demo_frame > 559.0 && demo_frame < 730.0)
                    || (demo_frame > 1090.0 && demo_frame < 1350.0)
                    || (2249.0..=2733.0).contains(&demo_frame)
                {
                    self.add_char(0x106, 0);
                    self.off_char_obj(0x106, 0, 9);
                    self.off_char_obj(0x106, 0, 6);
                } else if (4190.0..=4591.0).contains(&demo_frame) {
                    self.add_char(0x106, 0);
                    self.off_char_obj(0x106, 0, 9);
                    self.off_char_obj(0x106, 0, 6);
                    self.off_char_obj(0x106, 0, 0x1e);
                }
            }
            _ => {}
        }
    }
}

/// Evaluates retail PC `sh2pc.exe` `FUN_005ae9c0` (`0x005ae9c0`, `sh2pc_005a0000.c:6707-6795`)
/// per-character cutscene shadow suppression.
#[must_use]
pub fn is_pc_demo_char_shadow_suppressed(demo_id: u32, chara_id: u16, demo_frame: f32) -> bool {
    match demo_id {
        0x0f => true,
        0x21 | 0x27 => (0x100..=0x103).contains(&chara_id),
        0x22 => demo_frame < 902.0 && (0x100..=0x103).contains(&chara_id),
        0x30 => {
            (if demo_frame <= 71.0 {
                chara_id == 0x420
            } else {
                (0x100..=0x103).contains(&chara_id)
            }) || (demo_frame >= 567.0 && chara_id == 0x106)
        }
        0x32 => chara_id == 0x420,
        0x44 => (670.0..798.0).contains(&demo_frame) && chara_id == 0x204,
        0x48..=0x4b => matches!(chara_id, 0x438 | 0x421 | 0x100 | 0x101 | 0x205),
        0x4c => demo_frame >= 60.0,
        0x4d => demo_frame < 1160.0,
        0x51 | 0x52 => chara_id == 0x412,
        0x5b => demo_frame > 2500.0,
        _ => false,
    }
}

/// Evaluates the explicit actor allowlist used by retail PC `sh2pc.exe` `FUN_005a7ac0`
/// (`0x005a7ac0`, `sh2pc_005a0000.c:2365-2392`) for drop-shadow-only Meat Locker / `killer_edi`
/// scenes so props such as `i_colt` (`0x042a`) and `b_d06` (`0x0429`) never emit bogus drop
/// shadows around Eddie's gun or doorway.
#[must_use]
pub const fn is_drop_shadow_caster_allowed(
    demo_id: u32,
    stage_id: i16,
    room_id: i16,
    chara_id: u16,
) -> bool {
    let is_weapon = chara_id >= 0x800 && chara_id <= 0x80a;
    match demo_id {
        0x48 | 0x49 => matches!(chara_id, 0x103 | 0x205 | 0x108) || is_weapon,
        0x4a | 0x4b => matches!(chara_id, 0x102 | 0x205 | 0x108) || is_weapon,
        _ if stage_id == 0xb && (room_id == 0xbd || room_id == 0xc1) => {
            matches!(chara_id, 0x101 | 0x205) || is_weapon
        }
        _ => true,
    }
}
