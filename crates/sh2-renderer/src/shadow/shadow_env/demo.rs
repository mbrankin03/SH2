//! Cutscene (`DramaDemoNumber > 0`) shadow environment resolvers ported 1:1 from retail PC
//! `sh2pc.exe`:
//! - `FUN_005ac400` (`0x005ac400`, `sh2shd_get_demo_shadow_env_for_bg`)
//! - `FUN_005ac570` (`0x005ac570`, `sh2shd_get_demo_shadow_env_for_char`)
//! - `FUN_005acd60` (`0x005acd60`, `sh2shd_get_demo_jms_shadow_env`)
//! - `FUN_005ada20` (`0x005ada20`, `sh2shd_get_demo_drop_shadow_env`)

use glam::Vec3;

use super::tables::{
    BgShadowLightOverride, CharShadowLightOverride, DropShadowEnv, JmsShadowEnv, ShadowEnvEntry,
    DEFAULT_DROP_ENV, DEFAULT_ENV_BG, DEFAULT_ENV_CHR, JMS_SHADOW_ENV_DEMO_DEFAULT,
};

/// Evaluates retail PC `sh2pc.exe` `FUN_005ac400` (`0x005ac400:5517-5578`,
/// `sh2shd_get_demo_shadow_env_for_bg`), returning `(entry, optional_bg_light_override)`.
#[must_use]
pub fn sh2shd_get_demo_shadow_env_for_bg_full(
    demo_id: i32,
    demo_frame: f32,
) -> (ShadowEnvEntry, Option<BgShadowLightOverride>) {
    let mut env = DEFAULT_ENV_BG;
    let mut light_override = None;
    match demo_id {
        9 => {
            env.dist_mm = 8000.0; // 0x45fa0000
            env.flag = 999;
        }
        0x0b | 0x29 | 0x32 | 0x48 | 0x49 => env.flag = 999,
        0x0e => env.flag = 0x29a,
        0x1a => {
            env.flag = 999;
            env.dist_mm = 3000.0; // 0x453b8000
            light_override = Some(BgShadowLightOverride::SpotOverride {
                position_mm: Vec3::new(
                    f32::from_bits(0x4677_a800), // 15850.0
                    f32::from_bits(0xc4bb_8000), // -1500.0
                    f32::from_bits(0x4691_b400), // 18650.0
                ),
                direction: Vec3::Y,
                outer_cos: Some(f32::from_bits(0x3f34_fdf4)),
            });
        }
        0x27 => {
            env.dist_mm = 2500.0; // 0x451c4000
            env.flag = 999;
        }
        0x2f => {
            env.flag = if (563.0..=576.0).contains(&demo_frame) {
                0
            } else {
                999
            };
        }
        0x44 if (136.0..=192.0).contains(&demo_frame) => env.flag = 0x29a,
        _ => {}
    }
    (env, light_override)
}

/// Evaluates `sh2shd_get_demo_shadow_env_for_bg` (`FUN_005ac400` `0x005ac400`), returning the
/// [`ShadowEnvEntry`].
#[must_use]
pub fn sh2shd_get_demo_shadow_env_for_bg(demo_id: i32, demo_frame: f32) -> ShadowEnvEntry {
    sh2shd_get_demo_shadow_env_for_bg_full(demo_id, demo_frame).0
}

