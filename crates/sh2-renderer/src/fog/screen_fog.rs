//! 1:1 port of `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`, `Fog/fog.c`):
//! camera-coupled + wind-coupled screen-space fog UV scrolling and GS alpha scaling.

use glam::{Mat3, Vec3};

/// Camera displacement scale factor (`0.1 / area_size` in `fog_view_screen_fog` `0x0016c1c0`).
pub const SCREEN_FOG_CAM_SCALE: f32 = 0.1;

/// Wind velocity scale factor (`dt_scale * 0.005` in `fog_view_screen_fog` `0x0016c1c0`).
pub const SCREEN_FOG_WIND_SCALE: f32 = 0.005;

/// View-space UV scroll multiplier (`* 0.25` in `fog_view_screen_fog` `0x0016c1c0`).
pub const SCREEN_FOG_UV_SCROLL_SCALE: f32 = 0.25;

/// Half-span of the fullscreen fog quad UV window (`±0.125` in `fog_view_screen_fog` `0x0016c1c0`).
pub const SCREEN_FOG_UV_HALF_SPAN: f32 = 0.125;

/// Default PS2 fog wind speed magnitude (`0x3ecccccd` = `0.4f`) in `fogChangeWind`
/// (`SLUS_202.28` `0x00169380`, `uVar8 = 0x3ecccccd` for default `wind_type = 0` from
/// `fog_defset_data +0x10` at `0x002ab530`).
pub const PS2_FOG_WIND_DEFAULT_SPEED: f32 = 0.4;

/// Default PS2 horizontal wind vector at [`PS2_FOG_WIND_DEFAULT_SPEED`] (`fogChangeWind` `0x00169380`).
pub const PS2_DEFAULT_FOG_WIND_VEC: Vec3 = Vec3::new(PS2_FOG_WIND_DEFAULT_SPEED, 0.0, 0.0);

/// Default PS2 `fogSetColor` alpha byte (`0x80` = `128`) set by `fogInit` (`SLUS_202.28` `0x001687d0`).
pub const PS2_FOG_DEFAULT_COLOR_ALPHA_U8: u8 = 0x80;

/// Default PS2/PC projection focal length passed to `fogSetProjection(_VbScreenInfo)`
/// (`SLUS_202.28` `0x0016c530`, `Fog/sh2gfw_fogtest_main.c:53`, `_DAT_00581514`;
/// `sh2pc.exe` `FUN_004875f0(DAT_01f80fc0)` `0x004875f0`, `sh2pc_00480000.c:5560-5562`, `_DAT_01f7a684`).
/// Used as the exact divisor in `0.1 / projection` inside `fog_view_screen_fog` (`0x0016c1c0`).
pub const PS2_FOG_DEFAULT_PROJECTION: f32 = 512.0;

/// 1:1 screen-space fog UV accumulator (`_DAT_00581500`, `_DAT_00581504` in `Fog/fog.c`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenFogState {
    /// Wrapped horizontal UV center in `[0.0, 1.0)` (`_DAT_00581500`).
    pub u: f32,
    /// Wrapped vertical UV center in `[0.0, 1.0)` (`_DAT_00581504`).
    pub v: f32,
}

impl Default for ScreenFogState {
    fn default() -> Self {
        Self { u: 0.5, v: 0.5 }
    }
}

/// Output quad UV rectangle and GS alpha from `fog_view_screen_fog` (`0x0016c1c0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenFogEvaluation {
    /// Top-left UV `(u - 0.125, v - 0.125)`.
    pub uv_min: [f32; 2],
    /// Bottom-right UV `(u + 0.125, v + 0.125)`.
    pub uv_max: [f32; 2],
    /// PS2 GS alpha byte `max(1, (fog_color_a * fog_alpha_param) >> 9)` (`0x0016c1c0` line 2699).
    pub gs_alpha_u8: u8,
}

