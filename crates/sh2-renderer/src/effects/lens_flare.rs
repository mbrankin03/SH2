//! Screen-space additive 7-sprite lens flare pipeline (`Lens/lens_flare.c`, `lens_flare.tbn2`).

use bytemuck::{Pod, Zeroable};
use sh2_core::lighting::LensFlareQuad;

/// Maximum simultaneous lens flare quads in the reusable GPU vertex buffer (`256` supports
/// multiple full 27-quad 4-layer PS2 flares simultaneously).
pub const MAX_GPU_LENS_FLARE_QUADS: usize = 256;

/// Exponential visibility smoothing rate (`0.3`) from `SLUS_202.28` `kari_shLensFlareDraw`
/// (`0x00184ef0`, `Lens/kari_lf_draw.c` line 236: `rate += delta * 0.3`).
pub const PS2_LENS_FLARE_SMOOTH_RATE: f32 = 0.3;

/// PS2 NTSC pixel aspect multiplier (`512.0 / 448.0`) applied to lens flare vertical radius in
/// `SLUS_202.28` `shLensFlareDrawCommon` (`0x00184bf0`, `Lens/kari_lf_draw.c` line 183).
pub const PS2_LENS_FLARE_Y_ASPECT: f32 = 512.0 / 448.0;

/// Consecutive visible frames required before `shLensFlareLightCenterIsVisible` (`0x00187090`,
/// `Lens/lens_flare.c` line 67: `_lf_flicker_on < 4`) reports the flare center as unoccluded.
pub const PS2_LENS_FLARE_FLICKER_FRAMES: u32 = 4;

/// Authentic PS2 lens flare evaluation cadence (`30.0` Hz `draw_main` loop) used by
/// [`LensFlareSmoother::step_dt`] to make the `0.3` exponential smoothing and 4-frame debounce
/// framerate-independent at 60/120/240/unlimited Hz.
pub const PS2_LENS_FLARE_CADENCE_HZ: f32 = 30.0;

/// Stateful PS2 lens flare visibility smoother matching `SLUS_202.28` `kari_shLensFlareDraw`
/// (`0x00184ef0`), `shLensFlareDrawCommon` (`0x00184bf0`), and `shLensFlareLightCenterIsVisible`
/// (`0x00187090`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct LensFlareSmoother {
    /// Smoothed effect intensity rate (`_DAT_010137d8`, range `0.0..=2.0`).
    pub current_rate: f32,
    /// Consecutive unoccluded frames counter (`_lf_flicker_on` in `0x00187090`).
    pub flicker_on_frames: u32,
    /// Continuous-time unoccluded accumulator in seconds for framerate-independent [`Self::step_dt`].
    pub flicker_on_secs: f32,
}

impl LensFlareSmoother {
    /// Advances the visibility debounce (`0x00187090`) and `0.3` exponential smoothing (`0x00184ef0`)
    /// for one frame, returning the updated smoothed rate.
    ///
    /// When `camera_is_smooth` is `false` (`shLensFlareCameraIsSmooth` `0x00187070`, camera cut),
    /// snaps `current_rate` immediately to `0.0`.
    pub fn step(&mut self, center_visible: bool, target_rate: f32, camera_is_smooth: bool) -> f32 {
        let debounced_visible = if !center_visible {
            self.flicker_on_frames = 0;
            false
        } else if self.flicker_on_frames < PS2_LENS_FLARE_FLICKER_FRAMES {
            self.flicker_on_frames += 1;
            false
        } else {
            true
        };

        let delta = if debounced_visible {
            target_rate - self.current_rate
        } else {
            -self.current_rate
        };
        self.current_rate += delta * PS2_LENS_FLARE_SMOOTH_RATE;

        if !camera_is_smooth {
            self.current_rate = 0.0;
        }
        self.current_rate
    }

