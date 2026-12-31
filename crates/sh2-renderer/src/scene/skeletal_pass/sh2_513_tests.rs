//! Internal unit tests for `SH2-513`: dynamic `skeletal_light_buffer` growth, retiring
//! `SH2-439` `map_ambient_c19..c22` overflow aliasing in `NativeEnhanced`, and `Reverse_Light`
//! (`0x0012ff30`) mirror flagging under Clustered Forward+.

use super::*;
use crate::light::{CharacterLightPool, SpotlightUniforms};

#[test]
fn sh2_513_clustered_mode_retires_c19_c22_aliasing_and_flags_reflected_actors() {
    let mut pool = CharacterLightPool::new();
    pool.frame_ctx.active = true;
    for s in 5..10 {
        pool.set_point(
            s,
            glam::Vec3::new((s as f32) * 100.0, 0.0, 0.0),
            glam::Vec3::ONE,
            500.0,
            5000.0,
        );
    }
    let sentinel_c19 = [0.11, 0.22, 0.33, 1.0];
    let sentinel_c20 = [0.44, 0.55, 0.66, 0.0];
    let sentinel_c21 = [0.77, 0.88, 0.99, 0.0];
    let sentinel_c22 = [0.12, 0.34, 0.56, 0.0];
    let base = SpotlightUniforms {
        char_global_ambient: [0.3, 0.3, 0.3, 1.0],
        map_ambient_c19: sentinel_c19,
        map_base_color_c20: sentinel_c20,
        map_base_ambient_c21: sentinel_c21,
        map_vertex_ambient_c22: sentinel_c22,
        ..Default::default()
    };
    let mut scratch = pool.clone();

    // 1. Non-reflected `NativeEnhanced` (`clustered = true`): retires `c19..c22` aliasing,
    //    keeps `char_global_ambient[3] == 1.0`, zeroes `point_positions` (no double-counting).
    let u_clustered = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::ZERO,
        true,
        false,
        CharacterLightActorKind::Other,
        false,
        0.0,
        true,
    );
    assert_eq!(u_clustered.char_global_ambient[3], 1.0);
    assert_eq!(u_clustered.map_ambient_c19, sentinel_c19);
    assert_eq!(u_clustered.map_base_color_c20, sentinel_c20);
    assert_eq!(u_clustered.map_base_ambient_c21, sentinel_c21);
    assert_eq!(u_clustered.map_vertex_ambient_c22, sentinel_c22);
    assert_eq!(u_clustered.point_colors, [[0.0; 4]; 3]);
    assert_eq!(u_clustered.char_light_flags[2], 0.0);

    // 2. Reflected `NativeEnhanced` (`clustered = true, is_reflected = true`): sets
    //    `char_light_flags[2] = 1.0` so shader skips unmirrored `CHARACTER_ONLY` cluster lights
    //    and consumes `Reverse_Light`-mirrored `point_positions` instead (`x' = -40000 - x`).
    let u_refl = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::new(-40_500.0, 0.0, 0.0),
        true,
        false,
        CharacterLightActorKind::Other,
        true,
        0.0,
        true,
    );
    assert_eq!(u_refl.char_light_flags[2], 1.0);
    assert!(u_refl.point_colors[0][3] > 0.0);
    assert!((u_refl.point_positions[0][0] - (-40_000.0 - 500.0)).abs() < 1.0);

    // 3. `Ps2Authentic` / `Sh2ee` (`clustered = false`): retains exact `SH2-439` `c19..c22`
    //    overflow packing (`char_global_ambient[3] == 2.0`).
    let u_vanilla = apply_character_light_pool_for_actor(
        base,
        &pool,
        &mut scratch,
        glam::Vec3::ZERO,
        true,
        false,
        CharacterLightActorKind::Other,
        false,
        0.0,
        false,
    );
    assert_eq!(u_vanilla.char_global_ambient[3], 2.0);
    assert!(u_vanilla.map_base_color_c20[3] > 0.0);
    assert!(u_vanilla.map_vertex_ambient_c22[3] > 0.0);
    assert_eq!(u_vanilla.char_light_flags[2], 0.0);
}

#[test]
fn sh2_513_skeletal_light_buffer_grows_dynamically_past_initial_capacity() {
    let Some(ctx) = RenderContext::new_headless(crate::RendererConfig {
        width: 64,
        height: 64,
        ..Default::default()
    }) else {
        return;
    };
    let initial = ctx
        .skeletal_light_capacity
        .load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(initial, RenderContext::INITIAL_SKELETAL_LIGHT_SLOTS);
    assert!(ctx.skeletal_light_stride >= std::mem::size_of::<SpotlightUniforms>() as u32);
    assert_eq!(
        ctx.skeletal_light_stride
            % ctx
                .device
                .limits()
                .min_uniform_buffer_offset_alignment
                .max(1),
        0
    );

    let grown = ctx.ensure_skeletal_light_capacity(initial + 17);
    assert!(grown >= initial + 17);
    assert_eq!(
        ctx.skeletal_light_capacity
            .load(std::sync::atomic::Ordering::Relaxed),
        grown
    );
    let buf_size = ctx
        .skeletal_light_buffer
        .read()
        .expect("buffer lock")
        .size();
    assert_eq!(
        buf_size,
        (grown as u64) * u64::from(ctx.skeletal_light_stride)
    );
}
