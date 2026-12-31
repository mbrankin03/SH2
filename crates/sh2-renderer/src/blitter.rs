//! Window surface presentation blitter (`SurfaceBlitter`).

use wgpu::util::DeviceExt;

/// Window surface presentation blitter.
pub struct SurfaceBlitter {
    pub pipeline: wgpu::RenderPipeline,
    /// Pipeline for presenting `Rgba8Unorm` display-space sRGB LDR buffers (`ldr_output_texture`)
    /// onto `target_format`: decodes sRGB->linear when `target_format.is_srgb()` so the swapchain's
    /// hardware linear->sRGB write produces a 1:1 pass-through without double-gamma washout.
    pub ldr_pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub sampler: wgpu::Sampler,
    pub default_uniform_buffer: wgpu::Buffer,
    /// Dedicated UI/HUD tint uniform buffer carrying HDR UI paper-white luminance scaling
    /// (`paper_white_nits / 80.0`) and QD-OLED Care idle auto-dim opacity (`SH2-97`).
    pub ui_uniform_buffer: wgpu::Buffer,
}

impl SurfaceBlitter {
    pub fn new(device: &wgpu::Device, target_format: wgpu::TextureFormat) -> Self {
        Self::new_with_cache(device, target_format, None)
    }

    /// Creates a [`SurfaceBlitter`] using an optional on-disk [`wgpu::PipelineCache`] (`SH2-328`).
    pub fn new_with_cache(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Surface Blit Shader"),
            source: wgpu::ShaderSource::Wgsl(include_str!("blit.wgsl").into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Surface Blit Bind Group Layout"),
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
                    visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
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
            label: Some("Surface Blit Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Surface Blit Render Pipeline"),
            layout: Some(&pipeline_layout),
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
        });

