//! PS2 shadow environment resolvers (`sh2shd/sh2shd_shadow_env.c`, `SH2-268`).
//!
//! All static tables and per-room/per-demo rules are extracted 1:1 from `SLUS_202.28`
//! (`0x0027e310..0x00280bf0`, data segment `0x00375bb0..0x00375dd8`, jumptable `0x0039b890`).

pub mod tables;

use glam::Vec3;

pub use tables::{
    DropShadowEnv, JmsShadowEnv, JmsShadowEnvAction, ShadowEnvEntry, AP_ENV, BW_ENV, CB_ENV,
    CC_ENV, DEFAULT_DROP_ENV, DEFAULT_ENV_BG, DEFAULT_ENV_CHR, DEMO_JMS_BIAS_TEST2,
    DEMO_JMS_HEIGHT_TEST2, DEMO_JMS_SCALE_TEST2, HP_ENV, JMS_SHADOW_ENV_DEFAULT,
    JMS_SHADOW_ENV_DEMO_DEFAULT, PS_ENV, RR_ENV, RU_ENV,
};

fn lookup_table(table: &[ShadowEnvEntry], room_id: i16) -> Option<ShadowEnvEntry> {
    table.iter().copied().find(|e| e.room_id == room_id)
}

/// Evaluates `sh2shd_get_shadow_env_bg` (`SLUS_202.28` `0x0027e310`, `sh2shd_shadow_env.c`).
#[must_use]
pub fn sh2shd_get_shadow_env_bg(
    stage_id: i16,
    room_id: i16,
    event_progress: i32,
    jms_spot_on: bool,
    jms_pos_z_mm: f32,
    view_pos_y_mm: f32,
) -> ShadowEnvEntry {
    let mut env = DEFAULT_ENV_BG;
    match stage_id {
        2 => return lookup_table(&CB_ENV, room_id).unwrap_or(env),
        3 => return lookup_table(&CC_ENV, room_id).unwrap_or(env),
        7 => return lookup_table(&BW_ENV, room_id).unwrap_or(env),
        8 => {
            if room_id == 1 {
                env = ShadowEnvEntry::new(1, 999, 6000.0);
            } else if room_id == 5 {
                env = ShadowEnvEntry::new(5, 0, 6000.0);
            }
        }
        9 => {
            if let Some(found) = lookup_table(&AP_ENV, room_id) {
                env = found;
            }
            // Prototype-vs-retail drift: retail `sh2pc.exe` `FUN_005abed0` (`0x005abed0:5380-5393`)
            // removed `SLUS_202.28`'s `room_id == 6` (`ap06`) `0x29a` suppression so `ap06.kg2`
            // casts shadows normally, retaining only the `room_id == 0x2a` pre-flashlight gate.
            if room_id == 0x2a && event_progress < 5 && !jms_spot_on {
                env.flag = 0x29a;
            }
        }
        10 => {
            if let Some(found) = lookup_table(&HP_ENV, room_id) {
                env = found;
            }
            // Prototype-vs-retail drift: retail `sh2pc.exe` `FUN_005abed0` (`0x005abed0:5396-5434`)
            // added `0x25` (`hp37`), `0xae`, `0xc2` (`flag = 999`), `0x49` (`8000.0`), and `0xbe`
            // (`flag = 999`, `8000.0`).
            match room_id {
                0x25 | 0xae | 0xc2 => env.flag = 999,
                0x49 => env.dist_mm = 8000.0,
                0xbe => {
                    env.flag = 999;
                    env.dist_mm = 8000.0;
                }
                0x96 if jms_pos_z_mm > -222_800.0 => env.flag = 999,
                _ => {}
            }
        }
        0xb => {
            if let Some(found) = lookup_table(&PS_ENV, room_id) {
                env = found;
            }
            if room_id == 0x91 && view_pos_y_mm < -2000.0 {
                env.flag = 0x29a;
            }
        }
        0xc => return lookup_table(&RR_ENV, room_id).unwrap_or(env),
        0xd => return lookup_table(&RU_ENV, room_id).unwrap_or(env),
        _ => {}
    }
    env
}

