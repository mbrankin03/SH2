//! Layer 3 & Layer 4 parity tests for `SH2-483`:
//! 1. Dynamic `water_plane_height_mm` synchronization via both direct `water_pipeline.update(...)`
//!    and `RenderContext::update_lake_water(...)` at non-default heights (`±1500 mm`).
//! 2. Concurrent `lake_water_enabled` + `toluca_water_enabled` `plane_y` precedence.
//! 3. Non-finite (`NaN`/`Inf`) `plane_height_mm` guards across all exterior water update paths.
//! 4. `hh_class_water_00.c` `Object_Draw` (`0x0025bd00`) forward-difference ripple normals (golden
//!    vectors + GPU edge-column readback verifying `gx == 47` / `gz == 47` avoid Fresnel inversion).

mod proof_capture;

use std::path::Path;

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::MapFile;
use sh2_core::boat::WaterGridSim;
use sh2_core::config::WaterQualityMode;
use sh2_core::effects::TolucaLakeWaterSim;
use sh2_renderer::water::{
    WaterRippleBuffer, WaterUniforms, DEFAULT_WATER_HEIGHT_MM, WATER_GRID_SPACING_MM,
};
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba};
use super::water_test_helpers::{
    avg_region_rgb, build_lake_water_uniforms, build_toluca_water_uniforms, push_box_batch,
    push_mat, push_quad, setup_bright_ambient,
};

fn sample_h(heights: &[f32], gx: usize, gz: usize) -> f32 {
    heights[gx.min(47) + gz.min(47) * 48]
}

fn central_diff_normal(heights: &[f32], gx: usize, gz: usize) -> Vec3 {
    let h_l = sample_h(heights, gx.saturating_sub(1), gz);
    let h_r = sample_h(heights, (gx + 1).min(47), gz);
    let h_d = sample_h(heights, gx, gz.saturating_sub(1));
    let h_u = sample_h(heights, gx, (gz + 1).min(47));
    Vec3::new(h_r - h_l, -2.0 * WATER_GRID_SPACING_MM, h_u - h_d).normalize()
}

/// Exact `SLUS_202.28` `Effect2/hh_class_water_00.c` `Object_Draw` (`0x0025bd00`, lines 368-385)
/// with `(uVar6 + 1) % 48` X wrap (note: `Object_Draw` passes the unnormalized cross product to
/// `Specular_Calculator` `0x0025bb80`; normalized here for unit comparison).
fn ps2_wrap_forward_normal(heights: &[f32], gx: usize, gz: usize) -> Vec3 {
    let u1 = (gx + 1) % 48;
    let z1 = (gz + 1).min(47);
    let p00 = Vec3::new(
        gx as f32 * WATER_GRID_SPACING_MM,
        sample_h(heights, gx, gz),
        gz as f32 * WATER_GRID_SPACING_MM,
    );
    let p10 = Vec3::new(
        u1 as f32 * WATER_GRID_SPACING_MM,
        sample_h(heights, u1, gz),
        gz as f32 * WATER_GRID_SPACING_MM,
    );
    let p01 = Vec3::new(
        gx as f32 * WATER_GRID_SPACING_MM,
        sample_h(heights, gx, z1),
        z1 as f32 * WATER_GRID_SPACING_MM,
    );
    (p10 - p00)
        .normalize()
        .cross((p01 - p00).normalize())
        .normalize()
}

/// Boundary-safe forward difference matching `Object_Draw` (`0x0025bd00`, lines 368-385) on
/// `gx < 47 && gz < 47` and defensive backward difference at `47u` (matching `forest_pond.wgsl`).
fn safe_forward_normal(heights: &[f32], gx: usize, gz: usize) -> Vec3 {
    let h00 = sample_h(heights, gx, gz);
    let (gx1, dx_sign) = if gx == 47 {
        (gx - 1, -1.0)
    } else {
        (gx + 1, 1.0)
    };
    let (gz1, dz_sign) = if gz == 47 {
        (gz - 1, -1.0)
    } else {
        (gz + 1, 1.0)
    };
    let h10 = sample_h(heights, gx1, gz);
    let h01 = sample_h(heights, gx, gz1);
    let e1 = Vec3::new(WATER_GRID_SPACING_MM * dx_sign, h10 - h00, 0.0).normalize() * dx_sign;
    let e2 = Vec3::new(0.0, h01 - h00, WATER_GRID_SPACING_MM * dz_sign).normalize() * dz_sign;
    e1.cross(e2).normalize()
}

