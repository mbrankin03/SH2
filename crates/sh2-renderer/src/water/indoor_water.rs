//! Flooded Lakeview Hotel Basement (`HH_Class_Water_10..15`) & indoor water pipeline (`SH2-104`).
//!
//! Renders multi-rect indoor water grids (`SLUS_202.28` `_Area_Info_List` `0x0036f510..0x0036fe10`)
//! with retail `data/pic/effect/water02.tbn2` (`0x52EF`), supporting:
//! - `ClassicPs2`: 1:1 Vanilla PS2 `water02.tbn2` + flashlight cone + `Specular_Calculator` (`0x00260080`).
//! - `EnhancedEdition`: SH2:EE `WaterEnhancement.cpp` DuDv refraction + caustics + `HotelWater.cpp`.
//! - `NativeEnhanced`: SH2:EE DuDv + caustics + `HotelWater.cpp` + `150.0` mm depth-buffer shoreline blend.

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use sh2_core::config::WaterQualityMode;
use sh2_core::effects::{
    hotel_water_override, water_dudv_uv_addition, water_room_profile, IndoorWaterRoomSpec,
    WATER_SHORELINE_DEPTH_INDOOR_MM,
};
use wgpu::util::DeviceExt;

use super::dudv_assets::WaterUtilityTextures;

/// GPU vertex for indoor / Hotel Basement water surfaces (`HH_Class_Water_10..15`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct IndoorWaterVertex {
    /// World-space position in PS2 mm.
    pub position: [f32; 3],
    /// Base `water02.tbn2` texture UV coordinates.
    pub uv: [f32; 2],
    /// Per-vertex wave ripple vertical displacement in PS2 mm.
    pub wave_height_mm: f32,
}

/// GPU uniform block for [`IndoorWaterPipeline`].
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct IndoorWaterUniforms {
    /// Active camera view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// Active camera inverse projection matrix for depth-buffer shoreline linearization.
    pub inv_proj: [[f32; 4]; 4],
    /// `[cam_x, cam_y, cam_z, flashlight_enabled (0/1)]`.
    pub cam_pos_and_flash: [f32; 4],
    /// `[spot_x, spot_y, spot_z, outer_cone_cos]`.
    pub spot_pos_and_cos: [f32; 4],
    /// `[spot_dir_x, spot_dir_y, spot_dir_z, inner_cone_cos]`.
    pub spot_dir_and_inner: [f32; 4],
    /// `[spot_r * Light_Base, spot_g * Light_Base, spot_b * Light_Base, light_alpha]`.
    pub light_rgba: [f32; 4],
    /// `[amb_r * Amb_Base, amb_g * Amb_Base, amb_b * Amb_Base, amb_alpha]`.
    pub ambient_rgba: [f32; 4],
    /// Flashlight-off `Ambient_Color2` (PS2 `[19,19,19,255]` or `HotelWater.cpp` override).
    pub ambient_off_rgba: [f32; 4],
    /// Ripple `SpecularRgba` (PS2 `[255,255,255,64]` or `HotelWater.cpp` override).
    pub specular_rgba: [f32; 4],
    /// `[fog_r, fog_g, fog_b, fog_strength]`.
    pub fog_color: [f32; 4],
    /// `[fog_near_mm, fog_far_mm, uv_scroll_u, uv_scroll_v]`.
    pub fog_and_uv: [f32; 4],
    /// `[water_quality_mode (0/1/2), dudv_uv_add, dudv_scale, dudv_spec_scale]`.
    pub enhance_params: [f32; 4],
    /// `[spec_mult, spec_uv_mult, shoreline_depth_mm, 0.0]`.
    pub caustics_and_shore: [f32; 4],
}

impl Default for IndoorWaterUniforms {
    fn default() -> Self {
        Self {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            inv_proj: Mat4::IDENTITY.to_cols_array_2d(),
            cam_pos_and_flash: [0.0, -1_500.0, 0.0, 0.0],
            spot_pos_and_cos: [0.0, -1_200.0, 0.0, 0.82],
            spot_dir_and_inner: [0.0, 0.4, 0.9165, 0.95],
            light_rgba: [16.0, 16.0, 16.0, 128.0],
            ambient_rgba: [64.0, 64.0, 64.0, 32.0],
            ambient_off_rgba: [19.0, 19.0, 19.0, 255.0],
            specular_rgba: [255.0, 255.0, 255.0, 64.0],
            fog_color: [0.04, 0.04, 0.05, 0.0],
            fog_and_uv: [2_000.0, 14_000.0, 0.0, 0.0],
            enhance_params: [0.0, 0.0, 0.01, 0.009],
            caustics_and_shore: [0.05, 0.45, WATER_SHORELINE_DEPTH_INDOOR_MM, 0.0],
        }
    }
}

