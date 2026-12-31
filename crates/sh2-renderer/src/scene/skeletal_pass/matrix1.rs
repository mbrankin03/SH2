//! 2nd Parallel Light Matrix (`SLUS_202.28` `UpdateParallels` `0x00126d30`,
//! `MakeLambertShadingPacket` `0x00129a50`) octahedral direction codec and uniform packer for
//! per-character `skeletal_pass` lighting (`SH2-443`).

use crate::light::{CharacterLightPool, SpotlightUniforms, CHARACTER_POOL_LINEAR_SCALE};

/// Encodes a unit 3D direction into an exact 24-bit integer stored in `f32` (`4097..=16_777_215`)
/// using octahedral mapping (`12` bits per axis, `< 0.03°` angular error, zero NaN/subnormal risk)
/// for forwarding `SLUS_202.28` `UpdateParallels` (`0x00126d30`) Matrix 1 parallel light directions
/// (`nth_parallel_nlm(1)`) into `skinning_helpers.wgsl`.
#[must_use]
pub(crate) fn encode_oct24_f32(dir: glam::Vec3) -> f32 {
    let n = dir.normalize_or(glam::Vec3::Z);
    let l1 = n.x.abs() + n.y.abs() + n.z.abs();
    let (mut ox, mut oy) = if l1 > 1e-6 {
        (n.x / l1, n.y / l1)
    } else {
        (0.0, 0.0)
    };
    if n.z < 0.0 {
        let sx = if ox >= 0.0 { 1.0 } else { -1.0 };
        let sy = if oy >= 0.0 { 1.0 } else { -1.0 };
        let nx = (1.0 - oy.abs()) * sx;
        let ny = (1.0 - ox.abs()) * sy;
        ox = nx;
        oy = ny;
    }
    let ix = ((ox * 2047.0).round().clamp(-2047.0, 2047.0) as i32 + 2048) as u32;
    let iy = ((oy * 2047.0).round().clamp(-2047.0, 2047.0) as i32 + 2048) as u32;
    ((ix << 12) | iy) as f32
}

/// Decodes a 24-bit octahedral unit direction packed by [`encode_oct24_f32`] (exact CPU mirror of
/// `decode_oct24_dir` in `skeletal/skinning_helpers.wgsl`).
#[cfg(test)]
#[must_use]
pub(crate) fn decode_oct24_dir(packed_f: f32) -> glam::Vec3 {
    let packed = packed_f.round() as u32;
    let ix = ((packed >> 12) & 0xfff) as i32 - 2048;
    let iy = (packed & 0xfff) as i32 - 2048;
    let ox = ix as f32 / 2047.0;
    let oy = iy as f32 / 2047.0;
    let mut v = glam::Vec3::new(ox, oy, 1.0 - ox.abs() - oy.abs());
    if v.z < 0.0 {
        let sx = if v.x >= 0.0 { 1.0 } else { -1.0 };
        let sy = if v.y >= 0.0 { 1.0 } else { -1.0 };
        let nx = (1.0 - v.y.abs()) * sx;
        let ny = (1.0 - v.x.abs()) * sy;
        v.x = nx;
        v.y = ny;
    }
    v.normalize_or(glam::Vec3::Z)
}

