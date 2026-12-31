//! Instanced camera-facing billboard renderer for localized 3D proximity fog particles
//! (`fogMakePacket` @ `0x0016bb70` in `SLUS_202.28`, `ObservationDeckFogFix.cpp`) (`SH2-32`).

use bytemuck::{Pod, Zeroable};

/// Maximum GPU fog particle capacity matching `kFogParticleCountMax` (`ObservationDeckFogFix.cpp:27`).
pub const MAX_GPU_FOG_PARTICLES: usize = 2000;

/// Per-instance GPU data for one localized 3D proximity fog sprite (32 bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuFogParticle {
    /// World-space center `(x, y, z)` in PS2 mm and billboard half-radius in `w`.
    pub world_pos_radius: [f32; 4],
    /// Particle mist tint RGB (`xyz`) and evaluated border/parting alpha (`w` in `0.0..=1.0`).
    pub color_alpha: [f32; 4],
}

impl Default for GpuFogParticle {
    fn default() -> Self {
        Self {
            world_pos_radius: [0.0, 0.0, 0.0, 300.0],
            color_alpha: [0.65, 0.68, 0.72, 0.0],
        }
    }
}

/// Instanced billboard render pipeline for localized 3D proximity fog sprites.
pub struct FogParticlePipeline {
    pub pipeline: wgpu::RenderPipeline,
    /// Stenciled planar mirror fog particle pipeline (`Depth24PlusStencil8`, `stencil == 1`,
    /// hardware Reverse-Z depth test via `fs_main_mirror`, `SH2-397`).
    pub mirror_pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
}

impl FogParticlePipeline {
    pub(crate) const WGSL_PARTICLE_SHADER: &'static str = r#"
struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    clip_plane: vec4<f32>,
};

struct FogUniforms {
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
@group(0) @binding(1) var fog_tex: texture_2d<f32>;
@group(0) @binding(2) var fog_sampler: sampler;
@group(0) @binding(3) var depth_tex: texture_2d<f32>;
@group(0) @binding(4) var<uniform> fog: FogUniforms;

struct InstanceInput {
    @location(0) world_pos_radius: vec4<f32>,
    @location(1) color_alpha: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) local_pos: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color_alpha: vec4<f32>,
    @location(3) view_z_radius: vec2<f32>,
};

@vertex
fn vs_main(
    @builtin(vertex_index) vid: u32,
    @builtin(instance_index) iid: u32,
    inst: InstanceInput,
) -> VertexOutput {
    // Two-triangle billboard quad corners in [-1, 1]
    var corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0),
    );
    let corner = corners[vid % 6u];

    // Camera-facing basis vectors with near-zero distance and pole-alignment NaN guards
    let center = inst.world_pos_radius.xyz;
    let radius = inst.world_pos_radius.w;
    let to_cam_raw = camera.cam_pos.xyz - center;
    let to_cam_len = length(to_cam_raw);
    let to_cam = select(vec3<f32>(0.0, 0.0, 1.0), to_cam_raw / to_cam_len, to_cam_len > 1e-4);
    let ref_up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(to_cam.y) > 0.99);
    let right = normalize(cross(ref_up, to_cam));
    let up = cross(to_cam, right);

    let world_vertex = center + (right * corner.x + up * corner.y) * radius;

    // Exact `sh2pc.exe` `FUN_004896e0` (`0x004896e0` / `0x00488a00`, `sh2pc_00480000.c:5775-5782`) billboard UV sub-patch:
    // each particle owns a wrapped `[0, 1)` center in `fog.tex` and spans `±0.048828125`
    // (`12.5 / 256.0`), sampling a smooth zoomed-in cloud patch rather than the full 256x256 sheet.
    let uv_half_span: f32 = 0.048828125;
    let fi = f32(iid);
    let uv_center = fract(vec2<f32>(fi * 0.61803399, fi * 0.32471796));

    var out: VertexOutput;
    out.clip_pos = camera.view_proj * vec4<f32>(world_vertex, 1.0);
    // Exact 1:1 `sh2pc.exe` `FUN_004896e0` (`0x004896e0`, `sh2pc_00480000.c:5606,5682-5683,5715-5717`) /
    // `SLUS_202.28` `fogMakePacket` (`0x0016bb70`, `Fog/fog.c:2335-2349`) near-plane fade:
    // `scaled_z = view_z * 1.4`; fade linearly from `64.0` to `64.0 + 512.0` (`* 0.001953125`),
    // preserving authentic near-field 3D mist billboards (`0.4 m..1.5 m`) as James walks forward (`SH2-229`).
    let scaled_z = out.clip_pos.w * 1.4;
    let near_fade = clamp((scaled_z - 64.0) * 0.001953125, 0.0, 1.0);
    out.local_pos = corner;
    out.uv = uv_center + corner * uv_half_span;
    out.color_alpha = vec4<f32>(inst.color_alpha.rgb, inst.color_alpha.a * near_fade);
    out.view_z_radius = vec2<f32>(out.clip_pos.w, radius);
    return out;
}

