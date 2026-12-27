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
    fn wgsl_skinning_shader_multiplies_gun_boost_by_material_ambient_without_unconditional_floor() {
        assert!(WGSL_SKINNING_SHADER
            .contains("let gun_boost = vec3<f32>(spotlight.gun_and_dark_trim.x);"));
        assert!(!WGSL_SKINNING_SHADER.contains("jms_gun_floor"));
        assert!(WGSL_SKINNING_SHADER.contains(
            "material.ambient_shininess.xyz * (spotlight.char_global_ambient.xyz + gun_boost)"
        ));
    }

    #[test]
    fn wgsl_skinning_shader_scales_mat4_specular_uv_and_bypasses_pbr_normal_on_eyes() {
        // `sh2pc.exe` `FUN_00501540` (`0x00501771..0x00501800`) + `SLUS_202.28` `MakeSpecularPacket` (`0x0012d090`)
        assert!(WGSL_SKINNING_SHADER
            .contains("uv_scale * dot(norm, u_axis) + 0.5, uv_scale * dot(norm, v_axis) + 0.5"));
        assert!(WGSL_SKINNING_SHADER
            .contains("uv_scale * dot(norm, k_u) + 0.5, uv_scale * dot(norm, k_v) + 0.5"));
        assert!(WGSL_SKINNING_SHADER.contains("n_dot_l > 0.0 && dot(norm, h_spot) > 0.0"));
        assert!(WGSL_SKINNING_SHADER.contains("k_ndotl > 0.0 && dot(norm, h_key) > 0.0"));
        assert!(WGSL_SKINNING_SHADER.contains("let has_pbr_normal = mat_type != 4u"));
    }
}