/// Packs `SLUS_202.28` `UpdateParallels` (`0x00126d30`) Matrix 1 (`nth_parallel_nlm(1)` /
/// `nth_parallel_lcm(1)`, up to 4 additional parallel lights, overall indices `3..7`) into
/// `u.parallel_matrix1[0..4]` and `u.char_light_flags[0]` (`SH2-443`).
///
/// Leaves `u.map_ambient_c19..c22`, `u.char_global_ambient`, and `u.char_light_flags[1]`
/// (`mat1_ee_flag`) untouched so `SH2-439`'s 6-extra-lights packing and Matrix 1 operate
/// simultaneously with zero collision.
pub(crate) fn pack_parallel_matrix1(pool: &CharacterLightPool, u: &mut SpotlightUniforms) {
    u.parallel_matrix1 = [[0.0; 4]; 4];
    u.char_light_flags[0] = 0.0;
    let m1_count = pool.valid_parallel_count().saturating_sub(3).min(4);
    if m1_count > 0 {
        if let (Some(nlm1), Some(lcm1)) = (pool.nth_parallel_nlm(1), pool.nth_parallel_lcm(1)) {
            let nlm_cols = nlm1.to_cols_array_2d();
            let lcm_cols = lcm1.to_cols_array_2d();
            for (slot, dst) in u.parallel_matrix1.iter_mut().enumerate().take(m1_count) {
                let dir = glam::Vec3::new(nlm_cols[0][slot], nlm_cols[1][slot], nlm_cols[2][slot]);
                *dst = [
                    lcm_cols[slot][0] * CHARACTER_POOL_LINEAR_SCALE,
                    lcm_cols[slot][1] * CHARACTER_POOL_LINEAR_SCALE,
                    lcm_cols[slot][2] * CHARACTER_POOL_LINEAR_SCALE,
                    encode_oct24_f32(dir),
                ];
            }
            u.char_light_flags[0] = m1_count as f32;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{decode_oct24_dir, encode_oct24_f32};
    use crate::light::{CharacterLightPool, SpotlightUniforms, CHARACTER_POOL_LINEAR_SCALE};
    use crate::scene::skeletal_pass::{
        apply_character_light_pool_for_actor, apply_character_light_pool_to_uniforms,
        CharacterLightActorKind,
    };

    #[test]
    fn sh2_443_oct24_direction_codec_roundtrip_and_exact_f32() {
        let dirs = [
            glam::Vec3::X,
            glam::Vec3::NEG_X,
            glam::Vec3::Y,
            glam::Vec3::NEG_Y,
            glam::Vec3::Z,
            glam::Vec3::NEG_Z,
            glam::Vec3::new(0.4, -0.7, 0.5).normalize(),
            glam::Vec3::new(-0.8, 0.3, -0.5).normalize(),
        ];
        for dir in dirs {
            let packed = encode_oct24_f32(dir);
            assert!((4097.0..=16_777_215.0).contains(&packed));
            assert_eq!(packed.fract(), 0.0, "packed oct24 must be an exact f32 int");
            let decoded = decode_oct24_dir(packed);
            assert!(
                dir.dot(decoded) > 0.9999,
                "oct24 roundtrip drift for {dir:?}: decoded {decoded:?}"
            );
        }
    }

    #[test]
    fn sh2_443_second_parallel_matrix_forwards_parallels_3_to_6_and_clears_when_inactive() {
        let base = SpotlightUniforms::default();
        let mut pool = CharacterLightPool::new();
        // 7 simultaneous parallel lights (`SLUS_202.28` `UpdateParallels` `0x00126d30`):
        // Matrix 0 = slots 0..3, Matrix 1 = slots 3..7.
        let dirs = [
            glam::Vec3::Y,
            glam::Vec3::X,
            glam::Vec3::Z,
            glam::Vec3::NEG_X,
            glam::Vec3::NEG_Y,
            glam::Vec3::NEG_Z,
            glam::Vec3::new(1.0, 1.0, 1.0).normalize(),
        ];
        let colors = [
            glam::Vec3::new(0.1, 0.1, 0.1),
            glam::Vec3::new(0.2, 0.2, 0.2),
            glam::Vec3::new(0.3, 0.3, 0.3),
            glam::Vec3::new(0.4, 0.0, 0.0),
            glam::Vec3::new(0.0, 0.5, 0.0),
            glam::Vec3::new(0.0, 0.0, 0.6),
            glam::Vec3::new(0.7, 0.3, 0.2),
        ];
        for i in 0..7 {
            pool.set_parallel(i, dirs[i], colors[i]);
        }
        let u7 =
            apply_character_light_pool_to_uniforms(base, &pool, glam::Vec3::ZERO, false, false);
        assert_eq!(u7.char_light_flags[0], 4.0, "Matrix 1 count must be 4");
        for (idx, packed) in u7.parallel_matrix1.iter().enumerate() {
            let expected_col = colors[3 + idx] * CHARACTER_POOL_LINEAR_SCALE;
            assert!((packed[0] - expected_col.x).abs() < 1e-5);
            assert!((packed[1] - expected_col.y).abs() < 1e-5);
            assert!((packed[2] - expected_col.z).abs() < 1e-5);
            let decoded_dir = decode_oct24_dir(packed[3]);
            assert!(dirs[3 + idx].dot(decoded_dir) > 0.9999);
        }

        // 4 parallel lights -> Matrix 1 count == 1, remaining Matrix 1 slots zeroed.
        let mut pool4 = CharacterLightPool::new();
        for i in 0..4 {
            pool4.set_parallel(i, dirs[i], colors[i]);
        }
        let u4 =
            apply_character_light_pool_to_uniforms(base, &pool4, glam::Vec3::ZERO, false, false);
        assert_eq!(u4.char_light_flags[0], 1.0);
        assert!(u4.parallel_matrix1[0][3] > 0.5);
        assert_eq!(u4.parallel_matrix1[1], [0.0; 4]);
        assert_eq!(u4.parallel_matrix1[2], [0.0; 4]);
        assert_eq!(u4.parallel_matrix1[3], [0.0; 4]);

        // Shrinking back to 3 parallel lights disables Matrix 1 (`char_light_flags[0] == 0.0`).
        let mut pool3 = CharacterLightPool::new();
        for i in 0..3 {
            pool3.set_parallel(i, dirs[i], colors[i]);
        }
        let u3 = apply_character_light_pool_to_uniforms(u7, &pool3, glam::Vec3::ZERO, false, false);
        assert_eq!(u3.char_light_flags[0], 0.0);
        assert_eq!(u3.parallel_matrix1, [[0.0; 4]; 4]);
    }

    #[test]
    fn sh2_443_and_sh2_439_matrix1_six_extras_and_mat1_ee_flag_coexist_without_collision() {
        let mut pool = CharacterLightPool::new();
        pool.frame_ctx.active = true;
        // 6 parallel lights (Matrix 0 = 3, Matrix 1 = 3) in slots 1..=6
        for i in 1..=6 {
            let dir = glam::Vec3::new((i as f32) * 0.13, -1.0, (i as f32) * 0.07).normalize();
            pool.set_parallel(i, dir, glam::Vec3::new(0.2 * i as f32, 0.1, 0.3));
        }
        // 5 extra point lights (`SH2-439` overflow into `map_ambient_c19..c22`) in slots 7..=11
        for i in 0..5 {
            pool.set_point(
                7 + i,
                glam::Vec3::new((i as f32 + 1.0) * 100.0, 0.0, 0.0),
                glam::Vec3::ONE,
                500.0,
                5000.0,
            );
        }

        let mut base = SpotlightUniforms {
            char_global_ambient: [0.3, 0.3, 0.3, 1.0],
            ..Default::default()
        };
        // PS2 baseline: `mat1_ee_flag == 0.0` must stay 0.0 even when `SH2-439` sets `char_global_ambient[3] = 2.0`.
        base.set_mat1_retail_pc_ee(false);
        let mut scratch = pool.clone();
        let u_ps2 = apply_character_light_pool_for_actor(
            base,
            &pool,
            &mut scratch,
            glam::Vec3::ZERO,
            false,
            false,
            CharacterLightActorKind::Other,
            false,
            0.0,
            false,
        );
        assert_eq!(
            u_ps2.char_global_ambient[3], 2.0,
            "SH2-439 6-extra-lights flag must be active"
        );
        assert!(
            u_ps2.map_base_color_c20[3] > 0.0 && u_ps2.map_vertex_ambient_c22[3] > 0.0,
            "SH2-439 4th and 5th extra point lights must remain intact in c19..c22"
        );
        assert_eq!(
            u_ps2.char_light_flags[0], 3.0,
            "SH2-443 Matrix 1 count must be 3 simultaneously with SH2-439 6-extra lights"
        );
        assert!(u_ps2.parallel_matrix1[..3].iter().all(|slot| slot[3] > 0.5));
        assert_eq!(
            u_ps2.char_light_flags[1], 0.0,
            "PS2 mat1_ee_flag must NOT be clobbered by SH2-439 char_global_ambient[3] = 2.0"
        );

        // Retail PC EE: `mat1_ee_flag == 1.0` must be preserved alongside both Matrix 1 and 6 extras.
        base.set_mat1_retail_pc_ee(true);
        let u_ee = apply_character_light_pool_for_actor(
            base,
            &pool,
            &mut scratch,
            glam::Vec3::ZERO,
            false,
            false,
            CharacterLightActorKind::Other,
            false,
            0.0,
            false,
        );
        assert_eq!(u_ee.char_light_flags[0], 3.0);
        assert_eq!(u_ee.char_light_flags[1], 1.0);
        assert_eq!(u_ee.char_global_ambient[3], 2.0);
        assert!(u_ee.map_base_color_c20[3] > 0.0 && u_ee.map_vertex_ambient_c22[3] > 0.0);
    }
}
