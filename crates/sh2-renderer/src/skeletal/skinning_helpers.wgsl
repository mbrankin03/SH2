// Helper functions for skeletal fog evaluation, octahedral light decoding, cotangent normal
// perturbation, 4K PBR specular lobe evaluation, studio inspection lighting, and environment /
// `mat_type == 4` specular reflection passes, concatenated after `skinning.wgsl` inside
// `skeletal/shader.rs` (`SH2-415`, `SH2-468`).

// Decodes a 24-bit octahedral unit direction packed by `encode_oct24_f32` in
// `scene/skeletal_pass/matrix1.rs` for `SLUS_202.28` `UpdateParallels` (`0x00126d30`) Matrix 1.
fn decode_oct24_dir(packed_f: f32) -> vec3<f32> {
    let packed = u32(round(packed_f));
    let ix = i32((packed >> 12u) & 0xfffu) - 2048;
    let iy = i32(packed & 0xfffu) - 2048;
    let ox = f32(ix) / 2047.0;
    let oy = f32(iy) / 2047.0;
    var v = vec3<f32>(ox, oy, 1.0 - abs(ox) - abs(oy));
    if v.z < 0.0 {
        let sx = select(-1.0, 1.0, v.x >= 0.0);
        let sy = select(-1.0, 1.0, v.y >= 0.0);
        let nx = (1.0 - abs(v.y)) * sx;
        let ny = (1.0 - abs(v.x)) * sy;
        v.x = nx;
        v.y = ny;
    }
    let v_len = length(v);
    return select(vec3<f32>(0.0, 0.0, 1.0), v / v_len, v_len > 1e-4);
}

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

// Evaluates a single Blinn-Phong PBR specular lobe with incident light clamped to [0, 1]
// matching `model3_od0` (`sh2pc.exe` `FUN_00501540` `0x00501540`, `SH2-446`, `SH2-468`).
// `to_light` must be a normalized vector pointing from the fragment toward the light source.
fn evaluate_skeletal_pbr_spec_term(
    light_col: vec3<f32>,
    to_light: vec3<f32>,
    norm: vec3<f32>,
    view_dir: vec3<f32>,
    n_dot_l: f32,
    weight: f32,
    pbr_shininess: f32,
) -> vec3<f32> {
    let h_vec = to_light + view_dir;
    let h_len = length(h_vec);
    let half_dir = select(view_dir, h_vec / h_len, h_len > 1e-4);
    let col_clamped = clamp(light_col, vec3<f32>(0.0), vec3<f32>(1.0));
    return col_clamped * (pow(max(dot(norm, half_dir), 0.0), pbr_shininess) * n_dot_l * weight);
}

struct SkeletalExtraLightsResult {
    diffuse: vec3<f32>,
    pbr_spec: vec3<f32>,
};

// Evaluates one linear-attenuated character point light (`SLUS_202.28` `UpdateExtras` `0x00127360`,
// `sh2gfw_Get_DemoPointLight` `0x0017d680`), accumulating diffuse and optional clamped PBR specular.
fn evaluate_skeletal_point_light(
    pt_pos_near: vec4<f32>,
    pt_col_far: vec4<f32>,
    world_pos: vec3<f32>,
    norm: vec3<f32>,
    view_dir: vec3<f32>,
    pbr_shininess: f32,
    compute_pbr_spec: bool,
) -> SkeletalExtraLightsResult {
    if (pt_col_far.w <= pt_pos_near.w + 1e-3) {
        return SkeletalExtraLightsResult(vec3<f32>(0.0), vec3<f32>(0.0));
    }
    let pt_vec = pt_pos_near.xyz - world_pos;
    let pt_dist = length(pt_vec);
    let pt_dir = select(vec3<f32>(0.0, 1.0, 0.0), pt_vec / pt_dist, pt_dist > 1e-4);
    let pt_atten = clamp((pt_col_far.w - pt_dist) / max(pt_col_far.w - pt_pos_near.w, 1e-4), 0.0, 1.0);
    let pt_ndotl = max(dot(norm, pt_dir), 0.0);
    let pt_diff = pt_col_far.xyz * (pt_ndotl * pt_atten);
    var pt_spec = vec3<f32>(0.0);
    if (compute_pbr_spec && pt_ndotl > 0.0 && pt_atten > 0.0) {
        pt_spec = evaluate_skeletal_pbr_spec_term(
            pt_col_far.xyz,
            pt_dir,
            norm,
            view_dir,
            pt_ndotl,
            pt_atten,
            pbr_shininess,
        );
    }
    return SkeletalExtraLightsResult(pt_diff, pt_spec);
}

