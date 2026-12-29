//! WGSL GPU Linear Blend Skinning (LBS), PS2/PC per-primitive material shading,
//! `material_type == 4` specular gloss masking, and 1:1 PS2/PC 4096-bucket back-to-front sorted
//! hair transparency shader (`SH2-37`, `SH2-206`, `SH2-257`).

/// Complete WGSL source for skeletal character rendering (`vs_main`, `fs_opaque`,
/// `fs_transparent_sorted`, `fs_transparent_sorted_fogged`, `fs_transparent_sorted_fringe`,
/// and `fs_transparent_sorted_fogged_fringe`).
pub const WGSL_SKINNING_SHADER: &str = concat!(
    include_str!("skinning.wgsl"),
    "\n",
    include_str!("skinning_helpers.wgsl"),
);

#[cfg(test)]
mod tests {
    use super::WGSL_SKINNING_SHADER;

    #[test]
    fn wgsl_skinning_shader_uses_unconditional_model3_alpha_1_0x58_additive_specular() {
        assert!(WGSL_SKINNING_SHADER.contains("final_rgb = final_rgb + active_spec * gloss_mask;"));
        assert!(!WGSL_SKINNING_SHADER
            .contains("let day_spec_rgb = mix(final_rgb, active_spec, gloss_mask);"));
    }

    #[test]
    fn wgsl_skinning_shader_uses_slus_draw_env_base_ambient_002ad900() {
        assert!(WGSL_SKINNING_SHADER.contains("vec3<f32>(0.045, 0.045, 0.045)"));
        assert!(!WGSL_SKINNING_SHADER.contains("0.06, 0.06, 0.068"));
    }

    #[test]
    fn wgsl_skinning_shader_applies_env_ambient_scale_without_omnidirectional_gun_boost() {
        // `SLUS_202.28` `sh2gfw_set_JmsLIGHT` (`0x00130050`) / `sh2gfw_set_OtherLIGHT` (`0x00130710`):
        // gun flash on characters is strictly directional, never omnidirectional ambient (`SH2-439`).
        assert!(!WGSL_SKINNING_SHADER.contains("let gun_boost ="));
        assert!(!WGSL_SKINNING_SHADER.contains("jms_gun_floor"));
        assert!(WGSL_SKINNING_SHADER.contains(
            "material.ambient_shininess.xyz * (spotlight.char_global_ambient.xyz * env_ambient_scale)"
        ));
    }

    #[test]
    fn wgsl_skinning_shader_scales_mat4_specular_uv_and_bypasses_pbr_normal_on_eyes() {
        // `SLUS_202.28` `MakeSpecularPacket` (`0x0012d090`) + `UpdateReflections` (`0x00126f90`)
        // + `MakeData1` (`0x0012c300:268-281`): mat4 specular uses NHM `reflection_dir` & `reflection_color`.
        assert!(WGSL_SKINNING_SHADER
            .contains("uv_scale * dot(norm, u_axis) + 0.5, uv_scale * dot(norm, v_axis) + 0.5"));
        assert!(WGSL_SKINNING_SHADER
            .contains("uv_scale * dot(norm, k_u) + 0.5, uv_scale * dot(norm, k_v) + 0.5"));
        assert!(WGSL_SKINNING_SHADER.contains("dot(norm, h_refl) > 0.0"));
        assert!(WGSL_SKINNING_SHADER.contains("spotlight.reflection_color.xyz"));
        assert!(WGSL_SKINNING_SHADER.contains("k_ndotl > 0.0 && dot(norm, h_key) > 0.0"));
        assert!(WGSL_SKINNING_SHADER.contains("let has_pbr_normal = mat_type != 4u"));
    }

    #[test]
    fn wgsl_skinning_shader_clamps_pbr_spec_and_applies_dielectric_matte_floor() {
        // `SH2-446`: 4K PBR specular uses dielectric F0 = 0.04, clamps incident light to [0, 1]
        // matching `model3_od0`, and applies a matte roughness floor (`0.62`) on Lambert
        // `mat_type == 2u || mat_type == 3u` while remaining gated on `compute_pbr_spec`.
        assert!(WGSL_SKINNING_SHADER.contains("const PBR_SKELETAL_SPEC_STRENGTH: f32 = 0.04;"));
        assert!(
            WGSL_SKINNING_SHADER.contains("const PBR_SKELETAL_MATTE_ROUGHNESS_MIN: f32 = 0.62;")
        );
        assert!(WGSL_SKINNING_SHADER.contains("mat_type == 2u || mat_type == 3u,"));
        assert!(
            WGSL_SKINNING_SHADER.contains("mix(PBR_SKELETAL_MATTE_ROUGHNESS_MIN, 1.0, n_sample.a)")
        );
        assert!(WGSL_SKINNING_SHADER.contains("min(spotlight.color_outer.xyz, vec3<f32>(1.0))"));
        assert!(
            WGSL_SKINNING_SHADER.contains("min(spotlight.parallel_colors[pi].xyz, vec3<f32>(1.0))")
        );
        assert!(WGSL_SKINNING_SHADER.contains("min(pt_col_far.xyz, vec3<f32>(1.0))"));
        assert!(WGSL_SKINNING_SHADER.contains("min(cl_res.specular, vec3<f32>(1.0))"));
        assert!(WGSL_SKINNING_SHADER
            .contains("let compute_pbr_spec = has_pbr_normal && mat_type != 4u;"));
        assert!(crate::light::clustered::WGSL_CLUSTERED_LIGHT_FUNCTIONS
            .contains("min(l.color_far.xyz, vec3<f32>(1.0))"));
        assert!(crate::light::clustered::WGSL_CLUSTERED_LIGHT_FUNCTIONS
            .contains("cone * atten * vis * ndotl * spec_val"));
    }
}
