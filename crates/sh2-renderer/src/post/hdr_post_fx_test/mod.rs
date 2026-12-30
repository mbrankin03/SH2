//! Headless `wgpu` parity tests for PS2 2D post-process filters inside `post/hdr_output.wgsl`
//! (`SH2-469`). Zero retail-asset dependency so all tests execute on GitHub CI.

mod helpers;

use helpers::{
    dispatch_and_read_hdr, dispatch_post_only, make_ctx, upload_split_depth_texture,
    write_hdr_rgba16f,
};

use super::{
    nits_to_scrgb, HdrOutputUniforms, PostUniforms, POST_FLAG_DARK_BLUR, POST_FLAG_FILTER_RETAIN,
    RR91_GLOW_SOFT_PARAMS,
};
use crate::{perspective_rh_reverse_z, RenderContext, RendererConfig};

#[test]
fn hdr_toilet_dof_dual_plane_isolation_without_halo_bleed() {
    let (w, h) = (64u32, 64u32);
    let Some(ctx) = make_ctx(w, h) else {
        return;
    };

    let proj = perspective_rh_reverse_z(55.0_f32.to_radians(), 1.0, 25.0, 50_000.0);
    ctx.update_camera(proj, proj.inverse(), glam::Vec3::ZERO);

    // Project view_z = 250 mm (foreground < 450 mm) and view_z = 2000 mm (background >= 450 mm).
    let near_p = proj * glam::Vec4::new(0.0, 0.0, -250.0, 1.0);
    let far_p = proj * glam::Vec4::new(0.0, 0.0, -2000.0, 1.0);
    upload_split_depth_texture(&ctx, near_p.z / near_p.w, far_p.z / far_p.w, 32);

    // Left half (near plane): dark background with a bright vertical stripe at x = 30..32.
    // Right half (far plane): exact 0.000 nit black (must NOT receive halo bleed).
    let mut scene = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    for y in 0..h {
        scene[(y * w + 30) as usize] = [2.0, 2.0, 2.0, 1.0];
        scene[(y * w + 31) as usize] = [2.0, 2.0, 2.0, 1.0];
    }
    write_hdr_rgba16f(&ctx, &scene);

    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: 0,
        dof_focus_params: [450.0, 0.75, 0.0, 2.0],
        ..Default::default()
    });
    let out = dispatch_and_read_hdr(&ctx);

    let near_bleed = out[(32 * w + 28) as usize][0];
    assert!(
        near_bleed > 0.1,
        "Near plane must blur foreground stripe across near pixels (got {near_bleed})"
    );
    assert_eq!(out[(32 * w + 32) as usize][0], 0.0);
    assert_eq!(out[(32 * w + 34) as usize][0], 0.0);
}

#[test]
fn hdr_swap_glow_soft_lifts_bright_pixels_above_paper_white_and_leaves_dark_untouched() {
    let (w, h) = (64u32, 64u32);
    let Some(ctx) = make_ctx(w, h) else {
        return;
    };

    // Left half: exact 0.000 nit black; right half: diffuse white (1.0) above RR91 threshold (0.847).
    let mut scene = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    for y in 0..h {
        for x in 32..w {
            scene[(y * w + x) as usize] = [1.0, 1.0, 1.0, 1.0];
        }
    }
    write_hdr_rgba16f(&ctx, &scene);

    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: 0,
        ..Default::default()
    });
    let base = dispatch_and_read_hdr(&ctx);

    let p = RR91_GLOW_SOFT_PARAMS;
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        flags: 0,
        glow_threshold: f32::from(p.aref) / 255.0,
        glow_strength: f32::from(p.blend_alpha) / 128.0,
        glow_step_px: p.step_param as f32 * 0.25,
        ..Default::default()
    });
    let glow = dispatch_and_read_hdr(&ctx);

    let paper_white_scrgb = nits_to_scrgb(200.0);
    let base_bright = base[(32 * w + 48) as usize][0];
    let glow_bright = glow[(32 * w + 48) as usize][0];
    assert!(
        glow_bright > base_bright && glow_bright > paper_white_scrgb,
        "Swap_GlowSoft must lift >= threshold pixels above baseline & paper white (base={base_bright:.3}, glow={glow_bright:.3}, pw={paper_white_scrgb:.3})"
    );
    assert_eq!(glow[(32 * w + 8) as usize][0], 0.0);
}

