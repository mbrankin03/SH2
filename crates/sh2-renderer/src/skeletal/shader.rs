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

    fn compact_ws(src: &str) -> String {
        src.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn wgsl_skinning_shader_clamps_pbr_spec_and_applies_dielectric_matte_floor() {
        // `SH2-446` / `SH2-468`: 4K PBR specular uses dielectric F0 = 0.04, clamps incident light
        // to [0, 1] matching `model3_od0` inside the shared `evaluate_skeletal_pbr_spec_term`,
        // applies a matte roughness floor (`0.62`) on Lambert `mat_type == 2u || mat_type == 3u`,
        // and routes Matrix 1 (`parallel_matrix1`) and overflow `pt3`/`pt4` through shared
        // helpers strictly under `if (compute_pbr_spec ...)`.
        let compact = compact_ws(WGSL_SKINNING_SHADER);
        assert!(compact.contains("const PBR_SKELETAL_SPEC_STRENGTH: f32 = 0.04;"));
        assert!(compact.contains("const PBR_SKELETAL_MATTE_ROUGHNESS_MIN: f32 = 0.62;"));
        assert!(compact.contains("mat_type == 2u || mat_type == 3u,"));
        assert!(compact.contains("mix(PBR_SKELETAL_MATTE_ROUGHNESS_MIN, 1.0, n_sample.a)"));
        assert!(compact.contains("fn evaluate_skeletal_pbr_spec_term("));
        assert!(compact.contains("clamp(light_col, vec3<f32>(0.0), vec3<f32>(1.0))"));
        assert!(compact.contains("clamp(cl_res.specular, vec3<f32>(0.0), vec3<f32>(1.0))"));
        assert!(compact.contains("let compute_pbr_spec = has_pbr_normal && mat_type != 4u;"));
        for light_col_expr in [
            "spotlight.color_outer.xyz,",
            "spotlight.parallel_colors[pi].xyz,",
            "packed.xyz,",
            "pt_col_far.xyz,",
        ] {
            assert!(
                compact.contains(&format!(
                    "evaluate_skeletal_pbr_spec_term( {light_col_expr}"
                )),
                "expected evaluate_skeletal_pbr_spec_term call for {light_col_expr}"
            );
        }
        assert!(
            compact_ws(crate::light::clustered::WGSL_CLUSTERED_LIGHT_FUNCTIONS)
                .contains("clamp(l.color_far.xyz, vec3<f32>(0.0), vec3<f32>(1.0))")
        );
        assert!(
            compact_ws(crate::light::clustered::WGSL_CLUSTERED_LIGHT_FUNCTIONS)
                .contains("cone * atten * vis * ndotl * spec_val")
        );
    }

    #[test]
    fn wgsl_skinning_shader_gates_matrix1_and_overflow_point_pbr_spec() {
        let compact = compact_ws(WGSL_SKINNING_SHADER);
        let m1_start = compact
            .find("spotlight.parallel_matrix1[mi]")
            .expect("Matrix 1 loop");
        let m1_end = compact[m1_start..]
            .find("if (cluster_u.counts.y != 0u)")
            .expect("cluster block after Matrix 1")
            + m1_start;
        let m1_block = &compact[m1_start..m1_end];
        assert!(m1_block.contains("if (compute_pbr_spec && p_ndotl > 0.0) {"));
        assert!(m1_block.contains("evaluate_skeletal_pbr_spec_term( packed.xyz,"));

        let pt_fn_start = compact
            .find("fn evaluate_skeletal_point_light(")
            .expect("shared point light helper");
        let pt_fn_end = compact[pt_fn_start..]
            .find("fn evaluate_skeletal_extra_lights(")
            .expect("extra lights fn after point light helper")
            + pt_fn_start;
        let pt_fn_block = &compact[pt_fn_start..pt_fn_end];
        assert!(pt_fn_block.contains("if (compute_pbr_spec && pt_ndotl > 0.0 && pt_atten > 0.0) {"));
        assert!(pt_fn_block.contains("evaluate_skeletal_pbr_spec_term( pt_col_far.xyz,"));

        let ovf_start = compact
            .find("if (spotlight.char_global_ambient.w > 1.5)")
            .expect("overflow pt3/pt4 block");
        let ovf_end = compact[ovf_start..]
            .find("return SkeletalExtraLightsResult(")
            .expect("return after overflow block")
            + ovf_start;
        let ovf_block = &compact[ovf_start..ovf_end];
        assert!(ovf_block.contains(
            "evaluate_skeletal_point_light( spotlight.map_ambient_c19, spotlight.map_base_color_c20,"
        ));
        assert!(ovf_block.contains(
            "evaluate_skeletal_point_light( spotlight.map_base_ambient_c21, spotlight.map_vertex_ambient_c22,"
        ));
    }
}
