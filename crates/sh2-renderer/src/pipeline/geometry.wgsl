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

struct MapFogUniforms {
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
@group(0) @binding(6) var<uniform> fog: MapFogUniforms;
@group(0) @binding(7) var<uniform> cluster_u: ClusterGridUniforms;
@group(0) @binding(8) var<storage, read> cluster_lights: array<GpuClusterLight>;
@group(0) @binding(9) var<storage, read> cluster_grid: array<ClusterGridCellGpu>;
@group(0) @binding(10) var<uniform> shadow_atlas_u: ShadowAtlasUniforms;
@group(0) @binding(11) var shadow_atlas_tex: texture_depth_2d;
@group(0) @binding(12) var<storage, read> cluster_light_indices: array<u32>;
@group(0) @binding(13) var screen_shadow_tex: texture_2d<f32>;

@group(1) @binding(0) var diffuse_texture: texture_2d<f32>;
@group(1) @binding(1) var diffuse_sampler: sampler;
@group(1) @binding(2) var normal_texture: texture_2d<f32>;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) shader_mode: u32,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    // Centroid interpolation prevents MSAA sample UV extrapolation outside `[0, 1]` at
    // partially-covered polygon edges (eliminating repeat-wrap dotted borders around `ca11`
    // pine branch cards under 4x/8x MSAA while remaining 100% identical at 1x Vanilla PS2; `SH2-433`).
    @location(2) @interpolate(perspective, centroid) uv: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) @interpolate(flat) shader_mode: u32,
};

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.world_pos = in.position;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.normal = in.normal;
    out.uv = in.uv;
    out.color = in.color;
    out.shader_mode = in.shader_mode;
    return out;
}

// World PBR normal-perturbation & Toksvig specular AA helpers live in `pbr_world.wgsl`
// (concatenated in `GeometryPipeline::new_with_msaa`). Strictly inactive in Vanilla PS2 / SH2:EE
// where `default_normal_view` binds `[128, 128, 255, 255]` and `has_pbr_normal == false`.

fn eval_coupled_fog_rgb() -> vec3<f32> {
    let env_tint = select(vec3<f32>(1.0), spotlight.ambient_tint.xyz, spotlight.ambient_tint.w > 0.001);
    return mix(
        fog.fog_color.rgb,
        fog.fog_color.rgb * env_tint,
        clamp(fog.ambient_fog_coupling, 0.0, 1.0),
    );
}

struct ShadedGeometry {
    rgb: vec3<f32>,
    out_alpha: f32,
    tex_alpha: f32,
    tex_alpha_fw: f32,
};