/// Per-frame inputs to [`ScreenFogState::step`] (`fog_view_screen_fog` `0x0016c1c0`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScreenFogStepInput {
    /// Camera displacement `cam_pos - prev_cam_pos` in PS2 mm (`_DAT_00581460 - _DAT_00581450`).
    pub cam_delta: Vec3,
    /// Active fog area radius in PS2 mm (`_DAT_00581514`, e.g. `2000.0`).
    pub area_size: f32,
    /// Current wind vector (`_DAT_005814b0`).
    pub wind_vec: Vec3,
    /// Frame delta scale (`_DAT_005814ec`).
    pub dt_scale: f32,
    /// 3×3 world-to-view rotation matrix (`_DAT_00581410..00581430`).
    pub world_view_rot: Mat3,
    /// `fogSetColor` alpha byte (`_DAT_0058153c >> 24`, default `0x80`).
    pub fog_color_a: u8,
    /// Environment alpha byte (`_DAT_0058152e`).
    pub fog_alpha_param: u8,
}

impl ScreenFogState {
    /// Steps one frame of strict 1:1 `fog_view_screen_fog` (`0x0016c1c0` / `FUN_00487210`).
    pub fn step(&mut self, input: &ScreenFogStepInput) -> ScreenFogEvaluation {
        self.step_with_options(input, false)
    }

    /// Steps one frame of `fog_view_screen_fog` (`0x0016c1c0` / `FUN_00487210`), with an optional
    /// `forward_z_parallax` native enhancement (`VideoOptions::enable_forward_fog_parallax`,
    /// default `false` for strict 1:1 PS2).
    ///
    /// - Strict 1:1 PS2 (`forward_z_parallax == false`): couples only `view_delta.xy`
    ///   (`u -= view_delta.x * 0.25`, `v -= view_delta.y * 0.25`, `Fog/fog.c:2691-2692`).
    /// - Opt-in `forward_z_parallax == true`: adds subtle forward-motion `view_delta.z` mist drift
    ///   (`u += view_delta.z * 0.125`, `v -= view_delta.z * 0.0625`) so walking straight forward
    ///   never leaves the 2D screen-fog layer static (`SH2-229`).
    pub fn step_with_options(
        &mut self,
        input: &ScreenFogStepInput,
        forward_z_parallax: bool,
    ) -> ScreenFogEvaluation {
        let cam_term = input.cam_delta * (SCREEN_FOG_CAM_SCALE / input.area_size.max(1.0));
        let wind_term = input.wind_vec * (input.dt_scale * SCREEN_FOG_WIND_SCALE);
        let view_delta = input.world_view_rot * (cam_term + wind_term);

        self.u -= view_delta.x * SCREEN_FOG_UV_SCROLL_SCALE;
        self.v -= view_delta.y * SCREEN_FOG_UV_SCROLL_SCALE;
        if forward_z_parallax {
            self.u += view_delta.z * (SCREEN_FOG_UV_SCROLL_SCALE * 0.5);
            self.v -= view_delta.z * (SCREEN_FOG_UV_SCROLL_SCALE * 0.25);
        }
        // Wrap to [0.0, 1.0) matching `x - floor(x)` in `0x0016c1c0` lines 2693-2694
        self.u = self.u.rem_euclid(1.0);
        self.v = self.v.rem_euclid(1.0);

        let raw_alpha =
            ((u32::from(input.fog_color_a) * u32::from(input.fog_alpha_param)) >> 9).max(1);
        let gs_alpha_u8 = raw_alpha.min(255) as u8;

        ScreenFogEvaluation {
            uv_min: [
                self.u - SCREEN_FOG_UV_HALF_SPAN,
                self.v - SCREEN_FOG_UV_HALF_SPAN,
            ],
            uv_max: [
                self.u + SCREEN_FOG_UV_HALF_SPAN,
                self.v + SCREEN_FOG_UV_HALF_SPAN,
            ],
            gs_alpha_u8,
        }
    }

    /// Packs `[u, v, half_span (0.125), normalized_alpha]` for GPU uniform upload.
    #[must_use]
    pub fn to_gpu_vec4(&self, eval: &ScreenFogEvaluation) -> [f32; 4] {
        [
            self.u,
            self.v,
            SCREEN_FOG_UV_HALF_SPAN,
            f32::from(eval.gs_alpha_u8) / 128.0,
        ]
    }
}

