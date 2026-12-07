//! WGSL GPU Linear Blend Skinning (LBS), PS2/PC per-primitive material shading,
//! `material_type == 4` specular gloss masking, and 1:1 PS2/PC 4096-bucket back-to-front sorted
//! hair transparency shader (`SH2-37`, `SH2-206`).

/// Complete WGSL source for skeletal character rendering (`vs_main`, `fs_opaque`,
/// `fs_transparent_sorted`, and `fs_transparent_sorted_fogged`).
pub const WGSL_SKINNING_SHADER: &str = r#"
struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    clip_plane: vec4<f32>,
};

struct SpotlightUniforms {
    position: vec4<f32>,
    direction_inner: vec4<f32>,
    color_outer: vec4<f32>,
    ambient_tint: vec4<f32>,
    fill_and_range: vec4<f32>,
    parallel_dirs: array<vec4<f32>, 3>,
    parallel_colors: array<vec4<f32>, 3>,
    point_positions: array<vec4<f32>, 3>,
    point_colors: array<vec4<f32>, 3>,
    ps2_falloff_params: vec4<f32>,
    gun_and_dark_trim: vec4<f32>,
    reflection_dir: vec4<f32>,
    reflection_color: vec4<f32>,
    map_ambient_c19: vec4<f32>,
    map_base_color_c20: vec4<f32>,
    map_base_ambient_c21: vec4<f32>,
    map_vertex_ambient_c22: vec4<f32>,
    char_global_ambient: vec4<f32>,
    flashlight_reflection: vec4<f32>,
};

struct SkeletonBones {
    matrices: array<mat4x4<f32>, 128>,
};

struct SkeletalMaterialUniforms {
    diffuse_mtype: vec4<f32>,
    ambient_shininess: vec4<f32>,
    specular_cull: vec4<f32>,
    _reserved: vec4<f32>,
};

struct SkeletalFogUniforms {
    fog_color: vec4<f32>,
    fog_near: f32,
    fog_far: f32,
    density: f32,
    time: f32,
    step_count: u32,
    curve_type: u32,
    speed_mult: f32,
    ambient_fog_coupling: f32,
    layer1_uv_scale: vec4<f32>,
    layer2_params: vec4<f32>,
    layer_transparencies: vec4<f32>,
    shadow_view_proj: mat4x4<f32>,
    depth_fog_params: vec4<f32>,
    screen_fog_uv: vec4<f32>,
    wind_vec: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(0) @binding(1) var<uniform> spotlight: SpotlightUniforms;
@group(0) @binding(2) var<uniform> pcss_u: PcssShadowUniforms;
@group(0) @binding(3) var pcss_shadow_map: texture_depth_2d;
@group(0) @binding(4) var specular_sphere_tex: texture_2d<f32>;
@group(0) @binding(5) var specular_sphere_sampler: sampler;
@group(0) @binding(6) var<uniform> fog: SkeletalFogUniforms;
@group(0) @binding(7) var<uniform> cluster_u: ClusterGridUniforms;
@group(0) @binding(8) var<storage, read> cluster_lights: array<GpuClusterLight>;
@group(0) @binding(9) var<storage, read> cluster_grid: array<ClusterGridCellGpu>;
@group(0) @binding(10) var<uniform> shadow_atlas_u: ShadowAtlasUniforms;
@group(0) @binding(11) var shadow_atlas_tex: texture_depth_2d;
@group(0) @binding(12) var<storage, read> cluster_light_indices: array<u32>;
@group(1) @binding(0) var<uniform> skeleton: SkeletonBones;
@group(2) @binding(0) var diffuse_texture: texture_2d<f32>;
@group(2) @binding(1) var diffuse_sampler: sampler;
@group(2) @binding(2) var normal_texture: texture_2d<f32>;
@group(3) @binding(0) var<uniform> material: SkeletalMaterialUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) bone_indices: vec4<u32>,
    @location(4) weights: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) view_z: f32,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    // 4-bone Linear Blend Skinning (LBS)
    let w = in.weights;
    let b = in.bone_indices;

    let m0 = skeleton.matrices[b.x];
    let m1 = skeleton.matrices[b.y];
    let m2 = skeleton.matrices[b.z];
    let m3 = skeleton.matrices[b.w];

    let skin_matrix = m0 * w.x + m1 * w.y + m2 * w.z + m3 * w.w;

    let local_pos = vec4<f32>(in.position, 1.0);
    let skinned_pos = skin_matrix * local_pos;
    let raw_n = (skin_matrix * vec4<f32>(in.normal, 0.0)).xyz;
    let n_len = length(raw_n);
    let skinned_normal = select(vec3<f32>(0.0, -1.0, 0.0), raw_n / n_len, n_len > 1e-4);

    var out: VertexOutput;
    out.world_pos = skinned_pos.xyz;
    out.clip_position = camera.view_proj * vec4<f32>(skinned_pos.xyz, 1.0);
    out.normal = skinned_normal;
    out.uv = in.uv;
    out.color = vec4<f32>(1.0, 1.0, 1.0, 1.0);
    out.view_z = abs(out.clip_position.w);
    return out;
}

