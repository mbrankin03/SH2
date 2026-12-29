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
    assert!(LensFlarePipeline::WGSL_SHADER.contains("s.x < 0.0 || s.x > 1.0"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("s.y < 0.0 || s.y > 1.0"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("s.z < 0.0 || s.z > 1.0"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("discard;"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("in.prism_v0"));
    assert!(LensFlarePipeline::WGSL_SHADER.contains("in.prism_v3"));
}

#[test]
fn pc_lens_flare_prism_matches_sh2pc_00511520_exact_vertices_and_ap30_apex() {
    // Exact float constants from retail `sh2pc.exe` `FUN_00511520` (`0x00511520`):
    // `0x0069f344 = 6.0`, `0x006c3258 = 5.1000004`, `0x0062ede0 = 3.0`.
    assert_eq!(PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[0], [0.0, -6.0, 0.0]);
    assert_eq!(
        PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[1],
        [5.100_000_4, 3.0, -3.0]
    );
    assert_eq!(PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[2], [0.0, 3.0, 6.0]);
    assert_eq!(
        PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[3],
        [-5.100_000_4, 3.0, -3.0]
    );
    // Strip wraps back to v0, v1 (`sh2pc_00510000.c:773-805`).
    assert_eq!(
        PC_LENS_FLARE_PRISM_STRIP_OFFSETS_MM[4],
        PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[0]
    );
    assert_eq!(
        PC_LENS_FLARE_PRISM_STRIP_OFFSETS_MM[5],
        PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[1]
    );
    assert_eq!(std::mem::size_of::<GpuLensFlareQuad>(), 144);

    // Verify `ap30` (`AP[3]`) `shGetJamesLightInfo` (`0x00187850`) front apex clears `x_jlight.mdl`.
    let flash_pos = glam::Vec3::new(
        -20_000.0,
        -720.0 + 0.1788 * 50.0 - 3.0,
        20_000.0 + 0.9839 * 50.0 - 20.0,
    );
    let view = glam::Mat4::look_at_rh(
        glam::Vec3::new(-20_550.0, -1_000.0, 21_000.0),
        flash_pos,
        glam::Vec3::NEG_Y,
    );
    let proj = crate::perspective_rh_reverse_z(48.0_f32.to_radians(), 16.0 / 9.0, 25.0, 20_000.0);
    let vp = proj * view;
    let prism = project_lens_flare_prism_uvz(flash_pos, vp);
    let center_clip = vp * flash_pos.extend(1.0);
    let center_z = center_clip.z / center_clip.w;
    assert!(prism
        .iter()
        .all(|v| v[3] == 1.0 && (0.0..=1.0).contains(&v[0]) && (0.0..=1.0).contains(&v[1])));
    // Front apex v2 (`+6.0 mm Z`) is strictly closer to the camera in Reverse-Z (`larger ndc_z`).
    assert!(
        prism[2][2] > center_z,
        "FUN_00511520 front apex v2 ({}) must sit closer than center ({})",
        prism[2][2],
        center_z
    );
}
