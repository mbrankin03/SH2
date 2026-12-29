// Helper functions for skeletal fog evaluation and screen-space cotangent normal perturbation,
// concatenated before `skinning.wgsl` inside `skeletal/shader.rs` (`SH2-415`).

// Evaluates exact PS2/PC depth fog (`SLUS_202.28` `sh2gfw_Set_DepthFog` `0x00175df0`,
// `sh2_Model_MakeMatrixParams` `0x001281d0`, `MakeCalcPartPacket` `0x0012a130`;
// `sh2pc.exe` `FUN_00458b80` `0x00458b80`, `FUN_00503800` `0x00503800` `D3DRS_FOGENABLE = 1`)
// at a transparent fragment's own `view_z` for post-depth-fog `TransparentSortedFogged` /
// `TransparentSortedFoggedFringe` (`pass_mode == 2u || pass_mode == 4u`), clamping to `[0.0, 1.0]`
// identically to `FogComputePipeline::eval_depth_curve` (`SH2-194`, `SH2-197`, `SH2-206`).
fn apply_skeletal_depth_fog(rgb: vec3<f32>, view_z: f32, env_tint_rgb: vec3<f32>) -> vec3<f32> {
    let effective_density = clamp(fog.density * fog.fog_color.a, 0.0, 2.0);
    if effective_density <= 1e-4 {
        return rgb;
    }
    let fog_min = min(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let fog_max = max(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let span = max(1e-4, fog.fog_far - fog.fog_near);
    let curve_kind = fog.curve_type & 0xFFu;
    let shifted_z = view_z + max(0.0, fog.modern_fog_params.x);
    var base_curve: f32;
    if (curve_kind == 0u && fog.fog_near > 1e-4 && fog.fog_far > fog.fog_near + 1e-4) {
        let persp_fa = (fog.fog_far * fog.fog_near * (fog_min - fog_max)) / span;
        let persp_fb = (fog.fog_far * fog_max - fog.fog_near * fog_min) / span;
        base_curve = clamp(persp_fa / max(shifted_z, 1e-4) + persp_fb, 0.0, 1.0);
    } else {
        let linear_t = clamp((shifted_z - fog.fog_near) / span, 0.0, 1.0);
        if (curve_kind == 1u) {
            base_curve = clamp(mix(fog_min, fog_max, 1.0 - exp(-3.0 * linear_t)), 0.0, 1.0);
        } else if (curve_kind == 2u) {
            base_curve = clamp(mix(fog_min, fog_max, 1.0 - exp(-4.0 * linear_t * linear_t)), 0.0, 1.0);
        } else {
            base_curve = clamp(mix(fog_min, fog_max, linear_t), 0.0, 1.0);
        }
    }
    let fog_factor = clamp(base_curve * effective_density, 0.0, 1.0);
    let coupled_fog_rgb = mix(fog.fog_color.rgb, fog.fog_color.rgb * env_tint_rgb, clamp(fog.ambient_fog_coupling, 0.0, 1.0));
    return mix(rgb, coupled_fog_rgb, fog_factor);
}

// `native-upgrade` PBR tuning constants (strictly inactive in Vanilla PS2 / SH2:EE where
// `default_normal_view` binds `[128, 128, 255, 255]` and `has_pbr_normal == false`).
const PBR_SKELETAL_NORMAL_XY_SCALE: f32 = 1.25;
// Dielectric normal-incidence reflectance F0 = ((n - 1) / (n + 1))^2 = 0.04 for IOR ~1.5
// (skin, wool, cotton, matte cloth; Schlick 1994). Replaces legacy 0.45 metallic glare (`SH2-446`).
const PBR_SKELETAL_SPEC_STRENGTH: f32 = 0.04;
// Matte roughness floor for Team Silent's Lambert `mat_type == 2u || mat_type == 3u` submeshes:
// in `SLUS_202.28` `MakeCalcPartPacket` (`0x0012a130`, `model3_vu0_n.c:508-516`) and `sh2pc.exe`
// `FUN_00501540`, types 2 and 3 execute identical `MakeLambertShadingPacket` with zero specular
// packet (only type 4 invokes `MakeSpecularPacket`). Remaps neural roughness `n_sample.a` from
// `[0, 1]` into `[0.62, 1.0]` (`pbr_smoothness <= 0.38`) while retaining full 4K normal detail
// (`SH2-446`: e.g. `1503.dds` median A = 0.149; 19 retail `chr/**/*.mdl` files use `mtype == 3`).
const PBR_SKELETAL_MATTE_ROUGHNESS_MIN: f32 = 0.62;

// Screen-space cotangent frame (`dpdx`/`dpdy`) tangent-space normal perturbation for optional
// 4K PBR normal+roughness packs (`WorldTextureQuality::Ai4kMaster` / `Ai4kNeuralPbr`).
// Inactive in strict 1:1 Vanilla PS2 / SH2:EE (which bind the 1x1 neutral `[128,128,255,255]` map).
//
// Guards mirrored/degenerate UV folds (such as the centerline seam on `hhh_jms.mdl` hair) where
// `duv1 x duv2` collapses or one tangent axis vanishes relative to the other (`SH2-415`):
// falls back cleanly to `geom_norm` instead of producing inverted/dark seam normals.
fn perturb_skeletal_normal_cotangent(
    geom_norm: vec3<f32>,
    dp1: vec3<f32>,
    dp2: vec3<f32>,
    duv1: vec2<f32>,
    duv2: vec2<f32>,
    n_rgb: vec3<f32>,
) -> vec3<f32> {
    let dp2perp = cross(dp2, geom_norm);
    let dp1perp = cross(geom_norm, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = dp2perp * duv1.y + dp1perp * duv2.y;
    let t_sq = dot(t, t);
    let b_sq = dot(b, b);
    let invmax_sq = max(t_sq, b_sq);
    let min_sq = min(t_sq, b_sq);
    let uv_det = duv1.x * duv2.y - duv1.y * duv2.x;
    if (invmax_sq < 1e-10 || min_sq < invmax_sq * 1e-3 || abs(uv_det) < 1e-9) {
        return geom_norm;
    }
    let invmax = inverseSqrt(invmax_sq);
    let tn = normalize(vec3<f32>(
        (n_rgb.x * 2.0 - 1.0) * PBR_SKELETAL_NORMAL_XY_SCALE,
        (n_rgb.y * 2.0 - 1.0) * PBR_SKELETAL_NORMAL_XY_SCALE,
        max(n_rgb.z * 2.0 - 1.0, 0.05),
    ));
    return normalize(t * (invmax * tn.x) + b * (invmax * tn.y) + geom_norm * tn.z);
}
