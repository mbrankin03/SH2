//! Layer 3 & Layer 4 parity tests for `SH2-483`:
//! 1. Dynamic `water_plane_height_mm` synchronization via both direct `water_pipeline.update(...)`
//!    and `RenderContext::update_lake_water(...)` at non-default heights (`±1500 mm`).
//! 2. Reflection `clip_plane` shoreline bias comparison on synthetic shoreline/submerged-bed and
//!    retail `cd01.map` pier at grazing angles (`ClassicPs2` + `NativeEnhanced`).
//! 3. `hh_class_water_00.c` `Object_Draw` (`0x0025bd00`) forward-difference ripple normal golden
//!    vectors (flat grid, wave crest, `gx == 47` / `gz == 47` boundaries) vs central difference.

mod proof_capture;

use std::path::Path;

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile, MapMaterial};
use sh2_core::boat::WaterGridSim;
use sh2_core::config::WaterQualityMode;
use sh2_core::effects::{
    water_base_uv_offset, water_dudv_uv_addition, water_room_profile, ROOM_TOWN_LAKE,
    WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_WORLD_SCALE,
};
use sh2_renderer::water::{
    WaterRippleBuffer, WaterUniforms, DEFAULT_WATER_HEIGHT_MM, WATER_GRID_SPACING_MM,
};
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba};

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

/// Exact `SLUS_202.28` `Effect2/hh_class_water_00.c` `Object_Draw` (`0x0025bd00` lines 370-391)
/// with `(uVar6 + 1) % 48` X wrap.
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
    let e1 = (p10 - p00).normalize();
    let e2 = (p01 - p00).normalize();
    e1.cross(e2).normalize()
}

/// Boundary-safe forward difference matching `Object_Draw` (`0x0025bd00`) on `gx < 47 && gz < 47`
/// and `forest_pond.wgsl` (`0x00297230` lines 99-108) backward difference at `47u`.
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
    // 1. Flat grid: all three give upward (0, -1, 0) in interior, while exact wrap flips at gx=47.
    assert!((central_diff_normal(&heights, 24, 24) - Vec3::NEG_Y).length() < 1e-6);
    assert!((ps2_wrap_forward_normal(&heights, 24, 24) - Vec3::NEG_Y).length() < 1e-6);
    assert!((safe_forward_normal(&heights, 24, 24) - Vec3::NEG_Y).length() < 1e-6);
    assert!(
        (ps2_wrap_forward_normal(&heights, 47, 10) - Vec3::Y).length() < 1e-6,
        "PS2 (uVar6+1)%48 wrap flips flat border normal downward (0, +1, 0)"
    );
    assert!(
        (safe_forward_normal(&heights, 47, 10) - Vec3::NEG_Y).length() < 1e-6,
        "Boundary-safe backward difference keeps upward (0, -1, 0) Fresnel normal at gx=47"
    );

    // 2. Wave crest at (24, 24): central difference cancels symmetrically to flat (0, -1, 0),
    //    whereas Object_Draw forward difference tilts (-A, -500, -A).
    heights[24 + 24 * 48] = 100.0;
    let central_crest = central_diff_normal(&heights, 24, 24);
    let ps2_crest = ps2_wrap_forward_normal(&heights, 24, 24);
    let safe_crest = safe_forward_normal(&heights, 24, 24);
    assert!((central_crest - Vec3::NEG_Y).length() < 1e-6);
    let expected_crest = Vec3::new(-100.0, -500.0, -100.0).normalize();
    assert!((ps2_crest - expected_crest).length() < 1e-5);
    assert!((safe_crest - ps2_crest).length() < 1e-6);

    // 3. Boundary slope at gx=47, gz=47: h(46, 20) = 50 -> clamped central halves slope to 50/1000,
    //    safe forward preserves true 50/500 = 0.1 slope and upward normal.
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

pub(super) fn push_quad(map: &mut MapFile, mat_index: usize, pts: [[f32; 3]; 4]) {
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: mat_index,
        geo_id: 0,
        bounds_min: pts[0],
        bounds_max: pts[2],
        positions: pts.to_vec(),
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
        colors: vec![[255, 255, 255, 255]; 4],
        normals: vec![[0.0, -1.0, 0.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2],
    });
}

