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
    let extra_lights = evaluate_skeletal_extra_lights(
        in.clip_position.xy,
        in.view_z,
        in.world_pos,
        norm,
        view_dir,
        pbr_shininess,
        compute_pbr_spec,
    );
    let spot_diffuse =
        spotlight.color_outer.xyz * (n_dot_l * spot_cone * attenuation * pcss_vis)
        + extra_lights.diffuse;
    let pbr_extra_spec = extra_lights.pbr_spec;
    // Note: `spotlight.fill_and_range.x` (`camera_fill_k = 0.3 * s_flash_level * 0.25`) is strictly
    // a BG `.map` parallel light (`SLUS_202.28` `Programed_Light_Set` `0x0028eaf0:513` ->
    // `sh2gfw_Set_PallarelLight(..., 1)`; `sh2pc.exe` `FUN_0050ab80` `0x0050ab80:7238-7249` /
    // `0x0050b036` -> `FUN_0047b210(..., 1)`) and is NEVER applied to `Model3` character shading (`SH2-360`).
    // Gun muzzle flash on characters is strictly directional (`SLUS_202.28` `sh2gfw_set_JmsLIGHT`
    // `0x00130050` Slot 1 & `sh2gfw_set_OtherLIGHT` `0x00130710` Slot 0), never omnidirectional ambient (`SH2-439`).
    let dark_trim_scale = 1.0 + spotlight.gun_and_dark_trim.y * spotlight.gun_and_dark_trim.z;

    let studio = evaluate_studio_rig(norm, spot_diffuse);

    if shade_mode == 1 {
        let clay_albedo = vec3<f32>(0.76, 0.74, 0.72);
        return vec4<f32>(clay_albedo * (studio.amb + studio.direct), out_alpha);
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
    let studio_diffuse_light = (mat_ambient * studio.amb + mat_diffuse * studio.direct) * env_tint_rgb;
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
        let spec_primary = evaluate_skeletal_pbr_spec_term(
            spotlight.color_outer.xyz,
            -l_dir,
            norm,
            view_dir,
            n_dot_l,
            spot_cone * attenuation * pcss_vis,
            pbr_shininess,
        );
        final_rgb = final_rgb + (spec_primary + pbr_extra_spec) * (spec_weight * env_tint_rgb);
    }

    final_rgb = evaluate_environ_and_mat4_specular(EnvironSpecInput(
        final_rgb,
        norm,
        view_dir,
        tex_color.a,
        mat_type,
        pass_mode,
        shade_mode,
        env_tint_rgb,
        studio.key_dir,
        studio.k_ndotl,
        l_dir,
        inner_cos,
        outer_cos,
        current_cos,
        n_dot_l,
        spot_cone,
        attenuation,
        pcss_vis,
    ));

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
