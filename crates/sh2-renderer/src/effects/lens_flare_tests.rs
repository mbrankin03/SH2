use super::*;

#[test]
fn lens_flare_smoother_matches_slus_00184ef0_and_00187090() {
    let mut s = LensFlareSmoother::default();
    // First 4 visible frames debounce `_lf_flicker_on < 4` -> rate stays 0.0
    for _ in 0..PS2_LENS_FLARE_FLICKER_FRAMES {
        assert_eq!(s.step(true, 1.0, true), 0.0);
    }
    // Frame 5: visible -> 0.0 + (1.0 - 0.0) * 0.3 = 0.3
    let r1 = s.step(true, 1.0, true);
    assert!((r1 - 0.3).abs() < 1e-6);
    // Frame 6: 0.3 + (1.0 - 0.3) * 0.3 = 0.51
    let r2 = s.step(true, 1.0, true);
    assert!((r2 - 0.51).abs() < 1e-6);
    // Occluded: 0.51 + (-0.51) * 0.3 = 0.357, and flicker counter resets to 0
    let r3 = s.step(false, 1.0, true);
    assert!((r3 - 0.357).abs() < 1e-6);
    assert_eq!(s.flicker_on_frames, 0);
    // Camera cut (`camera_is_smooth == false`): snaps to 0.0
    let r4 = s.step(true, 1.0, false);
    assert_eq!(r4, 0.0);
}

#[test]
fn lens_flare_size_scale_and_y_aspect_match_slus_00184bf0() {
    // `(rate + 3.0) / 4.0` at rate=1.0 -> 1.0; at rate=0.0 -> 0.75
    assert!((LensFlareSmoother::size_scale(1.0) - 1.0).abs() < 1e-6);
    assert!((LensFlareSmoother::size_scale(0.0) - 0.75).abs() < 1e-6);
    let [rx, ry] = LensFlareSmoother::evaluate_sprite_half_extents(0.1, 1.0);
    assert!((rx - 0.1).abs() < 1e-6);
    assert!((ry - (0.1 * 512.0 / 448.0)).abs() < 1e-6);
}

#[test]
fn lens_flare_shader_guards_offscreen_and_out_of_range_center_depth() {
    assert!(LensFlarePipeline::WGSL_SHADER.contains("in.center_depth.x < 0.0"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("in.center_depth.x > 1.0"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("in.center_depth.y < 0.0"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("in.center_depth.y > 1.0"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("in.center_depth.z < 0.0"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("in.center_depth.z > 1.0"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("discard;"));
}
