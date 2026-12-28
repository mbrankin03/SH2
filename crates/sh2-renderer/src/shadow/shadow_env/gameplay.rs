//! Gameplay shadow environment resolvers ported 1:1 from retail PC `sh2pc.exe`:
//! - `FUN_005abed0` (`0x005abed0`, `sh2shd_get_shadow_env_bg`)
//! - `FUN_005aaf60` (`0x005aaf60`, `sh2shd_get_shadow_env_chr`)
//! - `FUN_005ac920` (`0x005ac920`, `sh2shd_get_jms_shadow_env`)
//! - `FUN_005ab580` (`0x005ab580`, `sh2shd_get_drop_shadow_env`)
//! - `FUN_005abb00` (`0x005abb00`, per-room gameplay character shadow suppression)

use glam::Vec3;

use super::tables::{
    BgShadowLightOverride, CharShadowLightOverride, DropShadowEnv, JmsShadowEnv,
    JmsShadowEnvAction, ShadowEnvEntry, AP_ENV, CB_ENV, CC_ENV, DEFAULT_DROP_ENV, DEFAULT_ENV_BG,
    DEFAULT_ENV_CHR, HP_ENV, JMS_SHADOW_ENV_DEFAULT, PS_ENV, RR_ENV, RU_ENV,
};

fn lookup_table(table: &[ShadowEnvEntry], room_id: i16) -> Option<ShadowEnvEntry> {
    table.iter().copied().find(|e| e.room_id == room_id)
}

#[inline]
fn within_tol(v: f32, center: f32, tol: f32) -> bool {
    (center - tol..=center + tol).contains(&v)
}

/// Evaluates `sh2shd_get_shadow_env_bg` (`SLUS_202.28` `0x0027e310` / retail PC `sh2pc.exe`
/// `FUN_005abed0` `0x005abed0:5292-5515`), returning `(entry, optional_bg_light_override)`,
/// defaulting Born From a Wish Stage `0x10` Room `0x45` Event Flag `710` (`DAT_01f7aa38 & 0x40`)
/// to `false`.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn sh2shd_get_shadow_env_bg_full(
    stage_id: i16,
    room_id: i16,
    event_progress: i32,
    jms_spot_on: bool,
    jms_pos_x_mm: f32,
    jms_pos_z_mm: f32,
    jms_yaw: f32,
    view_pos_y_mm: f32,
) -> (ShadowEnvEntry, Option<BgShadowLightOverride>) {
    sh2shd_get_shadow_env_bg_full_with_flags(
        stage_id,
        room_id,
        event_progress,
        jms_spot_on,
        jms_pos_x_mm,
        jms_pos_z_mm,
        jms_yaw,
        view_pos_y_mm,
        false,
    )
}

