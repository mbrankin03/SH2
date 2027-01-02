//! Toluca Lake 48×48 `WaterGridSim` render pipeline & planar reflection target (`SH2-80`, `SH2-483`).

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::RwLock;

use glam::Vec3;
use sh2_core::boat::WATER_GRID_SIZE;
use wgpu::util::DeviceExt;

use super::dudv_assets::WaterUtilityTextures;
use super::types::{WaterRippleBuffer, WaterUniforms, WaterVertex};
use super::{DEFAULT_WATER_HEIGHT_MM, WATER_GRID_SPACING_MM, WATER_REFLECTION_SIZE};

/// Toluca Lake water surface & planar reflection renderer (`hh_class_water_00.c` `0x0025bd00`).
pub struct LakeWaterPipeline {
    pub pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub uniform_buffer: wgpu::Buffer,
    pub ripple_buffer: wgpu::Buffer,
    pub grid_height_buffer: wgpu::Buffer,
    pub reflection_texture: wgpu::Texture,
    pub reflection_view: wgpu::TextureView,
    pub reflection_depth_texture: wgpu::Texture,
    pub reflection_depth_view: wgpu::TextureView,
    pub bind_group: RwLock<wgpu::BindGroup>,
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
    /// Last uploaded water plane Y height in PS2 world mm (`WaterUniforms::params[0]`,
    /// defaulting to `DEFAULT_WATER_HEIGHT_MM` / `sh2pc.exe` `0x0053efa0`).
    plane_height_mm: AtomicU32,
    /// True when the last uploaded uniforms require screen refraction (`enhance_params[0] > 0.0`, `SH2-544`).
    needs_refraction: std::sync::atomic::AtomicBool,
}

impl LakeWaterPipeline {
    /// Creates the Toluca Lake 48x48 `WaterGridSim` pipeline and planar reflection render target.
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Toluca Lake Water Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("shader.wgsl").into()),
        });

        let refl_extent = wgpu::Extent3d {
            width: WATER_REFLECTION_SIZE,
            height: WATER_REFLECTION_SIZE,
            depth_or_array_layers: 1,
        };
        let reflection_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Water Planar Reflection Texture"),
            size: refl_extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: hdr_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let reflection_view =
            reflection_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let reflection_depth_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("Water Planar Reflection Depth"),
            size: refl_extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: depth_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let reflection_depth_view =
            reflection_depth_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Water Uniforms Buffer"),
            contents: bytemuck::bytes_of(&WaterUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let ripple_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Water Oar Ripples Buffer"),
            contents: bytemuck::bytes_of(&WaterRippleBuffer::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let zero_heights = vec![0.0f32; WATER_GRID_SIZE * WATER_GRID_SIZE];
        let grid_height_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Water GridSim Height Buffer"),
            contents: bytemuck::cast_slice(&zero_heights),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let bind_group_layout = create_bind_group_layout(device);
        let bind_group = Self::create_bind_group(
            device,
            &bind_group_layout,
            &uniform_buffer,
            &ripple_buffer,
            &reflection_view,
            &grid_height_buffer,
            refraction_view,
            depth_view,
            utility,
        );

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Water Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Toluca Lake Water Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<WaterVertex>() as wgpu::BufferAddress,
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
                            format: wgpu::VertexFormat::Uint32x2,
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

        let (vertex_buffer, index_buffer, index_count) = build_lake_grid_mesh(device);
        Self {
            pipeline,
            bind_group_layout,
            uniform_buffer,
            ripple_buffer,
            grid_height_buffer,
            reflection_texture,
            reflection_view,
            reflection_depth_texture,
            reflection_depth_view,
            bind_group: RwLock::new(bind_group),
            vertex_buffer,
            index_buffer,
            index_count,
            plane_height_mm: AtomicU32::new(DEFAULT_WATER_HEIGHT_MM.to_bits()),
            needs_refraction: std::sync::atomic::AtomicBool::new(false),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn create_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniform_buffer: &wgpu::Buffer,
        ripple_buffer: &wgpu::Buffer,
        reflection_view: &wgpu::TextureView,
        grid_height_buffer: &wgpu::Buffer,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Water Bind Group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: ripple_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(reflection_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::Sampler(&utility.clamp_linear_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: grid_height_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(refraction_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&utility.dudv_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(&utility.caustics_view),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: wgpu::BindingResource::Sampler(&utility.wrap_linear_sampler),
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
            &self.ripple_buffer,
            &self.reflection_view,
            &self.grid_height_buffer,
            refraction_view,
            depth_view,
            utility,
        );
        if let Ok(mut guard) = self.bind_group.write() {
            *guard = bg;
        }
    }

    /// Uploads updated water uniforms and oar ripple state, tracking finite `uniforms.params[0]`
    /// as the active water plane Y height in PS2 world mm (`sh2pc.exe` `0x0053efa0` default = `3690.0`).
    pub fn update(
        &self,
        queue: &wgpu::Queue,
        uniforms: &WaterUniforms,
        ripples: &WaterRippleBuffer,
    ) {
        if uniforms.params[0].is_finite() {
            self.plane_height_mm
                .store(uniforms.params[0].to_bits(), Ordering::Relaxed);
        } else {
            tracing::warn!(
                height_mm = uniforms.params[0],
                "Ignoring non-finite WaterUniforms::params[0]; retaining previous plane height"
            );
        }
        self.needs_refraction
            .store(uniforms.enhance_params[0] > 0.0, Ordering::Relaxed);
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(uniforms));
        queue.write_buffer(&self.ripple_buffer, 0, bytemuck::bytes_of(ripples));
    }

    /// Returns `true` when the last uploaded uniforms require refraction (`enhance_params[0] > 0.0`).
    #[inline]
    #[must_use]
    pub fn needs_refraction(&self) -> bool {
        self.needs_refraction.load(Ordering::Relaxed)
    }

    /// Returns the last uploaded water plane Y height in PS2 world mm (`WaterUniforms::params[0]`).
    #[inline]
    #[must_use]
    pub fn plane_height_mm(&self) -> f32 {
        f32::from_bits(self.plane_height_mm.load(Ordering::Relaxed))
    }

    /// Uploads the 48x48 `WaterGridSim` heightfield (`hh_class_water_00.c` `0x0025ba70`).
    pub fn update_grid(&self, queue: &wgpu::Queue, heights: &[f32]) {
        let expected = WATER_GRID_SIZE * WATER_GRID_SIZE;
        if heights.len() == expected {
            queue.write_buffer(&self.grid_height_buffer, 0, bytemuck::cast_slice(heights));
        } else {
            tracing::warn!(
                got = heights.len(),
                expected,
                "Ignoring WaterGridSim heightfield upload with unexpected length"
            );
            debug_assert_eq!(heights.len(), expected);
        }
    }

    /// Encodes the water surface draw call inside an active read-only-depth render pass.
    pub fn draw<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        let Ok(bg) = self.bind_group.read() else {
            return;
        };
        rpass.set_pipeline(&self.pipeline);
        rpass.set_bind_group(0, &*bg, &[]);
        rpass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        rpass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint16);
        rpass.draw_indexed(0..self.index_count, 0, 0..1);
    }

    /// Returns the mirrored camera position across `y = plane_y`.
    #[inline]
    pub fn mirrored_camera_pos(cam_pos: Vec3, plane_y: f32) -> Vec3 {
        Vec3::new(cam_pos.x, 2.0 * plane_y - cam_pos.y, cam_pos.z)
    }
}

