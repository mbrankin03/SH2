//! Golden-vector math and `1280x720` headless GPU parity tests for Toluca Lake water (`SH2-463`).
//!
//! Verifies:
//! 1. **H2 — PS2 Y-down upward normal `(0, -1, 0)`** (`SLUS_202.28` `Effect2/hh_class_water_00.c`
//!    `Object_Draw` `0x0025bd00` lines 375-385 & `Specular_Calculator` `0x0025bb80`).
//! 2. **H3 — Clip-space NDC planar reflection UVs** independent of the `512x512` reflection target.
//! 3. **M7 — Single-fogged refraction** (fogging only surface tint + caustics before blending with
//!    already-fogged `refraction_tex`, matching `forest_pond.wgsl`).

mod cd01_smoke;

use cd01_smoke::render_retail_stage38_proof;
use std::path::PathBuf;

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile, MapMaterial};
use sh2_core::boat::WaterGridSim;
use sh2_core::config::WaterQualityMode;
use sh2_core::effects::{
    water_base_uv_offset, water_dudv_uv_addition, water_room_profile, ROOM_TOWN_LAKE,
    WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_WORLD_SCALE,
};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::water::{
    GpuOarRipple, WaterRippleBuffer, WaterUniforms, DEFAULT_WATER_HEIGHT_MM,
};
use sh2_renderer::{GpuMap, RenderContext, RendererConfig};

use super::harness::{readback_ldr_rgba8, save_png_rgba};

/// Mirrors `water/shader.wgsl` `vs_main` forward-difference Y-down normal (`hh_class_water_00.c`
/// `Object_Draw` `0x0025bd00`, `500.0` mm spacing, updated in `SH2-483`).
fn forward_diff_normal_y_down(h00: f32, h10: f32, h01: f32) -> Vec3 {
    let e1 = Vec3::new(500.0, h10 - h00, 0.0).normalize();
    let e2 = Vec3::new(0.0, h01 - h00, 500.0).normalize();
    e1.cross(e2).normalize()
}

/// Mirrors `SLUS_202.28` `Effect2/hh_class_water_00.c` `Specular_Calculator` (`0x0025bb80`).
fn ps2_specular(view_dir: Vec3, light_dir: Vec3, normal: Vec3) -> f32 {
    let n_dot_l = light_dir.dot(normal).abs();
    let reflected = (normal * (2.0 * n_dot_l) - light_dir).normalize();
    let cos_v = reflected.dot(view_dir).abs();
    if cos_v < 0.939_692 {
        0.0
    } else {
        1.0 - (1.0 - cos_v) / 0.060_307_98
    }
}

#[test]
fn sh2_463_water_normal_matches_ps2_y_down_outer_product() {
    // Flat grid yields upward PS2 Y-down normal (0, -1, 0).
    let flat = forward_diff_normal_y_down(0.0, 0.0, 0.0);
    assert!((flat - Vec3::new(0.0, -1.0, 0.0)).length() < 1e-6);

    // Sloped grid matches `sceVu0OuterProduct(e1, e2)` with 500 mm cell spacing.
    let (h00, h10, h01) = (-12.0_f32, 38.0_f32, -30.0_f32);
    let e1 = Vec3::new(500.0, h10 - h00, 0.0);
    let e2 = Vec3::new(0.0, h01 - h00, 500.0);
    let outer = e1.cross(e2).normalize();
    let shader_n = forward_diff_normal_y_down(h00, h10, h01);
    assert!(
        (shader_n - outer).length() < 1e-6,
        "shader_n={shader_n:?} must match sceVu0OuterProduct={outer:?}"
    );
    assert!(
        shader_n.y < 0.0,
        "upward normal in PS2 Y-down must have negative Y"
    );
}