/// Flag-aware variant of [`sh2shd_get_shadow_env_bg_full`] including retail PC `sh2pc.exe`
/// `FUN_005abed0:5501-5504` (`stage 0x10, room 0x45`, `DAT_01f7aa38 & 0x40` = Event Flag `710`,
/// Born From a Wish Baldwin Mansion attic candlestick lit -> `999` vs unlit -> `0x29a`).
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn sh2shd_get_shadow_env_bg_full_with_flags(
    stage_id: i16,
    room_id: i16,
    event_progress: i32,
    jms_spot_on: bool,
    jms_pos_x_mm: f32,
    jms_pos_z_mm: f32,
    jms_yaw: f32,
    view_pos_y_mm: f32,
    bfw_attic_candle_lit: bool,
) -> (ShadowEnvEntry, Option<BgShadowLightOverride>) {
    let mut env = DEFAULT_ENV_BG;
    let mut light_override = None;
    match stage_id {
        2 => return (lookup_table(&CB_ENV, room_id).unwrap_or(env), None),
        3 => {
            if let Some(found) = lookup_table(&CC_ENV, room_id) {
                env = found;
            }
            if room_id == 0x35 && jms_pos_x_mm < -84_320.0 {
                env.flag = 0x29a;
            }
        }
        6 if room_id == 5 => {
            env.flag = 999;
            light_override = Some(BgShadowLightOverride::OffsetLightY(-200.0));
        }
        7 if room_id == 1 => {
            env.dist_mm = f32::from_bits(0x453b_8000); // 3000.0
            light_override = Some(BgShadowLightOverride::SpotOverride {
                position_mm: Vec3::new(
                    f32::from_bits(0x4677_a800), // 15850.0
                    f32::from_bits(0xc4bb_8000), // -1500.0
                    f32::from_bits(0x4691_b400), // 18650.0
                ),
                direction: Vec3::Y,
                outer_cos: Some(f32::from_bits(0x3f34_fdf4)), // ~0.707
            });
        }
        8 if room_id == 1 => {
            env.flag = 999;
        }
        9 => {
            if let Some(found) = lookup_table(&AP_ENV, room_id) {
                env = found;
            }
            if room_id == 0x2a && event_progress < 5 && !jms_spot_on {
                env.flag = 0x29a;
            }
        }
        10 => {
            if let Some(found) = lookup_table(&HP_ENV, room_id) {
                env = found;
            }
            match room_id {
                5 | 9 | 0xd | 0x11 | 0x1d | 0x25 | 0x31 | 0x35 | 0x3d | 0x41 | 0x69 | 0x79
                | 0x7d | 0x91 | 0x9a | 0xae | 0xc2 | 0xd2 | 0xde => env.flag = 999,
                0x2d => {
                    env.flag = 999;
                    light_override = Some(BgShadowLightOverride::OffsetLightY(-200.0));
                }
                0x49 | 0x71 | 0xb2 | 0xca | 0xce | 0xd6 => env.dist_mm = 8000.0,
                0x96 => {
                    if jms_pos_z_mm > -222_800.0 {
                        env.flag = 999;
                    }
                    env.dist_mm = 8000.0;
                }
                0xbe => {
                    env.flag = 999;
                    env.dist_mm = 8000.0;
                }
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
        0xc => {
            if let Some(found) = lookup_table(&RR_ENV, room_id) {
                env = found;
            }
            if room_id == 0x11
                && jms_pos_x_mm > -64_500.0
                && jms_pos_x_mm < -59_800.0
                && jms_pos_z_mm > -64_600.0
                && jms_pos_z_mm < -63_500.0
                && jms_yaw < 0.0
            {
                // Retail PC `FUN_005abed0:5471-5480`: Hotel room `0x11` doorway yaw gate.
                env.flag = 0x29a;
            } else if room_id == 0x19 && !jms_spot_on {
                env.flag = 0;
                light_override = Some(BgShadowLightOverride::SpotOverride {
                    position_mm: Vec3::new(
                        f32::from_bits(0xc69c_4000), // -20000.0
                        f32::from_bits(0xc4fa_0000), // -2000.0
                        f32::from_bits(0x46c7_3800), // 25500.0
                    ),
                    direction: Vec3::Y,
                    outer_cos: None,
                });
            }
        }
        0xd => return (lookup_table(&RU_ENV, room_id).unwrap_or(env), None),
        0x10 => {
            // Retail PC `sh2pc.exe` `FUN_005abed0:5501-5504`:
            // `(-(ushort)(((byte)DAT_01f7aa38 & 0x40) != 0) & 0x14d) + 0x29a`
            // (`0x29a` = 666 when unlit; `0x29a + 0x14d` = 999 when Flag 710 is set).
            if room_id == 0x45 {
                env.flag = if bfw_attic_candle_lit { 999 } else { 0x29a };
            }
        }
        _ => {}
    }
    (env, light_override)
}

/// Evaluates `sh2shd_get_shadow_env_bg` (`FUN_005abed0` `0x005abed0`), returning the
/// [`ShadowEnvEntry`] without light overrides.
#[must_use]
pub fn sh2shd_get_shadow_env_bg(
    stage_id: i16,
    room_id: i16,
    event_progress: i32,
    jms_spot_on: bool,
    jms_pos_z_mm: f32,
    view_pos_y_mm: f32,
) -> ShadowEnvEntry {
    sh2shd_get_shadow_env_bg_full_with_flags(
        stage_id,
        room_id,
        event_progress,
        jms_spot_on,
        0.0,
        jms_pos_z_mm,
        0.0,
        view_pos_y_mm,
        false,
    )
    .0
}

/// Flag-aware variant of [`sh2shd_get_shadow_env_bg`] propagating Event Flag `710`
/// (`DAT_01f7aa38 & 0x40`, Born From a Wish `0x10:0x45` attic candlestick lit).
#[must_use]
pub fn sh2shd_get_shadow_env_bg_with_flags(
    stage_id: i16,
    room_id: i16,
    event_progress: i32,
    jms_spot_on: bool,
    jms_pos_z_mm: f32,
    view_pos_y_mm: f32,
    bfw_attic_candle_lit: bool,
) -> ShadowEnvEntry {
    sh2shd_get_shadow_env_bg_full_with_flags(
        stage_id,
        room_id,
        event_progress,
        jms_spot_on,
        0.0,
        jms_pos_z_mm,
        0.0,
        view_pos_y_mm,
        bfw_attic_candle_lit,
    )
    .0
}

/// Evaluates retail PC `sh2pc.exe` `FUN_005aaf60` (`0x005aaf60:4772-4938`,
/// `sh2shd_get_shadow_env_chr`), returning `(entry, optional_char_light_override)`.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn sh2shd_get_shadow_env_chr_full(
    stage_id: i16,
    room_id: i16,
    chara_id: u16,
    chara_pos_mm: Vec3,
    view_pos_mm: Vec3,
    light_pos_mm: Vec3,
    jms_spot_on: bool,
) -> (ShadowEnvEntry, Option<CharShadowLightOverride>) {
    let mut env = DEFAULT_ENV_CHR;
    env.dist_mm = if (1..=5).contains(&stage_id) {
        5000.0 // 0x459c4000
    } else {
        4000.0 // 0x457a0000
    };
    let mut light_override = None;

    match stage_id {
        8 => env.flag = 999,
        9 => match room_id {
            0x16 => {
                env.flag = 999;
                env.dist_mm = 4000.0;
            }
            0x1e => env.dist_mm = 2000.0, // 0x44fa0000
            0x32 => {
                if !jms_spot_on
                    && (view_pos_mm.z > 11_000.0 || chara_pos_mm.z > 10_800.0)
                    && chara_pos_mm.x > -105_000.0
                    && chara_pos_mm.x < -101_700.0
                {
                    env.flag = 0x29a;
                }
            }
            0x58 => {
                env.dist_mm = 3000.0; // 0x453b8000
                env.flag = 999;
            }
            _ => {}
        },
        10 => {
            if chara_id == 0x105 || chara_id == 0x106 {
                if jms_spot_on {
                    env.flag = 999;
                } else if room_id == 0x79 {
                    env.flag = 0x29a;
                }
            }
            match room_id {
                1 if chara_pos_mm.x > -20_400.0
                    && chara_pos_mm.x < -19_400.0
                    && chara_pos_mm.z > -17_000.0 =>
                {
                    env.flag = 999;
                }
                0x25 if chara_id == 0x203 => env.flag = 999,
                0xbe if chara_id == 0x40b => env.flag = 999,
                0xe6 => {
                    env.flag = 999;
                    let in_zone_a = (15_800.0..=20_200.0).contains(&chara_pos_mm.x)
                        && (-256_000.0..=-252_150.0).contains(&chara_pos_mm.z);
                    let in_zone_b = (18_000.0..=18_800.0).contains(&chara_pos_mm.x)
                        && (-252_150.0..=-251_000.0).contains(&chara_pos_mm.z);
                    if in_zone_a || in_zone_b {
                        env.dist_mm = 6000.0; // 0x45bb8000
                        light_override = Some(CharShadowLightOverride::PosAndDir {
                            position_mm: Vec3::new(
                                f32::from_bits(0x468c_a000), // 18000.0
                                f32::from_bits(0xc50b_3000), // -2227.0
                                f32::from_bits(0xc878_7000), // -254400.0
                            ),
                            direction: Vec3::Y,
                        });
                    }
                }
                _ => {}
            }
        }
        0xb => match room_id {
            0x0f => env.flag = 999,
            0x61 => {
                env.flag = 999;
                light_override = Some(CharShadowLightOverride::SetLightY(f32::from_bits(
                    0xc47a_0000,
                ))); // -1000.0 (-0x3b860000 as i32 = 0xc47a0000)
            }
            0x6d => env.dist_mm = 6000.0,
            0x91 if (0x100..=0x103).contains(&chara_id) => env.flag = 999,
            _ => {}
        },
        0xd if room_id == 0x19 => {
            env.flag = 999;
            light_override = Some(CharShadowLightOverride::SetPointFar(8000.0));
        }
        0x10 if room_id == 0x21 => {
            if chara_pos_mm.y < -1900.0 && light_pos_mm.y > -1900.0 {
                env.flag = 0x29a;
            } else if chara_pos_mm.z >= 60_000.0 {
                if within_tol(light_pos_mm.x, f32::from_bits(0x468e_3000), 10.0)
                    && within_tol(light_pos_mm.z, f32::from_bits(0x4762_b800), 10.0)
                {
                    env.flag = 0x29a;
                }
            } else if within_tol(light_pos_mm.x, f32::from_bits(0x4693_2e00), 10.0)
                && within_tol(light_pos_mm.z, f32::from_bits(0x476e_4900), 10.0)
            {
                env.flag = 0x29a;
            }
        }
        _ => {}
    }
    (env, light_override)
}

/// Evaluates `sh2shd_get_shadow_env_chr` (`FUN_005aaf60` `0x005aaf60`), returning the
/// [`ShadowEnvEntry`].
#[must_use]
pub fn sh2shd_get_shadow_env_chr(
    stage_id: i16,
    room_id: i16,
    chara_id: u16,
    chara_pos_mm: Vec3,
    jms_spot_on: bool,
) -> ShadowEnvEntry {
    sh2shd_get_shadow_env_chr_full(
        stage_id,
        room_id,
        chara_id,
        chara_pos_mm,
        Vec3::ZERO,
        Vec3::ZERO,
        jms_spot_on,
    )
    .0
}

/// Evaluates retail PC `sh2pc.exe` `FUN_005ac920` (`0x005ac920:5718-5875`,
/// `sh2shd_get_jms_shadow_env`).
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
        9 => match room_id {
            0x2a if event_progress < 5 && !jms_spot_on => env.shadow_type = 9,
            // Retained from `SLUS_202.28` `0x0027f1b0` (`ap72` / `ap34`) for compatibility.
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
            0x22 if caller_shadow_type == 1 => action = Some(JmsShadowEnvAction::DeleteJmsHead),
            _ => {}
        },
        10 if room_id == 0xe6 => {
            let in_zone_a = (15_800.0..=20_200.0).contains(&jms_pos_mm.x)
                && (-256_000.0..=-252_150.0).contains(&jms_pos_mm.z);
            let in_zone_b = (18_000.0..=18_800.0).contains(&jms_pos_mm.x)
                && (-252_150.0..=-251_000.0).contains(&jms_pos_mm.z);
            if in_zone_a || in_zone_b {
                env.shadow_type = 5;
                action = Some(JmsShadowEnvAction::OverridePointLight {
                    position_mm: Vec3::new(
                        f32::from_bits(0x468c_a000), // 18000.0
                        f32::from_bits(0xc50b_3000), // -2227.0
                        f32::from_bits(0xc878_7000), // -254400.0
                    ),
                    direction: Some(Vec3::Y),
                });
            }
        }
        0xb => match room_id {
            1 if view_pos_mm.z > 20_000.0 => env.shadow_type = 5,
            0x0f | 0x33 if jms_spot_on => env.shadow_type = 6,
            0x42 if !jms_spot_on => env.shadow_type = 9,
            _ => {}
        },
        0xc => match room_id {
            1 => env.shadow_type = 3,
            5 if jms_spot_on => env.shadow_type = 3,
            9 => env.shadow_type = 9,
            0x15 if !jms_spot_on => {
                env.shadow_type = 5;
                action = Some(JmsShadowEnvAction::OverridePointLight {
                    position_mm: Vec3::new(
                        f32::from_bits(0xc7c4_4a00), // -100500.0
                        f32::from_bits(0xc496_0000), // -1200.0
                        f32::from_bits(0xc76b_f000), // -60400.0
                    ),
                    direction: None,
                });
            }
            0x1d if jms_pos_mm.x > -61_370.0
                && jms_pos_mm.x < -58_800.0
                && jms_pos_mm.z > 18_430.0
                && jms_pos_mm.z < 20_980.0 =>
            {
                env.shadow_type = 5;
            }
            0x21 if caller_shadow_type == 2 => env.shadow_type = 3,
            0x3f => action = Some(JmsShadowEnvAction::DeleteJmsHead),
            0x4b if view_pos_mm.y < -1500.0 => {
                env.shadow_type = 5;
                action = Some(JmsShadowEnvAction::OverridePointLight {
                    position_mm: Vec3::new(
                        f32::from_bits(0x476a_6000), // 60000.0
                        f32::from_bits(0xc4af_0000), // -1400.0
                        f32::from_bits(0xc76a_6000), // -60000.0
                    ),
                    direction: None,
                });
            }
            0x5b => env.shadow_type = 4,
            _ => {}
        },
        0xd if matches!(room_id, 5 | 9) => action = Some(JmsShadowEnvAction::DeleteJmsHead),
        _ => {}
    }
    (env, action)
}

