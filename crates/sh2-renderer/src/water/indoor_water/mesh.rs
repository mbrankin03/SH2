//! Vertex/uniform data types and deterministic `_Area_Info_List` mesh builder for
//! [`super::IndoorWaterPipeline`] (`HH_Class_Water_10..15`, `SH2-104`).

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use sh2_core::config::WaterQualityMode;
use sh2_core::effects::{
    hotel_water_override, water_dudv_uv_addition, water_room_profile, IndoorWaterRoomSpec,
    WATER_SHORELINE_DEPTH_INDOOR_MM,
};

/// Default PS2 `DrawEnvData` flashlight cone range in mm (`sh2-core::lighting::draw_env`).
const DEFAULT_SPOTLIGHT_RANGE_MM: f32 = 6_000.0;

/// GPU vertex for indoor / Hotel Basement water surfaces (`HH_Class_Water_10..15`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct IndoorWaterVertex {
    /// World-space position in PS2 mm.
    pub position: [f32; 3],
    /// Base `water02.tbn2` texture UV coordinates.
    pub uv: [f32; 2],
    /// Per-vertex wave ripple vertical displacement in PS2 mm.
    pub wave_height_mm: f32,
}

/// GPU uniform block for [`super::IndoorWaterPipeline`].
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct IndoorWaterUniforms {
    /// Active camera view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// Active camera inverse projection matrix for depth-buffer shoreline linearization.
    pub inv_proj: [[f32; 4]; 4],
    /// `[cam_x, cam_y, cam_z, flashlight_enabled (0/1)]`.
    pub cam_pos_and_flash: [f32; 4],
    /// `[spot_x, spot_y, spot_z, outer_cone_cos]` (`HH_ClassWrapper_SpotLight_ColorRatio_Calculator` `param_1`).
    pub spot_pos_and_cos: [f32; 4],
    /// `[spot_dir_x, spot_dir_y, spot_dir_z, spot_range_mm]` (`HH_ClassWrapper_SpotLight_ColorRatio_Calculator` `param_2`).
    pub spot_dir_and_range: [f32; 4],
    /// `[spot_r * Light_Base, spot_g * Light_Base, spot_b * Light_Base, light_alpha]`.
    pub light_rgba: [f32; 4],
    /// `[amb_r * Amb_Base, amb_g * Amb_Base, amb_b * Amb_Base, amb_alpha]`.
    pub ambient_rgba: [f32; 4],
    /// Flashlight-off `Ambient_Color2` (PS2 `[19,19,19,255]` or `HotelWater.cpp` override).
    pub ambient_off_rgba: [f32; 4],
    /// Ripple `SpecularRgba` (PS2 `[255,255,255,64]` or `HotelWater.cpp` override).
    pub specular_rgba: [f32; 4],
    /// `[fog_r, fog_g, fog_b, fog_strength]`.
    pub fog_color: [f32; 4],
    /// `[fog_near_mm, fog_far_mm, uv_scroll_u, uv_scroll_v]`.
    pub fog_and_uv: [f32; 4],
    /// `[water_quality_mode (0/1/2), dudv_uv_add, dudv_scale, dudv_spec_scale]`.
    pub enhance_params: [f32; 4],
    /// `[spec_mult, spec_uv_mult, shoreline_depth_mm, cos_beta_min]`.
    pub caustics_and_shore: [f32; 4],
    /// `[dx_mm, dy_mm, dz_mm, unconditional_specular (0/1)]` dynamic surface translation in PS2 mm
    /// (e.g. `HH_Class_Water_30` `ap88` stairwell drain descent `0.0..=1700.0` mm, `sh2pc.exe`
    /// `0x004e318b`, `SH2-386`) and unconditional `SpecularRGBA_Calculator` flag (`0x00266ef0`,
    /// `SH2-413`).
    pub surface_offset_mm: [f32; 4],
}