fn shade_geometry_fragment_ex(in: VertexOutput) -> ShadedGeometry {
    // Sample diffuse + optional PBR normal/roughness and screen-space derivatives in uniform
    // control flow before any alpha-test or clip-plane discard.
    // Exact PS2/PC alpha-test (`SLUS_202.28` `shGs_InitDefaultRegsEnv` `0x001909e0` & `InitEnv1`
    // GIF packet `0x002a9780`: `TEST_1 = 0x5000d` -> `ATE = 1`, `ATST = 6 (GREATER)`, `AREF = 0`,
    // `AFAIL = 0 (KEEP)`; `sh2pc.exe` `FUN_005b4cc0` `0x005b4cc0` & `FUN_00503800` `0x00503800`:
    // `D3DRS_ALPHATESTENABLE = 1`, `D3DRS_ALPHAFUNC = 5 (D3DCMP_GREATER)`, `D3DRS_ALPHAREF = 0`):
    // discard quantized 8-bit `alpha == 0`. Backface culling is performed in hardware via
    // `PrimitiveState { front_face: Ccw, cull_mode: Some(Face::Back) }` (`D3DRS_CULLMODE = 2`).
    let tex_color = textureSample(diffuse_texture, diffuse_sampler, in.uv);
    let tex_alpha_fw = fwidth(tex_color.a);
    let n_sample = textureSample(normal_texture, diffuse_sampler, in.uv);
    let dp1 = dpdx(in.world_pos);
    let dp2 = dpdy(in.world_pos);
    let duv1 = dpdx(in.uv);
    let duv2 = dpdy(in.uv);
    let n_len = length(in.normal);
    let has_normal = n_len > 1e-4;
    let geom_norm = select(vec3<f32>(0.0, 1.0, 0.0), in.normal / n_len, has_normal);
    let has_pbr_normal = has_normal
        && (abs(n_sample.r - 0.5) + abs(n_sample.g - 0.5) + abs(n_sample.a - 1.0)) > 0.015;
    let norm = select(
        geom_norm,
        perturb_normal_cotangent(geom_norm, dp1, dp2, duv1, duv2, n_sample.rgb),
        has_pbr_normal,
    );
    let norm_dx = dpdx(norm);
    let norm_dy = dpdy(norm);
    if (dot(camera.clip_plane.xyz, camera.clip_plane.xyz) > 0.0
        && dot(vec4<f32>(in.world_pos, 1.0), camera.clip_plane) < 0.0) {
        discard;
    }
    let out_alpha = in.color.a * tex_color.a;
    if (out_alpha < (0.5 / 255.0)) {
        discard;
    }

    // Ambient floor from `SLUS_202.28` `DrawEnvData::base_ambient` (`+0x1c0` -> `DAT_002ad900` = `0x3d3851ec` = `0.045f`
    // in `SetupDrawEnvData` `0x00251370`, `sh2gfw_setparal3LGT_blk` `0x0017d7f0`, `sh2gfw_setsp1para2LGT_blk` `0x0017ddd0`).
    // Pre-lit skybox/vista geometry (`stride == 0x14`, `has_normal == false`) uses `0.045 * 4.0 = 0.18`
    // (`PS2_VU1_WORLD_LIGHT_SCALE = 0x40800000 = 4.0f` in `0x0017d7f0` / `0x0017ddd0`).
    let base_ambient = select(vec3<f32>(0.18, 0.18, 0.18), vec3<f32>(0.045, 0.045, 0.045), has_normal);

    // Dynamic Spotlight calculation matching dbg_spotL_ctl
    let light_to_frag = in.world_pos - spotlight.position.xyz;
    let dist = length(light_to_frag);
    let l_dir = normalize(light_to_frag);
    let spot_dir = normalize(spotlight.direction_inner.xyz);
    let cos_theta = dot(l_dir, spot_dir);

    let inner_cos = spotlight.direction_inner.w;
    let outer_cos = spotlight.color_outer.w;
    let spot_intensity = select(
        clamp((cos_theta - outer_cos) / max(inner_cos - outer_cos, 0.0001), 0.0, 1.0),
        1.0,
        inner_cos <= -0.99 && outer_cos <= -0.99,
    );

    // Exact PS2 distance attenuation (`sh2gfw_setsp1para2LGT_blk` 0x0017ddd0 / `UpdateFParam` 0x00126170):
    // Linear: clamp(fa * dist + fb, 0.0, 1.0); Hyperbolic: clamp(h_fa / dist + h_fb, 0.0, 1.0).
    // Parallel directional lights (`inner_cos <= -0.99 && outer_cos <= -0.99`, `sh2gfw_setparal3LGT_blk`
    // at `SLUS_202.28` `0x0017d7f0`) have no distance falloff.
    let lin_atten = clamp(spotlight.ps2_falloff_params.x * dist + spotlight.ps2_falloff_params.y, 0.0, 1.0);
    let hyp_atten = clamp(spotlight.ps2_falloff_params.z / max(dist, 1e-4) + spotlight.ps2_falloff_params.w, 0.0, 1.0);
    let local_atten = select(lin_atten, hyp_atten, spotlight.fill_and_range.w > 0.5);
    let atten = select(local_atten, 1.0, inner_cos <= -0.99 && outer_cos <= -0.99);
    let n_dot_l = max(0.0, dot(norm, -l_dir));
    let use_atlas_hero = shadow_atlas_u.info.z != 0u && shadow_atlas_u.info.w != 0u;
    let pcss_vis = select(
        evaluate_pcss_spotlight_visibility(in.world_pos, geom_norm, -l_dir),
        evaluate_atlas_pcss_visibility(0u, in.world_pos, geom_norm, -l_dir),
        use_atlas_hero,
    );
    let is_primary_parallel = inner_cos <= -0.99 && outer_cos <= -0.99;
    let primary_diffuse = spotlight.color_outer.xyz * (n_dot_l * spot_intensity * atten * pcss_vis);
    var diffuse = primary_diffuse;

    // Camera view direction (needed for camera fill, PBR specular, and SH2:EE grime glint).
    let cam_vec = camera.cam_pos.xyz - in.world_pos;
    let cam_len = length(cam_vec);
    let view_dir = select(vec3<f32>(0.0, 0.0, 1.0), cam_vec / cam_len, cam_len > 1e-4);

    // Precompute PBR smoothness/shininess + Toksvig normal-variance specular AA under
    // `has_pbr_normal` (before `base_shader_mode` is in scope); its output (`pbr_spec`) is strictly
    // gated on `has_pbr_normal && base_shader_mode != 0u && base_shader_mode != 3u` under
    // `shade_mode == 0 && spotlight.map_ambient_c19.w > 0.5`. Note: `dpdx(norm)`/`dpdy(norm)` run
    // unconditionally above in uniform control flow for valid WGSL derivatives.
    let pbr_smoothness = clamp(1.0 - n_sample.a, 0.0, 0.90);
    let pbr_shininess_base = mix(10.0, 96.0, pbr_smoothness * pbr_smoothness);
    var spec_aa = SpecularAaResult(pbr_shininess_base, 1.0);
    if (has_pbr_normal) {
        spec_aa = apply_toksvig_specular_aa(pbr_shininess_base, norm_dx, norm_dy);
    }
    let pbr_shininess = spec_aa.shininess;

    // Auxiliary parallel directional lights (`sh2gfw_setparal3LGT_blk` 0x0017d7f0: 3 parallel lights;
    // `sh2gfw_setsp1para2LGT_blk` 0x0017ddd0: 2 parallel lights in slots 1..2).
    var aux_parallel_diffuse = vec3<f32>(0.0, 0.0, 0.0);
    var aux_parallel_spec = vec3<f32>(0.0, 0.0, 0.0);
    for (var pi: u32 = 0u; pi < 3u; pi = pi + 1u) {
        let p_dir_en = spotlight.parallel_dirs[pi];
        if (p_dir_en.w > 0.5) {
            let p_len = length(p_dir_en.xyz);
            let p_dir = select(vec3<f32>(0.0, 1.0, 0.0), p_dir_en.xyz / p_len, p_len > 1e-4);
            let p_ndotl = select(1.0, max(dot(norm, -p_dir), 0.0), has_normal);
            aux_parallel_diffuse = aux_parallel_diffuse + spotlight.parallel_colors[pi].xyz * p_ndotl;
            if (has_pbr_normal && p_ndotl > 0.0) {
                let ph_vec = -p_dir + view_dir;
                let ph_len = length(ph_vec);
                let p_half = select(view_dir, ph_vec / ph_len, ph_len > 1e-4);
                let p_spec = pow(max(dot(norm, p_half), 0.0), pbr_shininess);
                aux_parallel_spec = aux_parallel_spec + spotlight.parallel_colors[pi].xyz * p_spec;
            }
        }
    }
    diffuse = diffuse + aux_parallel_diffuse;

    // Clustered Forward+ multi-light grid (`SH2-11`, gated by `cluster_u.counts.y != 0u`).
    // In Vanilla PS2 / EnhancedEdition (`cluster_u.counts.y == 0u`), BG `.map` geometry NEVER
    // evaluates character-only `spotlight.point_positions` (`SLUS_202.28` `sh2gfw_LightSet_ForBG`
    // `0x0017daf0` & `sh2pc.exe` `FUN_0047b3c0` `0x0047b3c0` never call `sh2gfw_Get_DemoPointLight`
    // `0x0017d680`, which is character-only in `Chacter_Draw/sh2gfw_model_light.c:1116`, `SH2-356`).
    var point_diffuse = vec3<f32>(0.0, 0.0, 0.0);
    var clustered_spec = vec3<f32>(0.0, 0.0, 0.0);
    if (cluster_u.counts.y != 0u) {
        let frag_view_z = 1.0 / max(in.clip_position.w, 1e-6);
        let cl_res = evaluate_clustered_extra_lights_with_spec(
            in.clip_position.xy,
            frag_view_z,
            in.world_pos,
            norm,
            geom_norm,
            has_normal,
            view_dir,
            pbr_shininess,
            has_pbr_normal,
            false,
        );
        point_diffuse = cl_res.diffuse;
        clustered_spec = cl_res.specular;
    }
    diffuse = diffuse + point_diffuse;

    // Authentic camera view-space directional fill light (`sh2pc.exe` `0x50b036`, `k = 0.3 * s_flash_level * 0.25`)
    let cam_fill_ndotl = select(1.0, max(dot(norm, view_dir), 0.0), has_normal);
    let camera_fill = vec3<f32>(spotlight.fill_and_range.x * cam_fill_ndotl);

    // Gun muzzle flash ambient boost (`(sh2gfw_Get_GunLight() * 2.0) / 4.0 = gun_light * 0.5` in
    // 1.0-normalized ambient space, factoring out `4.0` VU1 ambient scale in `0x0017d7f0` / `0x0017ddd0`)
    // and `DARK_Hosei` ambient trim (`0x002ab710` = 0.5, `sh2gfw_Get_DarkTrimFactor` 0x0028e350).
    let gun_boost = vec3<f32>(spotlight.gun_and_dark_trim.x);
    let dark_trim_scale = 1.0 + spotlight.gun_and_dark_trim.y * spotlight.gun_and_dark_trim.z;

    // `shade_mode >= 1` is exclusively the non-PS2 Model Viewer / Studio inspection rig;
    // Vanilla PS2 gameplay (`shade_mode == 0`) uses exact `sh2pc.exe` `VS[1..8]` (`0x008ef230..0x008efb68`).
    let shade_mode = i32(round(camera.cam_pos.w));
    let env_tint_rgb = select(vec3<f32>(1.0, 1.0, 1.0), spotlight.ambient_tint.xyz, spotlight.ambient_tint.w > 0.001);

    if (shade_mode == 0 && spotlight.map_ambient_c19.w > 0.5) {
        // Exact `sh2pc.exe` `.map` `VS[1..8]` (`0x008ef230..0x008efb68`) + `FUN_005b2d40` (`D3DTOP_MODULATE`):
        // - Parallel, `.dds` cutscene spotlight, BG fake spotlight, & clustered extra light colors
        //   are scaled by `4.0 * DAT_007f4120[0xc] = 0.25` (`FUN_0047a420:8121-8125`, `oD0 = 2.0 * 0.25 = 0.5x`),
        //   while characters in `skinning.wgsl` consume all lights at `1.0x` (`SH2-412`).
        // - James's pre-scaled pocket flashlight (`map_vertex_ambient_c22.w > 0.5`, from
        //   `evaluate_ps2_flashlight_rgb` embedding `2.0 * fl_mul * 0.0625`) uses `0.5` to invert `2.0 * r3`.
        let base_shader_mode = in.shader_mode & 0xffu;
        let is_dxt4_grime_glass = (in.shader_mode & 0x100u) != 0u;
        let primary_bg_scale = select(
            0.25,
            0.5,
            !is_primary_parallel && spotlight.map_vertex_ambient_c22.w > 0.5,
        );
        let bg_primary = primary_diffuse * primary_bg_scale;
        let bg_diffuse = bg_primary + (aux_parallel_diffuse + point_diffuse) * 0.25;
        var od0: vec3<f32>;
        if (base_shader_mode == 0u) {
            // `VS[1]` (`0x008ef700`) / `VS[3]` (`0x008ef880`): unlit fullbright `mov oD0, c14.wwww` (`1.0`).
            od0 = vec3<f32>(1.0, 1.0, 1.0);
        } else if (base_shader_mode == 3u || !has_normal) {
            // `VS[2]` (`0x008ef7c0`) / `VS[4]` (`0x008ef940`): unlit pre-lit vertex color `mov oD0, v5`.
            // SH2:EE `HalogenLightFix` (`Patches/LightingPatch.cpp`, `HALOGEN_FULLBRIGHT_ROOMS`):
            // when `map_base_color_c20.w > 0.5` in Enhanced/Native modes, render mode-3 fixtures fullbright.
            let halogen_fb = base_shader_mode == 3u && spotlight.map_base_color_c20.w > 0.5;
            od0 = select(in.color.rgb, vec3<f32>(1.0, 1.0, 1.0), halogen_fb);
        } else if (base_shader_mode == 1u || base_shader_mode == 2u || base_shader_mode == 6u) {
            // `VS[5]` (`0x008ef230`) / `VS[7]` (`0x008efa10`): `r3 = (diffuse + c19) * c26`, `oD0 = clamp(2.0 * r3, 0, 1)`.
            // `camera_fill` (`0.3 * flash_level * 0.25 = 0.075 * flash_level`) is already in `bg_diffuse`
            // space (`0.25x`), so `2.0 * r3` yields exact `0.15 * flash_level` (no double-halving; `SH2-441`).
            let r3 = (bg_diffuse + camera_fill + spotlight.map_ambient_c19.xyz) * in.color.rgb;
            od0 = clamp(r3 * 2.0, vec3<f32>(0.0), vec3<f32>(1.0));
        } else {
            // `VS[6]` (`0x008ef490`) / `VS[8]` (`0x008efb68`, modes `4, 5, 7`):
            // `r3 = (diffuse + c21) * c20 + v5 * c22`, `oD0 = clamp(2.0 * r3, 0, 1)`.
            // `camera_fill` belongs to `diffuse` inside `* c20` (`Programed_Light_Set` `0x0028eaf0`
            // slot 1 parallel light -> `bg_diffuse`, `SH2-441`).
            // Opt-in `native-upgrade` decoupling (`SH2-511`, `char_light_flags.w > 0.5`, BG-only;
            // leaves `.z` free for `SH2-513` `is_reflected_clustered`): bypasses baked per-vertex
            // radiance `v5 * c22` while keeping `c26` intact on modes `{1, 2, 6}`. Strictly `0.0` in
            // `Ps2Authentic`, `Sh2ee`, and default `NativeEnhanced`.
            let decouple_baked_v5 = spotlight.char_light_flags.w > 0.5;
            let baked_v5_term = select(
                in.color.rgb * spotlight.map_vertex_ambient_c22.xyz,
                vec3<f32>(0.0, 0.0, 0.0),
                decouple_baked_v5,
            );
            let r3 = (bg_diffuse + camera_fill + spotlight.map_base_ambient_c21.xyz)
                * spotlight.map_base_color_c20.xyz
                + baked_v5_term;
            od0 = clamp(r3 * 2.0, vec3<f32>(0.0), vec3<f32>(1.0));
        }
        var pbr_spec = vec3<f32>(0.0, 0.0, 0.0);
        if (has_pbr_normal && base_shader_mode != 0u && base_shader_mode != 3u) {
            let fresnel = 1.0 + 0.5 * pow(1.0 - max(dot(norm, view_dir), 0.0), 3.0);
            let spec_weight = PBR_WORLD_SPEC_STRENGTH * pbr_smoothness * pbr_smoothness * fresnel * spec_aa.weight_scale;
            let h_vec = -l_dir + view_dir;
            let h_len = length(h_vec);
            let half_dir = select(view_dir, h_vec / h_len, h_len > 1e-4);
            let spec_primary = pow(max(dot(norm, half_dir), 0.0), pbr_shininess)
                * select(0.0, 1.0, n_dot_l > 0.0);
            // Scale PBR specular by `primary_bg_scale` (`0.5` for James's pre-scaled flashlight,
            // `0.25` for parallel/cutscene/BG lights) and include aux parallel + clustered extra
            // lights so 4K PBR specular responds smoothly when the flashlight is off (`SH2-442`).
            pbr_spec = spotlight.color_outer.xyz * (primary_bg_scale * spec_primary * spot_intensity * atten * pcss_vis * spec_weight)
                + (aux_parallel_spec + clustered_spec) * (0.25 * spec_weight);
        }
        // SH2:EE grimy window flashlight specular glint (`FlashlightReflection.cpp:19-20, 98`,
        // `FlashlightReflection.h` `windowVertexShader` / `windowPixelShader:217-249`, `SH2-103`).
        // Strictly gated on SH2:EE DXT4 tag (`0x100`) AND runtime `flashlight_reflection.x > 0.5`
        // AND active spotlight (`!is_primary_parallel`), leaving Vanilla PS2 100% untouched.
        var grime_spec = vec3<f32>(0.0, 0.0, 0.0);
        let fl_rgb_sum = spotlight.color_outer.x + spotlight.color_outer.y + spotlight.color_outer.z;
        if (is_dxt4_grime_glass
            && spotlight.flashlight_reflection.x > 0.5
            && !is_primary_parallel
            && has_normal
            && fl_rgb_sum > 0.001)
        {
            let forward_ok = select(0.0, 1.0, dot(light_to_frag, spot_dir) > 0.0 && n_dot_l > 0.0);
            let h_vec = -l_dir + view_dir;
            let h_len = length(h_vec);
            let half_dir = select(view_dir, h_vec / h_len, h_len > 1e-4);
            let spec_lut = pow(clamp(dot(half_dir, norm), 0.0, 1.0), spotlight.flashlight_reflection.z);
            let grime_mask = clamp(1.0 - tex_color.a, 0.0, 1.0);
            let fl_mask = spot_intensity * atten * pcss_vis * forward_ok;
            grime_spec = vec3<f32>(spotlight.flashlight_reflection.w)
                * (spec_lut * grime_mask * fl_mask * 2.0);
        }
        return ShadedGeometry(
            (tex_color.rgb * od0 + pbr_spec + grime_spec) * env_tint_rgb,
            out_alpha,
            tex_color.a,
            tex_alpha_fw,
        );
    }

    let studio_ambient = select(base_ambient, vec3<f32>(0.22, 0.23, 0.25), shade_mode >= 1);
    let env_ambient_scale = select(1.0, spotlight.ambient_tint.w, spotlight.ambient_tint.w > 0.001);
    let lit_color = in.color.rgb * tex_color.rgb * (studio_ambient * env_tint_rgb * env_ambient_scale * dark_trim_scale + gun_boost + camera_fill * env_tint_rgb + diffuse * env_tint_rgb);
    return ShadedGeometry(lit_color, out_alpha, tex_color.a, tex_alpha_fw);
}