/// Evaluates `sh2shd_get_drop_shadow_env` (`SLUS_202.28` `0x0027fb70` / retail PC `sh2pc.exe`
/// `FUN_005ab580` `0x005ab580:4943-4989`).
#[must_use]
pub fn sh2shd_get_drop_shadow_env(
    stage_id: i16,
    room_id: i16,
    _jms_x_mm: f32,
    _jms_z_mm: f32,
) -> DropShadowEnv {
    let mut env = DEFAULT_DROP_ENV;
    match stage_id {
        1 if matches!(room_id, 10 | 11 | 13 | 14) => {
            env.radius_or_alpha = 64.0; // 0x42800000
            env.blur_or_mode = 0;
        }
        3 if room_id == 0x40 => {
            env.radius_or_alpha = 16.0; // 0x41800000
        }
        5 => {
            env.param1 = 32.0; // 0x42000000
            env.radius_or_alpha = 32.0; // 0x42000000
            env.blur_or_mode = 0;
        }
        9 if room_id == 0x54 => {
            env.param1 = 32.0; // 0x42000000
            env.radius_or_alpha = 32.0; // 0x42000000
        }
        0xb if matches!(room_id, 0xbd | 0xc1) => {
            env.param1 = 32.0; // 0x42000000
            env.radius_or_alpha = 32.0; // 0x42000000
        }
        _ => {}
    }
    env
}