impl Default for IndoorWaterUniforms {
    fn default() -> Self {
        Self {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            inv_proj: Mat4::IDENTITY.to_cols_array_2d(),
            cam_pos_and_flash: [0.0, -1_500.0, 0.0, 0.0],
            spot_pos_and_cos: [0.0, -1_200.0, 0.0, std::f32::consts::FRAC_PI_4.cos()],
            spot_dir_and_range: [0.0, 0.4, 0.9165, DEFAULT_SPOTLIGHT_RANGE_MM],
            light_rgba: [16.0, 16.0, 16.0, 128.0],
            ambient_rgba: [64.0, 64.0, 64.0, 32.0],
            ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
            specular_rgba: [255.0, 255.0, 255.0, 64.0],
            fog_color: [0.04, 0.04, 0.05, 0.0],
            fog_and_uv: [2_000.0, 14_000.0, 0.0, 0.0],
            enhance_params: [0.0, 0.0, 0.01, 0.009],
            caustics_and_shore: [0.05, 0.45, WATER_SHORELINE_DEPTH_INDOOR_MM, 0.0],
            surface_offset_mm: [0.0; 4],
        }
    }
}

impl IndoorWaterUniforms {
    /// Builds [`IndoorWaterUniforms`] for a PS2 [`IndoorWaterRoomSpec`] under `quality_mode`,
    /// multiplying room `DrawEnvData` `spotlight_rgb` by `spec.light_base_rgb` (`0x002601f0:195`)
    /// and `ambient_rgb` by `spec.amb_base_rgb` (`0x002601f0:196`), and applying `HotelWater.cpp`
    /// overrides + `WaterEnhancement.cpp` profiles when `quality_mode != WaterQualityMode::ClassicPs2`.
    #[must_use]
    pub fn for_room(
        spec: &IndoorWaterRoomSpec,
        quality_mode: WaterQualityMode,
        in_game_timer_ms: i64,
        flashlight_on: bool,
        spotlight_rgb: [f32; 3],
        ambient_rgb: [f32; 3],
    ) -> Self {
        let mut ambient_off = spec.ambient_off_rgba;
        let mut specular = spec.specular_rgba;

        if quality_mode.uses_hotel_water_fixes() {
            if let Some(ov) =
                hotel_water_override(spec.room_id, quality_mode.uses_dudv_refraction())
            {
                if let Some(rgb) = ov.ambient_off_rgb {
                    ambient_off[0] = rgb[0];
                    ambient_off[1] = rgb[1];
                    ambient_off[2] = rgb[2];
                }
                if let Some(a) = ov.ambient_off_alpha {
                    ambient_off[3] = a;
                }
                if let Some(srgb) = ov.specular_rgb {
                    specular[0] = srgb[0];
                    specular[1] = srgb[1];
                    specular[2] = srgb[2];
                }
            }
        }

        let profile = water_room_profile(spec.room_id, 0);
        let (dudv_scale, dudv_spec_scale, spec_mult, spec_uv_mult, shore_mm) = match profile {
            Some(p) => (
                p.dudv_scale,
                p.dudv_spec_scale,
                p.spec_mult,
                p.spec_uv_mult,
                p.shoreline_depth_mm,
            ),
            None => (0.01, 0.04, 0.05, 0.45, WATER_SHORELINE_DEPTH_INDOOR_MM),
        };

        // PS2 circular UV scroll (`hh_class_water_10.c:377-380`, `hh_class_water_11.c:446-448`):
        // `u = (uv_center + base_move * cos(angle)) / 512.0`,
        // `v = (uv_center + base_move * sin(angle)) / 512.0`.
        let t_secs = (in_game_timer_ms as f32) * 0.001;
        let angle = spec.uv_degree.to_radians() * t_secs;
        let uv_scroll_u = (spec.uv_center + spec.uv_base_move * angle.cos()) / 512.0;
        let uv_scroll_v = (spec.uv_center + spec.uv_base_move * angle.sin()) / 512.0;

        Self {
            cam_pos_and_flash: [0.0, -1_500.0, 0.0, if flashlight_on { 1.0 } else { 0.0 }],
            light_rgba: [
                spotlight_rgb[0] * spec.light_base_rgb[0],
                spotlight_rgb[1] * spec.light_base_rgb[1],
                spotlight_rgb[2] * spec.light_base_rgb[2],
                spec.light_alpha,
            ],
            ambient_rgba: [
                ambient_rgb[0] * spec.amb_base_rgb[0],
                ambient_rgb[1] * spec.amb_base_rgb[1],
                ambient_rgb[2] * spec.amb_base_rgb[2],
                spec.amb_alpha,
            ],
            ambient_off_rgba: ambient_off,
            specular_rgba: specular,
            fog_and_uv: [2_000.0, 14_000.0, uv_scroll_u, uv_scroll_v],
            enhance_params: [
                quality_mode.shader_mode(),
                water_dudv_uv_addition(in_game_timer_ms),
                dudv_scale,
                dudv_spec_scale,
            ],
            caustics_and_shore: [spec_mult, spec_uv_mult, shore_mm, spec.cos_beta_min],
            surface_offset_mm: [
                0.0,
                0.0,
                0.0,
                if spec.unconditional_specular {
                    1.0
                } else {
                    0.0
                },
            ],
            ..Self::default()
        }
    }
}