/// Evaluates `sh2shd_get_shadow_env_chr` (`SLUS_202.28` `0x0027e7c0`, jumptable `0x0039b890`).
#[must_use]
pub fn sh2shd_get_shadow_env_chr(
    stage_id: i16,
    room_id: i16,
    chara_id: u16,
    chara_pos_mm: Vec3,
    jms_spot_on: bool,
) -> ShadowEnvEntry {
    let mut env = DEFAULT_ENV_CHR;
    env.dist_mm = 4000.0;
    match stage_id {
        9 => match room_id {
            0x16 => {
                env.flag = 999;
                env.dist_mm = 4000.0;
            }
            0x1e => env.dist_mm = 2000.0,
            0x2a => {
                if !jms_spot_on && chara_id == 0x50e {
                    env.flag = 0x29a;
                }
            }
            0x32 => {
                if !jms_spot_on
                    && chara_pos_mm.z > 10_550.0
                    && ((chara_pos_mm.x > -105_000.0 && chara_pos_mm.x < -103_100.0)
                        || (chara_pos_mm.x > -102_600.0 && chara_pos_mm.x < -101_700.0))
                {
                    env.flag = 0x29a;
                }
            }
            0x58 => {
                env.dist_mm = 3000.0;
                env.flag = 999;
            }
            _ => {}
        },
        0xb => match room_id {
            0x0f => env.flag = 999,
            0x6d => env.dist_mm = 6000.0,
            0x91 if (0x100..=0x103).contains(&chara_id) => env.flag = 999,
            _ => {}
        },
        _ => {}
    }
    env
}

/// Evaluates `sh2shd_get_demo_shadow_env_for_bg` (`SLUS_202.28` `0x0027ea20`).
#[must_use]
pub fn sh2shd_get_demo_shadow_env_for_bg(demo_id: i32, demo_frame: f32) -> ShadowEnvEntry {
    let mut env = DEFAULT_ENV_BG;
    match demo_id {
        0x46 | 0x28 | 0x19 | 0x0b => env.flag = 999,
        0x42 if (136.0..=192.0).contains(&demo_frame) => env.flag = 0x29a,
        0x2e => {
            env.flag = if (563.0..=576.0).contains(&demo_frame) {
                0
            } else {
                999
            };
        }
        0x26 => {
            env.dist_mm = 2500.0; // 0x451c4000
            env.flag = 999;
        }
        0x0e => env.flag = 0x29a,
        0x09 => {
            env.flag = 999;
            env.dist_mm = 8000.0; // 0x45fa0000
        }
        _ => {}
    }
    env
}

/// Evaluates `sh2shd_get_demo_shadow_env_for_char` (`SLUS_202.28` `0x0027eca0`).
#[must_use]
pub fn sh2shd_get_demo_shadow_env_for_char(
    demo_id: i32,
    chara_id: u16,
    demo_frame: f32,
    view_pos_mm: Vec3,
) -> ShadowEnvEntry {
    let mut env = DEFAULT_ENV_CHR;
    match demo_id {
        0x50 | 0x4f | 0x46 | 0x3e | 0x21 | 0x20 | 0x19 | 0x0d | 0x09 => env.flag = 999,
        0x42 => {
            if chara_id == 0x107 {
                env.flag = if (136.0..=191.0).contains(&demo_frame) {
                    0x29a
                } else {
                    999
                };
            }
            if chara_id == 0x204
                && ((130.0..=200.0).contains(&demo_frame) || (470.0..=490.0).contains(&demo_frame))
            {
                env.flag = 0x29a;
            }
        }
        0x2e => {
            env.flag = 999;
            env.dist_mm = 900.0; // 0x44610000
        }
        0x28 => {
            env.flag = if demo_frame > 784.0 && demo_frame < 875.0 {
                0x29a
            } else {
                999
            };
        }
        0x26 => {
            env.flag = if view_pos_mm.x <= -141_000.0 || view_pos_mm.z >= -101_000.0 {
                999
            } else {
                0x29a
            };
            env.dist_mm = 2000.0; // 0x44fa0000
            if demo_frame > 2860.0 {
                env.flag = 0x29a;
            }
        }
        0x13 => env.dist_mm = 4000.0, // 0x457a0000
        0x0e => {
            // Note: SLUS_202.28 lines 334-338 unconditionally overwrite flag=999 & dist=6000.0
            // after the frame>394 && chara==0x208 check.
            env.flag = 999;
            env.dist_mm = 6000.0; // 0x45bb8000
        }
        _ => {}
    }
    env
}