/// Evaluates retail PC `sh2pc.exe` `FUN_005abb00` (`0x005abb00:5115-5224`) per-room gameplay
/// character shadow suppression.
#[allow(clippy::too_many_arguments)]
#[must_use]
pub fn is_pc_gameplay_char_shadow_suppressed(
    stage_id: i16,
    room_id: i16,
    chara_id: u16,
    chara_pos_mm: Vec3,
    view_pos_mm: Vec3,
    is_dark_room: bool,
    ground_normal: Vec3,
) -> bool {
    match stage_id {
        1 if room_id == 0x0c => view_pos_mm.x > 17_000.0,
        3 if room_id == 0x40 => !is_dark_room && (ground_normal.x != 0.0 || ground_normal.z != 0.0),
        4 if room_id == 0 => true,
        9 => match room_id {
            0x2a => chara_id == 0x50e,
            0x58 => chara_id == 0x200,
            _ => false,
        },
        10 if room_id == 0x96 => chara_id == 0x420,
        0xb if room_id == 0xc1 => matches!(chara_id, 0x421 | 0x420 | 0x102 | 0x103 | 0x108),
        0xc if room_id == 0x5b => chara_id == 0x412,
        0xd => match room_id {
            0x29 => chara_pos_mm.z < -18_600.0,
            0x2d => chara_pos_mm.z > -22_800.0,
            0x39 => chara_pos_mm.z < -57_850.0,
            _ => false,
        },
        0x10 if room_id == 0x4d => chara_pos_mm.y < -10.0,
        _ => false,
    }
}