// Evaluates PS2/PC depth-fog saturation (`SLUS_202.28` `sh2gfw_Set_DepthFog` @ `0x00175df0`,
// `sh2pc.exe` `FUN_00458b80` @ `0x00458b80`) directly from `(fog.fog_near, fog.fog_far)` and
// `fog.depth_fog_params.zw` (`fog_min`, `fog_max`) in lockstep with `fog/shader.wgsl`, so live
// uniform tweaks remain synchronized without re-uploading derived coefficients.
fn eval_depth_curve(dist_mm: f32) -> f32 {
    let fog_min = min(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let fog_max = max(fog.depth_fog_params.z, fog.depth_fog_params.w);
    let span = max(1e-4, fog.fog_far - fog.fog_near);
    let curve_kind = fog.curve_type & 0xFFu;
    if (curve_kind == 0u && fog.fog_near > 1e-4 && fog.fog_far > fog.fog_near + 1e-4) {
        let persp_fa = (fog.fog_far * fog.fog_near * (fog_min - fog_max)) / span;
        let persp_fb = (fog.fog_far * fog_max - fog.fog_near * fog_min) / span;
        let hyp = persp_fa / max(dist_mm, 1e-4) + persp_fb;
        return clamp(hyp, 0.0, 1.0);
    }
    let linear_t = clamp((dist_mm - fog.fog_near) / span, 0.0, 1.0);
    if (curve_kind == 1u) {
        return clamp(mix(fog_min, fog_max, 1.0 - exp(-3.0 * linear_t)), 0.0, 1.0);
    } else if (curve_kind == 2u) {
        return clamp(mix(fog_min, fog_max, 1.0 - exp(-4.0 * linear_t * linear_t)), 0.0, 1.0);
    }
    return clamp(mix(fog_min, fog_max, linear_t), 0.0, 1.0);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // Sample `fog_tex` unconditionally in uniform control flow before any non-uniform `discard`
    // (WGSL §14.3 Uniformity Analysis; `SH2-349`).
    let texel = textureSample(fog_tex, fog_sampler, in.uv);

    // `fog.layer_transparencies.z`: `0.0` = `FogQuality::ClassicPs2`, `1.0` = `ModernVolumetric`
    // (`fog/mod.rs`).
    let is_modern = fog.layer_transparencies.z > 0.5;

    // Mask evaluation:
    // - `ClassicPs2`: 1:1 PS2/PC 6-vertex Gouraud Triangle Fan (`SLUS_202.28` `fog_set_defpacket`
    //   `0x00168880` `PRIM = 0x5d`, `fogMakePacket` `0x0016bb70` `Fog/fog.c:2478-2606`;
    //   `sh2pc.exe` `FUN_004896e0` `0x004896e0`): center vertex has full alpha, all 4 perimeter
    //   corners have alpha `0` (`uVar7 & 0xffffff`), interpolating linearly as an L-inf pyramid
    //   `1.0 - max(|x|, |y|)` across `local_pos in [-1, 1]^2`.
    // - `ModernVolumetric`: circular paraboloid `1.0 - r^2` (`native-upgrade`).
    var mask: f32;
    if (is_modern) {
        let r2 = dot(in.local_pos, in.local_pos);
        if (r2 >= 1.0) {
            discard;
        }
        mask = 1.0 - r2;
    } else {
        mask = 1.0 - max(abs(in.local_pos.x), abs(in.local_pos.y));
        if (mask <= 0.0) {
            discard;
        }
    }

    // Exact Reverse-Z hardware depth occlusion against `depth_tex` (`in.clip_pos.z <= depth_val`
    // discards occluded fragments behind geometry, matching PS2 `TEST_1 = 0x50000` `ZTE=1, ZTST=2`
    // and PC `D3DRS_ZENABLE=1, D3DRS_ZWRITEENABLE=0`).
    let dims = textureDimensions(depth_tex);
    let px = clamp(vec2<i32>(in.clip_pos.xy), vec2<i32>(0), vec2<i32>(dims) - vec2<i32>(1));
    let depth_val = textureLoad(depth_tex, px, 0).r;
    if (in.clip_pos.z <= depth_val) {
        discard;
    }

    // Exact `sh2pc.exe` `FUN_00486fc0` (`0x00486fc0`, `sh2pc_00480000.c:4285-4290`):
    // `D3DTSS_COLOROP = D3DTOP_MODULATE2X (5)` with `diffuse.rgb = 0x80/255` -> `texel.rgb * in.color_alpha.rgb`,
    // `D3DTSS_ALPHAOP = D3DTOP_MODULATE (4)` with `D3DBLEND_SRCALPHA`, and `D3DRS_FOGENABLE = 0`
    // (`SLUS_202.28` `fog_set_defpacket` `0x00168880` `PRIM = 0x5d`, `FGE = 0`).
    var rgb = in.color_alpha.rgb * texel.rgb;
    var soft_fade: f32 = 1.0;

    // `ModernVolumetric` (`native-upgrade`) ONLY: hardware depth-buffer soft-particle intersection
    // fade and background depth-fog horizon blend (`SH2-349`: gated out of `ClassicPs2`).
    if (is_modern) {
        let is_sky = depth_val <= 1e-7;
        var scene_view_z: f32 = fog.fog_far;
        let uv = (vec2<f32>(px) + 0.5) / vec2<f32>(dims);
        let ray_clip = vec4<f32>(uv.x * 2.0 - 1.0, (1.0 - uv.y) * 2.0 - 1.0, select(depth_val, 0.5, is_sky), 1.0);
        let view_pos_h = camera.inv_proj * ray_clip;
        let view_pos = view_pos_h.xyz / max(1e-7, abs(view_pos_h.w));
        let ray_view_z = abs(view_pos.z);
        let ray_secant = length(view_pos) / max(ray_view_z, 1e-4);
        if (!is_sky) {
            scene_view_z = ray_view_z;
            let frag_view_z = in.view_z_radius.x;
            // `native-upgrade` (`ModernVolumetric` only; skipped in `ClassicPs2`): smooth
            // soft-particle feather (`<= 80 mm`, `0.35 * radius`) that prevents hard floor/wall
            // seams without erasing floor-hugging cold-storage mist in `ps189`/`ps193` (`SH2-389`).
            let fade_range = clamp(in.view_z_radius.y * 0.35, 1.0, 80.0);
            soft_fade = clamp((scene_view_z - frag_view_z) / fade_range, 0.0, 1.0);
        }

        let effective_density = clamp(fog.density * fog.fog_color.a, 0.0, 2.0);
        let use_radial = (fog.curve_type & 0x100u) != 0u;
        let radial_scale = select(1.0, ray_secant, use_radial);
        // `native-upgrade` (`ModernVolumetric` only; skipped in `ClassicPs2`): only blend
        // particles toward horizon depth-fog color when the room's depth fog is bright
        // outdoor/storm mist (`horizon_fog_peak > 0.05`, not pitch-black indoor `FOGCOL = [0, 0, 0]`
        // in `ps185`/`ps189`/`ps193`, where PS2 `FGE=0` / PC `D3DRS_FOGENABLE=0` keeps cold mist
        // bright, `SH2-389`).
        let horizon_fog_peak = max(fog.fog_color.r, max(fog.fog_color.g, fog.fog_color.b));
        if (fog.fog_far > fog.fog_near + 1.0 && effective_density > 0.001 && horizon_fog_peak > 0.05) {
            let fog_shift = max(0.0, fog.modern_fog_params.x);
            let frag_curve = eval_depth_curve(in.view_z_radius.x * radial_scale + fog_shift);
            let bg_curve = select(eval_depth_curve(scene_view_z * radial_scale + fog_shift), 1.0, is_sky);
            let far_blend = clamp(max(frag_curve, bg_curve) * effective_density, 0.0, 1.0);
            rgb = mix(rgb, fog.fog_color.rgb, far_blend);
        }
    }

    let alpha = mask * texel.r * in.color_alpha.a * soft_fade;
    // Exact `sh2pc.exe` `FUN_00486fc0` (`0x00486fc0`): `D3DRS_ALPHATESTENABLE = 1`,
    // `D3DRS_ALPHAFUNC = D3DCMP_GREATER (5)`, `D3DRS_ALPHAREF = 0` (`alpha_u8 > 0` = `0.5 / 255.0`).
    if (alpha < (0.5 / 255.0)) {
        discard;
    }
    return vec4<f32>(rgb, alpha);
}

// Stenciled planar mirror variant (`SH2-397`): relies on hardware Reverse-Z depth test and
// `stencil == 1` against `stencil_depth_view` instead of sampling `depth_tex`.
@fragment
fn fs_main_mirror(in: VertexOutput) -> @location(0) vec4<f32> {
    let texel = textureSample(fog_tex, fog_sampler, in.uv);
    let is_modern = fog.layer_transparencies.z > 0.5;
    var mask: f32;
    if (is_modern) {
        let r2 = dot(in.local_pos, in.local_pos);
        if (r2 >= 1.0) {
            discard;
        }
        mask = 1.0 - r2;
    } else {
        mask = 1.0 - max(abs(in.local_pos.x), abs(in.local_pos.y));
        if (mask <= 0.0) {
            discard;
        }
    }
    let rgb = in.color_alpha.rgb * texel.rgb;
    let alpha = mask * texel.r * in.color_alpha.a;
    if (alpha < (0.5 / 255.0)) {
        discard;
    }
    return vec4<f32>(rgb, alpha);
}
"#;

    /// Creates the instanced alpha-blended billboard pipeline for localized 3D proximity fog sprites.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        color_format: wgpu::TextureFormat,
        _depth_format: wgpu::TextureFormat,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Fog Particle Billboard Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_PARTICLE_SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Fog Particle Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Fog Particle Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let instance_layout = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GpuFogParticle>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }];

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Fog Particle Billboard Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(instance_layout[0].clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        });

        let stencil_equal_keep = wgpu::StencilFaceState {
            compare: wgpu::CompareFunction::Equal,
            fail_op: wgpu::StencilOperation::Keep,
            depth_fail_op: wgpu::StencilOperation::Keep,
            pass_op: wgpu::StencilOperation::Keep,
        };
        let mirror_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Fog Particle Billboard Mirror Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(instance_layout[0].clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main_mirror"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: crate::shadow::StencilShadowPipeline::STENCIL_FORMAT,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState {
                    front: stencil_equal_keep,
                    back: stencil_equal_keep,
                    read_mask: 0xff,
                    write_mask: 0x00,
                },
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        });

        Self {
            pipeline,
            mirror_pipeline,
            bind_group_layout,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gpu_fog_particle_layout() {
        assert_eq!(std::mem::size_of::<GpuFogParticle>(), 32);
        assert_eq!(std::mem::align_of::<GpuFogParticle>(), 4);
    }

    #[test]
    fn particle_shader_gates_soft_fade_and_horizon_blend_out_of_classic_ps2() {
        let src = FogParticlePipeline::WGSL_PARTICLE_SHADER;
        assert!(
            src.contains("depth_fog_params: vec4<f32>"),
            "FogUniforms in particles.rs must bind sh2gfw_Set_DepthFog depth_fog_params"
        );
        assert!(
            src.contains("if (in.clip_pos.z <= depth_val) {\n        discard;\n    }"),
            "Reverse-Z hardware depth discard must protect occluded fragments (SH2-206)"
        );
        assert!(
            src.contains("let is_modern = fog.layer_transparencies.z > 0.5;")
                && src.contains("mask = 1.0 - max(abs(in.local_pos.x), abs(in.local_pos.y));"),
            "ClassicPs2 must use the exact PS2/PC 6-vertex Gouraud Triangle Fan L-inf pyramid mask (SLUS_202.28 fogMakePacket 0x0016bb70)"
        );
        assert!(
            src.contains("if (is_modern) {\n        let is_sky = depth_val <= 1e-7;"),
            "soft_fade and horizon far_blend must be gated strictly to ModernVolumetric (SH2-349)"
        );
        assert!(
            src.contains("fn eval_depth_curve(dist_mm: f32) -> f32")
                && src.contains(
                    "let persp_fa = (fog.fog_far * fog.fog_near * (fog_min - fog_max)) / span;"
                ),
            "particles.rs must recompute sh2gfw_Set_DepthFog curve in-shader for ModernVolumetric"
        );
        assert!(
            src.contains("if (alpha < (0.5 / 255.0))"),
            "alpha test must match sh2pc.exe FUN_00486fc0 D3DCMP_GREATER AREF=0 (0.5 / 255.0)"
        );
        let sample_pos = src
            .find("textureSample(fog_tex")
            .expect("fog_tex textureSample present");
        let discard_pos = src.find("discard;").expect("discard present");
        assert!(
            sample_pos < discard_pos,
            "textureSample(fog_tex) must execute in uniform control flow before any discard (WGSL §14.3)"
        );
    }
}