#[test]
fn sh2_463_ps2_specular_and_fresnel_above_water() {
    let normal = Vec3::new(0.0, -1.0, 0.0);
    let water_y = DEFAULT_WATER_HEIGHT_MM;
    let cam_above = Vec3::new(0.0, water_y - 1200.0, -4000.0);
    let surface_pt = Vec3::new(0.0, water_y, 0.0);
    let view_dir = (cam_above - surface_pt).normalize();
    assert!(
        view_dir.dot(normal) > 0.0,
        "above-water camera must have dot(view_dir, normal) > 0"
    );

    // Grazing reflected light aligns with `view_dir` -> peak specular = 1.0.
    let ideal_light = Vec3::new(0.0, view_dir.y, -view_dir.z).normalize();
    let peak = ps2_specular(view_dir, ideal_light, normal);
    assert!((peak - 1.0).abs() < 1e-4, "expected peak 1.0, got {peak}");

    // Steep perpendicular view/light misses 20° cutoff (`cos(20°) = 0.939692`).
    let miss = ps2_specular(
        Vec3::new(0.0, -1.0, 0.0),
        Vec3::new(0.8, -0.6, 0.0).normalize(),
        normal,
    );
    assert_eq!(miss, 0.0);

    // Fresnel gradient: steep downward view gives much lower Fresnel than grazing view.
    let steep_view = Vec3::new(0.0, -0.95, -0.31).normalize();
    let grazing_view = Vec3::new(0.0, -0.15, -0.99).normalize();
    let fresnel_steep = (1.0 - steep_view.dot(normal).clamp(0.0, 1.0)).powi(3);
    let fresnel_grazing = (1.0 - grazing_view.dot(normal).clamp(0.0, 1.0)).powi(3);
    assert!(fresnel_steep < 0.01, "steep Fresnel={fresnel_steep}");
    assert!(
        fresnel_grazing > 0.6 && fresnel_grazing < 1.0,
        "grazing Fresnel={fresnel_grazing}"
    );
    assert!(fresnel_steep < fresnel_grazing);
}

fn push_box_batch(map: &mut MapFile, mat_index: usize, min: Vec3, max: Vec3) {
    let corners = [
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
        bounds_min: [min.x, min.y, min.z],
        bounds_max: [max.x, max.y, max.z],
        positions: corners.to_vec(),
        uvs: vec![[0.0, 0.0]; 8],
        colors: vec![[255, 255, 255, 255]; 8],
        normals: vec![[0.0, -1.0, 0.0]; 8],
        indices,
    });
}

fn make_lake_parity_scene_map(water_y: f32) -> MapFile {
    let mut map = MapFile {
        name: "sh2_463_lake_parity".to_string(),
        ..Default::default()
    };
    // `MapMaterial::color` is packed `0xAARRGGBB` in `GpuMap::from_map`.
    map.materials.push(MapMaterial {
        mode: 1,
        texture_id: 0,
        color: 0xff80_9040, // olive-green lakebed (`R=128, G=144, B=64`)
        overlay: 0xff00_0000,
        specularity: 0.0,
    });
    map.materials.push(MapMaterial {
        mode: 1,
        texture_id: 0,
        color: 0xffff_2020, // red beacon
        overlay: 0xff00_0000,
        specularity: 0.0,
    });
    map.materials.push(MapMaterial {
        mode: 1,
        texture_id: 0,
        color: 0xffff_d018, // yellow/amber beacon
        overlay: 0xff00_0000,
        specularity: 0.0,
    });

    // Sloped submerged lakebed from shallow near shore (`water_y - 200`) to deep bed.
    map.batches.push(MapBatch {
        group: BatchGroup::Opaque,
        material_index: 0,
        geo_id: 0,
        bounds_min: [-11_000.0, water_y - 200.0, -9_000.0],
        bounds_max: [11_000.0, water_y + 1_800.0, 11_000.0],
        positions: vec![
            [-11_000.0, water_y - 200.0, -9_000.0],
            [11_000.0, water_y - 200.0, -9_000.0],
            [11_000.0, water_y + 1_800.0, 11_000.0],
            [-11_000.0, water_y + 1_800.0, 11_000.0],
        ],
        uvs: vec![[0.0, 0.0], [4.0, 0.0], [4.0, 4.0], [0.0, 4.0]],
        colors: vec![[255, 255, 255, 255]; 4],
        normals: vec![[0.0, -1.0, 0.0]; 4],
        indices: vec![0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2],
    });

    // Left bright red beacon pillar (reflects onto x < 512) and right yellow/amber pillar (x > 640).
    push_box_batch(
        &mut map,
        1,
        Vec3::new(-4_200.0, water_y - 5_500.0, 2_000.0),
        Vec3::new(-2_200.0, water_y + 300.0, 3_600.0),
    );
    push_box_batch(
        &mut map,
        2,
        Vec3::new(2_200.0, water_y - 5_500.0, 2_000.0),
        Vec3::new(4_200.0, water_y + 300.0, 3_600.0),
    );

    map
}