// Accumulates primary parallels 0..3, Matrix 1 parallels 3..7 (`SLUS_202.28` `UpdateParallels`
// `0x00126d30`, `MakeLambertShadingPacket` `0x00129a50`), Forward+ clustered room lights,
// `CharacterLightPool` / `.dds` point lights 0..3 (`sh2gfw_Get_DemoPointLight` `0x0017d680`),
// and overflow point lights `pt3`/`pt4` (`UpdateExtras` `0x00127360`, `SH2-439`, `SH2-443`, `SH2-468`).
fn evaluate_skeletal_extra_lights(
    clip_xy: vec2<f32>,
    view_z: f32,
    world_pos: vec3<f32>,
    norm: vec3<f32>,
    view_dir: vec3<f32>,
    pbr_shininess: f32,
    compute_pbr_spec: bool,
) -> SkeletalExtraLightsResult {
    var spot_diffuse = vec3<f32>(0.0, 0.0, 0.0);
    var pbr_extra_spec = vec3<f32>(0.0, 0.0, 0.0);
    for (var pi: u32 = 0u; pi < 3u; pi = pi + 1u) {
        let p_dir_en = spotlight.parallel_dirs[pi];
        if (p_dir_en.w > 0.5) {
            let p_len = length(p_dir_en.xyz);
            let p_dir = select(vec3<f32>(0.0, 1.0, 0.0), p_dir_en.xyz / p_len, p_len > 1e-4);
            let p_ndotl = max(dot(norm, -p_dir), 0.0);
            spot_diffuse = spot_diffuse + spotlight.parallel_colors[pi].xyz * p_ndotl;
            if (compute_pbr_spec && p_ndotl > 0.0) {
                pbr_extra_spec = pbr_extra_spec + evaluate_skeletal_pbr_spec_term(
                    spotlight.parallel_colors[pi].xyz,
                    -p_dir,
                    norm,
                    view_dir,
                    p_ndotl,
                    1.0,
                    pbr_shininess,
                );
            }
        }
    }
    // 2nd Parallel Light Matrix (`SLUS_202.28` `UpdateParallels` `0x00126d30`,
    // `MakeLambertShadingPacket` `0x00129a50`: up to 4 additional parallel lights, indices 3..7),
    // forwarded exclusively in the unified dynamic-offset `skeletal_light_buffer` via dedicated
    // `spotlight.parallel_matrix1[0..4]` gated on `spotlight.char_light_flags.x > 0.5` (`SH2-443`, `SH2-513`),
    // completely decoupled from `SH2-439`'s 6-extra-lights `map_ambient_c19..c22` packing.
    let m1_count = u32(round(max(spotlight.char_light_flags.x, 0.0)));
    if m1_count > 0u {
        let n_extra = min(m1_count, 4u);
        for (var mi: u32 = 0u; mi < n_extra; mi = mi + 1u) {
            let packed = spotlight.parallel_matrix1[mi];
            if packed.w > 0.5 {
                let p_dir = decode_oct24_dir(packed.w);
                let p_ndotl = max(dot(norm, -p_dir), 0.0);
                spot_diffuse = spot_diffuse + packed.xyz * p_ndotl;
                if (compute_pbr_spec && p_ndotl > 0.0) {
                    pbr_extra_spec = pbr_extra_spec + evaluate_skeletal_pbr_spec_term(
                        packed.xyz,
                        -p_dir,
                        norm,
                        view_dir,
                        p_ndotl,
                        1.0,
                        pbr_shininess,
                    );
                }
            }
        }
    }
    if (cluster_u.counts.y != 0u) {
        // Skip unmirrored `CHARACTER_ONLY` (`2u`) clustered lights on `Reverse_Light` (`0x0012ff30`)
        // reflected actors (`char_light_flags.z > 0.5`); those consume mirrored `point_positions` below (`SH2-513`).
        let include_char_only = spotlight.char_light_flags.z < 0.5;
        let cl_res = evaluate_clustered_extra_lights_with_spec(
            clip_xy,
            view_z,
            world_pos,
            norm,
            norm,
            true,
            view_dir,
            pbr_shininess,
            compute_pbr_spec,
            include_char_only,
        );
        spot_diffuse = spot_diffuse + cl_res.diffuse;
        pbr_extra_spec = pbr_extra_spec + clamp(cl_res.specular, vec3<f32>(0.0), vec3<f32>(1.0));
    }
    // Evaluate character-only `CharacterLightPool` / `.dds` `DemoPointLight` slots
    // (`SLUS_202.28` `sh2gfw_Get_DemoPointLight` `0x0017d680`, `sh2gfw_model_light.c:1116`).
    // In `NativeEnhanced` (`clustered_lighting` ON), `sync_clustered_lights` uploads room `draw_env`
    // and `.dds` point lights into `cluster_lights` with `CLUSTER_LIGHT_FLAG_CHARACTER_ONLY` (`2u`),
    // so `prepare_skeletal_light_slots` leaves `point_positions` zeroed and does not alias
    // `map_ambient_c19..c22` on non-reflected actors (`SH2-513`). In `Ps2Authentic` / `Sh2ee`
    // (`cluster_u.counts.y == 0u`) and for `Reverse_Light` mirrored actors, all points flow here.
    for (var pti: u32 = 0u; pti < 3u; pti = pti + 1u) {
        let pt_res = evaluate_skeletal_point_light(
            spotlight.point_positions[pti],
            spotlight.point_colors[pti],
            world_pos,
            norm,
            view_dir,
            pbr_shininess,
            compute_pbr_spec,
        );
        spot_diffuse = spot_diffuse + pt_res.diffuse;
        pbr_extra_spec = pbr_extra_spec + pt_res.pbr_spec;
    }
    // Secondary character-only extra point lights 4 & 5 packed by `skeletal_pass` into unused
    // `.map` constant slots (`map_ambient_c19`/`c20` and `map_base_ambient_c21`/`c22`) when
    // `char_global_ambient.w > 1.5`, forwarding all 6 `UpdateExtras` (`0x00127360`) lights
    // (1 primary spot + 5 extra points) inside the per-character `SpotlightUniforms` block (`SH2-439`).
    if (spotlight.char_global_ambient.w > 1.5) {
        let pt3_res = evaluate_skeletal_point_light(
            spotlight.map_ambient_c19,
            spotlight.map_base_color_c20,
            world_pos,
            norm,
            view_dir,
            pbr_shininess,
            compute_pbr_spec,
        );
        spot_diffuse = spot_diffuse + pt3_res.diffuse;
        pbr_extra_spec = pbr_extra_spec + pt3_res.pbr_spec;
        let pt4_res = evaluate_skeletal_point_light(
            spotlight.map_base_ambient_c21,
            spotlight.map_vertex_ambient_c22,
            world_pos,
            norm,
            view_dir,
            pbr_shininess,
            compute_pbr_spec,
        );
        spot_diffuse = spot_diffuse + pt4_res.diffuse;
        pbr_extra_spec = pbr_extra_spec + pt4_res.pbr_spec;
    }
    return SkeletalExtraLightsResult(spot_diffuse, pbr_extra_spec);
}