fn shade_geometry_fragment(in: VertexOutput) -> vec4<f32> {
    let s = shade_geometry_fragment_ex(in);
    return vec4<f32>(s.rgb, s.out_alpha);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return shade_geometry_fragment(in);
}

// Opaque geometry entry point (`BlendState::REPLACE`): all `.map` batches in `sh2pc.exe`
// (`VS[1]` `0x008ef700`, `VS[2]` `0x008ef7c0`, `VS[3]` `0x008ef880`, `VS[4]` `0x008ef940`)
// compute `mad oFog.x (0xc0010001), c23.y, r11.x, c23.x` with `D3DRS_FOGENABLE (0x1c) = 1`
// (`FUN_005b4cc0` `0x005b4cc0`), including `stride == 0x14` Toluca Lake & distant hills (`ob01.map`).
@fragment
fn fs_opaque(in: VertexOutput) -> @location(0) vec4<f32> {
    let shaded = shade_geometry_fragment(in);
    return vec4<f32>(shaded.rgb, 1.0);
}

// Opt-in 4x/8x MSAA + Alpha-to-Coverage opaque & alpha-cutout entry point (`SH2-433`).
// Strictly inactive in Vanilla PS2 (`sample_count == 1`, `fs_opaque`).
// Applies screen-space derivative (`fwidth`) coverage sharpening around `cutoff = 0.10` with
// `fw` clamped to `<= 2 * cutoff` (`0.20`) so `tex_alpha == 0` (and faint UV-edge bleed)
// strictly maps to `0.0` coverage (preventing dotted branch-card borders when `fwidth` is large),
// while `tex_alpha >= 0.20` retains full 100% PS2 foliage density and 1-pixel edges smooth cleanly.
// Forces `1.0` coverage on SH2:EE DXT4 grimy-glass textures (`0x100u`, roughness stored in alpha).
@fragment
fn fs_opaque_a2c(in: VertexOutput) -> @location(0) vec4<f32> {
    let s = shade_geometry_fragment_ex(in);
    let is_dxt4_grime_glass = (in.shader_mode & 0x100u) != 0u;
    let fw = clamp(s.tex_alpha_fw, 0.0001, 0.20);
    let sharpened = select(
        0.0,
        clamp((s.tex_alpha - 0.10) / fw + 0.5, 0.0, 1.0),
        s.tex_alpha >= (0.5 / 255.0),
    );
    let coverage_alpha = select(sharpened, 1.0, is_dxt4_grime_glass);
    return vec4<f32>(s.rgb, coverage_alpha);
}

