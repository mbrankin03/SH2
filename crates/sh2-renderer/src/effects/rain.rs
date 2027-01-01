//! PS2 Rain Streaks (`Effect/ef_rain.c`) & SH2:EE 4-Triangle Tapered Teardrop Pipeline
//! (`Silent-Hill-2-Enhancements/Patches/RainParticles.cpp`) (`SH2-119`).
//!
//! - **Vanilla PS2 mode (`enable_enhanced_rain == false`):** renders exact 1-pixel screen-space
//!   vertical gradient streaks (matching PS2 GS `LINE` primitive `PRIM = 0x69` in
//!   `efRainDropDrawLINE` `0x0022cce0`, top RGB `0x40`, bottom RGB `0x80`, PS2 spotlight/ambient
//!   alpha) plus 4-line ground splash sprays (`efRainDropInitSpray` `0x0022ca80`).
//! - **Enhanced SH2:EE mode (`enable_enhanced_rain == true`):** renders falling raindrops using the
//!   exact 6-vertex, 4-triangle tapered teardrop mesh from `RainParticles.cpp` (`halfWidth = 1.0`,
//!   `halfHeight = 50.0` mm) with `45°` (`cos(45°) = 0.70710677`) flashlight cone illumination in the
//!   vertex shader, while ground splash sprays continue to render as 1-pixel streaks.

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use sh2_core::effects::{
    RainSegment, RAIN_PS2_BOTTOM_RGB_U8, RAIN_PS2_TOP_RGB_U8, RAIN_SH2EE_FLASHLIGHT_COS_45,
    RAIN_SH2EE_HALF_HEIGHT_MM, RAIN_SH2EE_HALF_WIDTH_MM,
};

/// Maximum simultaneous rain segments (falling drops + 4-line splash sprays) in the GPU buffer.
/// Accommodates `MAX_RAIN_DROPS (240) * 4 = 960` worst-case splash rays.
pub const MAX_GPU_RAIN_SEGMENTS: usize = 1024;

/// Default PS2 NTSC framebuffer width (`512.0` px) for 1-pixel GS `LINE` (`PRIM = 0x69`) projection.
pub const PS2_RAIN_DEFAULT_VIEWPORT_W: f32 = 512.0;

/// Default PS2 NTSC framebuffer height (`448.0` px) for 1-pixel GS `LINE` (`PRIM = 0x69`) projection.
pub const PS2_RAIN_DEFAULT_VIEWPORT_H: f32 = 448.0;

/// Uniform parameters for [`RainParticlePipeline`] (`64` bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct RainUniforms {
    /// James world position `(x, 0, z)` in PS2 mm + `w = flashlight_active` (`1.0` or `0.0`),
    /// matching `c92` and `c94.w` in `RainParticles.cpp` (`g_RainVSBytecode`).
    pub james_pos_flash_active: [f32; 4],
    /// Normalized horizontal flashlight direction `(dx, 0, dz)` + `w = enhanced_mode` (`1.0` SH2:EE, `0.0` PS2).
    pub flash_dir_mode: [f32; 4],
    /// `[half_width_mm (1.0), half_height_mm (50.0), cos_45 (0.70710677), 0.0]` (`RainParticles.cpp`).
    pub params: [f32; 4],
    /// `[viewport_w_px, viewport_h_px, 1.0 / viewport_w_px, 1.0 / viewport_h_px]` for exact
    /// 1-pixel screen-space GS `LINE` (`PRIM = 0x69`, `efRainDropDrawLINE` `0x0022cce0`) width.
    pub viewport_px: [f32; 4],
}

impl Default for RainUniforms {
    fn default() -> Self {
        Self::new_with_viewport(
            Vec3::ZERO,
            Vec3::Z,
            false,
            false,
            PS2_RAIN_DEFAULT_VIEWPORT_W,
            PS2_RAIN_DEFAULT_VIEWPORT_H,
        )
    }
}

impl RainUniforms {
    /// Builds [`RainUniforms`] with explicit framebuffer dimensions `(viewport_w_px, viewport_h_px)`
    /// for exact 1-pixel GS `LINE` (`PRIM = 0x69`) width in Vanilla PS2 mode.
    #[must_use]
    pub fn new_with_viewport(
        james_pos: Vec3,
        flashlight_dir: Vec3,
        flashlight_active: bool,
        enable_enhanced_rain: bool,
        viewport_w_px: f32,
        viewport_h_px: f32,
    ) -> Self {
        let dir_xz = Vec3::new(flashlight_dir.x, 0.0, flashlight_dir.z).normalize_or_zero();
        let vw = viewport_w_px.max(1.0);
        let vh = viewport_h_px.max(1.0);
        Self {
            james_pos_flash_active: [
                james_pos.x,
                0.0,
                james_pos.z,
                if flashlight_active { 1.0 } else { 0.0 },
            ],
            flash_dir_mode: [
                dir_xz.x,
                0.0,
                dir_xz.z,
                if enable_enhanced_rain { 1.0 } else { 0.0 },
            ],
            params: [
                RAIN_SH2EE_HALF_WIDTH_MM,
                RAIN_SH2EE_HALF_HEIGHT_MM,
                RAIN_SH2EE_FLASHLIGHT_COS_45,
                0.0,
            ],
            viewport_px: [vw, vh, 1.0 / vw, 1.0 / vh],
        }
    }