/// Evaluates exact 1:1 `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`, `Fog/fog.c:2704`) &
/// `sh2pc.exe` `FUN_00486fc0` (`0x00486fc0`, `sh2pc_00480000.c:4285-4287`,
/// `D3DTSS_COLOROP = D3DTOP_MODULATE2X [5]`, `COLORARG1 = TEXTURE [2]`, `COLORARG2 = CURRENT [1]`)
/// and `FUN_00487210` (`0x00487210`, `sh2pc_00480000.c:4366`, vertex diffuse = `fogSetColor` RGB):
/// `clamp(texel * fog_color_rgb * 2.0, 0.0, 1.0)`.
#[must_use]
#[inline]
pub fn modulate_screen_fog_rgb(texel: f32, fog_color_rgb: [f32; 3]) -> [f32; 3] {
    [
        (texel * fog_color_rgb[0] * 2.0).clamp(0.0, 1.0),
        (texel * fog_color_rgb[1] * 2.0).clamp(0.0, 1.0),
        (texel * fog_color_rgb[2] * 2.0).clamp(0.0, 1.0),
    ]
}

/// Fullscreen 2D screen-space fog overlay pipeline (`SLUS_202.28` `fog_view_screen_fog`
/// `0x0016c1c0`, `Fog/fog.c:2635-2637`; `sh2pc.exe` `FUN_00487210` `0x00487210`,
/// `sh2pc_00480000.c:5817-5819`).
///
/// Rendered onto `fog_color_view` AFTER all 3D geometry, Toluca Lake water, post-depth-fog
/// skeletal transparent hair fringe (`TransparentFringeFogged`), and 3D fog particles
/// (`spkSetOTPacketS(..., 0xffffffffffffffff, 1)`), so opaque hair (`Opaque`/`TransparentCore`)
/// and semi-transparent hair fringe (`TransparentFringeFogged`) receive identical screen-fog
/// compositing (`SH2-197`).
pub struct ScreenFogPipeline {
    /// Fullscreen alpha-blending render pipeline (`BlendState::ALPHA_BLENDING`, no depth).
    pub pipeline: wgpu::RenderPipeline,
    /// Bind group layout `@group(0)` (`fog_buffer`, `fog_noise_tex`, `fog_noise_sampler`).
    pub bind_group_layout: wgpu::BindGroupLayout,
}

