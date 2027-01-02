//! Batched 2D UI primitive renderer (`Ui2dRenderer`, `SH2-543`).
//!
//! Renders colored quads/triangles (via a built-in 1x1 white texture) and textured quads/rotated
//! triangles directly on the GPU, matching `blit.wgsl`'s SDR sRGB->linear decoding and HDR
//! paper-white / QD-OLED Care uniform scaling (`SH2-97`) with zero per-frame texture uploads.

use bytemuck::{Pod, Zeroable};
use wgpu::util::DeviceExt;

/// Raw GPU vertex for [`Ui2dRenderer`] (32 bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Ui2dVertex {
    /// Clip-space NDC position `[-1..1]`.
    pub pos_ndc: [f32; 2],
    /// Normalized texture coordinates `[0..1]`.
    pub uv: [f32; 2],
    /// Straight-alpha sRGB vertex color/tint `[0..1]`.
    pub color: [f32; 4],
}

/// Cached RGBA8 sRGB texture bound for [`Ui2dRenderer`] textured batches.
pub struct Ui2dTexture {
    _texture: wgpu::Texture,
    /// Texture width in pixels.
    pub width: u32,
    /// Texture height in pixels.
    pub height: u32,
    bind_group: wgpu::BindGroup,
}

/// Raw axis-aligned quad tuple `(rect: [x0, y0, x1, y1], uv: [u0, v0, u1, v1], color: [r, g, b, a])`.
pub type Ui2dRawQuad = ([f32; 4], [f32; 4], [u8; 4]);

/// Raw triangle tuple `(pos: [[x, y]; 3], uv: [[u, v]; 3], color: [r, g, b, a])`.
pub type Ui2dRawTri = ([[f32; 2]; 3], [[f32; 2]; 3], [u8; 4]);

/// Single draw batch sharing one optional texture (or the built-in 1x1 white texture when `None`).
pub struct Ui2dDrawBatch<'a> {
    /// Bound texture (`None` = built-in 1x1 opaque white texture for solid-color geometry).
    pub texture: Option<&'a Ui2dTexture>,
    /// Axis-aligned quads `(rect, uv, color)`.
    pub quads: &'a [Ui2dRawQuad],
    /// Arbitrary triangles `(pos, uv, color)`.
    pub tris: &'a [Ui2dRawTri],
}

/// Initial `wgpu` vertex buffer capacity (4,096 vertices = 128 KiB; non-binary GPU allocation).
const INITIAL_VERTEX_CAPACITY: usize = 4096;

/// Batched 2D UI primitive renderer matching `blit.wgsl` SDR/HDR/OLED Care presentation.
pub struct Ui2dRenderer {
    target_format: wgpu::TextureFormat,
    pipeline: wgpu::RenderPipeline,
    bind_group_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    ui_uniform_buffer: wgpu::Buffer,
    _white_texture: wgpu::Texture,
    white_bind_group: wgpu::BindGroup,
    vertex_buffer: wgpu::Buffer,
    vertex_capacity: usize,
    vertex_cursor: usize,
    cpu_vertices: Vec<Ui2dVertex>,
}

impl Ui2dRenderer {
    /// Creates a new [`Ui2dRenderer`] targeting `target_format`.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("UI 2D Bind Group Layout"),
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
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline = Self::build_pipeline(device, &bind_group_layout, target_format, cache);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("UI 2D Linear Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let init_tint = [1.0f32, 1.0, 1.0, 1.0];
        let ui_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("UI 2D Tint Uniform Buffer"),
            contents: bytemuck::cast_slice(&init_tint),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let white_texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some("UI 2D 1x1 White Texture"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &[255u8, 255, 255, 255],
        );
        let white_view = white_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let white_bind_group = Self::create_bind_group_inner(
            device,
            &bind_group_layout,
            &white_view,
            &sampler,
            &ui_uniform_buffer,
        );
        let vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("UI 2D Dynamic Vertex Buffer"),
            size: (INITIAL_VERTEX_CAPACITY * std::mem::size_of::<Ui2dVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            target_format,
            pipeline,
            bind_group_layout,
            sampler,
            ui_uniform_buffer,
            _white_texture: white_texture,
            white_bind_group,
            vertex_buffer,
            vertex_capacity: INITIAL_VERTEX_CAPACITY,
            vertex_cursor: 0,
            cpu_vertices: Vec::with_capacity(512),
        }
    }