    /// Convenience constructor using PS2 NTSC `512×448` default viewport dimensions.
    #[must_use]
    pub fn new(
        james_pos: Vec3,
        flashlight_dir: Vec3,
        flashlight_active: bool,
        enable_enhanced_rain: bool,
    ) -> Self {
        Self::new_with_viewport(
            james_pos,
            flashlight_dir,
            flashlight_active,
            enable_enhanced_rain,
            PS2_RAIN_DEFAULT_VIEWPORT_W,
            PS2_RAIN_DEFAULT_VIEWPORT_H,
        )
    }
}

/// Instanced GPU rain streak / teardrop record (`48` bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuRainSegment {
    /// Top endpoint `(x, y, z)` in PS2 mm + `w = is_spray` (`1.0` spray, `0.0` falling drop).
    pub start_is_spray: [f32; 4],
    /// Bottom endpoint `(x, y, z)` in PS2 mm + `w = base_alpha` (`0.0..=1.0`).
    pub end_alpha: [f32; 4],
    /// Top RGB (`0x40/255`) in `.xyz` + bottom RGB luminance (`0x80/255`) in `.w`
    /// (`efRainDropDrawLINE` `0x0022cce0`).
    pub top_rgb_bottom_luma: [f32; 4],
}

impl GpuRainSegment {
    /// Converts a [`RainSegment`] (`Effect/ef_rain.c`) into a [`GpuRainSegment`] with exact PS2
    /// `0x40` -> `0x80` gradient colors and `alpha`.
    #[must_use]
    pub fn from_segment(seg: &RainSegment, alpha: f32) -> Self {
        Self {
            start_is_spray: [
                seg.start.x,
                seg.start.y,
                seg.start.z,
                if seg.is_spray { 1.0 } else { 0.0 },
            ],
            end_alpha: [seg.end.x, seg.end.y, seg.end.z, alpha.clamp(0.0, 1.0)],
            top_rgb_bottom_luma: [
                f32::from(RAIN_PS2_TOP_RGB_U8[0]) / 255.0,
                f32::from(RAIN_PS2_TOP_RGB_U8[1]) / 255.0,
                f32::from(RAIN_PS2_TOP_RGB_U8[2]) / 255.0,
                f32::from(RAIN_PS2_BOTTOM_RGB_U8[0]) / 255.0,
            ],
        }
    }
}

/// Depth-tested alpha-blended GPU pipeline for PS2 rain streaks and SH2:EE tapered teardrops.
pub struct RainParticlePipeline {
    pub pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
}

impl RainParticlePipeline {
    /// WGSL shader implementing both Vanilla PS2 1-pixel gradient streaks (`efRainDropDrawLINE`
    /// `0x0022cce0`, GS `PRIM = 0x69`) and SH2:EE 4-triangle tapered teardrops + `45°` flashlight
    /// cone (`RainParticles.cpp`).
    pub const WGSL_SHADER: &'static str = r#"
struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
};

