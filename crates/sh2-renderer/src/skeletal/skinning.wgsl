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
    parallel_matrix1: array<vec4<f32>, 4>,
    char_light_flags: vec4<f32>,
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
    particle_color: vec4<f32>,
    modern_fog_params: vec4<f32>,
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
@group(0) @binding(13) var screen_shadow_tex: texture_2d<f32>;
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

// Decodes a 24-bit octahedral unit direction packed by `encode_oct24_f32` in
// `scene/skeletal_pass/helpers.rs` for `SLUS_202.28` `UpdateParallels` (`0x00126d30`) Matrix 1.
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

// `pass_mode`:
// 0u = Opaque pass (`is_transparent == false`; `SLUS_202.28` `InitEnv1` `0x002a9780`
//      `TEST_1 = 0x5000d` / `sh2pc.exe` `FUN_004ffde0` `0x004ffde0` `alpha > 0`, disabled when
//      `material._reserved.w < 0.5` for `chara_id` in `{0x0403, 0x0426, 0x0712, 0x0722}`)
// 1u = 4096-bucket back-to-front sorted transparent pass (`alpha > 0` single-pass in Vanilla PS2,
//      `alpha >= 0.5` core pass in Enhanced/4K; `depth_write_enabled = true`)
// 2u = Post-depth-fog 4096-bucket sorted transparent pass (in-shader depth fog)
// 3u = Enhanced/4K fringe pass (`PS2_ALPHA_TEST_THRESHOLD <= alpha < 0.5`, no Z-write; disabled in Vanilla PS2)
// 4u = Post-depth-fog Enhanced/4K fringe pass (in-shader depth fog; disabled in Vanilla PS2)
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

    let mat_type = u32(round(material.diffuse_mtype.w));

    // Do NOT flip vertex normals toward the viewer on double-sided cards (`cull == 0`).
    // Neither `SLUS_202.28` (`MakeCalcPartPacket` `0x0012a130`, `MakeLambertShadingPacket`
    // `0x00129a50`) nor `sh2pc.exe` (`FUN_00501540` `0x00501540`, `D3DRS_CULLMODE = D3DCULL_NONE`)
    // performs a view-dependent normal flip; flipping caused razor-sharp horizontal lighting cutoffs
    // across James/Angela/Laura/Eddie hair cards (`SH2-424`).
    // Bypass PBR normal perturbation on `mat_type == 4u` specular eye submeshes (`SH2-257`) so
    // smooth corneal curvature is preserved for `MakeSpecularPacket` (`0x0012d090`) catchlights.
    let geom_norm = raw_norm;
    let has_pbr_normal = mat_type != 4u
        && (abs(n_sample.r - 0.5) + abs(n_sample.g - 0.5) + abs(n_sample.a - 1.0)) > 0.015;
    let norm = select(
        geom_norm,
        perturb_skeletal_normal_cotangent(geom_norm, dp1, dp2, duv1, duv2, n_sample.rgb),
        has_pbr_normal,
    );

    // Vanilla PS2 (`Ps2Authentic`, `pcss_u.params.w > 0.99 || <= 0.01`):
    // - `pass_mode == 0u` (Opaque): `TEST_1 = 0x5000d` (`ATST = GREATER, AREF = 0`, `SLUS_202.28`
    //   `InitEnv1` `0x002a9780` & `sh2pc.exe` `FUN_004ffde0` `0x004ffde0`), bypassed when
    //   `material._reserved.w < 0.5` for the 4 retail alpha-test-disabled `chara_id` models.
    // - `pass_mode == 1u / 2u` (TransparentSorted): single-pass `ATST = GREATER, AREF = 0`
    //   (`sh2pc.exe` `FUN_00503800` `0x00503800`, `depth_write_enabled = true`, NO `0.5` split).
    // - `pass_mode == 3u / 4u` (Fringe): disabled in Vanilla PS2 (`SH2-348`).
    // Enhanced/4K (`EnhancedEdition` / `NativeEnhanced`): keeps the two-pass `0.5` core/fringe split
    // so 4K upscaled hair fringes blend without Z-culling denser cards behind them (`SH2-223`).
    let is_vanilla_ps2 = pcss_u.params.w > 0.99 || pcss_u.params.w <= 0.01;
    if pass_mode == 0u {
        if material._reserved.w > 0.5 && tex_color.a < PS2_ALPHA_TEST_THRESHOLD {
            discard;
        }
    } else if pass_mode == 1u || pass_mode == 2u {
        let min_alpha = select(0.5, PS2_ALPHA_TEST_THRESHOLD, is_vanilla_ps2);
        if tex_color.a < min_alpha {
            discard;
        }
    } else if pass_mode == 3u || pass_mode == 4u {
        if is_vanilla_ps2 || tex_color.a < PS2_ALPHA_TEST_THRESHOLD || tex_color.a >= 0.5 {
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
    let pbr_roughness = select(
        n_sample.a,
        mix(PBR_SKELETAL_MATTE_ROUGHNESS_MIN, 1.0, n_sample.a),
        mat_type == 2u || mat_type == 3u,
    );
    let pbr_smoothness = clamp(1.0 - pbr_roughness, 0.0, 0.88);
    let pbr_shininess = mix(10.0, 80.0, pbr_smoothness * pbr_smoothness);
    let compute_pbr_spec = has_pbr_normal && mat_type != 4u;
    var spot_diffuse = spotlight.color_outer.xyz * (n_dot_l * spot_cone * attenuation * pcss_vis);
    var pbr_extra_spec = vec3<f32>(0.0, 0.0, 0.0);
    for (var pi: u32 = 0u; pi < 3u; pi = pi + 1u) {
        let p_dir_en = spotlight.parallel_dirs[pi];
        if (p_dir_en.w > 0.5) {
            let p_len = length(p_dir_en.xyz);
            let p_dir = select(vec3<f32>(0.0, 1.0, 0.0), p_dir_en.xyz / p_len, p_len > 1e-4);
            let p_ndotl = max(dot(norm, -p_dir), 0.0);
            spot_diffuse = spot_diffuse + spotlight.parallel_colors[pi].xyz * p_ndotl;
            if (compute_pbr_spec && p_ndotl > 0.0) {
                let ph_vec = -p_dir + view_dir;
                let ph_len = length(ph_vec);
                let p_half = select(view_dir, ph_vec / ph_len, ph_len > 1e-4);
                // Clamp incident PBR specular light to [0, 1] matching `model3_od0` (`SH2-446`).
                let p_col_clamped = min(spotlight.parallel_colors[pi].xyz, vec3<f32>(1.0));
                pbr_extra_spec = pbr_extra_spec + p_col_clamped * (pow(max(dot(norm, p_half), 0.0), pbr_shininess) * p_ndotl);
            }
        }
    }
    // 2nd Parallel Light Matrix (`SLUS_202.28` `UpdateParallels` `0x00126d30`,
    // `MakeLambertShadingPacket` `0x00129a50`: up to 4 additional parallel lights, indices 3..7),
    // forwarded exclusively in per-character `skeletal_light_buffers` via dedicated
    // `spotlight.parallel_matrix1[0..4]` gated on `spotlight.char_light_flags.x > 0.5` (`SH2-443`),
    // completely decoupled from `SH2-439`'s 6-extra-lights `map_ambient_c19..c22` packing.
    let m1_count = u32(round(max(spotlight.char_light_flags.x, 0.0)));
    if m1_count > 0u {
        let n_extra = min(m1_count, 4u);
        for (var mi: u32 = 0u; mi < n_extra; mi = mi + 1u) {
            let packed = spotlight.parallel_matrix1[mi];
            if packed.w > 0.5 {
                let p_dir = decode_oct24_dir(packed.w);
                spot_diffuse = spot_diffuse + packed.xyz * max(dot(norm, -p_dir), 0.0);
            }
        }
    }
    if (cluster_u.counts.y != 0u) {
        let cl_res = evaluate_clustered_extra_lights_with_spec(
            in.clip_position.xy,
            in.view_z,
            in.world_pos,
            norm,
            norm,
            true,
            view_dir,
            pbr_shininess,
            compute_pbr_spec,
        );
        spot_diffuse = spot_diffuse + cl_res.diffuse;
        pbr_extra_spec = pbr_extra_spec + min(cl_res.specular, vec3<f32>(1.0));
    }
    // Always evaluate character-only `CharacterLightPool` / `.dds` `DemoPointLight` slots
    // (`SLUS_202.28` `sh2gfw_Get_DemoPointLight` `0x0017d680`, `sh2gfw_model_light.c:1116`).
    // `prepare_skeletal_light_slots` leaves `point_positions` zeroed during gameplay when
    // `clustered_lighting` is enabled (since `sync_clustered_lights` uploads room `draw_env`
    // point lights into `cluster_lights`), while cutscenes exclude `.dds` `DemoLightKind::Point`
    // and `draw_env` points from `cluster_lights` so there is zero double-counting (`SH2-356`).
    for (var pti: u32 = 0u; pti < 3u; pti = pti + 1u) {
        let pt_pos_near = spotlight.point_positions[pti];
        let pt_col_far = spotlight.point_colors[pti];
        if (pt_col_far.w > pt_pos_near.w + 1e-3) {
            let pt_vec = pt_pos_near.xyz - in.world_pos;
            let pt_dist = length(pt_vec);
            let pt_dir = select(vec3<f32>(0.0, 1.0, 0.0), pt_vec / pt_dist, pt_dist > 1e-4);
            let pt_atten = clamp((pt_col_far.w - pt_dist) / max(pt_col_far.w - pt_pos_near.w, 1e-4), 0.0, 1.0);
            let pt_ndotl = max(dot(norm, pt_dir), 0.0);
            spot_diffuse = spot_diffuse + pt_col_far.xyz * (pt_ndotl * pt_atten);
            if (compute_pbr_spec && pt_ndotl > 0.0 && pt_atten > 0.0) {
                let pth_vec = pt_dir + view_dir;
                let pth_len = length(pth_vec);
                let pt_half = select(view_dir, pth_vec / pth_len, pth_len > 1e-4);
                let pt_col_clamped = min(pt_col_far.xyz, vec3<f32>(1.0));
                pbr_extra_spec = pbr_extra_spec + pt_col_clamped * (pow(max(dot(norm, pt_half), 0.0), pbr_shininess) * pt_ndotl * pt_atten);
            }
        }
    }
    // Secondary character-only extra point lights 4 & 5 packed by `skeletal_pass` into unused
    // `.map` constant slots (`map_ambient_c19`/`c20` and `map_base_ambient_c21`/`c22`) when
    // `char_global_ambient.w > 1.5`, forwarding all 6 `UpdateExtras` (`0x00127360`) lights
    // (1 primary spot + 5 extra points) inside the per-character `SpotlightUniforms` block (`SH2-439`).
    if (spotlight.char_global_ambient.w > 1.5) {
        let pt3_pos_near = spotlight.map_ambient_c19;
        let pt3_col_far = spotlight.map_base_color_c20;
        if (pt3_col_far.w > pt3_pos_near.w + 1e-3) {
            let pt_vec = pt3_pos_near.xyz - in.world_pos;
            let pt_dist = length(pt_vec);
            let pt_dir = select(vec3<f32>(0.0, 1.0, 0.0), pt_vec / pt_dist, pt_dist > 1e-4);
            let pt_atten = clamp((pt3_col_far.w - pt_dist) / max(pt3_col_far.w - pt3_pos_near.w, 1e-4), 0.0, 1.0);
            spot_diffuse = spot_diffuse + pt3_col_far.xyz * (max(dot(norm, pt_dir), 0.0) * pt_atten);
        }
        let pt4_pos_near = spotlight.map_base_ambient_c21;
        let pt4_col_far = spotlight.map_vertex_ambient_c22;
        if (pt4_col_far.w > pt4_pos_near.w + 1e-3) {
            let pt_vec = pt4_pos_near.xyz - in.world_pos;
            let pt_dist = length(pt_vec);
            let pt_dir = select(vec3<f32>(0.0, 1.0, 0.0), pt_vec / pt_dist, pt_dist > 1e-4);
            let pt_atten = clamp((pt4_col_far.w - pt_dist) / max(pt4_col_far.w - pt4_pos_near.w, 1e-4), 0.0, 1.0);
            spot_diffuse = spot_diffuse + pt4_col_far.xyz * (max(dot(norm, pt_dir), 0.0) * pt_atten);
        }
    }
    // Note: `spotlight.fill_and_range.x` (`camera_fill_k = 0.3 * s_flash_level * 0.25`) is strictly
    // a BG `.map` parallel light (`SLUS_202.28` `Programed_Light_Set` `0x0028eaf0:513` ->
    // `sh2gfw_Set_PallarelLight(..., 1)`; `sh2pc.exe` `FUN_0050ab80` `0x0050ab80:7238-7249` /
    // `0x0050b036` -> `FUN_0047b210(..., 1)`) and is NEVER applied to `Model3` character shading (`SH2-360`).
    // Gun muzzle flash on characters is strictly directional (`SLUS_202.28` `sh2gfw_set_JmsLIGHT`
    // `0x00130050` Slot 1 & `sh2gfw_set_OtherLIGHT` `0x00130710` Slot 0), never omnidirectional ambient (`SH2-439`).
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

    // Material Type 1 (`SLUS_202.28` `MakeCalcPartPacket` `0x0012a130`, `model3_vu0_n.c:488-496`
    // vs `sh2pc.exe` `FUN_00501540` `0x00501540:1024-1027` & `0x0050190b..0x00501946`):
    // - PS2 baseline (`Ps2Authentic` / `NativeEnhanced`, `spotlight.char_light_flags.y < 0.5`):
    //   modulates unlit skeletal parts by `part + 0x60` (`material.diffuse_mtype.rgb`), falling
    //   back to `vec3<f32>(1.0)` when all diffuse channels are zero/uninitialized (e.g. `c1b.mdl`).
    // - Retail PC (`EnhancedEdition`, `spotlight.char_light_flags.y >= 0.5`): uses `1.0`
    //   (`D3DTOP_SELECTARG1` pure texture, `FUN_00501540:1144-1169`).
    if mat_type == 1u {
        let has_diffuse = (material.diffuse_mtype.r + material.diffuse_mtype.g + material.diffuse_mtype.b) > 1e-4;
        let ps2_mat1_diffuse = select(vec3<f32>(1.0), material.diffuse_mtype.rgb, has_diffuse);
        let is_retail_pc_ee = spotlight.char_light_flags.y >= 0.5;
        let mat1_tint = select(ps2_mat1_diffuse, vec3<f32>(1.0), is_retail_pc_ee);
        var unlit_rgb = in.color.rgb * tex_color.rgb * mat1_tint;
        if (pass_mode == 2u || pass_mode == 4u) && shade_mode == 0 {
            let fog_dist = select(in.view_z, length(in.world_pos - camera.cam_pos.xyz), (fog.curve_type & 0x100u) != 0u);
            unlit_rgb = apply_skeletal_depth_fog(unlit_rgb, fog_dist, env_tint_rgb);
        }
        return vec4<f32>(unlit_rgb, out_alpha);
    }

    // Exact `sh2pc.exe` `FUN_00501540` (`0x00501540` lines 1194-1199: `D3DTSS_COLOROP = D3DTOP_MODULATE [4]`,
    // `1.0x`) paired with `SLUS_202.28` `Model3UpdateGlobalAmbient` (`0x00128e70`) / `sh2pc.exe` `FUN_0050dd00`
    // (`0x0050dd00:8924-8935`, which already embeds the `2.0x` PS2 GS scale in `char_global_ambient`):
    // `oD0 = clamp(material.ambient * (char_global_ambient * env_ambient_scale) + material.diffuse * spot_diffuse, 0, 1)`
    // (`env_ambient_scale` applies Rm 307 Closet Cutscene `0.0625` and Rm 205 reveal scale to characters, `SH2-439`).
    let mat_diffuse = material.diffuse_mtype.xyz * 2.0;
    let mat_ambient = material.ambient_shininess.xyz * 2.0;

    let legacy_game_diffuse_light = (mat_ambient * (base_ambient * env_ambient_scale * dark_trim_scale) + mat_diffuse * spot_diffuse) * env_tint_rgb;
    let model3_od0 = clamp(
        material.ambient_shininess.xyz * (spotlight.char_global_ambient.xyz * env_ambient_scale)
            + material.diffuse_mtype.xyz * spot_diffuse,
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

    // Subtle dielectric roughness-modulated PBR specular sheen when a 4K normal+roughness map is bound
    // (inactive in strict Vanilla PS2 / SH2:EE where `default_normal_view` has `has_pbr_normal == false`).
    // Clamps incident light to [0, 1] matching `model3_od0`, applies roughness-aware Schlick Fresnel
    // from dielectric F0 = 0.04, and enforces a matte floor on `mat_type == 2u || 3u` Lambert (`SH2-446`).
    if compute_pbr_spec {
        let n_dot_v = max(dot(norm, view_dir), 0.0);
        let fresnel_grazing = max(pbr_smoothness, PBR_SKELETAL_SPEC_STRENGTH);
        let pbr_fresnel = PBR_SKELETAL_SPEC_STRENGTH
            + (fresnel_grazing - PBR_SKELETAL_SPEC_STRENGTH) * pow(1.0 - n_dot_v, 5.0);
        let spec_norm = (pbr_shininess + 8.0) * 0.125;
        let spec_weight = pbr_fresnel * pbr_smoothness * spec_norm;
        let h_vec = -l_dir + view_dir;
        let h_len = length(h_vec);
        let half_dir = select(view_dir, h_vec / h_len, h_len > 1e-4);
        let spec_primary = pow(max(dot(norm, half_dir), 0.0), pbr_shininess) * n_dot_l;
        let spot_col_clamped = min(spotlight.color_outer.xyz, vec3<f32>(1.0));
        final_rgb = final_rgb
            + (spot_col_clamped * (spec_primary * spot_cone * attenuation * pcss_vis) + pbr_extra_spec)
            * (spec_weight * env_tint_rgb);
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
    // `MakeSpecularPacket` `0x0012d090`, `UpdateReflections` `0x00126f90`, `MakeData1` `0x0012c300:268-281`;
    // `sh2pc.exe` `FUN_00501540` `0x00501771..0x00501800`):
    // 64x64 `pow(sqrt(1 - r^2), 8.0)` sphere-map lookup projected via the `UpdateReflections`
    // NHM `(U, V, H)` basis (`spotlight.reflection_dir.xyz`) and colored by `LightGetReflectionColor`
    // (`spotlight.reflection_color.xyz`), scaled by raw `ModelPrimitive::specular_scale`
    // (`material.ambient_shininess.w`, e.g. `3.25` on James's eyes `hhh_jms.mdl` `prim[1]`) and
    // gated on `dot(norm, H) > 0.0` (`SH2-257`, `SH2-439`).
    if mat_type == 4u {
        let spec_rgb = material.specular_cull.xyz;
        let gloss_mask = select(1.0, tex_color.a, pass_mode == 0u);
        let uv_scale = select(0.5, material.ambient_shininess.w, material.ambient_shininess.w > 0.0);

        let h_refl = select(
            view_dir,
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
        let h_key = normalize(key_dir + view_dir);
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
            * select(0.0, 1.0, k_ndotl > 0.0 && dot(norm, h_key) > 0.0)
            + spec_refl;

        // SH2:EE `SpecularFix` (`Patches/Specular.cpp:68-100`):
        // - `Ps2Authentic` sets `pcss_u.params.w == 1.0` -> `spec_scale = 1.0` (strict 1:1 PS2).
        // - `EnhancedEdition` / `NativeEnhanced` sets `pcss_u.params.w < 0.99` -> use per-model/
        //   per-material `material._reserved.z` (`1.0` on Maria's eyes `_mar` mat 3 / `dmr` mat 1,
        //   `0.5` on other character materials).
        let per_mat_spec = select(pcss_u.params.w, material._reserved.z, material._reserved.z > 0.01);
        let spec_scale = select(1.0, select(per_mat_spec, 1.0, pcss_u.params.w > 0.99), pcss_u.params.w > 0.01);
        let active_spec = select(spec_refl, spec_studio, shade_mode == 3) * env_tint_rgb * spec_scale * spec_rgb;
        // Exact PS2 GS `ALPHA_1 = 0x58` (`Cs * Ad + Cd`, destination-alpha additive) from
        // `InitAllDataOne` (`SLUS_202.28` `Chacter_Draw/model3_vu1_n.c` `0x0012be90` line 93,
        // `_all_data + 0x680`) used by `MakeSpecularPacket` (`0x0012d090` line 537) for all
        // `material_type == 4` character primitives in both day and night.
        final_rgb = final_rgb + active_spec * gloss_mask;
    }

    // SH2:EE hospital glass door flashlight specular glint (`FlashlightReflection.cpp:150, 176-178`,
    // `FlashlightReflection.h` `hospitalDoorPixelShader_stage0..3:701-721`, `SH2-103`).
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

    // Post-depth-fog `TransparentSortedFogged` / `TransparentSortedFoggedFringe` (`pass_mode == 2u || 4u`, `SH2-192`, `SH2-206`):
    // Apply depth fog first, then Pass 1.5/1.5b screen-space shadow darkening AFTER depth fog when
    // `apply_to_skeletal` (`shadow.b > 0.5`, i.e. `Check_DrawOrder == CharacterBeforeShadow`),
    // matching Pass 1 opaque hair caps composited onto `fog_color_view` after `FogComputePipeline`
    // (`SLUS_202.28` `Draw_Character_And_Shadow` `0x001a0500`, `SH2-442`).
    if (pass_mode == 2u || pass_mode == 4u) && shade_mode == 0 {
        let fog_dist = select(in.view_z, length(in.world_pos - camera.cam_pos.xyz), (fog.curve_type & 0x100u) != 0u);
        final_rgb = apply_skeletal_depth_fog(final_rgb, fog_dist, env_tint_rgb);
        let s_dims = textureDimensions(screen_shadow_tex);
        if (s_dims.x > 1u && s_dims.y > 1u) {
            let s_coord = clamp(vec2<i32>(in.clip_position.xy), vec2<i32>(0), vec2<i32>(s_dims) - vec2<i32>(1));
            let shadow = textureLoad(screen_shadow_tex, s_coord, 0);
            if (shadow.r > 0.001 && shadow.b > 0.5) {
                final_rgb = select(
                    final_rgb * (1.0 - shadow.r),
                    max(final_rgb - vec3<f32>(shadow.r), vec3<f32>(0.0)),
                    shadow.g > 0.5,
                );
            }
        }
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
