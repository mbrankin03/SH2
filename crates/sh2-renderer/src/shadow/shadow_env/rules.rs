//! Retail PC `sh2pc.exe` `FUN_005ad010` (`0x005ad010:5978-6283`) per-room and per-cutscene
//! character shadow light overrides (type, light position, and parallel light direction).

use glam::Vec3;

#[inline]
fn in_range(v: f32, lo: f32, hi: f32) -> bool {
    (lo..=hi).contains(&v)
}

#[inline]
fn within_tol(v: f32, center: f32, tol: f32) -> bool {
    (center - tol..=center + tol).contains(&v)
}

/// Mutable character shadow light state adjusted in place by [`apply_pc_char_shadow_light_override`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CharShadowLightState {
    pub shadow_type: i16,
    pub light_pos_mm: Vec3,
    pub parallel_light_dir: Option<Vec3>,
    pub disable_bg_shadow: bool,
}

/// Evaluates retail PC `sh2pc.exe` `FUN_005ad010` (`0x005ad010:5978-6283`) per-room and
/// per-cutscene character shadow light overrides.
#[allow(clippy::too_many_arguments)]
pub fn apply_pc_char_shadow_light_override(
    state: &mut CharShadowLightState,
    chara_id: u16,
    chara_pos_mm: Vec3,
    view_pos_mm: Vec3,
    demo_id: u32,
    demo_frame: f32,
    stage_id: i16,
    room_id: i16,
    jms_spot_on: bool,
) {
    if demo_id != 0 {
        match demo_id {
            0x52 if chara_id == 0x104 => {
                state.shadow_type = 4;
                state.parallel_light_dir = Some(Vec3::new(
                    f32::from_bits(0xbb84_63e8),
                    f32::from_bits(0x3f20_515f),
                    f32::from_bits(0x3f47_9517),
                ));
            }
            0x5f if demo_frame >= 3294.0 => {
                state.shadow_type = 4;
            }
            99 => {
                if demo_frame >= 1439.0 {
                    state.light_pos_mm = Vec3::new(59_500.0, -1500.0, 20_250.0);
                } else {
                    state.shadow_type = 9;
                }
            }
            0x66 => {
                if in_range(
                    demo_frame,
                    f32::from_bits(0x43e7_8000), // 463.0
                    f32::from_bits(0x445b_8000), // 878.0
                ) && in_range(
                    state.light_pos_mm.x,
                    f32::from_bits(0xc69a_b000),
                    f32::from_bits(0xc692_1800),
                ) && in_range(
                    state.light_pos_mm.z,
                    f32::from_bits(0x4699_2000),
                    f32::from_bits(0x4699_e800),
                ) {
                    state.shadow_type = 9;
                }
                if demo_frame > 7700.0
                    && within_tol(state.light_pos_mm.x, f32::from_bits(0xc68e_9200), 50.0)
                    && within_tol(state.light_pos_mm.z, f32::from_bits(0x46a3_1600), 50.0)
                {
                    state.shadow_type = 9;
                }
                if state.light_pos_mm.x == -18_249.0 && state.light_pos_mm.z == 20_875.0 {
                    state.shadow_type = 9;
                }
            }
            0x68 => {
                let suppress =
                    (in_range(
                        demo_frame,
                        f32::from_bits(0x44d5_c000), // 1710.0
                        f32::from_bits(0x450c_a000), // 2250.0
                    ) && within_tol(state.light_pos_mm.z, f32::from_bits(0x4699_b600), 5.0))
                        || (demo_frame > 5200.0 && demo_frame <= 7091.0)
                        || (demo_frame > 7091.0
                            && state.light_pos_mm.x == -18_249.0
                            && state.light_pos_mm.z == 20_875.0);
                if suppress {
                    state.shadow_type = 9;
                }
            }
            _ => {}
        }
        return;
    }

    match stage_id {
        8 if room_id == 9 && state.light_pos_mm.z < 20_350.0 => {
            state.light_pos_mm.z = 20_350.0;
        }
        9 => match room_id {
            0x40 if !jms_spot_on => {
                state.shadow_type = 4;
                state.parallel_light_dir = Some(Vec3::new(
                    f32::from_bits(0xbf34_fdf4),
                    f32::from_bits(0x3f19_999a),
                    0.0,
                ));
            }
            0x48 => state.shadow_type = 3,
            _ => {}
        },
        0xc => match room_id {
            0x19 if !jms_spot_on => {
                state.shadow_type = 4;
                state.parallel_light_dir = Some(Vec3::new(
                    0.0,
                    f32::from_bits(0x3f43_126f),
                    f32::from_bits(0xbf1f_7cee),
                ));
            }
            0x47 if !jms_spot_on => {
                state.shadow_type = 4;
                state.parallel_light_dir = Some(Vec3::new(
                    0.0,
                    f32::from_bits(0x3f5d_b22d),
                    f32::from_bits(0x3f33_3333),
                ));
            }
            _ => {}
        },
        0xd => match room_id {
            0x19 => state.shadow_type = 5,
            0x35 if !jms_spot_on => {
                state.shadow_type = 4;
                state.parallel_light_dir = Some(Vec3::new(
                    0.0,
                    f32::from_bits(0x3f5d_b22d),
                    f32::from_bits(0x3f33_3333),
                ));
            }
            _ => {}
        },
        0x10 => match room_id {
            9 => state.light_pos_mm.z = 99_000.0,
            0x19 => state.light_pos_mm.y -= 500.0,
            0x1d => {
                if chara_pos_mm.z > 22_500.0 {
                    state.light_pos_mm.y -= 350.0;
                }
                if chara_pos_mm.y < -1900.0 && chara_pos_mm.z < 19_000.0 {
                    state.shadow_type = 4;
                    state.parallel_light_dir = Some(Vec3::new(0.0, 0.5, 0.0));
                }
                if (state.light_pos_mm.x == 15_000.0 && state.light_pos_mm.z == 20_000.0)
                    || (state.light_pos_mm.x == 17_815.0 && state.light_pos_mm.z == 21_450.0)
                {
                    state.shadow_type = 4;
                    state.parallel_light_dir = Some(Vec3::new(0.5, 0.5, 0.0));
                }
            }
            0x21 => {
                if (21_100.0..=21_300.0).contains(&state.light_pos_mm.x)
                    && (61_500.0..=61_600.0).contains(&state.light_pos_mm.z)
                {
                    state.light_pos_mm.x = 22_200.0;
                    state.light_pos_mm.z = 61_171.0;
                }
                if (view_pos_mm.z < 59_700.0 || chara_pos_mm.y > -10.0)
                    && within_tol(state.light_pos_mm.y, f32::from_bits(0xc4bb_e000), 5.0)
                {
                    state.shadow_type = 9;
                }
            }
            0x25 => {
                if chara_pos_mm.y < -1900.0
                    && within_tol(state.light_pos_mm.y, f32::from_bits(0xc503_4000), 10.0)
                {
                    state.shadow_type = 9;
                }
                if chara_pos_mm.y > -600.0 && state.light_pos_mm.y < -1400.0 {
                    state.shadow_type = 9;
                } else if chara_pos_mm.y < -1990.0 {
                    state.light_pos_mm.y -= 400.0;
                }
                if in_range(
                    chara_pos_mm.y,
                    f32::from_bits(0xc416_0000), // -600.0
                    f32::from_bits(0xc2c8_0000), // -100.0
                ) {
                    state.shadow_type = 9;
                }
                if (within_tol(view_pos_mm.x, f32::from_bits(0x46a8_c000), 10.0)
                    && within_tol(view_pos_mm.z, f32::from_bits(0x47bf_9a00), 10.0)
                    && state.light_pos_mm.y < -1600.0)
                    || (within_tol(view_pos_mm.x, f32::from_bits(0x4692_e000), 10.0)
                        && within_tol(view_pos_mm.z, f32::from_bits(0x47c0_3000), 10.0)
                        && state.light_pos_mm.y < -3000.0)
                {
                    state.shadow_type = 9;
                }
            }
            0x29 => {
                let in_x = within_tol(state.light_pos_mm.x, f32::from_bits(0x4769_9800), 10.0);
                let in_z = within_tol(state.light_pos_mm.z, f32::from_bits(0x469c_4000), 10.0);
                if !(in_x && in_z) {
                    state.shadow_type = 9;
                }
            }
            0x2d => {
                state.shadow_type = 4;
                state.parallel_light_dir = Some(Vec3::new(
                    f32::from_bits(0xbf4c_cccd),
                    f32::from_bits(0x3ecc_cccd),
                    0.0,
                ));
            }
            0x31 => {
                state.shadow_type = 4;
                state.parallel_light_dir = Some(Vec3::new(
                    f32::from_bits(0xbf33_3333),
                    f32::from_bits(0x3e99_999a),
                    0.0,
                ));
            }
            0x35 => {
                state.shadow_type = 4;
                if let Some(ref mut dir) = state.parallel_light_dir {
                    dir.x = 0.0;
                }
            }
            0x39 if chara_pos_mm.x > 19_300.0 && state.light_pos_mm.y > -1000.0 => {
                state.light_pos_mm.y = -1000.0;
            }
            0x41 => {
                if in_range(
                    view_pos_mm.y,
                    f32::from_bits(0xc489_8000), // -1100.0
                    f32::from_bits(0xc454_8000), // -850.0
                ) || (within_tol(view_pos_mm.y, f32::from_bits(0xc41c_0000), 5.0)
                    && (state.light_pos_mm.y < -1000.0 || state.light_pos_mm.y > 1500.0))
                {
                    state.shadow_type = 9;
                }
            }
            0x45 => {
                if chara_pos_mm.y < -10.0
                    && within_tol(state.light_pos_mm.x, f32::from_bits(0x476f_2400), 5.0)
                    && within_tol(state.light_pos_mm.y, f32::from_bits(0xc4bc_c000), 5.0)
                {
                    state.shadow_type = 9;
                }
                if chara_pos_mm.y > -10.0 {
                    state.disable_bg_shadow = true;
                }
            }
            0x49 => {
                if chara_pos_mm.x <= 59_200.0 {
                    if state.light_pos_mm.x > 59_300.0 {
                        state.shadow_type = 9;
                    }
                } else if state.light_pos_mm.x < 58_700.0 {
                    state.shadow_type = 9;
                }
                if within_tol(state.light_pos_mm.x, f32::from_bits(0x4768_0800), 5.0)
                    && within_tol(state.light_pos_mm.z, f32::from_bits(0xc76a_5300), 5.0)
                {
                    if chara_pos_mm.z < -60_400.0 {
                        state.shadow_type = 9;
                    } else if chara_pos_mm.z < -60_000.0 {
                        state.light_pos_mm.z = chara_pos_mm.z;
                    }
                }
            }
            _ => {}
        },
        _ => {}
    }
}