// Post-depth-fog `BatchGroup::Transparent` entry point (`sh2pc.exe` `FUN_005b4cc0` `0x005b4cc0`,
// `iVar2 == 1` Transparent pass with `D3DRS_FOGENABLE (0x1c) = 1` & `VS[1..4]` `oFog.x`,
// `SLUS_202.28` `sh2gfw_Set_DepthFog` `0x00175df0`). Drawing semi-transparent fences/foliage
// onto `fog_color_view` AFTER `FogComputePipeline` ensures distant opaque geometry behind
// semi-transparent wire/leaf fringe pixels (`alpha ∈ (0, 1)`) is already fogged before blending,
// eliminating dark silhouette ghost cutoffs on `cb64` chain-link fences and `ca12` foliage (`SH2-229`).
@fragment
fn fs_transparent_fogged(in: VertexOutput) -> @location(0) vec4<f32> {
    let shaded = shade_geometry_fragment(in);
    // Sample Pass 1.5/1.5b screen-space stencil & drop shadow mask (`SH2-442`):
    // - When `shadow.b > 0.5` (`Check_DrawOrder == CharacterBeforeShadow`), Pass 1.5/1.5b
    //   composited onto `fog_color_view` AFTER `FogComputePipeline` (1:1 PS2
    //   `Draw_Character_And_Shadow` `0x001a0500` / `sh2gfw_ShadowControl_Main` `0x00176ac0`),
    //   so apply shadow darkening AFTER depth fog to match Pass 1 opaque geometry.
    // - When `shadow.b <= 0.5` (`ShadowBeforeCharacter` on `0x000a007d`/`0x00090016`), Pass
    //   1.5/1.5b composited onto `hdr_color_view` BEFORE `FogComputePipeline`, so apply before fog.
    var lit_rgb = shaded.rgb;
    var screen_shadow = vec4<f32>(0.0);
    let s_dims = textureDimensions(screen_shadow_tex);
    if (s_dims.x > 1u && s_dims.y > 1u) {
        let s_coord = clamp(vec2<i32>(in.clip_position.xy), vec2<i32>(0), vec2<i32>(s_dims) - vec2<i32>(1));
        screen_shadow = textureLoad(screen_shadow_tex, s_coord, 0);
        if (screen_shadow.r > 0.001 && screen_shadow.b <= 0.5) {
            lit_rgb = select(
                lit_rgb * (1.0 - screen_shadow.r),
                max(lit_rgb - vec3<f32>(screen_shadow.r), vec3<f32>(0.0)),
                screen_shadow.g > 0.5,
            );
        }
    }
    let view_z = 1.0 / max(in.clip_position.w, 1e-6);
    let curve_kind = fog.curve_type & 0xFFu;
    let use_radial = (fog.curve_type & 0x100u) != 0u;
    let fog_dist = select(view_z, length(in.world_pos - camera.cam_pos.xyz), use_radial)
        + max(0.0, fog.modern_fog_params.x);
    let fog_min = min(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let fog_max = max(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let span = max(1e-4, fog.fog_far - fog.fog_near);
    var base_curve: f32;
    if (curve_kind == 0u && fog.fog_near > 1e-4 && fog.fog_far > fog.fog_near + 1e-4) {
        let persp_fa = (fog.fog_far * fog.fog_near * (fog_min - fog_max)) / span;
        let persp_fb = (fog.fog_far * fog_max - fog.fog_near * fog_min) / span;
        base_curve = clamp(persp_fa / max(fog_dist, 1e-4) + persp_fb, 0.0, 1.0);
    } else {
        let linear_t = clamp((fog_dist - fog.fog_near) / span, 0.0, 1.0);
        if (curve_kind == 1u) {
            base_curve = clamp(mix(fog_min, fog_max, 1.0 - exp(-3.0 * linear_t)), 0.0, 1.0);
        } else if (curve_kind == 2u) {
            base_curve = clamp(mix(fog_min, fog_max, 1.0 - exp(-4.0 * linear_t * linear_t)), 0.0, 1.0);
        } else {
            base_curve = clamp(mix(fog_min, fog_max, linear_t), 0.0, 1.0);
        }
    }
    let effective_density = clamp(fog.density * fog.fog_color.a, 0.0, 2.0);
    let fog_factor = clamp(base_curve * effective_density, 0.0, 1.0);
    let coupled_fog_rgb = eval_coupled_fog_rgb();
    var fogged_rgb = mix(lit_rgb, coupled_fog_rgb, fog_factor);
    if (screen_shadow.r > 0.001 && screen_shadow.b > 0.5) {
        fogged_rgb = select(
            fogged_rgb * (1.0 - screen_shadow.r),
            max(fogged_rgb - vec3<f32>(screen_shadow.r), vec3<f32>(0.0)),
            screen_shadow.g > 0.5,
        );
    }
    return vec4<f32>(fogged_rgb, shaded.a);
}