#[test]
fn hdr_filter_blur_and_dark_blur_preserve_highlights_and_oled_black() {
    let (w, h) = (64u32, 64u32);
    let Some(ctx) = make_ctx(w, h) else {
        return;
    };

    // Frame 1: x=0..16 true black (0.0), x=16..48 bright HDR spark (4.0), x=48..64 diffuse white (1.0).
    let mut f1 = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    for y in 0..h {
        for x in 16..48 {
            f1[(y * w + x) as usize] = [4.0, 4.0, 4.0, 1.0];
        }
        for x in 48..w {
            f1[(y * w + x) as usize] = [1.0, 1.0, 1.0, 1.0];
        }
    }
    write_hdr_rgba16f(&ctx, &f1);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 1,
        motion_blur_strength: 0.5,
        flags: 0,
        ..Default::default()
    });
    let out_f1 = dispatch_and_read_hdr(&ctx);
    let prev_spark = out_f1[(32 * w + 24) as usize][0];
    let prev_white = out_f1[(32 * w + 56) as usize][0];
    assert!(prev_spark > nits_to_scrgb(500.0));

    // Frame 2 (`Filter_Blur`, full): clear scene to 0.0 -> spark decays linearly in scRGB.
    let black = vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize];
    write_hdr_rgba16f(&ctx, &black);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 2,
        motion_blur_strength: 0.5,
        flags: 0,
        ..Default::default()
    });
    let out_f2 = dispatch_and_read_hdr(&ctx);
    assert_eq!(out_f2[(32 * w + 8) as usize][0], 0.0);
    let decayed_spark = out_f2[(32 * w + 24) as usize][0];
    assert!(
        (decayed_spark - prev_spark * 0.5).abs() < 0.08,
        "Filter_Blur must blend >1.0 HDR spark linearly (got {decayed_spark:.3}, expected ~{:.3})",
        prev_spark * 0.5
    );

    // Frame 3: re-seed `prev_frame_hdr_in` with bright spark (4.0), then run `DARK_BLUR` (`aref=0.5`)
    // where x=16..32 is dark (0.0 <= 0.5 -> trails!) and x=32..48 is mid-tone `[0.6, 0.6, 0.6]`:
    //   - pre-EOTF PS2 display-space luma = `0.6 > 0.5` -> MUST be masked (exact match to unblurred ref!)
    //   - post-EOTF linear luma = `0.6^2.2 = 0.325 <= 0.5` -> buggy post-EOTF gate would wrongly trail!
    write_hdr_rgba16f(&ctx, &f1);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 3,
        motion_blur_strength: 0.5,
        flags: POST_FLAG_DARK_BLUR,
        photo_params: [0.0, 0.5, 0.0, 0.0],
        ..Default::default()
    });
    let _ = dispatch_and_read_hdr(&ctx);

    let mut f4 = black;
    for y in 0..h {
        for x in 32..48 {
            f4[(y * w + x) as usize] = [0.6, 0.6, 0.6, 1.0];
        }
    }
    write_hdr_rgba16f(&ctx, &f4);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 4,
        motion_blur_strength: 0.5,
        flags: POST_FLAG_DARK_BLUR,
        photo_params: [0.0, 0.5, 0.0, 0.0],
        ..Default::default()
    });
    let out_f4 = dispatch_and_read_hdr(&ctx);

    write_hdr_rgba16f(&ctx, &f4);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 5,
        motion_blur_strength: 0.0,
        flags: 0,
        ..Default::default()
    });
    let unblurred_ref = dispatch_and_read_hdr(&ctx);

    assert!(out_f4[(32 * w + 24) as usize][0] > prev_white);
    assert_eq!(
        out_f4[(32 * w + 40) as usize],
        unblurred_ref[(32 * w + 40) as usize],
        "DARK_BLUR must gate on pre-EOTF PS2 luma (0.6 > 0.5), not post-EOTF linear (0.325 <= 0.5)"
    );
}