struct RainUniforms {
    james_pos_flash_active: vec4<f32>,
    flash_dir_mode: vec4<f32>,
    params: vec4<f32>,
    viewport_px: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(0) @binding(1) var<uniform> rain: RainUniforms;

struct InstanceInput {
    @location(0) start_is_spray: vec4<f32>,
    @location(1) end_alpha: vec4<f32>,
    @location(2) top_rgb_bottom_luma: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) color: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceInput) -> VertexOutput {
    let start_pos = inst.start_is_spray.xyz;
    let end_pos = inst.end_alpha.xyz;
    let is_spray = inst.start_is_spray.w > 0.5;
    let base_alpha = inst.end_alpha.w;
    let top_rgb = inst.top_rgb_bottom_luma.xyz;
    let bot_rgb = vec3<f32>(inst.top_rgb_bottom_luma.w);

    let center = (start_pos + end_pos) * 0.5;
    let to_cam = normalize(camera.cam_pos.xyz - center);
    // Horizontal camera right vector (PS2 Y-down: world_up = (0, -1, 0))
    let raw_right = cross(vec3<f32>(0.0, -1.0, 0.0), to_cam);
    let right_len = length(raw_right);
    let cam_right = select(vec3<f32>(1.0, 0.0, 0.0), raw_right / right_len, right_len > 1e-4);

    let enhanced_teardrop = (rain.flash_dir_mode.w > 0.5) && !is_spray;

    var out: VertexOutput;
    var v_rgb = bot_rgb;
    var v_alpha = base_alpha;

    if (enhanced_teardrop) {
        // Exact 6-vertex, 4-triangle SH2:EE teardrop from RainParticles.cpp lines 104-118:
        // verts: (0,1), (1,-0.975), (-1,-0.975), (0.83,-0.989), (-0.83,-0.989), (0,-1)
        // indices: (0,2,1), (2,3,1), (2,4,3), (4,5,3)
        var offsets = array<vec2<f32>, 12>(
            vec2<f32>( 0.0,   1.0  ), vec2<f32>(-1.0,  -0.975), vec2<f32>( 1.0,  -0.975),
            vec2<f32>(-1.0,  -0.975), vec2<f32>( 0.83, -0.989), vec2<f32>( 1.0,  -0.975),
            vec2<f32>(-1.0,  -0.975), vec2<f32>(-0.83, -0.989), vec2<f32>( 0.83, -0.989),
            vec2<f32>(-0.83, -0.989), vec2<f32>( 0.0,  -1.0  ), vec2<f32>( 0.83, -0.989),
        );
        var is_top = array<f32, 12>(
            1.0, 0.0, 0.0,
            0.0, 0.0, 0.0,
            0.0, 0.0, 0.0,
            0.0, 0.0, 0.0,
        );
        let off = offsets[vid];
        let world_up = vec3<f32>(0.0, -1.0, 0.0);
        let world_pos = center
            + cam_right * (off.x * rain.params.x)
            + world_up * (off.y * rain.params.y);
        v_rgb = mix(bot_rgb, top_rgb, is_top[vid]);

        // Part 2: 45-degree flashlight cone illumination (`RainParticles.cpp` lines 35-49)
        let to_drop_xz = vec3<f32>(
            center.x - rain.james_pos_flash_active.x,
            0.0,
            center.z - rain.james_pos_flash_active.z,
        );
        let d_len = length(to_drop_xz);
        let d_norm = select(vec3<f32>(0.0, 0.0, 1.0), to_drop_xz / d_len, d_len > 1e-4);
        let cone_dot = dot(d_norm, rain.flash_dir_mode.xyz);
        let in_cone = select(0.0, 1.0, cone_dot >= rain.params.z);
        let lit_alpha = in_cone * rain.james_pos_flash_active.w;
        v_alpha = max(base_alpha, lit_alpha);
        out.clip_position = camera.view_proj * vec4<f32>(world_pos, 1.0);
    } else {
        // Vanilla PS2 1-pixel gradient streak (`efRainDropDrawLINE` 0x0022cce0, GS PRIM=0x69)
        // or 4-line ground splash spray (`efRainDropInitSpray` 0x0022ca80).
        if (vid < 6u) {
            let clip_a = camera.view_proj * vec4<f32>(start_pos, 1.0);
            let clip_b = camera.view_proj * vec4<f32>(end_pos, 1.0);
            let ndc_a = clip_a.xy / max(abs(clip_a.w), 1e-4);
            let ndc_b = clip_b.xy / max(abs(clip_b.w), 1e-4);
            let screen_dir = (ndc_b - ndc_a) * rain.viewport_px.xy;
            let s_len = length(screen_dir);
            let perp_px = select(
                vec2<f32>(1.0, 0.0),
                vec2<f32>(-screen_dir.y, screen_dir.x) / s_len,
                s_len > 1e-4,
            );
            // Exact 1-pixel total width -> ±1.0 in NDC*viewport = ±(1.0 / viewport) in NDC (0.5 px each side * 2 NDC/viewport)
            let half_ndc = perp_px * rain.viewport_px.zw;

            var side_sign = array<f32, 6>(-1.0, 1.0, 1.0, -1.0, 1.0, -1.0);
            var end_t = array<f32, 6>(0.0, 0.0, 1.0, 0.0, 1.0, 1.0);
            let t = end_t[vid];
            var clip_pos = mix(clip_a, clip_b, t);
            clip_pos = vec4<f32>(
                clip_pos.xy + half_ndc * (side_sign[vid] * clip_pos.w),
                clip_pos.zw,
            );
            out.clip_position = clip_pos;
            v_rgb = mix(top_rgb, bot_rgb, t);
        } else {
            out.clip_position = vec4<f32>(0.0, 0.0, 2.0, 1.0);
            v_alpha = 0.0;
        }
    }

    out.color = vec4<f32>(v_rgb, v_alpha);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if (in.color.a < 0.004) {
        discard;
    }
    return in.color;
}
"#;

    /// Creates the depth-tested alpha-blended rain render pipeline.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Rain Particle Shader (SH2-119)"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Rain Particle Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Rain Particle Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Rain Particle Pipeline (SH2-119)"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<GpuRainSegment>() as wgpu::BufferAddress,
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
                        wgpu::VertexAttribute {
                            offset: 32,
                            shader_location: 2,
                            format: wgpu::VertexFormat::Float32x4,
                        },
                    ],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        });

        Self {
            pipeline,
            bind_group_layout,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rain_uniforms_and_instance_layouts_are_16_byte_aligned() {
        assert_eq!(std::mem::size_of::<RainUniforms>(), 64);
        assert_eq!(std::mem::size_of::<GpuRainSegment>(), 48);
    }

    #[test]
    fn rain_wgsl_shader_validates_with_naga() {
        let module = naga::front::wgsl::parse_str(RainParticlePipeline::WGSL_SHADER)
            .expect("rain WGSL must parse cleanly");
        let mut validator = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        );
        validator
            .validate(&module)
            .expect("rain WGSL must pass naga validation");
    }
}