pub(super) fn make_box(map: &mut MapFile, mat_index: usize, min: Vec3, max: Vec3) {
    let c = [
        [min.x, min.y, min.z],
        [max.x, min.y, min.z],
        [max.x, max.y, min.z],
        [min.x, max.y, min.z],
        [min.x, min.y, max.z],
        [max.x, min.y, max.z],
        [max.x, max.y, max.z],
        [min.x, max.y, max.z],
    ];
    let tris: &[[u32; 3]] = &[
        [0, 1, 2],
        [0, 2, 3],
        [5, 4, 7],
        [5, 7, 6],
        [4, 0, 3],
        [4, 3, 7],
        [1, 5, 6],
        [1, 6, 2],
        [4, 5, 1],
        [4, 1, 0],
        [3, 2, 6],
        [3, 6, 7],
    ];
    let mut indices = Vec::with_capacity(tris.len() * 6);
    for t in tris {
        indices.extend_from_slice(&[t[0], t[1], t[2], t[0], t[2], t[1]]);
    }
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: mat_index,
        geo_id: 0,
        bounds_min: min.to_array(),
        bounds_max: max.to_array(),
        positions: c.to_vec(),
        uvs: vec![[0.0; 2]; 8],
        colors: vec![[255; 4]; 8],
        normals: vec![[0.0, -1.0, 0.0]; 8],
        indices,
    });
}

pub(super) fn push_mat(map: &mut MapFile, color_argb: u32) -> usize {
    let idx = map.materials.len();
    map.materials.push(MapMaterial {
        mode: 1,
        texture_id: 0,
        color: color_argb,
        overlay: 0xff00_0000,
        specularity: 0.0,
    });
    idx
}