/// Evaluates `sh2shd_get_jms_shadow_env` (`SLUS_202.28` `0x0027f1b0`).
#[must_use]
pub fn sh2shd_get_jms_shadow_env(
    stage_id: i16,
    room_id: i16,
    caller_shadow_type: i16,
    jms_pos_mm: Vec3,
    view_pos_mm: Vec3,
    event_progress: i32,
    jms_spot_on: bool,
) -> (JmsShadowEnv, Option<JmsShadowEnvAction>) {
    let mut env = JMS_SHADOW_ENV_DEFAULT;
    let mut action = None;
    match stage_id {
        0xc => match room_id {
            0x5b => env.shadow_type = 4,
            0x21 if caller_shadow_type == 2 => env.shadow_type = 3,
            0x1d if jms_pos_mm.x > -61_370.0
                && jms_pos_mm.x < -58_800.0
                && jms_pos_mm.z > 18_430.0
                && jms_pos_mm.z < 20_980.0 =>
            {
                env.shadow_type = 5;
            }
            0x09 => env.shadow_type = 9,
            0x05 if jms_spot_on => env.shadow_type = 2,
            0x01 => env.shadow_type = 2,
            _ => {}
        },
        0xb => match room_id {
            0x33 | 0x0f if jms_spot_on => env.shadow_type = 6,
            0x01 if view_pos_mm.z > 20_000.0 => env.shadow_type = 5,
            _ => {}
        },
        10 if room_id == 0x45 => env.shadow_type = 9,
        9 => match room_id {
            0x48 => {
                env.shadow_type = 4;
                if view_pos_mm.x > 17_500.0 {
                    action = Some(JmsShadowEnvAction::HideHeadWithLightDir(Vec3::new(
                        0.0,
                        f32::from_bits(0x3f34_fdf4),
                        0.0,
                    )));
                } else {
                    action = Some(JmsShadowEnvAction::DisableBgShadowWithLightDir(Vec3::new(
                        f32::from_bits(0x3e4c_cccd),
                        f32::from_bits(0x3f34_fdf4),
                        f32::from_bits(0xbf34_fdf4),
                    )));
                }
            }
            0x2a if event_progress < 5 && !jms_spot_on => env.shadow_type = 9,
            0x22 if caller_shadow_type == 1 => action = Some(JmsShadowEnvAction::DeleteJmsHead),
            _ => {}
        },
        _ => {}
    }
    (env, action)
}

/// Evaluates `sh2shd_get_demo_jms_shadow_env` (`SLUS_202.28` `0x0027f600`).
#[must_use]
pub fn sh2shd_get_demo_jms_shadow_env(
    demo_id: i32,
    demo_frame: f32,
    angela_0x104_z_mm: f32,
) -> JmsShadowEnv {
    let mut env = JMS_SHADOW_ENV_DEMO_DEFAULT;
    match demo_id {
        0x4e | 0x4d => env.shadow_type = 4,
        0x4a if angela_0x104_z_mm < 59_000.0 => env.shadow_type = 9,
        0x42 => {
            if (136.0..=192.0).contains(&demo_frame)
                || (517.0..=593.0).contains(&demo_frame)
                || (979.0..=1020.0).contains(&demo_frame)
            {
                env.shadow_type = 9;
            } else if (2290.0..=2550.0).contains(&demo_frame) {
                env.shadow_type = 6;
                env.bias_mm = DEMO_JMS_BIAS_TEST2;
                env.height_mm = DEMO_JMS_HEIGHT_TEST2;
                env.scale = DEMO_JMS_SCALE_TEST2;
            }
        }
        0x34 | 0x21 | 0x0a => env.shadow_type = 6,
        0x33 => {
            env.shadow_type = 8;
            env.height_mm = 3000.0; // 0x453b8000
        }
        0x2e | 0x13 => env.shadow_type = 8,
        0x28 => {
            env.shadow_type = if demo_frame > 244.0 && demo_frame <= 1100.0 {
                2
            } else {
                3
            };
        }
        0x26 => {
            env.shadow_type = if (1000.0..1360.0).contains(&demo_frame) {
                3
            } else if (1510.0..2240.0).contains(&demo_frame) {
                2
            } else if demo_frame > 2860.0 {
                9
            } else {
                -1
            };
        }
        0x10 => env.shadow_type = 9,
        0x0e => {
            env.shadow_type = 3;
            env.height_mm = 1800.0; // 0x44e10000
            env.bias_mm = 500.0; // 0x43fa0000
        }
        0x0b => env.shadow_type = 2,
        _ => {}
    }
    env
}

/// Evaluates `sh2shd_get_drop_shadow_env` (`SLUS_202.28` `0x0027fb70`).
#[must_use]
pub fn sh2shd_get_drop_shadow_env(
    stage_id: i16,
    room_id: i16,
    jms_x_mm: f32,
    jms_z_mm: f32,
) -> DropShadowEnv {
    let mut env = DEFAULT_DROP_ENV;
    match stage_id {
        5 => env.radius_or_alpha = 128.0, // 0x43000000
        3 if room_id == 0x33 => {
            if jms_x_mm < -99_100.0 || (jms_x_mm < -98_700.0 && jms_z_mm < 39_550.0) {
                env.radius_or_alpha = 128.0;
            }
        }
        1 if matches!(room_id, 10 | 11 | 13 | 14) => {
            env.radius_or_alpha = 64.0; // 0x42800000
            env.blur_or_mode = 0;
        }
        _ => {}
    }
    env
}