    /// Framerate-independent equivalent of [`Self::step`] for 60/120/240/unlimited Hz rendering.
    ///
    /// Converts PS2's 30 Hz `0.3` per-frame smoothing (`0x00184ef0`) into exact continuous time
    /// `alpha = 1.0 - (1.0 - 0.3).powf(dt_secs * 30.0)` and measures the 4-frame debounce
    /// (`0x00187090`) as `4.0 / 30.0` seconds. At `dt_secs == 1.0 / 30.0`, matches [`Self::step`]
    /// identically.
    pub fn step_dt(
        &mut self,
        center_visible: bool,
        target_rate: f32,
        camera_is_smooth: bool,
        dt_secs: f32,
    ) -> f32 {
        let safe_dt = if dt_secs.is_finite() && dt_secs > 0.0 {
            dt_secs
        } else {
            0.0
        };
        let debounce_secs = (PS2_LENS_FLARE_FLICKER_FRAMES as f32) / PS2_LENS_FLARE_CADENCE_HZ;
        let debounced_visible = if !center_visible {
            self.flicker_on_secs = 0.0;
            self.flicker_on_frames = 0;
            false
        } else if self.flicker_on_secs < debounce_secs - 1e-6 {
            self.flicker_on_secs += safe_dt;
            self.flicker_on_frames =
                (self.flicker_on_secs * PS2_LENS_FLARE_CADENCE_HZ).floor() as u32;
            false
        } else {
            self.flicker_on_frames = PS2_LENS_FLARE_FLICKER_FRAMES;
            true
        };

        let alpha =
            1.0 - (1.0 - PS2_LENS_FLARE_SMOOTH_RATE).powf(safe_dt * PS2_LENS_FLARE_CADENCE_HZ);
        let delta = if debounced_visible {
            target_rate - self.current_rate
        } else {
            -self.current_rate
        };
        self.current_rate += delta * alpha;

        if !camera_is_smooth {
            self.current_rate = 0.0;
        }
        self.current_rate
    }

    /// Evaluates the PS2 sprite radius scale factor `(rate + 3.0) / 4.0`
    /// (`shLensFlareDrawCommon` `0x00184bf0` line 180).
    #[must_use]
    pub fn size_scale(rate: f32) -> f32 {
        (rate + 3.0) / 4.0
    }

    /// Evaluates the PS2 `(half_w, half_h)` for a sprite with `base_half_w` and smoothed `rate`,
    /// applying `(rate + 3.0) / 4.0` size scaling and `512.0 / 448.0` Y-aspect ratio
    /// (`shLensFlareDrawCommon` `0x00184bf0` lines 180-183).
    #[must_use]
    pub fn evaluate_sprite_half_extents(base_half_w: f32, rate: f32) -> [f32; 2] {
        let rx = base_half_w * Self::size_scale(rate);
        let ry = rx * PS2_LENS_FLARE_Y_ASPECT;
        [rx, ry]
    }
}

/// Applies PS2 `kari_shLensFlareDraw` (`0x00184ef0`) / `shLensFlareDrawCommon` (`0x00184bf0`)
/// size scaling `(rate + 3.0) / 4.0`, `512.0 / 448.0` Y aspect, and color intensity scaling
/// in-place to a slice of [`GpuLensFlareQuad`]s.
pub fn apply_ps2_lens_flare_smoothing(quads: &mut [GpuLensFlareQuad], rate: f32) {
    let size_mul = LensFlareSmoother::size_scale(rate);
    for q in quads {
        let cx = 0.25 * (q.corners_top[0] + q.corners_top[2] + q.corners_bot[0] + q.corners_bot[2]);
        let cy = 0.25 * (q.corners_top[1] + q.corners_top[3] + q.corners_bot[1] + q.corners_bot[3]);
        let half_w = 0.5 * (q.corners_top[2] - q.corners_top[0]).abs() * size_mul;
        let half_h = half_w * PS2_LENS_FLARE_Y_ASPECT;
        q.corners_top = [cx - half_w, cy + half_h, cx + half_w, cy + half_h];
        q.corners_bot = [cx - half_w, cy - half_h, cx + half_w, cy - half_h];
        q.color[0] = (q.color[0] * rate).clamp(0.0, 1.0);
        q.color[1] = (q.color[1] * rate).clamp(0.0, 1.0);
        q.color[2] = (q.color[2] * rate).clamp(0.0, 1.0);
    }
}

/// Exact 4 unique vertices of the 6-vertex `D3DPT_TRIANGLESTRIP` visibility prism in
/// `sh2pc.exe` `FUN_00511520` (`0x00511520`, `sh2pc_00510000.c:773-805`), in PS2 mm offsets
/// relative to `flash_pos` (`0x0069f344 = 6.0`, `0x006c3258 = 5.1000004`, `0x0062ede0 = 3.0`).
/// Strip vertex order is `[v0, v1, v2, v3, v0, v1]`.
pub const PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM: [[f32; 3]; 4] = [
    [0.0, -6.0, 0.0],
    [5.100_000_4, 3.0, -3.0],
    [0.0, 3.0, 6.0],
    [-5.100_000_4, 3.0, -3.0],
];