fn create_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    let buffer_entry = |binding, visibility, ty| wgpu::BindGroupLayoutEntry {
        binding,
        visibility,
        ty: wgpu::BindingType::Buffer {
            ty,
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    };
    let tex_entry = |binding, sample_type| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    };
    let sampler_entry = |binding| wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
        count: None,
    };
    let float_tex = wgpu::TextureSampleType::Float { filterable: true };
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("Water Bind Group Layout"),
        entries: &[
            buffer_entry(
                0,
                wgpu::ShaderStages::VERTEX_FRAGMENT,
                wgpu::BufferBindingType::Uniform,
            ),
            buffer_entry(
                1,
                wgpu::ShaderStages::FRAGMENT,
                wgpu::BufferBindingType::Uniform,
            ),
            tex_entry(2, float_tex),
            sampler_entry(3),
            buffer_entry(
                4,
                wgpu::ShaderStages::VERTEX,
                wgpu::BufferBindingType::Storage { read_only: true },
            ),
            tex_entry(5, float_tex),
            tex_entry(6, float_tex),
            tex_entry(7, float_tex),
            tex_entry(8, wgpu::TextureSampleType::Depth),
            sampler_entry(9),
        ],
    })
}

/// Builds the 48×48 vertex/index buffers (`hh_class_water_00.c` `0x0025bd00`: `500.0` mm spacing,
/// centered around the origin).
fn build_lake_grid_mesh(device: &wgpu::Device) -> (wgpu::Buffer, wgpu::Buffer, u32) {
    let half_span = ((WATER_GRID_SIZE - 1) as f32 * WATER_GRID_SPACING_MM) * 0.5;
    let mut vertices = Vec::with_capacity(WATER_GRID_SIZE * WATER_GRID_SIZE);
    for gz in 0..WATER_GRID_SIZE {
        for gx in 0..WATER_GRID_SIZE {
            let x = (gx as f32) * WATER_GRID_SPACING_MM - half_span;
            let z = (gz as f32) * WATER_GRID_SPACING_MM - half_span;
            vertices.push(WaterVertex {
                position: [x, 0.0, z],
                uv: [
                    gx as f32 / (WATER_GRID_SIZE - 1) as f32,
                    gz as f32 / (WATER_GRID_SIZE - 1) as f32,
                ],
                grid_xy: [gx as u32, gz as u32],
            });
        }
    }
    let mut indices = Vec::with_capacity((WATER_GRID_SIZE - 1) * (WATER_GRID_SIZE - 1) * 6);
    for gz in 0..(WATER_GRID_SIZE - 1) {
        for gx in 0..(WATER_GRID_SIZE - 1) {
            let i0 = (gx + gz * WATER_GRID_SIZE) as u16;
            let i1 = i0 + 1;
            let i2 = i0 + WATER_GRID_SIZE as u16;
            let i3 = i2 + 1;
            indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
        }
    }
    let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Water Grid Vertex Buffer"),
        contents: bytemuck::cast_slice(&vertices),
        usage: wgpu::BufferUsages::VERTEX,
    });
    let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Water Grid Index Buffer"),
        contents: bytemuck::cast_slice(&indices),
        usage: wgpu::BufferUsages::INDEX,
    });
    (vertex_buffer, index_buffer, indices.len() as u32)
}
