//! Retail PC gameplay room shadow suppression rules (`sh2pc.exe` `FUN_005ab700` `0x005ab700:5021-5112`).

use glam::Vec3;

use super::ShadowOffWork;

impl ShadowOffWork {
    /// Populates gameplay room shadow suppressions (`sh2pc.exe` `FUN_005ab700` `0x005ab700:5021-5112`,
    /// superseding prototype `SLUS_202.28` `sh2shd_shadow_off` `0x002808f0`).
    pub fn apply_gameplay_rules(
        &mut self,
        stage_id: i16,
        room_id: i16,
        view_pos_mm: Vec3,
        jms_pos_z_mm: f32,
    ) {
        self.apply_gameplay_rules_full(
            stage_id,
            room_id,
            view_pos_mm,
            Vec3::new(0.0, 0.0, jms_pos_z_mm),
            0.0,
        );
    }

    /// Full retail PC `FUN_005ab700` (`0x005ab700:5021-5112`) gameplay room shadow suppression
    /// including `9:1`, `10:0xbe`, `10:0xe6`, and `0xc:0x19` (`jms_pos_mm` + `jms_yaw`).
    pub fn apply_gameplay_rules_full(
        &mut self,
        stage_id: i16,
        room_id: i16,
        view_pos_mm: Vec3,
        jms_pos_mm: Vec3,
        jms_yaw: f32,
    ) {
        match stage_id {
            9 if room_id == 1
                && jms_pos_mm.x > -20_300.0
                && jms_pos_mm.x < -19_620.0
                && jms_pos_mm.z > -18_820.0
                && jms_pos_mm.z < -18_200.0 =>
            {
                self.add_map(1);
                self.off_obj(1, 8);
                self.off_obj(1, 0x2b);
            }
            10 => match room_id {
                0x2d => {
                    self.add_char(0x104, 0);
                    self.off_char_all_parts(0x104, 0);
                }
                0x96 if jms_pos_mm.z > -222_800.0 => {
                    self.add_map(0x96);
                    self.off_obj(0x96, 8);
                }
                0xbe => {
                    if view_pos_mm.x < -22_000.0 {
                        self.add_map(0xbe);
                        self.off_obj(0xbe, 0xf);
                        if jms_pos_mm.z > -182_000.0 {
                            self.off_obj(0xbe, 0x10);
                        }
                    } else if view_pos_mm.x > -17_900.0 {
                        self.add_map(0xbe);
                        self.off_obj(0xbe, 0xe);
                        if jms_pos_mm.z > -182_000.0 {
                            self.off_obj(0xbe, 0xd);
                        }
                    }
                }
                0xe6 => {
                    self.bg_shadow_off();
                }
                _ => {}
            },
            0xb if room_id == 0x71 && view_pos_mm.y > -1000.0 => {
                self.add_map(0x71);
                for obj in [2, 0x15, 0x17, 0x16, 0x18] {
                    self.off_obj(0x71, obj);
                }
            }
            0xc => match room_id {
                9 if view_pos_mm.y > -2000.0 => {
                    self.add_map(9);
                    self.off_obj(9, 0x52);
                }
                0x19 if jms_pos_mm.z < 18_800.0 => {
                    self.add_map(0x19);
                    if jms_pos_mm.x < -20_600.0 && jms_yaw > 0.0 {
                        self.off_obj(0x19, 0xa6);
                    } else if jms_pos_mm.x > -19_400.0 && jms_yaw < 0.0 {
                        self.off_obj(0x19, 0xa5);
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
}
