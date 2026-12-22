use super::*;
use sh2_core::effects::blood::BLOOD_FOOTMARK_UV_RECTS;

#[test]
fn blood_quad_corner_uv_matches_slus_vertex_info_and_stq_tables() {
    // Verify WGSL shader uses the same V-flip formula (`0.5 - c.y * 0.5`) as the pure helper.
    assert!(
        BloodEffectPipeline::WGSL_SHADER
            .contains("let v = mix(inst.uv_rect.y, inst.uv_rect.w, 0.5 - c.y * 0.5);"),
        "WGSL_SHADER must match blood_quad_corner_uv V-flip mapping"
    );

    // SLUS_202.28 _vertex_info_list (0x0036e620) + _square_0x_stq_list (0x0036e4c0..0x0036e5b0):
    //   v0 (-110, 0, +120) -> corner (-1, +1) (+Z toes) -> (u_min, v_min)
    //   v1 (-110, 0, -120) -> corner (-1, -1) (-Z heel) -> (u_min, v_max)
    //   v2 (+110, 0, +120) -> corner (+1, +1) (+Z toes) -> (u_max, v_min)
    //   v3 (+110, 0, -120) -> corner (+1, -1) (-Z heel) -> (u_max, v_max)
    for side_rects in &BLOOD_FOOTMARK_UV_RECTS {
        for &uv_rect in side_rects {
            let [u_min, v_min, u_max, v_max] = uv_rect;
            assert_eq!(blood_quad_corner_uv([-1.0, 1.0], uv_rect), [u_min, v_min]);
            assert_eq!(blood_quad_corner_uv([-1.0, -1.0], uv_rect), [u_min, v_max]);
            assert_eq!(blood_quad_corner_uv([1.0, 1.0], uv_rect), [u_max, v_min]);
            assert_eq!(blood_quad_corner_uv([1.0, -1.0], uv_rect), [u_max, v_max]);
        }
    }
}

#[test]
fn blood_depth_fog_visibility_matches_sh2gfw_set_depth_fog_cb54_bounds() {
    // `cb54` Vachss Rd tunnel: `fog_near = 3000 mm`, `fog_far = 5500 mm`, `curve_type = 0`
    // (PS2 hyperbolic `sh2gfw_Set_DepthFog` `0x00175df0`).
    let near_vis = blood_depth_fog_visibility(2500.0, 3000.0, 5500.0, 0.0, 1.0, 1.0, 0);
    assert!(
        (near_vis - 1.0).abs() < 1e-5,
        "closer than fog_near must have full visibility (got {near_vis})"
    );
    let mid_vis = blood_depth_fog_visibility(4000.0, 3000.0, 5500.0, 0.0, 1.0, 1.0, 0);
    assert!(
        mid_vis > 0.35 && mid_vis < 0.55,
        "mid-band hyperbolic visibility should decay smoothly (got {mid_vis})"
    );
    let far_vis = blood_depth_fog_visibility(5500.0, 3000.0, 5500.0, 0.0, 1.0, 1.0, 0);
    assert!(
        far_vis.abs() < 1e-5,
        "at fog_far visibility must reach 0.0 (got {far_vis})"
    );
    // Reversed (fog_min > fog_max) arguments must remain safely ordered & clamped to [0, 1].
    let rev_mid = blood_depth_fog_visibility(4000.0, 3000.0, 5500.0, 1.0, 0.0, 1.0, 0);
    assert!((rev_mid - mid_vis).abs() < 1e-5);
    // Disabled fog (`density == 0`) always returns 1.0.
    assert_eq!(
        blood_depth_fog_visibility(10_000.0, 3000.0, 5500.0, 0.0, 1.0, 0.0, 0),
        1.0
    );
}

#[test]
fn blood_pool_spoke_radii_match_wgsl_shader_literals() {
    let fmt_arr = |arr: &[f32; 8]| {
        arr.iter()
            .map(|v| format!("{v:.3}"))
            .collect::<Vec<_>>()
            .join(", ")
    };
    let r2 = fmt_arr(&BLOOD_02_POOL_SPOKE_RADII[2]);
    let r3 = fmt_arr(&BLOOD_02_POOL_SPOKE_RADII[3]);
    assert!(
        BloodEffectPipeline::WGSL_SHADER.contains(&r2),
        "WGSL r2 spoke array out of sync with BLOOD_02_POOL_SPOKE_RADII[2]: {r2}"
    );
    assert!(
        BloodEffectPipeline::WGSL_SHADER.contains(&r3),
        "WGSL r3 spoke array out of sync with BLOOD_02_POOL_SPOKE_RADII[3]: {r3}"
    );
}