#[test]
fn sh2_483_forward_vs_central_vs_ps2_wrap_normals() {
    let mut heights = vec![0.0_f32; 48 * 48];
    assert!((central_diff_normal(&heights, 24, 24) - Vec3::NEG_Y).length() < 1e-6);
    assert!((ps2_wrap_forward_normal(&heights, 24, 24) - Vec3::NEG_Y).length() < 1e-6);
    assert!((safe_forward_normal(&heights, 24, 24) - Vec3::NEG_Y).length() < 1e-6);
    assert!((ps2_wrap_forward_normal(&heights, 47, 10) - Vec3::Y).length() < 1e-6);
    assert!((safe_forward_normal(&heights, 47, 10) - Vec3::NEG_Y).length() < 1e-6);

    heights[24 + 24 * 48] = 100.0;
    let central_crest = central_diff_normal(&heights, 24, 24);
    let ps2_crest = ps2_wrap_forward_normal(&heights, 24, 24);
    let safe_crest = safe_forward_normal(&heights, 24, 24);
    assert!((central_crest - Vec3::NEG_Y).length() < 1e-6);
    assert!((ps2_crest - Vec3::new(-100.0, -500.0, -100.0).normalize()).length() < 1e-5);
    assert!((safe_crest - ps2_crest).length() < 1e-6);

    heights[46 + 20 * 48] = 50.0;
    heights[20 + 46 * 48] = 50.0;
    let central_bx = central_diff_normal(&heights, 47, 20);
    let safe_bx = safe_forward_normal(&heights, 47, 20);
    let safe_bz = safe_forward_normal(&heights, 20, 47);
    assert!((central_bx.x / central_bx.y.abs() - -0.05).abs() < 1e-5);
    assert!((safe_bx.x / safe_bx.y.abs() - -0.10).abs() < 1e-5);
    assert!((safe_bz.z / safe_bz.y.abs() - -0.10).abs() < 1e-5);
    assert!(safe_bx.y < 0.0 && safe_bz.y < 0.0);
}

fn make_height_sync_map(plane_y: f32) -> MapFile {
    let mut map = MapFile {
        name: "sh2_483_height_sync".to_string(),
        ..Default::default()
    };
    let red = push_mat(&mut map, 0xffff_2020);
    let blue = push_mat(&mut map, 0xff20_40ff);
    let floor = push_mat(&mut map, 0xff30_3830);
    push_box_batch(
        &mut map,
        red,
        Vec3::new(-1800.0, plane_y - 3200.0, 500.0),
        Vec3::new(1800.0, plane_y, 2000.0),
    );
    push_box_batch(
        &mut map,
        blue,
        Vec3::new(-1800.0, plane_y + 20.0, 500.0),
        Vec3::new(1800.0, plane_y + 3200.0, 2000.0),
    );
    push_quad(
        &mut map,
        floor,
        [
            [-10_000.0, plane_y + 3200.0, -8_000.0],
            [10_000.0, plane_y + 3200.0, -8_000.0],
            [10_000.0, plane_y + 3200.0, 10_000.0],
            [-10_000.0, plane_y + 3200.0, 10_000.0],
        ],
    );
    map
}

pub(super) fn default_lake_u(
    vp: Mat4,
    inv_proj: Mat4,
    eye: Vec3,
    plane_y: f32,
    mode: WaterQualityMode,
    refl: bool,
) -> WaterUniforms {
    build_lake_water_uniforms(
        vp,
        inv_proj,
        eye,
        plane_y,
        mode,
        refl,
        false,
        [0.22, 0.26, 0.30, 0.0],
        10_000.0,
        48_000.0,
        0.85,
    )
}

