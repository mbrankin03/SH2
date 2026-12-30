//! GPU vertex, uniform, ripple, and reflection-matrix types for Toluca Lake water (`SH2-80`, `SH2-104`).

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use sh2_core::boat::BOAT_WORLD_SCALE_MM;
use sh2_core::effects::{WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_WORLD_SCALE};

use super::{DEFAULT_WATER_HEIGHT_MM, MAX_OAR_RIPPLES};

/// GPU vertex for the 48x48 Toluca Lake `WaterGridSim` mesh (`Effect2/hh_class_water_00.c` `0x0025bd00`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct WaterVertex {
    pub position: [f32; 3],
    pub uv: [f32; 2],
    pub grid_xy: [u32; 2],
}

/// GPU uniform block for Toluca Lake water rendering.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct WaterUniforms {
    pub view_proj: [[f32; 4]; 4],
    pub inv_proj: [[f32; 4]; 4],
    pub cam_pos: [f32; 4],
    pub light_dir: [f32; 4],
    pub water_tint: [f32; 4],
    pub fog_color: [f32; 4],
    /// `[water_height_mm, 0.0, enable_water_reflections, enable_oar_ripples]`
    pub params: [f32; 4],
    /// `[fog_start_mm, fog_end_mm, reflection_strength, specular_strength]`
    pub fog_and_spec: [f32; 4],
    /// `[water_quality_mode (0/1/2), dudv_uv_add, dudv_scale (0.005), dudv_spec_scale (0.04)]`
    pub enhance_params: [f32; 4],
    /// `[spec_mult (0.07), spec_uv_mult (1.0), shoreline_depth_mm (400.0), 0.0]`
    pub caustics_and_shore: [f32; 4],
    /// `[base_uv_offset_u, base_uv_offset_v, kWorldScale (1/3000), 0.0]`
    pub base_uv_offset: [f32; 4],
}

impl Default for WaterUniforms {
    fn default() -> Self {
        Self {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            inv_proj: Mat4::IDENTITY.to_cols_array_2d(),
            cam_pos: [0.0, DEFAULT_WATER_HEIGHT_MM - BOAT_WORLD_SCALE_MM, 0.0, 1.0],
            light_dir: [0.0, -1.0, 0.0, 0.0],
            water_tint: [0.04, 0.08, 0.10, 0.88],
            fog_color: [0.12, 0.14, 0.16, 1.0],
            params: [DEFAULT_WATER_HEIGHT_MM, 0.0, 0.0, 0.0],
            fog_and_spec: [4000.0, 45000.0, 0.75, 0.35],
            enhance_params: [0.0, 0.0, 0.005, 0.04],
            caustics_and_shore: [0.07, 1.0, WATER_SHORELINE_DEPTH_EXTERIOR_MM, 0.0],
            base_uv_offset: [0.0, 0.0, WATER_WORLD_SCALE, 0.0],
        }
    }
}

/// Single GPU oar ripple entry (`OarRipple` in `water/shader.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuOarRipple {
    /// `[x_mm, y_mm, z_mm, age_secs]` (`age_secs < 0.0` = inactive).
    pub pos_age: [f32; 4],
    /// `[radius_mm, amplitude, wavelength_mm, max_age_secs]`
    pub params: [f32; 4],
}

impl Default for GpuOarRipple {
    fn default() -> Self {
        Self {
            pos_age: [0.0, 0.0, 0.0, -1.0],
            params: [0.0, 0.0, BOAT_WORLD_SCALE_MM * 2.0, 3.0],
        }
    }
}

/// Uniform buffer of 8 active oar ripples.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct WaterRippleBuffer {
    pub ripples: [GpuOarRipple; MAX_OAR_RIPPLES],
}

impl Default for WaterRippleBuffer {
    fn default() -> Self {
        Self {
            ripples: [GpuOarRipple::default(); MAX_OAR_RIPPLES],
        }
    }
}

/// Computes the planar reflection view-projection matrix mirrored across horizontal plane `y = plane_y`.
#[inline]
pub fn mirrored_reflection_view_proj(view_proj: Mat4, plane_y: f32) -> Mat4 {
    let reflect = Mat4::from_cols_array(&[
        1.0,
        0.0,
        0.0,
        0.0, //
        0.0,
        -1.0,
        0.0,
        0.0, //
        0.0,
        0.0,
        1.0,
        0.0, //
        0.0,
        2.0 * plane_y,
        0.0,
        1.0,
    ]);
    view_proj * reflect
}