/// Builds a scene whose beacon splits horizontally across `plane_y`: bright red above water
/// (`y < plane_y`) and bright blue below water (`y > plane_y + 20 mm`), so reflection clip errors
/// immediately show blue leaking into the reflection.
fn make_height_sync_map(plane_y: f32) -> MapFile {
    let mut map = MapFile {
        name: "sh2_483_height_sync".to_string(),
        ..Default::default()
    };
    let red = push_mat(&mut map, 0xffff_2020);
    let blue = push_mat(&mut map, 0xff20_40ff);
    let floor = push_mat(&mut map, 0xff30_3830);
    make_box(
        &mut map,
        red,
        Vec3::new(-1800.0, plane_y - 3200.0, 500.0),
        Vec3::new(1800.0, plane_y, 2000.0),
    );
    make_box(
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

pub(super) fn lake_uniforms(
    vp: Mat4,
    inv_proj: Mat4,
    eye: Vec3,
    plane_y: f32,
    mode: WaterQualityMode,
    refl: bool,
) -> WaterUniforms {
    let profile = water_room_profile(ROOM_TOWN_LAKE, 0).unwrap();
    let timer_ms = 1_500_i64;
    let uv_off = water_base_uv_offset(ROOM_TOWN_LAKE, 0, timer_ms, [0.0, 0.0]);
    WaterUniforms {
        view_proj: vp.to_cols_array_2d(),
        inv_proj: inv_proj.to_cols_array_2d(),
        cam_pos: [eye.x, eye.y, eye.z, 1.0],
        light_dir: [0.15, -0.92, 0.36, 0.0],
        water_tint: [0.04, 0.09, 0.12, 0.72],
        fog_color: [0.22, 0.26, 0.30, 0.0],
        params: [plane_y, 0.0, if refl { 1.0 } else { 0.0 }, 0.0],
        fog_and_spec: [10_000.0, 48_000.0, 0.85, 0.45],
        enhance_params: [
            mode.shader_mode(),
            water_dudv_uv_addition(timer_ms),
            profile.dudv_scale,
            profile.dudv_spec_scale,
        ],
        caustics_and_shore: [
            profile.spec_mult,
            profile.spec_uv_mult,
            WATER_SHORELINE_DEPTH_EXTERIOR_MM,
            0.0,
        ],
        base_uv_offset: [uv_off[0], uv_off[1], WATER_WORLD_SCALE, 0.0],
    }
}

pub(super) fn avg_rgb(rgba: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> [f32; 3] {
    let (mut r, mut g, mut b, mut n) = (0.0_f64, 0.0_f64, 0.0_f64, 0.0_f64);
    for y in y0..y1 {
        for x in x0..x1 {
            let i = ((y * w + x) * 4) as usize;
            r += f64::from(rgba[i]);
            g += f64::from(rgba[i + 1]);
            b += f64::from(rgba[i + 2]);
            n += 1.0;
        }
    }
    [(r / n) as f32, (g / n) as f32, (b / n) as f32]
}

pub(super) fn setup_bright_ambient(ctx: &RenderContext) {
    ctx.set_room_clear_color(false, None);
    ctx.update_spotlight(&sh2_renderer::light::SpotlightUniforms {
        ambient_tint: [1.0, 1.0, 1.0, 1.0],
        map_ambient_c19: [1.0, 1.0, 1.0, 1.0],
        fill_and_range: [0.0, 200_000.0, 0.0, 0.0],
        parallel_dirs: [
            [0.2, -0.9, -0.3, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ],
        parallel_colors: [[0.8, 0.8, 0.8, 1.0], [0.0; 4], [0.0; 4]],
        ..Default::default()
    });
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
        let map = make_height_sync_map(plane_y);
        let gpu_map = GpuMap::from_map(&ctx.device, &map);
        let eye = Vec3::new(0.0, plane_y - 1_500.0, -5_500.0);
        let target = Vec3::new(0.0, plane_y + 100.0, 1_200.0);
        let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
        let (proj, inv_proj) = ctx.perspective_projection(48.0_f32.to_radians(), 100.0, 200_000.0);
        let vp = proj * view;
        ctx.update_camera(vp, inv_proj, eye);

        // Path A: direct `water_pipeline.update(...)` with `lake_water_enabled = true`.
        ctx.disable_forest_water();
        ctx.disable_toluca_water();
        ctx.set_lake_water_enabled(true);
        ctx.water_reflection_pass_enabled
            .store(true, std::sync::atomic::Ordering::Relaxed);
        ctx.water_pipeline.update_grid(&ctx.queue, heights);
        let u = lake_uniforms(
            vp,
            inv_proj,
            eye,
            plane_y,
            WaterQualityMode::NativeEnhanced,
            true,
        );
        ctx.water_pipeline.update(&ctx.queue, &u, &ripples);
        assert_eq!(ctx.water_pipeline.plane_height_mm(), plane_y);
        ctx.render_scene(Some(&gpu_map), None, &[]);
        let direct_px = readback_ldr_rgba8(&ctx);
        let direct_refl = avg_rgb(&direct_px, w, 240, 195, 400, 310);

        // Path B: `RenderContext::update_lake_water(...)`.
        ctx.update_lake_water(u, heights, &ripples, true);
        assert_eq!(ctx.water_pipeline.plane_height_mm(), plane_y);
        ctx.render_scene(Some(&gpu_map), None, &[]);
        let ctx_px = readback_ldr_rgba8(&ctx);
        let ctx_refl = avg_rgb(&ctx_px, w, 240, 195, 400, 310);

        // Path C: reference with reflections OFF to verify red reflects & blue does NOT leak.
        ctx.update_lake_water(u, heights, &ripples, false);
        ctx.render_scene(Some(&gpu_map), None, &[]);
        let no_refl_px = readback_ldr_rgba8(&ctx);
        let no_refl = avg_rgb(&no_refl_px, w, 240, 195, 400, 310);

        let d_red = direct_refl[0] - no_refl[0];
        let d_blue = direct_refl[2] - no_refl[2];
        let c_red = ctx_refl[0] - no_refl[0];
        let c_blue = ctx_refl[2] - no_refl[2];
        assert!(
            d_red > 15.0 && d_red > d_blue + 15.0 && d_blue.abs() < 10.0,
            "Direct update at height={plane_y} must reflect red without blue leak (d_red={d_red:.2}, d_blue={d_blue:.2})"
        );
        assert!(
            c_red > 15.0 && c_red > c_blue + 15.0 && c_blue.abs() < 10.0,
            "update_lake_water at height={plane_y} must reflect red without blue leak (c_red={c_red:.2}, c_blue={c_blue:.2})"
        );
        for c in 0..3 {
            assert!(
                (direct_refl[c] - ctx_refl[c]).abs() < 2.0,
                "Direct and context paths must match at height={plane_y}: direct={direct_refl:?}, ctx={ctx_refl:?}"
            );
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