fn stitch_side_by_side(panels: &[(&[u8], u32, u32)]) -> Vec<u8> {
    let w = panels[0].1;
    let h = panels[0].2;
    let total_w = w * panels.len() as u32;
    let mut out = vec![0u8; (total_w * h * 4) as usize];
    for (p_idx, (rgba, _, _)) in panels.iter().enumerate() {
        let x_off = p_idx as u32 * w;
        for y in 0..h {
            let src = (y * w * 4) as usize;
            let dst = ((y * total_w + x_off) * 4) as usize;
            out[dst..dst + (w * 4) as usize].copy_from_slice(&rgba[src..src + (w * 4) as usize]);
        }
    }
    out
}

fn avg_region_rgb(rgba: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> [f32; 3] {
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

struct LakeTestFog {
    color: [f32; 4],
    near: f32,
    far: f32,
}

fn build_uniforms(
    vp: Mat4,
    inv_proj: Mat4,
    eye: Vec3,
    mode: WaterQualityMode,
    reflect: bool,
    ripples: bool,
    fog: LakeTestFog,
) -> WaterUniforms {
    let timer_ms = 1_500_i64;
    let profile = water_room_profile(ROOM_TOWN_LAKE, 0).unwrap();
    let uv_off = water_base_uv_offset(ROOM_TOWN_LAKE, 0, timer_ms, [0.0, 0.0]);
    WaterUniforms {
        view_proj: vp.to_cols_array_2d(),
        inv_proj: inv_proj.to_cols_array_2d(),
        cam_pos: [eye.x, eye.y, eye.z, 1.0],
        light_dir: [0.15, -0.92, 0.36, 0.0],
        water_tint: [0.04, 0.09, 0.12, 0.72],
        fog_color: fog.color,
        params: [
            DEFAULT_WATER_HEIGHT_MM,
            0.0,
            if reflect { 1.0 } else { 0.0 },
            if ripples { 1.0 } else { 0.0 },
        ],
        fog_and_spec: [fog.near, fog.far, 0.78, 0.45],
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

#[test]
fn sh2_463_lake_water_1280x720_reflection_refraction_and_fog() {
    let (w, h) = (1280u32, 720u32);
    let Some(ctx) = RenderContext::new_headless(RendererConfig {
        width: w,
        height: h,
        enable_hdr: true,
        enable_fog: true,
        enable_post: true,
    }) else {
        eprintln!("Skipping SH2-463 headless test: no wgpu adapter available");
        return;
    };

    let water_y = DEFAULT_WATER_HEIGHT_MM;
    let scene_map = make_lake_parity_scene_map(water_y);
    let scene_gpu = GpuMap::from_map(&ctx.device, &scene_map);

    let eye = Vec3::new(0.0, water_y - 1_750.0, -7_200.0);
    let target = Vec3::new(0.0, water_y + 150.0, 2_000.0);
    let view = Mat4::look_at_rh(eye, target, Vec3::NEG_Y);
    let (proj, inv_proj) = ctx.perspective_projection(48.0_f32.to_radians(), 100.0, 200_000.0);
    let vp = proj * view;
    ctx.update_camera(vp, inv_proj, eye);

    let fog_color = [0.22_f32, 0.26, 0.30, 0.85];
    let (fog_near, fog_far) = (10_000.0_f32, 48_000.0_f32);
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
    ctx.update_fog(&FogUniforms {
        fog_color,
        fog_near,
        fog_far,
        density: 1.0,
        ..FogUniforms::default()
    });
    ctx.lake_water_enabled
        .store(true, std::sync::atomic::Ordering::Relaxed);

    let mut grid = WaterGridSim::default();
    grid.add_impulse(24, 24, 22.0);
    grid.step();
    ctx.water_pipeline.update_grid(&ctx.queue, grid.heights());
    let mut ripples = WaterRippleBuffer::default();
    ripples.ripples[0] = GpuOarRipple {
        pos_age: [0.0, water_y, -1_500.0, 0.35],
        params: [1_000.0, 0.35, 650.0, 3.0],
    };

    let render = |mode, reflect, use_ripples| {
        ctx.water_reflection_pass_enabled
            .store(reflect, std::sync::atomic::Ordering::Relaxed);
        let u = build_uniforms(
            vp,
            inv_proj,
            eye,
            mode,
            reflect,
            use_ripples,
            LakeTestFog {
                color: fog_color,
                near: fog_near,
                far: fog_far,
            },
        );
        ctx.water_pipeline.update(&ctx.queue, &u, &ripples);
        ctx.render_scene(Some(&scene_gpu), None, &[]);
        readback_ldr_rgba8(&ctx)
    };

    let classic = render(WaterQualityMode::ClassicPs2, false, false);
    let enhanced = render(WaterQualityMode::EnhancedEdition, false, false);
    let native_no_refl = render(WaterQualityMode::NativeEnhanced, false, true);
    let native_refl = render(WaterQualityMode::NativeEnhanced, true, true);

    if let Ok(dir) = std::env::var("SH2_PREVIEW_OUT") {
        let out_dir = PathBuf::from(dir);
        save_png_rgba(
            &out_dir.join("sh2_463_lake_classic_ps2.png"),
            w,
            h,
            &classic,
        );
        save_png_rgba(
            &out_dir.join("sh2_463_lake_enhanced_edition.png"),
            w,
            h,
            &enhanced,
        );
        save_png_rgba(
            &out_dir.join("sh2_463_lake_native_enhanced.png"),
            w,
            h,
            &native_refl,
        );
        let strip =
            stitch_side_by_side(&[(&classic, w, h), (&enhanced, w, h), (&native_refl, w, h)]);
        save_png_rgba(
            &out_dir.join("sh2_463_toluca_lake_side_by_side.png"),
            w * 3,
            h,
            &strip,
        );
    }

    // H3 verification: planar reflection changes pixels in BOTH the left half (x < 512)
    // and right half (x > 640, beyond the broken 512px divisor clamp!).
    let left_no = avg_region_rgb(&native_no_refl, w, 150, 360, 480, 620);
    let left_on = avg_region_rgb(&native_refl, w, 150, 360, 480, 620);
    let right_no = avg_region_rgb(&native_no_refl, w, 800, 360, 1130, 620);
    let right_on = avg_region_rgb(&native_refl, w, 800, 360, 1130, 620);
    eprintln!(
        "SH2-463 refl probe: left off={left_no:?} on={left_on:?} | right off={right_no:?} on={right_on:?}"
    );
    assert!(
        left_on[0] - left_no[0] > 10.0 && left_on[0] > left_on[1] + 5.0,
        "Left half must reflect red beacon (off={left_no:?}, on={left_on:?})"
    );
    assert!(
        right_on[0] - right_no[0] > 10.0
            && right_on[1] - right_no[1] > 10.0
            && right_on[1] > left_on[1] + 10.0,
        "Right half (>512px) must reflect yellow/amber beacon distinctly from left red beacon (left_on={left_on:?}, right_off={right_no:?}, right_on={right_on:?})"
    );

    // M7 verification: single-fogged `EnhancedEdition` matches hardware alpha-blended `ClassicPs2`
    // over the submerged bed within <= 5.0 RGB units (zero double-fog collapse toward fog grey).
    assert_ne!(classic, enhanced);
    assert_ne!(native_no_refl, native_refl);
    let bed_classic = avg_region_rgb(&classic, w, 520, 440, 760, 680);
    let bed_enhanced = avg_region_rgb(&enhanced, w, 520, 440, 760, 680);
    let max_ch_delta = (0..3)
        .map(|c| (bed_enhanced[c] - bed_classic[c]).abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_ch_delta <= 5.0,
        "M7 single-fogged EnhancedEdition must match ClassicPs2 submerged bed within 5 RGB (classic={bed_classic:?}, enhanced={bed_enhanced:?})"
    );

    // Verify Fresnel gradient: far grazing water reflects more strongly than near steep water.
    let near_no = avg_region_rgb(&native_no_refl, w, 240, 600, 440, 700);
    let near_on = avg_region_rgb(&native_refl, w, 240, 600, 440, 700);
    let far_no = avg_region_rgb(&native_no_refl, w, 240, 360, 440, 460);
    let far_on = avg_region_rgb(&native_refl, w, 240, 360, 440, 460);
    let near_delta = (near_on[0] - near_no[0]).abs();
    let far_delta = (far_on[0] - far_no[0]).abs();
    eprintln!("SH2-463 fresnel probe: near_delta={near_delta:.2} far_delta={far_delta:.2}");
    assert!(
        far_delta > near_delta,
        "Grazing far water (delta={far_delta:.2}) must show stronger Fresnel reflection than steep near water (delta={near_delta:.2})"
    );

    // Optional retail Stage 38 `cd01.map` pier/fog no-regression smoke check exercising
    // `toluca_water_pipeline` (`forest_pond.wgsl`) + `scene/water_pass.rs` (`clip_plane`).
    // Skips cleanly when the retail rip is absent in GitHub CI.
    render_retail_stage38_proof(&ctx, w, h);
}