/// Evaluates `sh2shd_get_demo_drop_shadow_env` (`SLUS_202.28` `0x0027fcb0`).
#[must_use]
pub fn sh2shd_get_demo_drop_shadow_env(demo_id: i32) -> DropShadowEnv {
    let mut env = DEFAULT_DROP_ENV;
    match demo_id {
        0x1c..=0x1e => {
            env.param1 = 32.0; // 0x42000000
            env.radius_or_alpha = 32.0;
            env.blur_or_mode = 0;
        }
        3 | 4 => {
            env.radius_or_alpha = 128.0; // 0x43000000
            env.blur_or_mode = 0;
        }
        _ => {}
    }
    env
}

/// Evaluates `check_bg_light_exist` (`SLUS_202.28` `0x00280b70`):
/// - Stage `0x0c`, Room `0x5b`: returns `4` (parallel light)
/// - Stage `9`, Room `0x2a`: returns `0` (spotlight)
/// - Otherwise: returns `9` (none)
#[must_use]
pub const fn check_bg_light_exist(stage_id: i16, room_id: i16) -> i16 {
    if stage_id == 0x0c && room_id == 0x5b {
        4
    } else if stage_id == 9 && room_id == 0x2a {
        0
    } else {
        9
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_env_bg_tables_and_dynamic_rules_match_slus_0027e310() {
        assert_eq!(
            sh2shd_get_shadow_env_bg(2, 0x1e, 0, false, 0.0, 0.0),
            ShadowEnvEntry::new(0x1e, 888, 8000.0)
        );
        assert_eq!(
            sh2shd_get_shadow_env_bg(9, 0x2a, 4, false, 0.0, 0.0).flag,
            0x29a
        );
        assert_eq!(
            sh2shd_get_shadow_env_bg(9, 0x2a, 5, false, 0.0, 0.0).flag,
            0
        );
        assert_eq!(
            sh2shd_get_shadow_env_bg(10, 0x96, 0, false, -220_000.0, 0.0).flag,
            999
        );
        assert_eq!(
            sh2shd_get_shadow_env_bg(0xb, 0x91, 0, false, 0.0, -2500.0),
            ShadowEnvEntry::new(0x91, 0x29a, 2500.0)
        );
        assert_eq!(
            sh2shd_get_shadow_env_bg(0xc, 0x15, 0, false, 0.0, 0.0),
            ShadowEnvEntry::new(0x15, 666, 6000.0)
        );
        assert_eq!(
            sh2shd_get_shadow_env_bg(0xd, 0x3d, 0, false, 0.0, 0.0),
            ShadowEnvEntry::new(0x3d, 999, 6000.0)
        );
    }

    #[test]
    fn shadow_env_chr_and_demo_and_bg_light_exist_match_slus() {
        assert_eq!(
            sh2shd_get_shadow_env_chr(9, 0x58, 0x100, Vec3::ZERO, false),
            ShadowEnvEntry::new(1, 999, 3000.0)
        );
        assert_eq!(
            sh2shd_get_shadow_env_chr(9, 0x32, 0x200, Vec3::new(-104_000.0, 0.0, 11_000.0), false)
                .flag,
            0x29a
        );
        assert_eq!(
            sh2shd_get_shadow_env_chr(0xb, 0x91, 0x100, Vec3::ZERO, false).flag,
            999
        );
        assert_eq!(sh2shd_get_demo_shadow_env_for_bg(0x26, 0.0).dist_mm, 2500.0);
        assert_eq!(sh2shd_get_demo_shadow_env_for_bg(0x09, 0.0).dist_mm, 8000.0);
        assert_eq!(
            sh2shd_get_demo_shadow_env_for_char(0x28, 0x100, 800.0, Vec3::ZERO).flag,
            0x29a
        );
        assert_eq!(check_bg_light_exist(0x0c, 0x5b), 4);
        assert_eq!(check_bg_light_exist(9, 0x2a), 0);
        assert_eq!(check_bg_light_exist(10, 1), 9);
    }

    #[test]
    fn jms_shadow_env_and_demo_jms_env_match_slus() {
        let (env, action) = sh2shd_get_jms_shadow_env(
            9,
            0x48,
            0,
            Vec3::ZERO,
            Vec3::new(18_000.0, 0.0, 0.0),
            0,
            false,
        );
        assert_eq!(env.shadow_type, 4);
        assert!(matches!(
            action,
            Some(JmsShadowEnvAction::HideHeadWithLightDir(_))
        ));

        let demo42 = sh2shd_get_demo_jms_shadow_env(0x42, 2400.0, 0.0);
        assert_eq!(demo42.shadow_type, 6);
        assert_eq!(demo42.bias_mm, 300.0);
        assert_eq!(demo42.height_mm, 1300.0);
        assert_eq!(demo42.scale, 10.0);
    }
}