struct StudioRigResult {
    key_dir: vec3<f32>,
    k_ndotl: f32,
    amb: vec3<f32>,
    direct: vec3<f32>,
};

// Non-PS2 3-Point Studio Rig (Key + Warm Fill + Cool Rim) used exclusively in Model Viewer
// inspection modes (`shade_mode == 1` clay, `shade_mode == 3` studio); inactive in Vanilla PS2
// (`shade_mode == 0`).
fn evaluate_studio_rig(norm: vec3<f32>, spot_diffuse: vec3<f32>) -> StudioRigResult {
    let key_dir = normalize(vec3<f32>(0.45, -0.65, 0.60));
    let fill_dir = normalize(vec3<f32>(-0.65, -0.25, 0.70));
    let rim_dir = normalize(vec3<f32>(0.0, -0.40, -0.90));

    let k_ndotl = max(dot(norm, key_dir), 0.0);
    let f_ndotl = max(dot(norm, fill_dir), 0.0);
    let r_ndotl = max(dot(norm, rim_dir), 0.0);

    let k_diff = k_ndotl * vec3<f32>(0.68, 0.66, 0.63);
    let f_diff = f_ndotl * vec3<f32>(0.24, 0.28, 0.33);
    let r_diff = pow(r_ndotl, 2.0) * vec3<f32>(0.36, 0.40, 0.48);
    let studio_amb = vec3<f32>(0.18, 0.18, 0.20);
    let studio_direct = k_diff + f_diff + r_diff + spot_diffuse * 0.45;
    return StudioRigResult(key_dir, k_ndotl, studio_amb, studio_direct);
}

