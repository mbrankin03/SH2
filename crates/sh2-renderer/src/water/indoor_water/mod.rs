//! Flooded Lakeview Hotel Basement (`HH_Class_Water_10..15`) & indoor water pipeline (`SH2-104`).
//!
//! Renders multi-rect indoor water grids (`SLUS_202.28` `_Area_Info_List` `0x0036f510..0x0036fe10`)
//! with retail `data/pic/effect/water02.tbn2` (`0x52EF`), supporting:
//! - `ClassicPs2`: 1:1 Vanilla PS2 `water02.tbn2` + flashlight cone + `Specular_Calculator` (`0x00260080`).
//! - `EnhancedEdition`: SH2:EE `WaterEnhancement.cpp` DuDv refraction + caustics + `HotelWater.cpp`.
//! - `NativeEnhanced`: SH2:EE DuDv + caustics + `HotelWater.cpp` + `150.0` mm depth-buffer shoreline blend.

pub mod mesh;

pub use mesh::{build_indoor_water_mesh, IndoorWaterUniforms, IndoorWaterVertex};

use sh2_core::effects::IndoorWaterRoomSpec;
use wgpu::util::DeviceExt;

use super::dudv_assets::WaterUtilityTextures;

/// GPU pipeline & dynamic mesh buffers for Flooded Hotel Basement / indoor water (`SH2-104`).
pub struct IndoorWaterPipeline {
    pub pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub uniform_buffer: wgpu::Buffer,
    pub base_texture: wgpu::Texture,
    pub base_view: wgpu::TextureView,
    pub bind_group: std::sync::RwLock<wgpu::BindGroup>,
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
    needs_refraction: std::sync::atomic::AtomicBool,
}

impl IndoorWaterPipeline {
    /// Creates the indoor / Hotel Basement water pipeline.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        hdr_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Indoor / Hotel Basement Water Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("../indoor_water.wgsl").into()),
        });

        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Indoor Water Uniforms"),
            contents: bytemuck::bytes_of(&IndoorWaterUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        // Neutral white 1x1 fallback until retail `water02.tbn2` is uploaded.
        let (base_texture, base_view) = create_rgba8_water_tex(
            device,
            queue,
            "Indoor Water Base Texture (Neutral White Fallback)",
            1,
            1,
            &[255, 255, 255, 255],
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
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Indoor / Hotel Basement Water Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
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
                })],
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
            bind_group: std::sync::RwLock::new(bind_group),
            vertex_buffer,
            index_buffer,
            index_count: init_idxs.len() as u32,
            needs_refraction: std::sync::atomic::AtomicBool::new(false),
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

    /// Rebuilds the bind group after window resize or lazy water refraction target toggle.
    pub fn rebuild_bind_group(
        &self,
        device: &wgpu::Device,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
    ) {
        let bg = Self::create_bind_group(
            device,
            &self.bind_group_layout,
            &self.uniform_buffer,
            &self.base_view,
            refraction_view,
            depth_view,
            utility,
        );
        if let Ok(mut guard) = self.bind_group.write() {
            *guard = bg;
        }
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
        self.needs_refraction.store(
            uniforms.enhance_params[0] > 0.0,
            std::sync::atomic::Ordering::Relaxed,
        );
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(uniforms));
    }

    /// Returns `true` when the last uploaded uniforms require refraction (`enhance_params[0] > 0.0`).
    #[inline]
    #[must_use]
    pub fn needs_refraction(&self) -> bool {
        self.needs_refraction
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Encodes the indoor water draw call inside an active read-only-depth render pass.
    pub fn draw<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        if self.index_count == 0 {
            return;
        }
        let Ok(bg) = self.bind_group.read() else {
            return;
        };
        rpass.set_pipeline(&self.pipeline);
        rpass.set_bind_group(0, &*bg, &[]);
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
        texture_binding_view_dimension: None,
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * size.width),
            rows_per_image: Some(size.height),
        },
        size,
    );
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    (texture, view)
}