/// Full 6-vertex `D3DPT_TRIANGLESTRIP` visibility prism from `sh2pc.exe` `FUN_00511520`
/// (`0x00511520`, `sh2pc_00510000.c:773-805`), in PS2 mm offsets around `flash_pos`.
pub const PC_LENS_FLARE_PRISM_STRIP_OFFSETS_MM: [[f32; 3]; 6] = [
    PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[0],
    PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[1],
    PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[2],
    PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[3],
    PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[0],
    PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM[1],
];

/// Projects the 4 unique vertices of `sh2pc.exe` `FUN_00511520`'s 6-vertex visibility prism
/// around `flash_pos_mm` into `[u, v, ndc_z, enabled]` for GPU Reverse-Z depth testing.
#[must_use]
pub fn project_lens_flare_prism_uvz(
    flash_pos_mm: glam::Vec3,
    view_proj: glam::Mat4,
) -> [[f32; 4]; 4] {
    PC_LENS_FLARE_PRISM_UNIQUE_OFFSETS_MM.map(|offset| {
        let p = flash_pos_mm + glam::Vec3::from_array(offset);
        let clip = view_proj * p.extend(1.0);
        if clip.w > 1e-5 {
            let ndc = clip.truncate() / clip.w;
            [ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5, ndc.z, 1.0]
        } else {
            [-1.0, -1.0, -1.0, 0.0]
        }
    })
}

/// Instanced GPU quad record for [`LensFlarePipeline`] (`144` bytes, 16-byte aligned).
///
/// Supports arbitrary 4-corner rotated quads (Layer 2's 16 starburst rays in
/// `kari_shLensFlareEffect_Draw` `0x00185140`) as well as axis-aligned sprites.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuLensFlareQuad {
    /// Top-left and top-right NDC corners `[tl_x, tl_y, tr_x, tr_y]`.
    pub corners_top: [f32; 4],
    /// Bottom-left and bottom-right NDC corners `[bl_x, bl_y, br_x, br_y]`.
    pub corners_bot: [f32; 4],
    /// `(u_min, v_min, u_max, v_max)` in `lens_flare.tbn2`.
    pub uv_rect: [f32; 4],
    /// Additive linear RGBA tint.
    pub color: [f32; 4],
    /// Light-source screen UV and Reverse-Z NDC depth `[center_u, center_v, light_ndc_z, enabled]`
    /// for 1:1 GPU Z-buffer occlusion (`shLensFlareLightCenterIsVisible` `SLUS_202.28` `0x00187090`,
    /// `Lens/lens_flare.c:63`: `light_z < zbuffer_pixel` => occluded).
    pub center_depth: [f32; 4],
    /// Projected 4 unique vertices `[u, v, ndc_z, enabled]` of `sh2pc.exe` `FUN_00511520`'s
    /// 6-vertex `D3DPT_TRIANGLESTRIP` visibility prism (`0x00511520`). When all `.w <= 0.5`,
    /// `fs_main` falls back to the single-point `center_depth` test.
    pub prism_verts: [[f32; 4]; 4],
}

impl GpuLensFlareQuad {
    /// Constructs an axis-aligned [`GpuLensFlareQuad`] from `[cx, cy, half_w, half_h]`.
    #[must_use]
    pub fn from_rect(rect: [f32; 4], uv_rect: [f32; 4], color: [f32; 4]) -> Self {
        let [cx, cy, hw, hh] = rect;
        Self {
            corners_top: [cx - hw, cy + hh, cx + hw, cy + hh],
            corners_bot: [cx - hw, cy - hh, cx + hw, cy - hh],
            uv_rect,
            color,
            center_depth: [0.5, 0.5, 1.0, 0.0],
            prism_verts: [[0.0; 4]; 4],
        }
    }

    /// Attaches the light center's projected UV and Reverse-Z NDC depth for GPU Z-buffer occlusion
    /// (`shLensFlareLightCenterIsVisible` `SLUS_202.28` `0x00187090`).
    #[must_use]
    pub const fn with_center_depth(mut self, center_uv: [f32; 2], light_ndc_z: f32) -> Self {
        self.center_depth = [center_uv[0], center_uv[1], light_ndc_z, 1.0];
        self
    }