struct EnvironSpecInput {
    base_rgb: vec3<f32>,
    norm: vec3<f32>,
    view_dir: vec3<f32>,
    tex_alpha: f32,
    mat_type: u32,
    pass_mode: u32,
    shade_mode: i32,
    env_tint_rgb: vec3<f32>,
    key_dir: vec3<f32>,
    k_ndotl: f32,
    l_dir: vec3<f32>,
    inner_cos: f32,
    outer_cos: f32,
    current_cos: f32,
    n_dot_l: f32,
    spot_cone: f32,
    attenuation: f32,
    pcss_vis: f32,
};

// Evaluates `MakeEnvironPacket` (`SLUS_202.28` `0x0012cf20`), `mat_type == 4`
// `MakeSpecularPacket` (`0x0012d090`, `InitAllDataOne` `0x0012be90` `ALPHA_1 = 0x58`), and the
// SH2:EE hospital glass door flashlight glint (`FlashlightReflection.cpp:150, 176-178`, `SH2-103`).
fn evaluate_environ_and_mat4_specular(inp: EnvironSpecInput) -> vec3<f32> {
    var final_rgb = inp.base_rgb;

    // MakeEnvironPacket (`SLUS_202.28` `0x0012cf20`, dispatched by `MakeDrawPacket` `0x0012d5a0`
    // line 672 ONLY when part header byte `+0x45` (`material._reserved.x`) != 0): optional
    // environment reflection pass projected via the `UpdateReflections` (`0x00126f90`) NHM halfway
    // axis (`spotlight.reflection_dir.xyz`). Never fires on matte or eye `mat_type == 4` submeshes
    // whose `+0x45` byte is 0 (e.g. `hhh_jms.mdl` `prim[1]` eyes).
    if material._reserved.x > 0.001 && spotlight.reflection_color.w > 0.001 {
        let env_dir = select(
            inp.view_dir,
            normalize(spotlight.reflection_dir.xyz),
            length(spotlight.reflection_dir.xyz) > 1e-4,
        );
        let env_ref_up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(env_dir.y) > 0.99);
        let env_u_axis = normalize(cross(env_ref_up, env_dir));
        let env_v_axis = normalize(cross(env_dir, env_u_axis));
        let env_uv = clamp(vec2<f32>(0.5 * dot(inp.norm, env_u_axis) + 0.5, 0.5 * dot(inp.norm, env_v_axis) + 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        let env_sample = textureSampleLevel(specular_sphere_tex, specular_sphere_sampler, env_uv, 0.0).rgb;
        // `MakeEnvironPacket` (`SLUS_202.28` `0x0012cf20`): GS vertex RGB = `[0x80, 0x80, 0x80]` (1.0),
        // alpha weight = `*(byte*)(part + 0x45) / 128.0` (`material._reserved.x`, `SH2-544`).
        final_rgb = final_rgb + env_sample * spotlight.reflection_color.xyz * material._reserved.x * spotlight.reflection_color.w;
    }

    // Material Type 4 (`SLUS_202.28` `mdl_SpecularMappingMakeTexture` `0x0012f0c0`,
    // `MakeSpecularPacket` `0x0012d090`, `UpdateReflections` `0x00126f90`, `MakeData1` `0x0012c300:268-281`;
    // `sh2pc.exe` `FUN_00501540` `0x00501771..0x00501800`):
    // 64x64 `pow(sqrt(1 - r^2), 8.0)` sphere-map lookup projected via the `UpdateReflections`
    // NHM `(U, V, H)` basis (`spotlight.reflection_dir.xyz`) and colored by `LightGetReflectionColor`
    // (`spotlight.reflection_color.xyz`), scaled by raw `ModelPrimitive::specular_scale`
    // (`material.ambient_shininess.w`, e.g. `3.25` on James's eyes `hhh_jms.mdl` `prim[1]`) and
    // gated on `dot(norm, H) > 0.0` (`SH2-257`, `SH2-439`).
    if inp.mat_type == 4u {
        let norm = inp.norm;
        let spec_rgb = material.specular_cull.xyz;
        let gloss_mask = select(1.0, inp.tex_alpha, inp.pass_mode == 0u);
        let uv_scale = select(0.5, material.ambient_shininess.w, material.ambient_shininess.w > 0.0);

        let h_refl = select(
            inp.view_dir,
            normalize(spotlight.reflection_dir.xyz),
            length(spotlight.reflection_dir.xyz) > 1e-4,
        );
        let ref_up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(h_refl.y) > 0.99);
        let u_axis = normalize(cross(ref_up, h_refl));
        let v_axis = normalize(cross(h_refl, u_axis));
        let refl_spec_uv = clamp(
            vec2<f32>(uv_scale * dot(norm, u_axis) + 0.5, uv_scale * dot(norm, v_axis) + 0.5),
            vec2<f32>(0.0),
            vec2<f32>(1.0),
        );
        let sphere_val = textureSampleLevel(specular_sphere_tex, specular_sphere_sampler, refl_spec_uv, 0.0).rgb;
        let spec_refl = sphere_val
            * select(0.0, 1.0, dot(norm, h_refl) > 0.0)
            * spotlight.reflection_color.xyz;

        // Studio inspection mode (`shade_mode == 3`) also samples the exact 64x64 sphere-map
        let h_key = normalize(inp.key_dir + inp.view_dir);
        let k_ref_up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(h_key.y) > 0.99);
        let k_u = normalize(cross(k_ref_up, h_key));
        let k_v = normalize(cross(h_key, k_u));
        let k_uv = clamp(
            vec2<f32>(uv_scale * dot(norm, k_u) + 0.5, uv_scale * dot(norm, k_v) + 0.5),
            vec2<f32>(0.0),
            vec2<f32>(1.0),
        );
        let spec_studio = textureSampleLevel(specular_sphere_tex, specular_sphere_sampler, k_uv, 0.0).rgb
            * vec3<f32>(0.90, 0.88, 0.84)
            * select(0.0, 1.0, inp.k_ndotl > 0.0 && dot(norm, h_key) > 0.0)
            + spec_refl;

        // SH2:EE `SpecularFix` (`Patches/Specular.cpp:68-100`):
        // - `Ps2Authentic` sets `pcss_u.params.w == 1.0` -> `spec_scale = 1.0` (strict 1:1 PS2).
        // - `EnhancedEdition` / `NativeEnhanced` sets `pcss_u.params.w < 0.99` -> use per-model/
        //   per-material `material._reserved.z` (`1.0` on Maria's eyes `_mar` mat 3 / `dmr` mat 1,
        //   `0.5` on other character materials).
        let per_mat_spec = select(pcss_u.params.w, material._reserved.z, material._reserved.z > 0.01);
        let spec_scale = select(1.0, select(per_mat_spec, 1.0, pcss_u.params.w > 0.99), pcss_u.params.w > 0.01);
        let active_spec = select(spec_refl, spec_studio, inp.shade_mode == 3) * inp.env_tint_rgb * spec_scale * spec_rgb;
        // Exact PS2 GS `ALPHA_1 = 0x58` (`Cs * Ad + Cd`, destination-alpha additive) from
        // `InitAllDataOne` (`SLUS_202.28` `Chacter_Draw/model3_vu1_n.c` `0x0012be90` line 93,
        // `_all_data + 0x680`) used by `MakeSpecularPacket` (`0x0012d090` line 537) for all
        // `material_type == 4` character primitives in both day and night.
        final_rgb = final_rgb + active_spec * gloss_mask;
    }

    // SH2:EE hospital glass door flashlight specular glint (`FlashlightReflection.cpp:150, 176-178`,
    // `FlashlightReflection.h` `hospitalDoorPixelShader_stage0..3:701-721`, `SH2-103`).
    let is_primary_parallel = inp.inner_cos <= -0.99 && inp.outer_cos <= -0.99;
    let fl_rgb_sum = spotlight.color_outer.x + spotlight.color_outer.y + spotlight.color_outer.z;
    if inp.shade_mode == 0
        && material._reserved.y > 0.5
        && spotlight.flashlight_reflection.y > 0.001
        && !is_primary_parallel
        && fl_rgb_sum > 0.001
    {
        let forward_ok = select(0.0, 1.0, inp.current_cos > 0.0 && inp.n_dot_l > 0.0);
        let h_vec = -inp.l_dir + inp.view_dir;
        let h_len = length(h_vec);
        let half_dir = select(inp.view_dir, h_vec / h_len, h_len > 1e-4);
        let spec_lut = pow(clamp(dot(half_dir, inp.norm), 0.0, 1.0), spotlight.flashlight_reflection.z);
        let grime_mask = clamp(1.0 - inp.tex_alpha, 0.0, 1.0);
        let fl_mask = inp.spot_cone * inp.attenuation * inp.pcss_vis * forward_ok;
        let door_spec_color = vec3<f32>(spotlight.flashlight_reflection.w * spotlight.flashlight_reflection.y);
        final_rgb = final_rgb + door_spec_color * (spec_lut * grime_mask * fl_mask) * inp.env_tint_rgb;
    }

    return final_rgb;
}