/// Builds deterministic triangle mesh vertices and indices for all `_Area_Info_List` rectangles
/// in `spec` (`SLUS_202.28` `hh_class_water_10..15.c` `Object_Draw`).
pub fn build_indoor_water_mesh(
    spec: &IndoorWaterRoomSpec,
    z_uv_stretch: f32,
) -> (Vec<IndoorWaterVertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let sx = spec.uv_scale_st[0].max(0.01);
    let ty = spec.uv_scale_st[1].max(0.01) * z_uv_stretch.max(0.01);

    for area in spec.areas {
        let base_vertex = vertices.len() as u32;
        let nx = area.nx.max(2);
        let nz = area.nz.max(2);
        for iz in 0..nz {
            let local_z = iz as f32 * area.pitch_mm;
            let v = if spec.stretch_uv_01 {
                // `SLUS_202.28` `hh_class_water_30.c` `Object_Draw` (`0x00266f30:199-204`):
                // maps grid rows directly across `[0.0..=1.0]`.
                iz as f32 / (nz - 1) as f32
            } else {
                (local_z / (ty * area.pitch_mm)) * 0.25
            };
            for ix in 0..nx {
                let local_x = ix as f32 * area.pitch_mm;
                let u = if spec.stretch_uv_01 {
                    ix as f32 / (nx - 1) as f32
                } else {
                    (local_x / (sx * area.pitch_mm)) * 0.25
                };
                vertices.push(IndoorWaterVertex {
                    position: [
                        area.origin_mm[0] + local_x,
                        area.origin_mm[1],
                        area.origin_mm[2] + local_z,
                    ],
                    uv: [u, v],
                    wave_height_mm: 0.0,
                });
            }
        }
        for iz in 0..(nz - 1) {
            for ix in 0..(nx - 1) {
                let i0 = base_vertex + ix + iz * nx;
                let i1 = i0 + 1;
                let i2 = i0 + nx;
                let i3 = i2 + 1;
                indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
    }

    (vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_core::effects::{WATER_11_HOTEL_BAR, WATER_30_APART_STAIRWELL};

    #[test]
    fn water_30_stretches_uvs_01_and_sets_unconditional_specular_flag() {
        let (verts, idxs) = build_indoor_water_mesh(&WATER_30_APART_STAIRWELL, 1.0);
        assert_eq!(verts.len(), 20 * 16);
        assert_eq!(idxs.len(), 19 * 15 * 6);
        assert_eq!(verts.first().unwrap().uv, [0.0, 0.0]);
        assert_eq!(verts.last().unwrap().uv, [1.0, 1.0]);

        let u_classic = IndoorWaterUniforms::for_room(
            &WATER_30_APART_STAIRWELL,
            WaterQualityMode::ClassicPs2,
            0,
            false,
            [1.0; 3],
            [1.0; 3],
        );
        assert_eq!(u_classic.ambient_off_rgba, [19.0, 19.0, 19.0, 192.0]);
        assert_eq!(u_classic.surface_offset_mm[3], 1.0);

        let u_bar = IndoorWaterUniforms::for_room(
            &WATER_11_HOTEL_BAR,
            WaterQualityMode::ClassicPs2,
            0,
            false,
            [1.0; 3],
            [1.0; 3],
        );
        assert_eq!(u_bar.surface_offset_mm[3], 0.0);
        let (bar_verts, _) = build_indoor_water_mesh(&WATER_11_HOTEL_BAR, 1.0);
        assert!((bar_verts.last().unwrap().uv[0] - 2.4).abs() < 1e-4);
    }
}