// Exact 8-bit UNORM midpoint matching `SLUS_202.28` `InitEnv1` (`0x002a9780`, `TEST_1 = 0x5000d`:
// `ATE=1, ATST=6 (GREATER), AREF=0`) and `sh2pc.exe` `FUN_00503800` (`0x00503800`:
// `D3DRS_ALPHATESTENABLE = 1`, `D3DRS_ALPHAFUNC = D3DCMP_GREATER (5)`, `D3DRS_ALPHAREF = 0`):
// discards `alpha_u8 == 0` (`< 0.5 / 255.0`), passes all `alpha_u8 >= 1` in a single
// 4096-bucket back-to-front sorted pass with `depth_write_enabled = true` (`SH2-206`).
const PS2_ALPHA_TEST_THRESHOLD: f32 = 0.5 / 255.0;

// Evaluates exact PS2/PC depth fog (`SLUS_202.28` `sh2gfw_Set_DepthFog` `0x00175df0`,
// `sh2_Model_MakeMatrixParams` `0x001281d0`, `MakeCalcPartPacket` `0x0012a130`;
// `sh2pc.exe` `FUN_00458b80` `0x00458b80`, `FUN_00503800` `0x00503800` `D3DRS_FOGENABLE = 1`)
// at a transparent fragment's own `view_z` for post-depth-fog `TransparentSortedFogged`
// (`pass_mode == 2u`), clamping to `[0.0, 1.0]` identically to `FogComputePipeline::eval_depth_curve`
// (`SH2-194`, `SH2-197`, `SH2-206`).
fn apply_skeletal_depth_fog(rgb: vec3<f32>, view_z: f32, env_tint_rgb: vec3<f32>) -> vec3<f32> {
    let effective_density = clamp(fog.density * fog.fog_color.a, 0.0, 2.0);
    if effective_density <= 1e-4 {
        return rgb;
    }
    let fog_min = min(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let fog_max = max(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let span = max(1e-4, fog.fog_far - fog.fog_near);
    var base_curve: f32;
    if (fog.curve_type == 0u && fog.fog_near > 1e-4 && fog.fog_far > fog.fog_near + 1e-4) {
        let persp_fa = (fog.fog_far * fog.fog_near * (fog_min - fog_max)) / span;
        let persp_fb = (fog.fog_far * fog_max - fog.fog_near * fog_min) / span;
        base_curve = clamp(persp_fa / max(view_z, 1e-4) + persp_fb, 0.0, 1.0);
    } else {
        let linear_t = clamp((view_z - fog.fog_near) / span, 0.0, 1.0);
        if (fog.curve_type == 1u) {
            base_curve = clamp(mix(fog_min, fog_max, 1.0 - exp(-3.0 * linear_t)), 0.0, 1.0);
        } else if (fog.curve_type == 2u) {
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
const PBR_SKELETAL_SPEC_STRENGTH: f32 = 0.45;

// Screen-space cotangent frame (`dpdx`/`dpdy`) tangent-space normal perturbation for optional
// 4K PBR normal+roughness packs (`WorldTextureQuality::Ai4kMaster` / `Ai4kNeuralPbr`).
// Inactive in strict 1:1 Vanilla PS2 / SH2:EE (which bind the 1x1 neutral `[128,128,255,255]` map).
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
    let invmax_sq = max(dot(t, t), dot(b, b));
    if (invmax_sq < 1e-10) {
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

// `pass_mode`:
// 0u = Opaque pass (`is_transparent == false`; `sh2pc.exe` `0x00500008` `ALPHATESTENABLE = 0`)
// 1u = Single-pass 4096-bucket back-to-front sorted transparent pass (`alpha_u8 >= 1`, writes depth)
// 2u = Post-depth-fog single-pass sorted transparent pass (`alpha_u8 >= 1`, writes depth, in-shader depth fog)
fn shade_skeletal_fragment(in: VertexOutput, pass_mode: u32) -> vec4<f32> {
    // Sample diffuse + optional PBR normal/roughness and screen-space derivatives unconditionally
    // in uniform control flow before any early returns so derivative evaluation satisfies strict WGSL uniformity.
    let tex_color = textureSample(diffuse_texture, diffuse_sampler, in.uv);
    let n_sample = textureSample(normal_texture, diffuse_sampler, in.uv);
    let dp1 = dpdx(in.world_pos);
    let dp2 = dpdy(in.world_pos);
    let duv1 = dpdx(in.uv);
    let duv2 = dpdy(in.uv);
    if (dot(camera.clip_plane.xyz, camera.clip_plane.xyz) > 0.0
        && dot(vec4<f32>(in.world_pos, 1.0), camera.clip_plane) < 0.0) {
        discard;
    }

    let n_len = length(in.normal);
    let raw_norm = select(vec3<f32>(0.0, -1.0, 0.0), in.normal / n_len, n_len > 1e-4);

    let to_cam = camera.cam_pos.xyz - in.world_pos;
    let cam_dist = length(to_cam);
    let view_dir = select(vec3<f32>(0.0, 0.0, 1.0), to_cam / cam_dist, cam_dist > 1e-4);

    // Orient normals toward the viewer on double-sided hair/fringe cards (`cull == 0`) while keeping
    // smooth interpolated normals intact on curved single-sided limbs (`cull == 1`).
    let geom_norm = select(raw_norm, -raw_norm, material.specular_cull.w < 0.5 && dot(raw_norm, view_dir) < 0.0);
    let has_pbr_normal = (abs(n_sample.r - 0.5) + abs(n_sample.g - 0.5) + abs(n_sample.a - 1.0)) > 0.015;
    let norm = select(
        geom_norm,
        perturb_skeletal_normal_cotangent(geom_norm, dp1, dp2, duv1, duv2, n_sample.rgb),
        has_pbr_normal,
    );

    let mat_type = u32(round(material.diffuse_mtype.w));

    // Per-pass alpha discard before shading modes so cutout/hair silhouettes match across all modes:
    // - `pass_mode == 0u` (`Opaque`): solid & PS2 specular gloss-mask submeshes (`red.mdl` `1303`,
    //   Maria's `1245` fingernails/rings, `scu.mdl` `1282`, `pap.mdl` `1293`) NEVER discard texels
    //   (`sh2pc.exe` `0x00500008` `ALPHATESTENABLE = 0`), as genuine cutout `prim` cards (`lll_jms`,
    //   `lll_mar`, `lxx_mar` hair) are promoted to `pass_mode == 1u / 2u` at mesh compilation time.
    // - `pass_mode == 1u / 2u`: transparent `tprim` and promoted cutout hair submeshes enforce exact
    //   1:1 `sh2pc.exe` `FUN_00503800` (`0x00503800`: `D3DRS_ALPHATESTENABLE = 1`,
    //   `D3DRS_ALPHAFUNC = D3DCMP_GREATER (5)`, `D3DRS_ALPHAREF = 0`, `D3DRS_ZWRITEENABLE = 1`)
    //   and `SLUS_202.28` `SortEnvPrim` (`0x00128550` / `envpacketdata$970` `0x002a9580`:
    //   `ZBUF_1.ZMSK = 0`, `ALPHA_1 = 0x44`) in a single 4096-bucket back-to-front sorted pass (`SH2-206`).
    // Two-pass 4096-bucket back-to-front sorted hair alpha partitioning (`SH2-206`, `SH2-223`):
    // - `pass_mode == 1u / 2u` (Core, `depth_write_enabled = true`): keeps dense hair strands
    //   (`tex_color.a >= 0.5`, PS2 GS `AREF = 0x80` midpoint) and writes their Z so background
    //   depth fog and 3D fog particles never bleed through hair.
    // - `pass_mode == 3u / 4u` (Fringe, `depth_write_enabled = false`): keeps outer wispy hair
    //   fringes (`PS2_ALPHA_TEST_THRESHOLD <= tex_color.a < 0.5`) without writing Z so translucent
    //   fringe triangles never hardware Z-cull denser hair cards behind them.
    if pass_mode == 1u || pass_mode == 2u {
        if tex_color.a < 0.5 {
            discard;
        }
    } else if pass_mode == 3u || pass_mode == 4u {
        if tex_color.a < PS2_ALPHA_TEST_THRESHOLD || tex_color.a >= 0.5 {
            discard;
        }
    }

    let out_alpha = select(clamp(in.color.a * tex_color.a, 0.0, 1.0), 1.0, pass_mode == 0u);

    // Inspect shading mode encoded in camera.cam_pos.w:
    // 0 = Textured (Spotlight + Ambient)
    // 1 = Untextured Clay (3-Point Studio Shading)
    // 2 = Surface Normals (RGB Vector Map)
    // 3 = Textured with 3-Point Studio Lighting (Key + Fill + Rim + Spotlight)
    let shade_mode = i32(round(camera.cam_pos.w));
    if shade_mode == 2 {
        let n_rgb = norm * 0.5 + vec3<f32>(0.5, 0.5, 0.5);
        return vec4<f32>(n_rgb, out_alpha);
    }

    // Spotlight lighting evaluation (world units are PS2 millimeters: `1000.0 == 1.0 m`)
    let light_to_frag = in.world_pos - spotlight.position.xyz;
    let dist = length(light_to_frag);
    let l_dir = select(vec3<f32>(0.0, 1.0, 0.0), light_to_frag / dist, dist > 1e-4);

    let spot_dir_len = length(spotlight.direction_inner.xyz);
    let spot_dir = select(vec3<f32>(0.0, 0.0, -1.0), spotlight.direction_inner.xyz / spot_dir_len, spot_dir_len > 1e-4);
    let inner_cos = spotlight.direction_inner.w;
    let outer_cos = spotlight.color_outer.w;

    let current_cos = dot(l_dir, spot_dir);
    // Reject fragments behind narrow pocket-flashlight emitter plane (`outer_cos >= 0`) while allowing
    // wide stage/ceiling lights (`outer_cos < 0`) to wrap smoothly across their hemisphere.
    let forward_gate = select(0.0, 1.0, current_cos > min(outer_cos, 0.0));
    let spot_cone = select(
        clamp((current_cos - outer_cos) / max(inner_cos - outer_cos, 0.0001), 0.0, 1.0) * forward_gate,
        1.0,
        inner_cos <= -0.99 && outer_cos <= -0.99
    );

    // Exact PS2 linear/hyperbolic falloff (`sh2gfw_setsp1para2LGT_blk` 0x0017ddd0 / `UpdateFParam` 0x00126170)
    let lin_atten = clamp(spotlight.ps2_falloff_params.x * dist + spotlight.ps2_falloff_params.y, 0.0, 1.0);
    let hyp_atten = clamp(spotlight.ps2_falloff_params.z / max(dist, 1e-4) + spotlight.ps2_falloff_params.w, 0.0, 1.0);
    let local_atten = select(lin_atten, hyp_atten, spotlight.fill_and_range.w > 0.5);
    let attenuation = select(local_atten, 1.0, inner_cos <= -0.99 && outer_cos <= -0.99);
    let n_dot_l = max(dot(norm, -l_dir), 0.0);
    let use_atlas_hero = shadow_atlas_u.info.z != 0u && shadow_atlas_u.info.w != 0u;
    let pcss_vis = select(
        evaluate_pcss_spotlight_visibility(in.world_pos, norm, -l_dir),
        evaluate_atlas_pcss_visibility(0u, in.world_pos, norm, -l_dir),
        use_atlas_hero,
    );

    // Character base ambient floor from `SLUS_202.28` `DrawEnvData::base_ambient` (`+0x1c0` -> `DAT_002ad900` =
    // `0x3d3851ec` = `0.045f` in `SetupDrawEnvData` `0x00251370`, `sh2gfw_setparal3LGT_blk` `0x0017d7f0` line 457,
    // `sh2gfw_setsp1para2LGT_blk` `0x0017ddd0` line 639).
    let base_ambient = vec3<f32>(0.045, 0.045, 0.045);
    var spot_diffuse = spotlight.color_outer.xyz * (n_dot_l * spot_cone * attenuation * pcss_vis);
    for (var pi: u32 = 0u; pi < 3u; pi = pi + 1u) {
        let p_dir_en = spotlight.parallel_dirs[pi];
        if (p_dir_en.w > 0.5) {
            let p_len = length(p_dir_en.xyz);
            let p_dir = select(vec3<f32>(0.0, 1.0, 0.0), p_dir_en.xyz / p_len, p_len > 1e-4);
            spot_diffuse = spot_diffuse + spotlight.parallel_colors[pi].xyz * max(dot(norm, -p_dir), 0.0);
        }
    }
    if (cluster_u.counts.y != 0u) {
        spot_diffuse = spot_diffuse + evaluate_clustered_extra_lights(
            in.clip_position.xy,
            in.view_z,
            in.world_pos,
            norm,
            norm,
            true,
        );
    } else {
        for (var pti: u32 = 0u; pti < 3u; pti = pti + 1u) {
            let pt_pos_near = spotlight.point_positions[pti];
            let pt_col_far = spotlight.point_colors[pti];
            if (pt_col_far.w > pt_pos_near.w + 1e-3) {
                let pt_vec = pt_pos_near.xyz - in.world_pos;
                let pt_dist = length(pt_vec);
                let pt_dir = select(vec3<f32>(0.0, 1.0, 0.0), pt_vec / pt_dist, pt_dist > 1e-4);
                let pt_atten = clamp((pt_col_far.w - pt_dist) / max(pt_col_far.w - pt_pos_near.w, 1e-4), 0.0, 1.0);
                spot_diffuse = spot_diffuse + pt_col_far.xyz * (max(dot(norm, pt_dir), 0.0) * pt_atten);
            }
        }
    }
    let camera_fill = vec3<f32>(spotlight.fill_and_range.x * max(dot(norm, view_dir), 0.0));
    // Gun muzzle flash ambient boost (`sh2gfw_Get_GunLight` `0x0028e290` -> `gun_light * 0.5` in
    // `spotlight.gun_and_dark_trim.x`) and `DARK_Hosei` ambient trim (`0x002ab710` = 0.5,
    // `sh2gfw_Get_DarkTrimFactor` `0x0028e350`). Although `sh2gfw_Get_JmsGunLight` (`0x0028e240`)
    // returns `gun_light + 0.075`, every caller in `SLUS_202.28` (`sh2gfw_model_light.c:574-831`)
    // and `sh2pc.exe` (`sh2pc_00500000.c:5527-5828`) immediately subtracts `0.075`, and
    // `FUN_0050dd00` (`0x0050dd00:8919-8937`) applies no `+0.075` floor to character ambient.
    let gun_boost = vec3<f32>(spotlight.gun_and_dark_trim.x);
    let dark_trim_scale = 1.0 + spotlight.gun_and_dark_trim.y * spotlight.gun_and_dark_trim.z;

    // Non-PS2 3-Point Studio Rig (Key + Warm Fill + Cool Rim) used exclusively in Model Viewer
    // inspection modes (`shade_mode == 1` clay, `shade_mode == 3` studio); inactive in Vanilla PS2 (`shade_mode == 0`).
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

    if shade_mode == 1 {
        let clay_albedo = vec3<f32>(0.76, 0.74, 0.72);
        return vec4<f32>(clay_albedo * (studio_amb + studio_direct), out_alpha);
    }

    let env_tint_rgb = select(vec3<f32>(1.0, 1.0, 1.0), spotlight.ambient_tint.xyz, spotlight.ambient_tint.w > 0.001);
    let env_ambient_scale = select(1.0, spotlight.ambient_tint.w, spotlight.ambient_tint.w > 0.001);

    // Material Type 1 (`SLUS_202.28` `DrawPart1` `0x12d934` / `MakeCalcPartPacket` `0x0012a130` /
    // `sh2pc.exe` `0x501586` & `FUN_00503800` `0x00503800`): unlit full-bright, still subject to
    // depth fog in `pass_mode == 2u` (`TransparentSortedFogged`).
    if mat_type == 1u {
        var unlit_rgb = in.color.rgb * tex_color.rgb;
        if pass_mode == 2u && shade_mode == 0 {
            unlit_rgb = apply_skeletal_depth_fog(unlit_rgb, in.view_z, env_tint_rgb);
        }
        return vec4<f32>(unlit_rgb, out_alpha);
    }

    // Exact `sh2pc.exe` `FUN_00501540` (`0x00501540` lines 1194-1199: `D3DTSS_COLOROP = D3DTOP_MODULATE [4]`,
    // `1.0x`) paired with `SLUS_202.28` `Model3UpdateGlobalAmbient` (`0x00128e70`) / `sh2pc.exe` `FUN_0050dd00`
    // (`0x0050dd00:8924-8935`, which already embeds the `2.0x` PS2 GS scale in `char_global_ambient`):
    // `oD0 = clamp(material.ambient * (char_global_ambient + gun_boost) + material.diffuse * (spot_diffuse + camera_fill), 0, 1)`.
    let mat_diffuse = material.diffuse_mtype.xyz * 2.0;
    let mat_ambient = material.ambient_shininess.xyz * 2.0;

    let legacy_game_diffuse_light = (mat_ambient * (base_ambient * env_ambient_scale * dark_trim_scale + gun_boost) + mat_diffuse * (spot_diffuse + camera_fill)) * env_tint_rgb;
    let model3_od0 = clamp(
        material.ambient_shininess.xyz * (spotlight.char_global_ambient.xyz + gun_boost)
            + material.diffuse_mtype.xyz * (spot_diffuse + camera_fill),
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    let model3_game_diffuse_light = model3_od0 * env_tint_rgb;
    let game_diffuse_light = select(
        legacy_game_diffuse_light,
        model3_game_diffuse_light,
        spotlight.char_global_ambient.w > 0.5,
    );
    let studio_diffuse_light = (mat_ambient * studio_amb + mat_diffuse * studio_direct) * env_tint_rgb;
    let total_diffuse_light = select(game_diffuse_light, studio_diffuse_light, shade_mode == 3);

    var final_rgb = total_diffuse_light * in.color.rgb * tex_color.rgb;

    // Subtle roughness-modulated PBR specular sheen when a 4K normal+roughness map is bound
    // (inactive in strict Vanilla PS2 / SH2:EE where `default_normal_view` has `has_pbr_normal == false`).
    if has_pbr_normal && mat_type != 4u {
        let smoothness = clamp(1.0 - n_sample.a, 0.0, 0.88);
        let shininess = mix(10.0, 80.0, smoothness * smoothness);
        let spec_weight = PBR_SKELETAL_SPEC_STRENGTH * smoothness * smoothness;
        let h_vec = -l_dir + view_dir;
        let h_len = length(h_vec);
        let half_dir = select(view_dir, h_vec / h_len, h_len > 1e-4);
        let spec_primary = pow(max(dot(norm, half_dir), 0.0), shininess)
            * select(0.0, 1.0, n_dot_l > 0.0);
        final_rgb = final_rgb
            + spotlight.color_outer.xyz * (spec_primary * spot_cone * attenuation * pcss_vis * spec_weight) * env_tint_rgb;
    }

    // MakeEnvironPacket (`SLUS_202.28` `0x0012cf20`, dispatched by `MakeDrawPacket` `0x0012d5a0`
    // line 672 ONLY when part header byte `+0x45` (`material._reserved.x`) != 0): optional
    // environment reflection pass projected via the `UpdateReflections` (`0x00126f90`) NHM halfway
    // axis (`spotlight.reflection_dir.xyz`). Never fires on matte or eye `mat_type == 4` submeshes
    // whose `+0x45` byte is 0 (e.g. `hhh_jms.mdl` `prim[1]` eyes).
    if material._reserved.x > 0.001 && spotlight.reflection_color.w > 0.001 {
        let env_dir = select(
            view_dir,
            normalize(spotlight.reflection_dir.xyz),
            length(spotlight.reflection_dir.xyz) > 1e-4,
        );
        let env_ref_up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(env_dir.y) > 0.99);
        let env_u_axis = normalize(cross(env_ref_up, env_dir));
        let env_v_axis = normalize(cross(env_dir, env_u_axis));
        let env_uv = clamp(vec2<f32>(0.5 * dot(norm, env_u_axis) + 0.5, 0.5 * dot(norm, env_v_axis) + 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        let env_sample = textureSampleLevel(specular_sphere_tex, specular_sphere_sampler, env_uv, 0.0).rgb;
        final_rgb = final_rgb + env_sample * spotlight.reflection_color.xyz * material.specular_cull.xyz * spotlight.reflection_color.w;
    }

    // Material Type 4 (`SLUS_202.28` `mdl_SpecularMappingMakeTexture` `0x0012f0c0`,
    // `MakeSpecularPacket` `0x0012d090`, `UpdateReflections` `0x00126f90`, `sh2gfw_Set_SpecularAlpha`
    // `0x00181be0` `ALPHA_1 = 0x58` night / `0x54` day / `sh2pc.exe` `0x00501750`):
    // 64x64 `pow(sqrt(1 - r^2), 8.0)` sphere-map lookup projected via NHM `(U, V, H)` basis.
    if mat_type == 4u {
        let spec_rgb = material.specular_cull.xyz;
        let gloss_mask = select(1.0, tex_color.a, pass_mode == 0u);

        let h_spot_raw = -l_dir + view_dir;
        let h_spot = select(view_dir, normalize(h_spot_raw), length(h_spot_raw) > 1e-4);
        let ref_up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(h_spot.y) > 0.99);
        let u_axis = normalize(cross(ref_up, h_spot));
        let v_axis = normalize(cross(h_spot, u_axis));
        let spot_spec_uv = clamp(
            vec2<f32>(0.5 * dot(norm, u_axis) + 0.5, 0.5 * dot(norm, v_axis) + 0.5),
            vec2<f32>(0.0),
            vec2<f32>(1.0),
        );
        let sphere_val = textureSampleLevel(specular_sphere_tex, specular_sphere_sampler, spot_spec_uv, 0.0).rgb;
        let spec_spot = sphere_val
            * spot_cone
            * attenuation
            * pcss_vis
            * select(0.0, 1.0, n_dot_l > 0.0)
            * spotlight.color_outer.xyz;

        // Studio inspection mode (`shade_mode == 3`) also samples the exact 64x64 sphere-map
        let h_key = normalize(key_dir + view_dir);
        let k_ref_up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(h_key.y) > 0.99);
        let k_u = normalize(cross(k_ref_up, h_key));
        let k_v = normalize(cross(h_key, k_u));
        let k_uv = clamp(vec2<f32>(0.5 * dot(norm, k_u) + 0.5, 0.5 * dot(norm, k_v) + 0.5), vec2<f32>(0.0), vec2<f32>(1.0));
        let spec_studio = textureSampleLevel(specular_sphere_tex, specular_sphere_sampler, k_uv, 0.0).rgb
            * vec3<f32>(0.90, 0.88, 0.84)
            * select(0.0, 1.0, k_ndotl > 0.0)
            + spec_spot;

        let spec_scale = select(1.0, pcss_u.params.w, pcss_u.params.w > 0.01);
        let active_spec = select(spec_spot, spec_studio, shade_mode == 3) * env_tint_rgb * spec_scale * spec_rgb;
        // Exact PS2 GS `ALPHA_1 = 0x58` (`Cs * Ad + Cd`, destination-alpha additive) from
        // `InitAllDataOne` (`SLUS_202.28` `Chacter_Draw/model3_vu1_n.c` `0x0012be90` line 93,
        // `_all_data + 0x680`) used by `MakeSpecularPacket` (`0x0012d090` line 537) for all
        // `material_type == 4` character primitives in both day and night.
        // (`sh2gfw_Set_SpecularAlpha` `0x00181be0` `0x54` lerp applies only to background `.map` `EM_env`.)
        final_rgb = final_rgb + active_spec * gloss_mask;
    }

    // SH2:EE hospital glass door flashlight specular glint (`FlashlightReflection.cpp:150, 176-178`,
    // `FlashlightReflection.h` `hospitalDoorPixelShader_stage0..3:701-721`, `SH2-103`).
    // Strictly gated on SH2:EE DXT4 tag (`material._reserved.y > 0.5`) AND runtime
    // `flashlight_reflection.y > 0.001` (`brightness_r / 7.0`) AND active spotlight.
    let is_primary_parallel = inner_cos <= -0.99 && outer_cos <= -0.99;
    let fl_rgb_sum = spotlight.color_outer.x + spotlight.color_outer.y + spotlight.color_outer.z;
    if shade_mode == 0
        && material._reserved.y > 0.5
        && spotlight.flashlight_reflection.y > 0.001
        && !is_primary_parallel
        && fl_rgb_sum > 0.001
    {
        let forward_ok = select(0.0, 1.0, current_cos > 0.0 && n_dot_l > 0.0);
        let h_vec = -l_dir + view_dir;
        let h_len = length(h_vec);
        let half_dir = select(view_dir, h_vec / h_len, h_len > 1e-4);
        let spec_lut = pow(clamp(dot(half_dir, norm), 0.0, 1.0), spotlight.flashlight_reflection.z);
        let grime_mask = clamp(1.0 - tex_color.a, 0.0, 1.0);
        let fl_mask = spot_cone * attenuation * pcss_vis * forward_ok;
        let door_spec_color = vec3<f32>(spotlight.flashlight_reflection.w * spotlight.flashlight_reflection.y);
        final_rgb = final_rgb + door_spec_color * (spec_lut * grime_mask * fl_mask) * env_tint_rgb;
    }

    // Post-depth-fog `TransparentSortedFogged` (`pass_mode == 2u`, `SH2-192`, `SH2-206`):
    // Matches `SLUS_202.28` `Model3DrawVu0Parts` (`0x0012bd50`) + `SortEnvPrim` (`0x00128550`) +
    // `sh2_Model_MakeMatrixParams` (`0x001281d0`) + `sh2gfw_Set_DepthFog` (`0x00175df0`) and
    // `sh2pc.exe` `FUN_00503800` (`0x00503800` `D3DRS_FOGENABLE = 1`): evaluate depth fog at the
    // hair fragment's own `view_z` before alpha-blending over the already-fogged background in
    // 4096-bucket back-to-front order with `depth_write_enabled = true`.
    if (pass_mode == 2u || pass_mode == 4u) && shade_mode == 0 {
        final_rgb = apply_skeletal_depth_fog(final_rgb, in.view_z, env_tint_rgb);
    }

    return vec4<f32>(final_rgb, out_alpha);
}

@fragment
fn fs_opaque(in: VertexOutput) -> @location(0) vec4<f32> {
    return shade_skeletal_fragment(in, 0u);
}

@fragment
fn fs_transparent_sorted(in: VertexOutput) -> @location(0) vec4<f32> {
    return shade_skeletal_fragment(in, 1u);
}

@fragment
fn fs_transparent_sorted_fogged(in: VertexOutput) -> @location(0) vec4<f32> {
    return shade_skeletal_fragment(in, 2u);
}

@fragment
fn fs_transparent_sorted_fringe(in: VertexOutput) -> @location(0) vec4<f32> {
    return shade_skeletal_fragment(in, 3u);
}

@fragment
fn fs_transparent_sorted_fogged_fringe(in: VertexOutput) -> @location(0) vec4<f32> {
    return shade_skeletal_fragment(in, 4u);
}
"#;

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
}