    /// Attaches both the light center and the 4 unique projected vertices of `sh2pc.exe`
    /// `FUN_00511520`'s 6-vertex 3D visibility prism so `x_jlight.mdl` (`0x0705`) cannot
    /// self-occlude its own lens flare (`SH2-446`).
    #[must_use]
    pub const fn with_prism_depth(
        mut self,
        center_uv: [f32; 2],
        light_ndc_z: f32,
        prism_verts: [[f32; 4]; 4],
    ) -> Self {
        self.center_depth = [center_uv[0], center_uv[1], light_ndc_z, 1.0];
        self.prism_verts = prism_verts;
        self
    }

    /// Returns the axis-aligned half-extents `[half_w, half_h]` of this quad in NDC.
    #[must_use]
    pub fn half_extents(&self) -> [f32; 2] {
        [
            0.5 * (self.corners_top[2] - self.corners_top[0]).abs(),
            0.5 * (self.corners_top[1] - self.corners_bot[1]).abs(),
        ]
    }
}

impl From<LensFlareQuad> for GpuLensFlareQuad {
    fn from(q: LensFlareQuad) -> Self {
        Self {
            corners_top: [
                q.corners_ndc[0][0],
                q.corners_ndc[0][1],
                q.corners_ndc[1][0],
                q.corners_ndc[1][1],
            ],
            corners_bot: [
                q.corners_ndc[2][0],
                q.corners_ndc[2][1],
                q.corners_ndc[3][0],
                q.corners_ndc[3][1],
            ],
            uv_rect: [q.uv_min[0], q.uv_min[1], q.uv_max[0], q.uv_max[1]],
            color: q.color_rgba,
            center_depth: [0.5, 0.5, 1.0, 0.0],
            prism_verts: [[0.0; 4]; 4],
        }
    }
}

/// Additive-blended screen-space pipeline for 4-layer `lens_flare.tbn2` halo & starburst flares.
pub struct LensFlarePipeline {
    pub pipeline: wgpu::RenderPipeline,
    pub texture_bind_group_layout: wgpu::BindGroupLayout,
}

impl LensFlarePipeline {
    pub(crate) const WGSL_SHADER: &'static str = r#"
@group(0) @binding(0) var flare_tex: texture_2d<f32>;
@group(0) @binding(1) var flare_sampler: sampler;
@group(0) @binding(2) var scene_depth: texture_depth_2d;

struct InstanceInput {
    @location(0) corners_top: vec4<f32>,
    @location(1) corners_bot: vec4<f32>,
    @location(2) uv_rect: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) center_depth: vec4<f32>,
    @location(5) prism_v0: vec4<f32>,
    @location(6) prism_v1: vec4<f32>,
    @location(7) prism_v2: vec4<f32>,
    @location(8) prism_v3: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) center_depth: vec4<f32>,
    @location(3) prism_v0: vec4<f32>,
    @location(4) prism_v1: vec4<f32>,
    @location(5) prism_v2: vec4<f32>,
    @location(6) prism_v3: vec4<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstanceInput) -> VertexOutput {
    let tl = inst.corners_top.xy;
    let tr = inst.corners_top.zw;
    let bl = inst.corners_bot.xy;
    let br = inst.corners_bot.zw;

    var positions = array<vec2<f32>, 6>(bl, br, tr, bl, tr, tl);
    var uvs = array<vec2<f32>, 6>(
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 1.0),
        vec2<f32>(1.0, 0.0),
        vec2<f32>(0.0, 0.0),
    );
    let pos = positions[vid];
    let t = uvs[vid];
    let uv = mix(inst.uv_rect.xy, inst.uv_rect.zw, t);

    var out: VertexOutput;
    out.clip_position = vec4<f32>(pos, 0.0, 1.0);
    out.uv = uv;
    out.color = inst.color;
    out.center_depth = inst.center_depth;
    out.prism_v0 = inst.prism_v0;
    out.prism_v1 = inst.prism_v1;
    out.prism_v2 = inst.prism_v2;
    out.prism_v3 = inst.prism_v3;
    return out;
}