impl IndoorWaterUniforms {
    /// Builds [`IndoorWaterUniforms`] for a PS2 [`IndoorWaterRoomSpec`] under `quality_mode`,
    /// automatically applying `HotelWater.cpp` overrides and `WaterEnhancement.cpp` profiles when
    /// `quality_mode != WaterQualityMode::ClassicPs2`.
    #[must_use]
    pub fn for_room(
        spec: &IndoorWaterRoomSpec,
        quality_mode: WaterQualityMode,
        in_game_timer_ms: i64,
        flashlight_on: bool,
    ) -> Self {
        let mut ambient_off = spec.ambient_off_rgba;
        let mut specular = spec.specular_rgba;

        if quality_mode.uses_hotel_water_fixes() {
            if let Some(ov) =
                hotel_water_override(spec.room_id, quality_mode.uses_dudv_refraction())
            {
                if let Some(rgb) = ov.ambient_off_rgb {
                    ambient_off[0] = rgb[0];
                    ambient_off[1] = rgb[1];
                    ambient_off[2] = rgb[2];
                }
                if let Some(a) = ov.ambient_off_alpha {
                    ambient_off[3] = a;
                }
                if let Some(srgb) = ov.specular_rgb {
                    specular[0] = srgb[0];
                    specular[1] = srgb[1];
                    specular[2] = srgb[2];
                }
            }
        }

        let profile = water_room_profile(spec.room_id, 0);
        let (dudv_scale, dudv_spec_scale, spec_mult, spec_uv_mult, shore_mm) = match profile {
            Some(p) => (
                p.dudv_scale,
                p.dudv_spec_scale,
                p.spec_mult,
                p.spec_uv_mult,
                p.shoreline_depth_mm,
            ),
            None => (0.01, 0.04, 0.05, 0.45, WATER_SHORELINE_DEPTH_INDOOR_MM),
        };

        // PS2 circular UV scroll (`hh_class_water_11.c` `HH_Class_Water_11` `0x00260b60`):
        // `angle = degree * (PI/180) * t_secs`, `u = (base_move + base_move*cos(angle))/512`.
        let t_secs = (in_game_timer_ms as f32) * 0.001;
        let angle = spec.uv_degree.to_radians() * t_secs;
        let uv_scroll_u = (spec.uv_base_move + spec.uv_base_move * angle.cos()) / 512.0;
        let uv_scroll_v = (spec.uv_base_move + spec.uv_base_move * angle.sin()) / 512.0;

        Self {
            cam_pos_and_flash: [0.0, -1_500.0, 0.0, if flashlight_on { 1.0 } else { 0.0 }],
            light_rgba: [
                spec.light_base_rgb[0] * 10.0,
                spec.light_base_rgb[1] * 10.0,
                spec.light_base_rgb[2] * 10.0,
                spec.light_alpha,
            ],
            ambient_rgba: [
                spec.amb_base_rgb[0],
                spec.amb_base_rgb[1],
                spec.amb_base_rgb[2],
                spec.amb_alpha,
            ],
            ambient_off_rgba: ambient_off,
            specular_rgba: specular,
            fog_and_uv: [2_000.0, 14_000.0, uv_scroll_u, uv_scroll_v],
            enhance_params: [
                quality_mode.shader_mode(),
                water_dudv_uv_addition(in_game_timer_ms),
                dudv_scale,
                dudv_spec_scale,
            ],
            caustics_and_shore: [spec_mult, spec_uv_mult, shore_mm, 0.0],
            ..Self::default()
        }
    }
}

