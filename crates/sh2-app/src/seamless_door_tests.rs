//! Unit tests for `sh2-app` seamless doorway cross-fade runtime (`SH2-515`).

use sh2_core::campaign::SEAMLESS_CROSSFADE_DURATION_SECS;
use sh2_core::events::engine::PendingSeamlessDoorSe;
use sh2_core::lighting::lookup_draw_env;
use sh2_renderer::fog::FogUniforms;

use super::SeamlessDoorRuntime;

#[test]
fn runtime_crossfade_is_noop_when_idle_interpolates_and_defers_door_se() {
    let mut rt = SeamlessDoorRuntime::default();
    let mut from_fog = FogUniforms {
        fog_color: [0.0, 0.0, 0.0, 1.0],
        ..Default::default()
    };
    from_fog.set_depth_fog_bounds(3000.0, 7500.0, 0.0, 1.0);
    let mut to_fog = FogUniforms {
        fog_color: [0.6, 0.6, 0.6, 1.0],
        ..Default::default()
    };
    to_fog.set_depth_fog_bounds(19_000.0, 33_000.0, 0.1, 0.9);

    let env_a = *lookup_draw_env("AP", 7).expect("AP[7]");
    let env_b = *lookup_draw_env("AP", 30).expect("AP[30]");
    let deferred_se = PendingSeamlessDoorSe {
        open_se: 0x1234,
        close_se: 0x5678,
        se_pos: [100.0, -500.0, 200.0],
    };

    // Idle returns target bit-identically.
    assert_eq!(
        bytemuck::bytes_of(&rt.blend_fog_uniforms(&to_fog)),
        bytemuck::bytes_of(&to_fog)
    );
    assert_eq!(rt.blend_draw_env(&env_b), env_b);
    assert_eq!(rt.advance_crossfade(0.1), None);

    // Active midpoint interpolates both FogUniforms and DrawEnvData (no .fcl needed for `ap`)
    // and keeps `deferred_se` latched until completion.
    rt.start_crossfade(from_fog, Some(env_a), deferred_se);
    assert_eq!(
        rt.advance_crossfade(SEAMLESS_CROSSFADE_DURATION_SECS * 0.5),
        None
    );
    assert!(rt.crossfade.is_active());
    let mid_fog = rt.blend_fog_uniforms(&to_fog);
    assert!((mid_fog.fog_color[0] - 0.3).abs() < 1e-4);
    assert!((mid_fog.fog_near - 11_000.0).abs() < 1.0);
    let mid_env = rt.blend_draw_env(&env_b);
    assert!((mid_env.ambient[0] - 0.5 * (env_a.ambient[0] + env_b.ambient[0])).abs() < 1e-4);

    // Completing cross-fade clears endpoints, emits deferred SE once, and returns exact target.
    assert_eq!(
        rt.advance_crossfade(SEAMLESS_CROSSFADE_DURATION_SECS),
        Some(deferred_se)
    );
    assert_eq!(rt.advance_crossfade(0.1), None);
    assert!(!rt.crossfade.is_active());
    assert_eq!(
        bytemuck::bytes_of(&rt.blend_fog_uniforms(&to_fog)),
        bytemuck::bytes_of(&to_fog)
    );
    assert_eq!(rt.blend_draw_env(&env_b), env_b);
}