#[test]
fn hdr_filter_retain_freezes_scrgb_and_applies_linear_fade() {
    let (w, h) = (64u32, 64u32);
    let Some(ctx) = make_ctx(w, h) else {
        return;
    };

    // Frame 1: prime `hdr.prev_frame_texture` with color A so `prev_frame_valid == true` AND
    // `hdr_prev_frame_valid == true` before isolating the WGSL `post.frame_count > 0u` guard.
    let color_a = vec![[3.5f32, 2.0, 1.0, 1.0]; (w * h) as usize];
    write_hdr_rgba16f(&ctx, &color_a);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 1,
        motion_blur_strength: 0.5,
        flags: 0,
        ..Default::default()
    });
    let px_a = dispatch_and_read_hdr(&ctx)[(16 * w + 16) as usize];
    assert!(ctx.is_prev_frame_valid());
    assert!(px_a[0] > nits_to_scrgb(300.0));

    // Frame `0` guard: with `prev_frame_valid == true`, ONLY WGSL `post.frame_count > 0u`
    // prevents returning primed color A.
    let color_b = vec![[0.2f32, 0.8, 0.4, 1.0]; (w * h) as usize];
    write_hdr_rgba16f(&ctx, &color_b);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 0,
        flags: POST_FLAG_FILTER_RETAIN,
        ..Default::default()
    });
    let px_b = dispatch_and_read_hdr(&ctx)[(16 * w + 16) as usize];
    assert_ne!(px_b, px_a);
    assert!(px_b[1] > px_b[0]);

    // Frame 2: pitch-black live scene; RETAIN outputs bit-exact frozen color_b.
    write_hdr_rgba16f(&ctx, &vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize]);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 2,
        flags: POST_FLAG_FILTER_RETAIN,
        ..Default::default()
    });
    let frozen = dispatch_and_read_hdr(&ctx);
    assert_eq!(frozen[(16 * w + 16) as usize], px_b);

    // Frame 3: RETAIN + 50% black fade scales linear scRGB exactly by 0.5.
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 3,
        flags: POST_FLAG_FILTER_RETAIN,
        fade_rgba: [0.0, 0.0, 0.0, 0.5],
        ..Default::default()
    });
    let faded_px = dispatch_and_read_hdr(&ctx)[(16 * w + 16) as usize];
    assert!(
        (faded_px[0] - px_b[0] * 0.5).abs() < 0.02 && (faded_px[1] - px_b[1] * 0.5).abs() < 0.02,
        "RETAIN + fade_rgba must fade in linear scRGB space (got {faded_px:?} vs half of {px_b:?})"
    );
}

#[test]
fn hdr_toggle_mid_session_without_update_post_never_reads_uninitialized_prev_frame() {
    let (w, h) = (64u32, 64u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    ctx.update_hdr_output(&HdrOutputUniforms::new(1000.0, 200.0));

    let live_hdr = vec![[1.0f32, 0.5, 0.25, 1.0]; (w * h) as usize];
    ctx.set_hdr_output_enabled(true);
    write_hdr_rgba16f(&ctx, &live_hdr);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 1,
        flags: 0,
        ..Default::default()
    });
    let ref_px = dispatch_and_read_hdr(&ctx)[(16 * w + 16) as usize];
    ctx.set_hdr_output_enabled(false);

    // Case A (`RETAIN`): prime SDR with RETAIN active, toggle HDR ON with NO intervening `update_post()`.
    write_hdr_rgba16f(&ctx, &vec![[0.25f32, 0.5, 0.75, 1.0]; (w * h) as usize]);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 1,
        flags: POST_FLAG_FILTER_RETAIN,
        ..Default::default()
    });
    dispatch_post_only(&ctx, "SDR RETAIN Prime");
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 2,
        flags: POST_FLAG_FILTER_RETAIN,
        ..Default::default()
    });
    dispatch_post_only(&ctx, "SDR RETAIN Hold");
    assert!(ctx.is_prev_frame_valid());

    ctx.set_hdr_output_enabled(true);
    write_hdr_rgba16f(&ctx, &live_hdr);
    let first_hdr = dispatch_and_read_hdr(&ctx)[(16 * w + 16) as usize];
    assert_eq!(
        first_hdr, ref_px,
        "First HDR frame after RETAIN toggle without update_post must render live scene, not uninitialized VRAM"
    );
    write_hdr_rgba16f(&ctx, &vec![[0.0f32, 0.0, 0.0, 1.0]; (w * h) as usize]);
    assert_eq!(dispatch_and_read_hdr(&ctx)[(16 * w + 16) as usize], ref_px);

    // Case B (`motion_blur`): prime SDR blur, toggle HDR ON with NO intervening `update_post()`.
    ctx.set_hdr_output_enabled(false);
    ctx.update_post(&PostUniforms {
        grain_intensity: 0.0,
        frame_count: 3,
        motion_blur_strength: 0.75,
        flags: 0,
        ..Default::default()
    });
    dispatch_post_only(&ctx, "SDR Blur Prime");

    ctx.set_hdr_output_enabled(true);
    write_hdr_rgba16f(&ctx, &live_hdr);
    assert_eq!(
        dispatch_and_read_hdr(&ctx)[(16 * w + 16) as usize],
        ref_px,
        "First HDR frame after motion-blur toggle without update_post must skip uninitialized prev_frame_hdr_in"
    );
}