#[test]
fn sh2_483_dynamic_water_plane_height_sync_direct_and_context() {
    let (w, h) = (640u32, 360u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-483 dynamic height sync test: no wgpu adapter");
        return;
    };
    setup_bright_ambient(&ctx);
    let grid = WaterGridSim::default();
    let ripples = WaterRippleBuffer::default();
    let heights = grid.heights();

    for offset in [-1500.0_f32, 1500.0_f32] {
        let plane_y = DEFAULT_WATER_HEIGHT_MM + offset;
        let gpu_map = GpuMap::from_map(&ctx.device, &make_height_sync_map(plane_y));
        let eye = Vec3::new(0.0, plane_y - 1_500.0, -5_500.0);
        let view = Mat4::look_at_rh(eye, Vec3::new(0.0, plane_y + 100.0, 1_200.0), Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(48.0_f32.to_radians(), 100.0, 200_000.0);
        let vp = proj * view;
        ctx.update_camera(vp, inv_proj, eye);

        ctx.disable_forest_water();
        ctx.disable_toluca_water();
        ctx.set_lake_water_enabled(true);
        ctx.water_reflection_pass_enabled
            .store(true, std::sync::atomic::Ordering::Relaxed);
        ctx.water_pipeline.update_grid(&ctx.queue, heights);
        let u = default_lake_u(
            vp,
            inv_proj,
            eye,
            plane_y,
            WaterQualityMode::EnhancedEdition,
            true,
        );
        ctx.water_pipeline.update(&ctx.queue, &u, &ripples);
        assert_eq!(ctx.water_pipeline.plane_height_mm(), plane_y);
        ctx.render_scene(Some(&gpu_map), None, &[]);
        let direct_refl = avg_region_rgb(&readback_ldr_rgba8(&ctx), w, 240, 195, 400, 310);

        ctx.update_lake_water(u, heights, &ripples, true);
        assert_eq!(ctx.water_pipeline.plane_height_mm(), plane_y);
        ctx.render_scene(Some(&gpu_map), None, &[]);
        let ctx_px = readback_ldr_rgba8(&ctx);
        let ctx_refl = avg_region_rgb(&ctx_px, w, 240, 195, 400, 310);

        ctx.update_lake_water(u, heights, &ripples, false);
        ctx.render_scene(Some(&gpu_map), None, &[]);
        let no_refl = avg_region_rgb(&readback_ldr_rgba8(&ctx), w, 240, 195, 400, 310);

        let (d_red, d_blue) = (direct_refl[0] - no_refl[0], direct_refl[2] - no_refl[2]);
        let (c_red, c_blue) = (ctx_refl[0] - no_refl[0], ctx_refl[2] - no_refl[2]);
        assert!(d_red > 15.0 && d_red > d_blue + 15.0 && d_blue.abs() < 10.0);
        assert!(c_red > 15.0 && c_red > c_blue + 15.0 && c_blue.abs() < 10.0);
        for c in 0..3 {
            assert!((direct_refl[c] - ctx_refl[c]).abs() < 2.0);
        }
        if let Ok(dir) = std::env::var("SH2_PREVIEW_OUT") {
            let tag = if offset < 0.0 {
                "minus1500"
            } else {
                "plus1500"
            };
            save_png_rgba(
                &Path::new(&dir).join(format!("sh2_483_height_sync_{tag}.png")),
                w,
                h,
                &ctx_px,
            );
        }
    }
}

#[test]
fn sh2_483_non_finite_guard_and_concurrent_plane_y_precedence() {
    let (w, h) = (320u32, 180u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    setup_bright_ambient(&ctx);
    let plane_y = 2_190.0_f32;
    let gpu_map = GpuMap::from_map(&ctx.device, &make_height_sync_map(plane_y));
    let eye = Vec3::new(0.0, plane_y - 1_500.0, -5_500.0);
    let view = Mat4::look_at_rh(eye, Vec3::new(0.0, plane_y + 100.0, 1_200.0), Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(48.0_f32.to_radians(), 100.0, 200_000.0);
    let vp = proj * view;
    ctx.update_camera(vp, inv_proj, eye);

    let grid = WaterGridSim::default();
    let ripples = WaterRippleBuffer::default();
    let mut u = default_lake_u(
        vp,
        inv_proj,
        eye,
        plane_y,
        WaterQualityMode::EnhancedEdition,
        true,
    );
    ctx.update_lake_water(u, grid.heights(), &ripples, true);
    assert_eq!(ctx.water_pipeline.plane_height_mm(), plane_y);

    // 1. Non-finite inputs must be ignored by `LakeWaterPipeline::update` and `update_*_water`.
    let mut sim = TolucaLakeWaterSim::new();
    sim.step(1.0 / 60.0, [0.0, 0.0], false);
    for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        u.params[0] = bad;
        ctx.water_pipeline.update(&ctx.queue, &u, &ripples);
        assert_eq!(ctx.water_pipeline.plane_height_mm(), plane_y);
        ctx.update_lake_water(u, grid.heights(), &ripples, true);
        assert_eq!(ctx.water_pipeline.plane_height_mm(), plane_y);
        let bad_f = build_toluca_water_uniforms(
            [0.0, bad, 0.0],
            WaterQualityMode::EnhancedEdition,
            true,
            [0.0; 4],
            6_000.0,
            22_000.0,
        );
        ctx.update_toluca_water(bad_f, sim.heights_mm(), true);
        ctx.update_forest_water(bad_f, &vec![0.0; 52 * 34], true);
    }

    // 2. Concurrent `lake` + `toluca` precedence: `water_pass.rs` uses `self.water_plane_height_mm`
    //    (`2190.0`) while `toluca_water_enabled == true`, then switches to `water_pipeline`
    //    (`1590.0`, still below eye `690.0` so the water surface stays unobstructed) once
    //    `disable_toluca_water()` runs.
    ctx.disable_forest_water();
    let good_t = build_toluca_water_uniforms(
        [0.0, plane_y, 100_000.0], // far offscreen so only the 48×48 lake mesh draws in frame
        WaterQualityMode::EnhancedEdition,
        true,
        [0.0; 4],
        6_000.0,
        22_000.0,
    );
    ctx.update_toluca_water(good_t, sim.heights_mm(), true);
    u.params[0] = 1_590.0;
    ctx.water_pipeline.update(&ctx.queue, &u, &ripples);
    assert_eq!(ctx.water_pipeline.plane_height_mm(), 1_590.0);
    ctx.render_scene(Some(&gpu_map), None, &[]);
    let concurrent_px = readback_ldr_rgba8(&ctx);
    let concurrent_refl = avg_region_rgb(&concurrent_px, w, 120, 120, 200, 170);

    ctx.disable_toluca_water();
    ctx.render_scene(Some(&gpu_map), None, &[]);
    let lake_only_px = readback_ldr_rgba8(&ctx);
    let lake_only_refl = avg_region_rgb(&lake_only_px, w, 120, 120, 200, 170);
    let changed_px = concurrent_px
        .as_chunks::<4>()
        .0
        .iter()
        .zip(lake_only_px.as_chunks::<4>().0.iter())
        .filter(|(a, b)| (0..3).any(|c| a[c].abs_diff(b[c]) > 8))
        .count();
    assert!(
        changed_px > 500 || (concurrent_refl[0] - lake_only_refl[0]).abs() > 5.0,
        "Disabling toluca must switch reflection plane_y from 2190 to 1590 (changed_px={changed_px}, concurrent={concurrent_refl:?}, lake_only={lake_only_refl:?})"
    );
}

#[test]
fn sh2_483_gpu_border_gx47_gz47_has_no_fresnel_inversion_seam() {
    let (w, h) = (320u32, 180u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: false,
        enable_post: true,
    }) else {
        return;
    };
    setup_bright_ambient(&ctx);
    let plane_y = DEFAULT_WATER_HEIGHT_MM;
    let mut map = MapFile {
        name: "sh2_483_border_fresnel".to_string(),
        ..Default::default()
    };
    let sky = push_mat(&mut map, 0xffff_2020);
    push_quad(
        &mut map,
        sky,
        [
            [-18_000.0, plane_y - 2_000.0, -18_000.0],
            [18_000.0, plane_y - 2_000.0, -18_000.0],
            [18_000.0, plane_y - 2_000.0, 18_000.0],
            [-18_000.0, plane_y - 2_000.0, 18_000.0],
        ],
    );
    let gpu_map = GpuMap::from_map(&ctx.device, &map);
    let grid = WaterGridSim::default();
    let ripples = WaterRippleBuffer::default();
    let half_span = 47.0 * WATER_GRID_SPACING_MM * 0.5; // 11750.0 mm

    // Angled view (~53° pitch, non-degenerate vs `up = NEG_Y`) onto `gx == 47` and `gz == 47`:
    // compare the border strip (`46 -> 47`) against the interior (`44 -> 45`). An inverted
    // `(0, +1, 0)` wrap normal at `47` spikes Fresnel to `1.0` (bright red reflection seam).
    for (eye, target, label) in [
        (
            Vec3::new(half_span - 500.0, plane_y - 2_000.0, -1_500.0),
            Vec3::new(half_span - 500.0, plane_y, 0.0),
            "gx47",
        ),
        (
            Vec3::new(-1_500.0, plane_y - 2_000.0, half_span - 500.0),
            Vec3::new(0.0, plane_y, half_span - 500.0),
            "gz47",
        ),
    ] {
        let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(50.0_f32.to_radians(), 100.0, 80_000.0);
        let vp = proj * view;
        ctx.update_camera(vp, inv_proj, eye);
        let mut u = default_lake_u(
            vp,
            inv_proj,
            eye,
            plane_y,
            WaterQualityMode::ClassicPs2,
            true,
        );
        // Disable specular glint so the comparison isolates pure Fresnel reflection across the seam.
        u.fog_and_spec[3] = 0.0;
        ctx.update_lake_water(u, grid.heights(), &ripples, true);
        ctx.render_scene(Some(&gpu_map), None, &[]);
        let px = readback_ldr_rgba8(&ctx);
        // `right = fwd × NEG_Y`: for `gx47` (fwd=+Z), +X is screen-right; for `gz47` (fwd=+X), +Z is screen-left.
        let (interior, border) = if label == "gx47" {
            (
                avg_region_rgb(&px, w, 125, 80, 145, 100),
                avg_region_rgb(&px, w, 175, 80, 195, 100),
            )
        } else {
            (
                avg_region_rgb(&px, w, 175, 80, 195, 100),
                avg_region_rgb(&px, w, 125, 80, 145, 100),
            )
        };
        for c in 0..3 {
            assert!(
                (border[c] - interior[c]).abs() < 6.0,
                "{label} flat border must match interior without Fresnel inversion seam (border={border:?}, interior={interior:?})"
            );
        }
    }
}