/// Evaluates retail PC `sh2pc.exe` `FUN_005ac570` (`0x005ac570:5581-5715`,
/// `sh2shd_get_demo_shadow_env_for_char`), returning `(entry, optional_char_light_override)`.
#[must_use]
pub fn sh2shd_get_demo_shadow_env_for_char_full(
    demo_id: i32,
    room_id: i16,
    chara_id: u16,
    demo_frame: f32,
    view_pos_mm: Vec3,
) -> (ShadowEnvEntry, Option<CharShadowLightOverride>) {
    let mut env = DEFAULT_ENV_CHR;
    let mut light_override = None;
    match demo_id {
        0x0c if chara_id == 0x422 => env.flag = 999,
        0x0e => {
            // `FUN_005ac570:5603` unconditionally sets `flag = 999, dist = 6000.0`
            // (matching `SLUS_202.28` `0x0027eca0:334-338`).
            env.flag = 999;
            env.dist_mm = 6000.0; // 0x45bb8000
        }
        0x13 => env.dist_mm = 4000.0, // 0x457a0000
        0x19 => env.dist_mm = 2000.0, // 0x44fa0000
        0x1a => {
            env.flag = 999;
            if chara_id == 0x108 {
                env.dist_mm = 2000.0;
            }
            if chara_id == 0x108 || chara_id == 0x42f {
                light_override = Some(CharShadowLightOverride::PosAndDir {
                    position_mm: Vec3::new(
                        f32::from_bits(0x4677_a800), // 15850.0
                        f32::from_bits(0xc4bb_8000), // -1500.0
                        f32::from_bits(0x4691_b400), // 18650.0
                    ),
                    direction: Vec3::Y,
                });
            }
        }
        0x27 => {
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
        0x29 => {
            env.flag = if demo_frame > 784.0 && demo_frame < 875.0 {
                0x29a
            } else {
                999
            };
        }
        9 | 0x0d | 0x21 | 0x22 | 0x2d | 0x3f | 0x48 | 0x49 | 0x53 | 0x54 | 99 => {
            env.flag = 999;
        }
        0x2f => {
            env.flag = 999;
            env.dist_mm = if demo_frame >= 758.0 {
                800.0 // 0x44480000
            } else {
                2000.0 // 0x44fa0000
            };
        }
        0x44 => {
            if chara_id == 0x107 {
                if (136.0..=191.0).contains(&demo_frame) {
                    env.flag = 0x29a;
                } else if demo_frame > 191.0 {
                    env.flag = 999;
                }
            }
            if chara_id == 0x204
                && ((130.0..=200.0).contains(&demo_frame) || (470.0..=490.0).contains(&demo_frame))
            {
                env.flag = 0x29a;
            }
        }
        0x4e if room_id == 0x18 => {
            if demo_frame < 781.0 {
                light_override = Some(CharShadowLightOverride::PosAndDir {
                    position_mm: Vec3::new(
                        f32::from_bits(0xc76a_6000), // -60000.0
                        f32::from_bits(0xc51c_4000), // -2500.0
                        f32::from_bits(0x475f_3e00), // 57150.0
                    ),
                    direction: Vec3::Y,
                });
            } else if demo_frame < 1421.0 {
                light_override = Some(CharShadowLightOverride::OffsetLightXy(-50.0, -100.0));
            }
        }
        _ => {}
    }
    (env, light_override)
}

/// Evaluates `sh2shd_get_demo_shadow_env_for_char` (`FUN_005ac570` `0x005ac570`), returning the
/// [`ShadowEnvEntry`].
#[must_use]
pub fn sh2shd_get_demo_shadow_env_for_char(
    demo_id: i32,
    chara_id: u16,
    demo_frame: f32,
    view_pos_mm: Vec3,
) -> ShadowEnvEntry {
    sh2shd_get_demo_shadow_env_for_char_full(demo_id, 0, chara_id, demo_frame, view_pos_mm).0
}

/// Evaluates retail PC `sh2pc.exe` `FUN_005acd60` (`0x005acd60:5878-5975`,
/// `sh2shd_get_demo_jms_shadow_env`).
///
/// Prototype-vs-retail drift vs `SLUS_202.28` `0x0027f600`: retail PC uses default
/// `(bias=200.0, height=1500.0, scale=1.0)`, shifts demo IDs (`0x42->0x44`, `0x4a->0x4e`,
/// `0x4d/0x4e->0x51/0x52`, `0x2e->0x2f`, `0x28->0x29`, `0x26->0x27`), and adds `0x3f` (`bg_off`).
#[must_use]
pub fn sh2shd_get_demo_jms_shadow_env(
    demo_id: i32,
    demo_frame: f32,
    angela_0x104_z_mm: f32,
) -> JmsShadowEnv {
    let mut env = JMS_SHADOW_ENV_DEMO_DEFAULT;
    match demo_id {
        9 => env.shadow_type = 3,
        10 | 0x10 | 0x29 => env.shadow_type = 9,
        0x0b => {
            env.shadow_type = 2;
            env.height_mm = 1500.0; // 0x44bb8000
            env.bias_mm = 1000.0; // 0x447a0000
            env.scale = 10.0; // 0x41200000
        }
        0x0e => {
            env.shadow_type = 3;
            env.height_mm = 1800.0; // 0x44e10000
            env.bias_mm = 500.0; // 0x43fa0000
            env.scale = 10.0; // 0x41200000
        }
        0x13 => env.shadow_type = 8,
        0x2f if (498.0..=559.0).contains(&demo_frame) => {
            env.shadow_type = 8;
            env.height_mm = 500.0; // 0x43fa0000
            env.bias_mm = 700.0; // 0x442f0000
            env.scale = 1.0;
        }
        0x44 => {
            if (136.0..=192.0).contains(&demo_frame)
                || (517.0..=593.0).contains(&demo_frame)
                || (715.0..=801.0).contains(&demo_frame)
                || (979.0..=1020.0).contains(&demo_frame)
            {
                env.shadow_type = 9;
            } else if (2290.0..=2550.0).contains(&demo_frame) {
                env.shadow_type = 1;
            }
        }
        0x4e if angela_0x104_z_mm < 59_000.0 => env.shadow_type = 9,
        0x51 | 0x52 => env.shadow_type = 4,
        _ => {}
    }
    env
}

/// Evaluates `sh2shd_get_demo_drop_shadow_env` (`SLUS_202.28` `0x0027fcb0` / retail `sh2pc.exe`
/// `FUN_005ada20` `0x005ada20:6287-6359`), using frame `0.0` for frame-dependent demo `0x5c`.
#[must_use]
pub fn sh2shd_get_demo_drop_shadow_env(demo_id: i32) -> DropShadowEnv {
    sh2shd_get_demo_drop_shadow_env_at_frame(demo_id, 0.0)
}

/// Frame-aware variant of [`sh2shd_get_demo_drop_shadow_env`] matching retail PC `sh2pc.exe`
/// `FUN_005ada20` (`0x005ada20:6287-6359`).
#[must_use]
pub fn sh2shd_get_demo_drop_shadow_env_at_frame(demo_id: i32, demo_frame: f32) -> DropShadowEnv {
    let mut env = DEFAULT_DROP_ENV;
    match demo_id {
        2 => {
            env.param1 = 16.0; // 0x41800000
            env.radius_or_alpha = 16.0; // 0x41800000
            env.blur_or_mode = 0;
        }
        3 | 4 => {
            env.radius_or_alpha = 128.0; // 0x43000000
            env.blur_or_mode = 0;
        }
        0x1b => {
            env.param1 = 0.0;
            env.radius_or_alpha = 16.0; // 0x41800000
            env.blur_or_mode = 0;
        }
        0x1d => {
            env.param1 = 32.0; // 0x42000000
            env.radius_or_alpha = 16.0; // 0x41800000
            env.blur_or_mode = 0;
        }
        0x1e | 0x1f => {
            env.param1 = 8.0; // 0x41000000
            env.radius_or_alpha = 8.0; // 0x41000000
            env.blur_or_mode = 0;
        }
        0x48..=0x4b | 0x58 | 0x5a | 0x5b | 0x5d | 0x5e | 0x60 => {
            env.param1 = 32.0; // 0x42000000
            env.radius_or_alpha = 32.0; // 0x42000000
            env.blur_or_mode = 0;
        }
        0x5c => {
            if demo_frame < 745.0 {
                env.param1 = 8.0; // 0x41000000
                env.radius_or_alpha = 16.0; // 0x41800000
            } else {
                env.param1 = 32.0; // 0x42000000
                env.radius_or_alpha = 32.0; // 0x42000000
            }
            env.blur_or_mode = 0;
        }
        _ => {}
    }
    env
}
