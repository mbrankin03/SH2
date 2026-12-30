//! Shared geometry, uniform, lighting, and image helpers for `sh2_463` & `sh2_483` water tests.

use glam::{Mat4, Vec3};
use sh2_assets::formats::map::{BatchGroup, MapBatch, MapFile, MapMaterial};
use sh2_core::config::WaterQualityMode;
use sh2_core::effects::{
    water_base_uv_offset, water_dudv_uv_addition, water_room_profile,
    FOREST_WATER_DEFAULT_SPOTLIGHT_RGB, LAKE_WATER_AMBIENT_RGBA, LAKE_WATER_GRID_SPACING_MM,
    LAKE_WATER_LIGHT_ALPHA, LAKE_WATER_LIGHT_BASE_RGB, LAKE_WATER_LIGHT_DIR, ROOM_TOWN_LAKE,
    WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_WORLD_SCALE,
};
use sh2_renderer::water::{ForestWaterUniforms, WaterUniforms};
use sh2_renderer::RenderContext;

/// Appends a solid `MapMaterial` (`color_argb` packed `0xAARRGGBB`) and returns its index.
pub fn push_mat(map: &mut MapFile, color_argb: u32) -> usize {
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

/// Appends a double-sided opaque quad batch to `map`.
pub fn push_quad(map: &mut MapFile, mat_index: usize, pts: [[f32; 3]; 4]) {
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

/// Appends an axis-aligned double-sided opaque box batch covering `[min, max]`.
pub fn push_box_batch(map: &mut MapFile, mat_index: usize, min: Vec3, max: Vec3) {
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
        bounds_min: min.to_array(),
        bounds_max: max.to_array(),
        positions: corners.to_vec(),
        uvs: vec![[0.0, 0.0]; 8],
        colors: vec![[255, 255, 255, 255]; 8],
        normals: vec![[0.0, -1.0, 0.0]; 8],
        indices,
    });
}

/// Computes mean `[R, G, B]` (0..255) over `[x0..x1, y0..y1]` in an RGBA8 buffer of width `w`.
#[must_use]
pub fn avg_region_rgb(rgba: &[u8], w: u32, x0: u32, y0: u32, x1: u32, y1: u32) -> [f32; 3] {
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

/// Stitches equal-sized RGBA8 panels horizontally side by side.
#[must_use]
pub fn stitch_side_by_side(panels: &[(&[u8], u32, u32)]) -> Vec<u8> {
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

/// Installs deterministic bright ambient + directional lighting for synthetic water parity tests.
pub fn setup_bright_ambient(ctx: &RenderContext) {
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

/// Builds `WaterUniforms` for the 48×48 Toluca Lake pipeline (`ROOM_TOWN_LAKE` profile).
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn build_lake_water_uniforms(
    vp: Mat4,
    inv_proj: Mat4,
    eye: Vec3,
    plane_y: f32,
    mode: WaterQualityMode,
    reflect: bool,
    ripples: bool,
    fog_color: [f32; 4],
    fog_near: f32,
    fog_far: f32,
    reflection_strength: f32,
) -> WaterUniforms {
    let timer_ms = 1_500_i64;
    let profile = water_room_profile(ROOM_TOWN_LAKE, 0).expect("ROOM_TOWN_LAKE profile");
    let uv_off = water_base_uv_offset(ROOM_TOWN_LAKE, 0, timer_ms, [0.0, 0.0]);
    WaterUniforms {
        view_proj: vp.to_cols_array_2d(),
        inv_proj: inv_proj.to_cols_array_2d(),
        cam_pos: [eye.x, eye.y, eye.z, 1.0],
        light_dir: [0.15, -0.92, 0.36, 0.0],
        water_tint: [0.04, 0.09, 0.12, 0.72],
        fog_color,
        params: [
            plane_y,
            0.0,
            if reflect { 1.0 } else { 0.0 },
            if ripples { 1.0 } else { 0.0 },
        ],
        fog_and_spec: [fog_near, fog_far, reflection_strength, 0.45],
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

/// Builds `ForestWaterUniforms` for Stage 38 `cd01.map` (`HH_Class_Water_80` `0x00296b90`).
#[must_use]
pub fn build_toluca_water_uniforms(
    origin: [f32; 3],
    mode: WaterQualityMode,
    reflect: bool,
    fog_color: [f32; 4],
    fog_near: f32,
    fog_far: f32,
) -> ForestWaterUniforms {
    let timer_ms = 1_500_i64;
    let profile = water_room_profile(ROOM_TOWN_LAKE, 0).expect("ROOM_TOWN_LAKE profile");
    let base_uv_off = water_base_uv_offset(ROOM_TOWN_LAKE, 0, timer_ms, [origin[0], origin[2]]);
    ForestWaterUniforms {
        origin_spacing: [origin[0], origin[1], origin[2], LAKE_WATER_GRID_SPACING_MM],
        light_dir: [
            LAKE_WATER_LIGHT_DIR[0],
            LAKE_WATER_LIGHT_DIR[1],
            LAKE_WATER_LIGHT_DIR[2],
            0.0,
        ],
        light_rgba: [
            FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[0] * LAKE_WATER_LIGHT_BASE_RGB[0],
            FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[1] * LAKE_WATER_LIGHT_BASE_RGB[1],
            FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[2] * LAKE_WATER_LIGHT_BASE_RGB[2],
            LAKE_WATER_LIGHT_ALPHA,
        ],
        ambient_rgba: LAKE_WATER_AMBIENT_RGBA,
        fog_color,
        params: [fog_near, fog_far, if reflect { 1.0 } else { 0.0 }, 0.75],
        enhance_params: [
            mode.shader_mode(),
            water_dudv_uv_addition(timer_ms),
            profile.dudv_scale,
            profile.dudv_spec_scale,
        ],
        caustics_and_shore: [
            profile.spec_mult,
            profile.spec_uv_mult,
            profile.shoreline_depth_mm,
            0.0,
        ],
        base_uv_offset: [base_uv_off[0], base_uv_off[1], WATER_WORLD_SCALE, 0.0],
        ..ForestWaterUniforms::default()
    }
}