impl ScreenFogPipeline {
    /// WGSL shader implementing exact 1:1 `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`,
    /// `Fog/fog.c:2695-2711`) and `sh2pc.exe` `FUN_00487210` (`0x00487210`,
    /// `sh2pc_00480000.c:4354-4366`) + SH2:EE `FogFix.cpp:81-88` enhanced mode.
    pub const WGSL_SHADER: &'static str = r#"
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

@group(0) @binding(0) var<uniform> fog: FogUniforms;
@group(0) @binding(1) var fog_noise_tex: texture_2d<f32>;
@group(0) @binding(2) var fog_noise_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) idx: u32) -> VertexOutput {
    // Fullscreen triangle covering NDC [-1, 1] x [-1, 1] with UV [0, 1] top-to-bottom.
    var pos = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var uvs = array<vec2<f32>, 3>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(2.0, 1.0),
        vec2<f32>(0.0, -1.0),
    );
    var out: VertexOutput;
    out.clip_pos = vec4<f32>(pos[idx], 0.0, 1.0);
    out.uv = uvs[idx];
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let effective_density = clamp(fog.density * fog.fog_color.a, 0.0, 2.0);
    let screen_fog_alpha = clamp(fog.screen_fog_uv.w * effective_density, 0.0, 1.0);
    if (fog.screen_fog_uv.w <= 0.001 || screen_fog_alpha <= 0.001) {
        discard;
    }

    let volumetric_mode = fog.layer_transparencies.z > 0.5;
    let is_classic_ps2 = !volumetric_mode || fog.step_count <= 1u;

    // Exact 1:1 `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`, `Fog/fog.c:2695-2711`) &
    // `sh2pc.exe` `FUN_00487210` (`0x00487210`, `sh2pc_00480000.c:4354-4366`) + `FogFix.cpp:81-88`:
    // - In `ClassicPs2` mode (`is_classic_ps2`), enforce exact PS2 square `±0.125` UV half-span
    //   (`fog.screen_fog_uv.z`) and pure vertex alpha `As = (fog_color_a * fog_alpha_param) >> 9`.
    // - In `ModernVolumetric` / Enhanced mode, allow SH2:EE `layer1_uv_scale.xy` (`[0.250, 0.125]`)
    //   and texture-modulated blend (`screen_fog_alpha * screen_fog_texel`).
    let classic_half_span = vec2<f32>(fog.screen_fog_uv.z, fog.screen_fog_uv.z);
    let enhanced_half_span = select(
        classic_half_span,
        fog.layer1_uv_scale.xy,
        fog.layer1_uv_scale.x > 0.001 && fog.layer1_uv_scale.y > 0.001,
    );
    let half_span = select(enhanced_half_span, classic_half_span, is_classic_ps2);
    let screen_uv_window = fog.screen_fog_uv.xy + (in.uv - vec2<f32>(0.5)) * (half_span * 2.0);
    let screen_fog_texel = textureSampleLevel(fog_noise_tex, fog_noise_sampler, screen_uv_window, 0.0).r;
    // Exact `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`, `Fog/fog.c:2704`: GS RGBAQ vertex
    // color carries `_DAT_0058153c & 0xffffff` from `fogSetColor` `0x0016c410`, GS `TFX=MODULATE`
    // `(C_tex * C_vert) >> 7`) & `sh2pc.exe` `FUN_00486fc0` (`0x00486fc0`, `sh2pc_00480000.c:4285-4287`,
    // `D3DTSS_COLOROP = D3DTOP_MODULATE2X [5]`): `fog.particle_color.rgb` is already normalized in
    // PS2 GS `C_vert / 128.0` units (identical to `particles.rs`, distinct from indoor black `FOGCOL`
    // depth fog in `ps185`/`ps189`/`ps193`, `SH2-389`):
    let screen_fog_rgb = clamp(
        vec3<f32>(screen_fog_texel) * fog.particle_color.rgb,
        vec3<f32>(0.0),
        vec3<f32>(1.0),
    );
    // Exact `sh2pc.exe` `FUN_00486fc0` (`0x00486fc0`, `sh2pc_00480000.c:4288-4290`,
    // `D3DTSS_ALPHAOP = D3DTOP_MODULATE(TEXTURE, DIFFUSE)`) & PS2 GS CLUT alpha modulation
    // (`fog_set_defpacket` `0x00168880`):
    // - `ClassicPs2` preserves exact `clamp(screen_fog_alpha * screen_fog_texel, 0.0, 1.0)`.
    // - `ModernVolumetric` (`native-upgrade`) uses unattenuated `SLUS_202.28` `fog_view_screen_fog`
    //   (`0x0016c1c0`) vertex alpha `As = (fog_color_a * fog_alpha_param) >> 9` (`screen_fog_alpha`)
    //   so tight courtyards (`cb03` cam #22, `alpha_u8 = 16`) retain visible mist (`SH2-429`).
    let screen_blend = select(
        screen_fog_alpha,
        clamp(screen_fog_alpha * screen_fog_texel, 0.0, 1.0),
        is_classic_ps2,
    );
    return vec4<f32>(screen_fog_rgb, screen_blend);
}
"#;

    /// Compiles the fullscreen screen-space fog overlay render pipeline.
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Screen Fog Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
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
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Screen Fog Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Screen Fog WGSL Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SHADER.into()),
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Screen Fog Overlay Render Pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::COLOR,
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
    fn test_fog_view_screen_fog_uv_wrap_and_alpha() {
        let mut st = ScreenFogState { u: 0.5, v: 0.5 };
        let eval = st.step(&ScreenFogStepInput {
            cam_delta: Vec3::new(2000.0, 0.0, 0.0),
            area_size: 2000.0,
            wind_vec: Vec3::ZERO,
            dt_scale: 1.0,
            world_view_rot: Mat3::IDENTITY,
            fog_color_a: 0x80,
            fog_alpha_param: 0x80,
        });
        // cam_term.x = 2000 * (0.1 / 2000) = 0.1; u = 0.5 - 0.1 * 0.25 = 0.475
        assert!((st.u - 0.475).abs() < 1e-6);
        assert!((eval.uv_min[0] - 0.35).abs() < 1e-6);
        assert!((eval.uv_max[0] - 0.60).abs() < 1e-6);
        // (128 * 128) >> 9 = 16384 >> 9 = 32
        assert_eq!(eval.gs_alpha_u8, 32);
    }

    #[test]
    fn test_screen_fog_drifts_continuously_when_camera_stationary() {
        let mut st = ScreenFogState { u: 0.5, v: 0.5 };
        // Stationary camera (`cam_delta = 0`), wind_type = 0 (`wind_vec = [0.4, 0, 0]`), unscaled 60 Hz (`dt_scale = 1.0`)
        for _ in 0..60 {
            st.step(&ScreenFogStepInput {
                cam_delta: Vec3::ZERO,
                area_size: 2000.0,
                wind_vec: Vec3::new(0.4, 0.0, 0.0),
                dt_scale: 1.0,
                world_view_rot: Mat3::IDENTITY,
                fog_color_a: 0x80,
                fog_alpha_param: 0x10,
            });
        }
        // Expected UV drift after 60 frames: 60 * 0.4 * 0.005 * 0.25 = 0.03 -> u = 0.5 - 0.03 = 0.47
        assert!(
            (st.u - 0.47).abs() < 1e-5,
            "expected u=0.47 after 1 s of stationary 0.4 wind, got {}",
            st.u
        );
        assert!((st.v - 0.5).abs() < 1e-6);
    }

    #[test]
    fn test_screen_fog_strict_ps2_vs_forward_z_parallax_option() {
        // Pure forward camera motion (`view_delta = (0, 0, -50)` with `prev_cam - curr_cam`):
        // - Strict 1:1 PS2 (`forward_z_parallax = false`) keeps `u`/`v` unchanged when wind == 0.
        // - Opt-in `forward_z_parallax = true` drifts `u`/`v` smoothly with forward motion.
        let input = ScreenFogStepInput {
            cam_delta: Vec3::new(0.0, 0.0, -50.0),
            area_size: PS2_FOG_DEFAULT_PROJECTION,
            wind_vec: Vec3::ZERO,
            dt_scale: 1.0,
            world_view_rot: Mat3::IDENTITY,
            fog_color_a: PS2_FOG_DEFAULT_COLOR_ALPHA_U8,
            fog_alpha_param: 0x10,
        };
        let mut ps2 = ScreenFogState { u: 0.5, v: 0.5 };
        ps2.step_with_options(&input, false);
        assert!((ps2.u - 0.5).abs() < 1e-6);
        assert!((ps2.v - 0.5).abs() < 1e-6);

        let mut enhanced = ScreenFogState { u: 0.5, v: 0.5 };
        enhanced.step_with_options(&input, true);
        assert!((enhanced.u - 0.5).abs() > 1e-4);
        assert!((enhanced.v - 0.5).abs() > 1e-4);
    }

    #[test]
    fn test_screen_fog_wgsl_preserves_classic_ps2_and_unattenuated_modern_alpha() {
        let src = ScreenFogPipeline::WGSL_SHADER;
        assert!(
            src.contains("select(\n        screen_fog_alpha,\n        clamp(screen_fog_alpha * screen_fog_texel, 0.0, 1.0),\n        is_classic_ps2,\n    )"),
            "ModernVolumetric must use unattenuated vertex alpha while ClassicPs2 stays texel-modulated (SH2-429)"
        );
        assert!(
            src.contains("modern_fog_params: vec4<f32>"),
            "ScreenFogPipeline FogUniforms must match 240-byte Rust layout (SH2-429)"
        );
    }
}