        // Decode display-space sRGB (`Rgba8Unorm`) -> linear when targeting either an sRGB
        // swapchain (so hardware linear->sRGB is 1:1) OR a linear scRGB `Rgba16Float` HDR
        // swapchain (`SH2-97`, where `color_tint.rgb` carries `paper_white_nits / 80.0`).
        let ldr_entry_point = if target_format.has_srgb_suffix()
            || target_format == wgpu::TextureFormat::Rgba16Float
        {
            "fs_main_srgb_input"
        } else {
            "fs_main"
        };
        let ldr_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Surface LDR Blit Render Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(ldr_entry_point),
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
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("Surface Blit Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let default_uniforms = [1.0f32, 1.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0];
        let default_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Surface Blit Default Uniform Buffer"),
            contents: bytemuck::cast_slice(&default_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let ui_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Surface Blit UI Paper-White & OLED Care Uniform Buffer (SH2-97)"),
            contents: bytemuck::cast_slice(&default_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        Self {
            pipeline,
            ldr_pipeline,
            bind_group_layout,
            sampler,
            default_uniform_buffer,
            ui_uniform_buffer,
        }
    }

    /// Creates a cached bind group using [`Self::ui_uniform_buffer`] for 2D UI/HUD overlays
    /// so HDR paper-white luminance scaling and QD-OLED Care auto-dim apply uniformly (`SH2-97`).
    pub fn create_ui_bind_group(
        &self,
        device: &wgpu::Device,
        src_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        self.create_bind_group_with_uniform_buffer(device, src_view, &self.ui_uniform_buffer)
    }

    /// Updates the UI/HUD overlay tint (`rgb_scale = paper_white_nits / 80.0` in HDR or `1.0` in
    /// SDR; `alpha = OledCareState::hud_opacity()`).
    pub fn update_ui_tint(&self, queue: &wgpu::Queue, rgb_scale: f32, alpha: f32) {
        let s = rgb_scale.max(0.0);
        let a = alpha.clamp(0.0, 1.0);
        let uniforms = [s, s, s, a, 0.0, 0.0, 1.0, 1.0];
        queue.write_buffer(&self.ui_uniform_buffer, 0, bytemuck::cast_slice(&uniforms));
    }

    /// Creates a cached bind group for the given source texture view.
    pub fn create_bind_group(
        &self,
        device: &wgpu::Device,
        src_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        self.create_bind_group_with_uniform_buffer(device, src_view, &self.default_uniform_buffer)
    }

    /// Creates a cached bind group for the given source texture view and a specific tint uniform buffer.
    pub fn create_bind_group_with_uniform_buffer(
        &self,
        device: &wgpu::Device,
        src_view: &wgpu::TextureView,
        uniform_buffer: &wgpu::Buffer,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Surface Blit Bind Group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: uniform_buffer.as_entire_binding(),
                },
            ],
        })
    }

    /// Renders using a pre-cached bind group to eliminate per-frame descriptor allocations.
    pub fn render_with_bind_group(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bind_group: &wgpu::BindGroup,
        dst_view: &wgpu::TextureView,
    ) {
        self.render_with_bind_group_and_load_op(
            encoder,
            bind_group,
            dst_view,
            wgpu::LoadOp::Clear(wgpu::Color::BLACK),
        );
    }

    /// Renders using a pre-cached bind group with configurable LoadOp (e.g. LoadOp::Load for overlays).
    pub fn render_with_bind_group_and_load_op(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bind_group: &wgpu::BindGroup,
        dst_view: &wgpu::TextureView,
        load_op: wgpu::LoadOp<wgpu::Color>,
    ) {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Surface Blit Pass"),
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

        rpass.set_pipeline(&self.pipeline);
        rpass.set_bind_group(0, bind_group, &[]);
        rpass.draw(0..3, 0..1);
    }

    /// Renders `bind_group` into a sub-rectangle `viewport = (x, y, width, height)` of `dst_view`.
    /// Used by the 1:1 PS2 Status/Inventory screen (`look_hp` @ `SLUS_202.28` `0x001d9660`) to
    /// display the live frozen 3D gameplay snapshot inside the top-left `Status` box over black.
    pub fn render_with_bind_group_in_viewport(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bind_group: &wgpu::BindGroup,
        dst_view: &wgpu::TextureView,
        load_op: wgpu::LoadOp<wgpu::Color>,
        viewport: (f32, f32, f32, f32),
    ) {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Surface Viewport Blit Pass"),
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
        if vw > 0.0 && vh > 0.0 {
            rpass.set_viewport(vx, vy, vw, vh, 0.0, 1.0);
            rpass.set_pipeline(&self.pipeline);
            rpass.set_bind_group(0, bind_group, &[]);
            rpass.draw(0..3, 0..1);
        }
    }

    /// Presents a display-space sRGB `Rgba8Unorm` LDR frame (`ldr_output_view`) using
    /// `ldr_pipeline` so sRGB swapchains do not apply a second gamma curve.
    pub fn render_ldr_with_bind_group(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bind_group: &wgpu::BindGroup,
        dst_view: &wgpu::TextureView,
    ) {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Surface LDR Blit Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: dst_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        rpass.set_pipeline(&self.ldr_pipeline);
        rpass.set_bind_group(0, bind_group, &[]);
        rpass.draw(0..3, 0..1);
    }

    /// Presents a display-space sRGB `Rgba8Unorm` LDR frame into a sub-rectangle `viewport` of
    /// `dst_view` (used by the PS2 Status/Inventory live snapshot box).
    pub fn render_ldr_with_bind_group_in_viewport(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bind_group: &wgpu::BindGroup,
        dst_view: &wgpu::TextureView,
        load_op: wgpu::LoadOp<wgpu::Color>,
        viewport: (f32, f32, f32, f32),
    ) {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Surface LDR Viewport Blit Pass"),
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
        if vw > 0.0 && vh > 0.0 {
            rpass.set_viewport(vx, vy, vw, vh, 0.0, 1.0);
            rpass.set_pipeline(&self.ldr_pipeline);
            rpass.set_bind_group(0, bind_group, &[]);
            rpass.draw(0..3, 0..1);
        }
    }

    /// Blits the LDR texture into `viewport` and then overlays optional 2px-tall vertically
    /// shifted textured glitch strips (`SLUS_202.28` `look_hp` `0x001d9c10..0x001da160`,
    /// `sh2pc.exe` `0x0046f210..0x0046f400`) in the same render pass using scissor rects.
    pub fn render_ldr_with_bind_group_in_viewport_with_strips(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        bind_group: &wgpu::BindGroup,
        dst: (&wgpu::TextureView, (u32, u32)),
        load_op: wgpu::LoadOp<wgpu::Color>,
        viewport: (f32, f32, f32, f32),
        strips: &[(u32, u32, u32, u32)],
    ) {
        let (dst_view, dst_size) = dst;
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Surface LDR Viewport Blit Pass"),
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
        if vw > 0.0 && vh > 0.0 {
            rpass.set_viewport(vx, vy, vw, vh, 0.0, 1.0);
            rpass.set_pipeline(&self.ldr_pipeline);
            rpass.set_bind_group(0, bind_group, &[]);
            rpass.draw(0..3, 0..1);

            let (dst_w, dst_h) = dst_size;
            for &(sx, sy, sw, sh) in strips {
                if sw == 0 || sh == 0 || sx >= dst_w || sy >= dst_h {
                    continue;
                }
                let clamped_w = sw.min(dst_w - sx);
                let clamped_h = sh.min(dst_h - sy);
                if clamped_w == 0 || clamped_h == 0 {
                    continue;
                }
                // Shift viewport up by `clamped_h` (2 logical px) to replicate `look_hp`'s
                // `+2px` V-offset textured slice (`otn_itemmain.c:3391`, `sh2pc_00460000.c:7718`).
                let shifted_y = (vy - clamped_h as f32).max(0.0);
                rpass.set_viewport(vx, shifted_y, vw, vh, 0.0, 1.0);
                rpass.set_scissor_rect(sx, sy, clamped_w, clamped_h);
                rpass.draw(0..3, 0..1);
            }
        }
    }
}
