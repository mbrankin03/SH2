//! Unit tests for [`super::FogUniforms`], procedural fog noise, and `ClassicPs2` / `SH2-389`
//! shader invariants (extracted from `fog/mod.rs` to maintain the 500 LOC modularity target).

use super::*;
use sh2_core::fog::{evaluate_room_fog, RoomFogContext, R_OBSV_DECK_ID};

#[test]
fn test_fog_uniforms_layout_and_size() {
    assert_eq!(std::mem::size_of::<FogUniforms>(), 240);
    assert_eq!(std::mem::align_of::<FogUniforms>(), 4);
    let d = FogUniforms::default();
    assert_eq!(d.fog_near, PS2_DEFAULT_FOG_NEAR_MM);
    assert_eq!(d.fog_far, PS2_DEFAULT_FOG_FAR_MM);
    assert_eq!(d.modern_fog_params, [0.0; 4]);
}

#[test]
fn test_fog_uniforms_classic_ps2_baseline() {
    let eval = evaluate_room_fog(&RoomFogContext {
        room_id: R_OBSV_DECK_ID,
        ..Default::default()
    });
    let classic = FogUniforms::from_room_evaluation(&eval, FogQuality::ClassicPs2, false);
    assert_eq!(classic.step_count, 1);
    assert_eq!(classic.layer_transparencies[2], 0.0);
    assert_eq!(classic.layer_transparencies[3], 0.0);

    // `SH2-545`: even if `volumetric_light` arg is `true`, strict `ClassicPs2` keeps volumetric off.
    let coerced = FogUniforms::from_room_evaluation(&eval, FogQuality::ClassicPs2, true);
    assert_eq!(coerced.step_count, 1);
    assert_eq!(coerced.layer_transparencies[2], 0.0);
    assert_eq!(coerced.layer_transparencies[3], 0.0);
}

#[test]
fn test_procedural_fog_noise_is_non_flat() {
    let rgba = generate_procedural_fog_noise_rgba(64);
    assert_eq!(rgba.len(), 64 * 64 * 4);
    let min = rgba.iter().step_by(4).copied().min().unwrap_or(0);
    let max = rgba.iter().step_by(4).copied().max().unwrap_or(0);
    assert!(
        max > min + 30,
        "procedural fog noise should have visible contrast"
    );
}

#[test]
fn test_classic_ps2_fog_wgsl_omits_uncited_042_plane_blend() {
    let src = include_str!("shader.wgsl");
    let screen_src = ScreenFogPipeline::WGSL_SHADER;
    assert!(!src.contains("plane_noise * base_curve * 0.42"));
    assert!(!src.contains("exp(-step_sigma * 1.45)"));
    assert!(!src.contains("plane_noise * combined * 0.35"));
    assert!(!src.contains("height_above_cam * 0.00010"));
    assert!(screen_src
        .contains("let classic_half_span = vec2<f32>(fog.screen_fog_uv.z, fog.screen_fog_uv.z);"));
    assert!(screen_src.contains("clamp(screen_fog_alpha * screen_fog_texel, 0.0, 1.0)"));
    assert!(screen_src.contains("fog.particle_color.rgb,"));
    assert!(src.contains("log((1.0 - f0) / max(1e-4, 1.0 - f1))"));
}

#[test]
fn test_sh2_389_meat_locker_particle_color_distinct_from_black_depth_fog() {
    let eval = sh2_core::fog::evaluate_stage_fog_for_scenario(
        "ps189",
        &RoomFogContext {
            room_id: sh2_core::fog::R_EDI_BOSS_RM_1_ID,
            is_night_time_of_day: true,
            ..Default::default()
        },
        sh2_core::scenario::ScenarioKind::LetterFromSilentHeaven,
        false,
    );
    let u = FogUniforms::from_room_evaluation(&eval, FogQuality::ClassicPs2, false);
    assert_eq!(u.fog_color, [0.0, 0.0, 0.0, 1.0]);
    assert!((u.particle_color[0] - 127.0 / 128.0).abs() < 1e-4);
    assert!((u.particle_color[1] - 177.0 / 128.0).abs() < 1e-4);
    assert!((u.particle_color[2] - 127.0 / 128.0).abs() < 1e-4);
}