/// Builds deterministic triangle mesh vertices and indices for all `_Area_Info_List` rectangles
/// in `spec` (`SLUS_202.28` `hh_class_water_10..15.c` `Object_Draw`).
pub fn build_indoor_water_mesh(
    spec: &IndoorWaterRoomSpec,
    z_uv_stretch: f32,
) -> (Vec<IndoorWaterVertex>, Vec<u32>) {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    let sx = spec.uv_scale_st[0].max(0.01);
    let ty = spec.uv_scale_st[1].max(0.01) * z_uv_stretch.max(0.01);

    for area in spec.areas {
        let base_vertex = vertices.len() as u32;
        let nx = area.nx.max(2);
        let nz = area.nz.max(2);
        for iz in 0..nz {
            let local_z = iz as f32 * area.pitch_mm;
            let v = (local_z / (ty * area.pitch_mm)) * 0.25;
            for ix in 0..nx {
                let local_x = ix as f32 * area.pitch_mm;
                let u = (local_x / (sx * area.pitch_mm)) * 0.25;
                vertices.push(IndoorWaterVertex {
                    position: [
                        area.origin_mm[0] + local_x,
                        area.origin_mm[1],
                        area.origin_mm[2] + local_z,
                    ],
                    uv: [u, v],
                    wave_height_mm: 0.0,
                });
            }
        }
        for iz in 0..(nz - 1) {
            for ix in 0..(nx - 1) {
                let i0 = base_vertex + ix + iz * nx;
                let i1 = i0 + 1;
                let i2 = i0 + nx;
                let i3 = i2 + 1;
                indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }
    }

    (vertices, indices)
}

/// GPU pipeline & dynamic mesh buffers for Flooded Hotel Basement / indoor water (`SH2-104`).
pub struct IndoorWaterPipeline {
    pub pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub uniform_buffer: wgpu::Buffer,
    pub base_texture: wgpu::Texture,
    pub base_view: wgpu::TextureView,
    pub bind_group: wgpu::BindGroup,
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
}

impl IndoorWaterPipeline {
    /// Creates the indoor / Hotel Basement water pipeline.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        hdr_format: wgpu::TextureFormat,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Indoor / Hotel Basement Water Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("indoor_water.wgsl").into()),
        });

        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Indoor Water Uniforms"),
            contents: bytemuck::bytes_of(&IndoorWaterUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        // Default 1x1 dark teal water fallback until retail `water02.tbn2` is uploaded.
        let (base_texture, base_view) = create_rgba8_water_tex(
            device,
            queue,
            "Indoor Water Base Texture (Default)",
            1,
            1,
            &[96, 128, 124, 180],
        );

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Indoor Water Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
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
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });

        let bind_group = Self::create_bind_group(
            device,
            &bind_group_layout,
            &uniform_buffer,
            &base_view,
            refraction_view,
            depth_view,
            utility,
        );

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Indoor Water Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Indoor / Hotel Basement Water Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<IndoorWaterVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            offset: 0,
                            shader_location: 0,
                            format: wgpu::VertexFormat::Float32x3,
                        },
                        wgpu::VertexAttribute {
                            offset: 12,
                            shader_location: 1,
                            format: wgpu::VertexFormat::Float32x2,
                        },
                        wgpu::VertexAttribute {
                            offset: 20,
                            shader_location: 2,
                            format: wgpu::VertexFormat::Float32,
                        },
                    ],
                }],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: wgpu::TextureFormat::Depth32Float,
                depth_write_enabled: false,
                depth_compare: wgpu::CompareFunction::LessEqual,
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState::default(),
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview: None,
            cache: None,
        });

        let (init_verts, init_idxs) =
            build_indoor_water_mesh(&sh2_core::effects::WATER_11_HOTEL_BAR, 1.0);
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Indoor Water Vertex Buffer"),
            contents: bytemuck::cast_slice(&init_verts),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Indoor Water Index Buffer"),
            contents: bytemuck::cast_slice(&init_idxs),
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        });

        Self {
            pipeline,
            bind_group_layout,
            uniform_buffer,
            base_texture,
            base_view,
            bind_group,
            vertex_buffer,
            index_buffer,
            index_count: init_idxs.len() as u32,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn create_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniform_buffer: &wgpu::Buffer,
        base_view: &wgpu::TextureView,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Indoor Water Bind Group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(base_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(refraction_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&utility.dudv_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&utility.caustics_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::Sampler(&utility.wrap_linear_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::Sampler(&utility.clamp_linear_sampler),
                },
            ],
        })
    }

    /// Rebuilds the bind group after window resize (recreated `refraction_view` / `depth_view`).
    pub fn rebuild_bind_group(
        &mut self,
        device: &wgpu::Device,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
    ) {
        self.bind_group = Self::create_bind_group(
            device,
            &self.bind_group_layout,
            &self.uniform_buffer,
            &self.base_view,
            refraction_view,
            depth_view,
            utility,
        );
    }

    /// Uploads a decoded retail `water02.tbn2` (or `water01.tbn2`) RGBA8 texture and rebuilds the bind group.
    #[allow(clippy::too_many_arguments)]
    pub fn upload_base_texture(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        rgba: &[u8],
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
    ) {
        let (tex, view) = create_rgba8_water_tex(
            device,
            queue,
            "Indoor Water Base Texture (water02.tbn2)",
            width,
            height,
            rgba,
        );
        self.base_texture = tex;
        self.base_view = view;
        self.rebuild_bind_group(device, refraction_view, depth_view, utility);
    }

    /// Rebuilds the GPU vertex and index buffers for `spec` (`HH_Class_Water_10..15`).
    pub fn set_room_mesh(
        &mut self,
        device: &wgpu::Device,
        spec: &IndoorWaterRoomSpec,
        z_uv_stretch: f32,
    ) {
        let (verts, idxs) = build_indoor_water_mesh(spec, z_uv_stretch);
        self.vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Indoor Water Vertex Buffer"),
            contents: bytemuck::cast_slice(&verts),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        self.index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Indoor Water Index Buffer"),
            contents: bytemuck::cast_slice(&idxs),
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        });
        self.index_count = idxs.len() as u32;
    }

    /// Uploads updated [`IndoorWaterUniforms`] to the GPU.
    pub fn update_uniforms(&self, queue: &wgpu::Queue, uniforms: &IndoorWaterUniforms) {
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(uniforms));
    }

    /// Encodes the indoor water draw call inside an active read-only-depth render pass.
    pub fn draw<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        if self.index_count == 0 {
            return;
        }
        rpass.set_pipeline(&self.pipeline);
        rpass.set_bind_group(0, &self.bind_group, &[]);
        rpass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        rpass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
        rpass.draw_indexed(0..self.index_count, 0, 0..1);
    }
}

fn create_rgba8_water_tex(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    label: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
) -> (wgpu::Texture, wgpu::TextureView) {
    let size = wgpu::Extent3d {
        width: width.max(1),
        height: height.max(1),
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::ImageCopyTexture {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::ImageDataLayout {
            offset: 0,
            bytes_per_row: Some(4 * size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}