    fn build_pipeline(
        device: &wgpu::Device,
        bind_group_layout: &wgpu::BindGroupLayout,
        target_format: wgpu::TextureFormat,
        cache: Option<&wgpu::PipelineCache>,
    ) -> wgpu::RenderPipeline {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("UI 2D Primitive Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("ui_2d.wgsl").into()),
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("UI 2D Pipeline Layout"),
            bind_group_layouts: &[Some(bind_group_layout)],
            immediate_size: 0,
        });
        let vb_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Ui2dVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 8,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        };
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("UI 2D Render Pipeline"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(vb_layout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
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
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        })
    }

    fn create_bind_group_inner(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        view: &wgpu::TextureView,
        sampler: &wgpu::Sampler,
        uniform_buffer: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("UI 2D Bind Group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform_buffer.as_entire_binding(),
                },
            ],
        })
    }

    /// Rebuilds the render pipeline if the swapchain format changed (e.g. SDR <-> HDR toggle).
    pub fn ensure_target_format(
        &mut self,
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        cache: Option<&wgpu::PipelineCache>,
    ) {
        if self.target_format != target_format {
            self.pipeline =
                Self::build_pipeline(device, &self.bind_group_layout, target_format, cache);
            self.target_format = target_format;
        }
    }

    /// Resets the per-frame dynamic vertex cursor (call once per frame before recording passes).
    #[inline]
    pub fn begin_frame(&mut self) {
        self.vertex_cursor = 0;
    }

    /// Updates HDR paper-white RGB luminance scale and QD-OLED Care opacity (`SH2-97`).
    pub fn update_ui_tint(&self, queue: &wgpu::Queue, rgb_scale: f32, alpha: f32) {
        let s = rgb_scale.max(0.0);
        let a = alpha.clamp(0.0, 1.0);
        let tint = [s, s, s, a];
        queue.write_buffer(&self.ui_uniform_buffer, 0, bytemuck::cast_slice(&tint));
    }

    /// Uploads an sRGB RGBA8 image once as a cached [`Ui2dTexture`].
    pub fn create_texture(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        width: u32,
        height: u32,
        rgba: &[u8],
        label: Option<&str>,
    ) -> Ui2dTexture {
        let texture = device.create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label,
                size: wgpu::Extent3d {
                    width: width.max(1),
                    height: height.max(1),
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            rgba,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let bind_group = Self::create_bind_group_inner(
            device,
            &self.bind_group_layout,
            &view,
            &self.sampler,
            &self.ui_uniform_buffer,
        );
        Ui2dTexture {
            _texture: texture,
            width,
            height,
            bind_group,
        }
    }

    /// Renders `batches` into `dst_view` inside `viewport = (vx, vy, vw, vh)` with pixel
    /// coordinates mapped over `logical_size = (lw, lh)` (`[0..lw] x [0..lh]`).
    #[allow(clippy::too_many_arguments)]
    pub fn draw_batches(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        dst_view: &wgpu::TextureView,
        load_op: wgpu::LoadOp<wgpu::Color>,
        viewport: (f32, f32, f32, f32),
        logical_size: (f32, f32),
        batches: &[Ui2dDrawBatch<'_>],
    ) {
        let inv_w = 1.0 / logical_size.0.max(1.0);
        let inv_h = 1.0 / logical_size.1.max(1.0);
        let to_ndc = |x: f32, y: f32| [x * inv_w * 2.0 - 1.0, 1.0 - y * inv_h * 2.0];
        let to_col = |c: [u8; 4]| {
            [
                f32::from(c[0]) / 255.0,
                f32::from(c[1]) / 255.0,
                f32::from(c[2]) / 255.0,
                f32::from(c[3]) / 255.0,
            ]
        };

        self.cpu_vertices.clear();
        let mut ranges: Vec<(usize, u32, u32)> = Vec::with_capacity(batches.len());
        for (idx, batch) in batches.iter().enumerate() {
            let start = self.cpu_vertices.len() as u32;
            for &(rect, uv, col) in batch.quads {
                let c = to_col(col);
                let p00 = to_ndc(rect[0], rect[1]);
                let p10 = to_ndc(rect[2], rect[1]);
                let p11 = to_ndc(rect[2], rect[3]);
                let p01 = to_ndc(rect[0], rect[3]);
                self.cpu_vertices.extend_from_slice(&[
                    Ui2dVertex {
                        pos_ndc: p00,
                        uv: [uv[0], uv[1]],
                        color: c,
                    },
                    Ui2dVertex {
                        pos_ndc: p10,
                        uv: [uv[2], uv[1]],
                        color: c,
                    },
                    Ui2dVertex {
                        pos_ndc: p11,
                        uv: [uv[2], uv[3]],
                        color: c,
                    },
                    Ui2dVertex {
                        pos_ndc: p00,
                        uv: [uv[0], uv[1]],
                        color: c,
                    },
                    Ui2dVertex {
                        pos_ndc: p11,
                        uv: [uv[2], uv[3]],
                        color: c,
                    },
                    Ui2dVertex {
                        pos_ndc: p01,
                        uv: [uv[0], uv[3]],
                        color: c,
                    },
                ]);
            }
            for &(pos, uv, col) in batch.tris {
                let c = to_col(col);
                for i in 0..3 {
                    self.cpu_vertices.push(Ui2dVertex {
                        pos_ndc: to_ndc(pos[i][0], pos[i][1]),
                        uv: uv[i],
                        color: c,
                    });
                }
            }
            let end = self.cpu_vertices.len() as u32;
            if end > start {
                ranges.push((idx, start, end));
            }
        }

        let total = self.cpu_vertices.len();
        if total == 0 && matches!(load_op, wgpu::LoadOp::Load) {
            return;
        }
        let base_vertex = if total > 0 {
            let needed = self.vertex_cursor + total;
            if needed > self.vertex_capacity {
                self.vertex_capacity = needed.next_power_of_two().max(INITIAL_VERTEX_CAPACITY);
                self.vertex_buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("UI 2D Dynamic Vertex Buffer"),
                    size: (self.vertex_capacity * std::mem::size_of::<Ui2dVertex>()) as u64,
                    usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                self.vertex_cursor = 0;
            }
            let offset_bytes = (self.vertex_cursor * std::mem::size_of::<Ui2dVertex>()) as u64;
            queue.write_buffer(
                &self.vertex_buffer,
                offset_bytes,
                bytemuck::cast_slice(&self.cpu_vertices),
            );
            let base = self.vertex_cursor as u32;
            self.vertex_cursor += total;
            base
        } else {
            0
        };

        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("UI 2D Primitive Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: load_op,
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        let (vx, vy, vw, vh) = viewport;
        if vw <= 0.0 || vh <= 0.0 || ranges.is_empty() {
            return;
        }
        rpass.set_viewport(vx, vy, vw, vh, 0.0, 1.0);
        rpass.set_pipeline(&self.pipeline);
        rpass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
        for (batch_idx, start, end) in ranges {
            let bg = batches[batch_idx]
                .texture
                .map_or(&self.white_bind_group, |t| &t.bind_group);
            rpass.set_bind_group(0, bg, &[]);
            rpass.draw((base_vertex + start)..(base_vertex + end), 0..1);
        }
    }
}