fn sample_visible_reverse_z(s: vec4<f32>, dims: vec2<i32>) -> bool {
    // Off-screen / behind-far / in-front-of-near guard (`SLUS_202.28`
    // `shLensFlareSetLightSeed` `0x00187180`, `Lens/lens_flare.c:96-114`).
    if (s.w <= 0.5 || s.x < 0.0 || s.x > 1.0 || s.y < 0.0 || s.y > 1.0 || s.z < 0.0 || s.z > 1.0) {
        return false;
    }
    let px = clamp(vec2<i32>(s.xy * vec2<f32>(dims)), vec2<i32>(0), dims - vec2<i32>(1));
    // Reverse-Z (`1.0` near, `0.0` far): `light_z >= z_buf` passes (`0x00187090`).
    return s.z >= textureLoad(scene_depth, px, 0);
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    if (in.center_depth.w > 0.5) {
        let dims = vec2<i32>(textureDimensions(scene_depth));
        let has_prism = in.prism_v0.w > 0.5 || in.prism_v1.w > 0.5 || in.prism_v2.w > 0.5 || in.prism_v3.w > 0.5;
        var vis = sample_visible_reverse_z(in.center_depth, dims);
        if (!vis && has_prism) {
            // Retail `sh2pc.exe` `FUN_00511520` (`0x00511520`, `sh2pc_00510000.c:773-805`)
            // 6-vertex prism visibility test (4 unique corners): pass if any corner passes Z.
            vis = sample_visible_reverse_z(in.prism_v0, dims)
                || sample_visible_reverse_z(in.prism_v1, dims)
                || sample_visible_reverse_z(in.prism_v2, dims)
                || sample_visible_reverse_z(in.prism_v3, dims);
        }
        if (!vis) {
            discard;
        }
    }
    let sample_rgba = textureSample(flare_tex, flare_sampler, in.uv);
    let rgb = sample_rgba.rgb * in.color.rgb * sample_rgba.a;
    return vec4<f32>(rgb, sample_rgba.a * in.color.a);
}
"#;

    /// Creates the additive-blended screen-space lens flare render pipeline.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        hdr_color_format: wgpu::TextureFormat,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Lens Flare Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SHADER.into()),
        });

        let texture_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Lens Flare Texture Bind Group Layout"),
                entries: &[
                    wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Float { filterable: true },
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 1,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                        count: None,
                    },
                    wgpu::BindGroupLayoutEntry {
                        binding: 2,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Texture {
                            sample_type: wgpu::TextureSampleType::Depth,
                            view_dimension: wgpu::TextureViewDimension::D2,
                            multisampled: false,
                        },
                        count: None,
                    },
                ],
            });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Lens Flare Pipeline Layout"),
            bind_group_layouts: &[Some(&texture_bind_group_layout)],
            immediate_size: 0,
        });

        let instance_vb = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<GpuLensFlareQuad>() as u64,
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
                wgpu::VertexAttribute {
                    offset: 48,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 64,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 80,
                    shader_location: 5,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 96,
                    shader_location: 6,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 112,
                    shader_location: 7,
                    format: wgpu::VertexFormat::Float32x4,
                },
                wgpu::VertexAttribute {
                    offset: 128,
                    shader_location: 8,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }];

        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Lens Flare Pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(instance_vb[0].clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr_color_format,
                    blend: Some(additive),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        });

        Self {
            pipeline,
            texture_bind_group_layout,
        }
    }
}

/// Generates a procedural 128x128 radial halo fallback texture matching the 4-quadrant layout of
/// `lens_flare.tbn2` when retail assets are unavailable (e.g. headless unit tests).
#[must_use]
pub fn generate_procedural_lens_flare_rgba(size: u32) -> Vec<u8> {
    let s = size.max(16);
    let mut out = vec![0u8; (s * s * 4) as usize];
    let half = (s as f32) * 0.5;
    for y in 0..s {
        for x in 0..s {
            // 2x2 sub-atlas of soft radial glows
            let lx = ((x as f32) % half) / half * 2.0 - 1.0;
            let ly = ((y as f32) % half) / half * 2.0 - 1.0;
            let r = (lx * lx + ly * ly).sqrt();
            let v = (1.0 - r).clamp(0.0, 1.0).powf(2.2);
            let b = (v * 255.0).round() as u8;
            let idx = ((y * s + x) * 4) as usize;
            out[idx] = b;
            out[idx + 1] = b;
            out[idx + 2] = b;
            out[idx + 3] = b;
        }
    }
    out
}

#[cfg(test)]
#[path = "lens_flare_tests.rs"]
mod tests;
