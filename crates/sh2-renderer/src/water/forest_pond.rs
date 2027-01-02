//! Stage 4 Forest / Cemetery pond water surface renderer (`SH2-199`, `SH2-104`).
//!
//! Renders the 52×34 `ForestPondWaterSim` wave grid (`SLUS_202.28` `Effect2/hh_class_water_90.c`
//! `0x00297230`, `sh2pc.exe` `FUN_004d3470` `0x004d3470`) anchored at
//! `(-16800.0, 3500.0, 2100.0)` mm with `300.0` mm spacing, with toggleable SH2:EE DuDv
//! refraction, scrolling caustics (`WaterEnhancement.cpp`), and `400.0` mm depth-buffer shoreline blending.

use bytemuck::{Pod, Zeroable};
use glam::Mat4;
use sh2_core::effects::{
    FOREST_WATER_AMBIENT_ALPHA, FOREST_WATER_AMBIENT_RGB, FOREST_WATER_DEFAULT_SPOTLIGHT_RGB,
    FOREST_WATER_GRID_NX, FOREST_WATER_GRID_NZ, FOREST_WATER_GRID_SPACING_MM,
    FOREST_WATER_LIGHT_ALPHA, FOREST_WATER_LIGHT_BASE_RGB, FOREST_WATER_LIGHT_DIR,
    FOREST_WATER_ORIGIN_MM, WATER_SHORELINE_DEPTH_EXTERIOR_MM, WATER_WORLD_SCALE,
};
use wgpu::util::DeviceExt;

use super::dudv_assets::WaterUtilityTextures;

/// GPU vertex for the 52×34 Stage 4 Forest Pond mesh (`HH_Class_Water_90` `0x00297230`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ForestWaterVertex {
    /// Grid coordinates `(gx, gz)` with `gx in 0..52`, `gz in 0..34`.
    pub grid_xy: [u32; 2],
}

/// GPU uniform block for Stage 4 Forest Pond water rendering (`HH_Class_Water_90` `0x00297230`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ForestWaterUniforms {
    /// Active camera view-projection matrix.
    pub view_proj: [[f32; 4]; 4],
    /// Active camera inverse projection matrix for depth-buffer shoreline linearization.
    pub inv_proj: [[f32; 4]; 4],
    /// `[origin_x, origin_y, origin_z, grid_spacing_mm]` (`[-16800, 3500, 2100, 300]`).
    pub origin_spacing: [f32; 4],
    /// `[cam_x, cam_y, cam_z, 1.0]` in PS2 world mm.
    pub cam_pos: [f32; 4],
    /// `[light_x, light_y, light_z, 0.0]` (`FOREST_WATER_LIGHT_DIR`).
    pub light_dir: [f32; 4],
    /// `[spotlight_r * 18, spotlight_g * 18, spotlight_b * 18, 50.0]` in PS2 0..255 units.
    pub light_rgba: [f32; 4],
    /// `[50.0, 50.0, 50.0, 40.0]` (`Ambient_Color` + `amb_alpha_109` in PS2 0..255 / 0..128 units).
    pub ambient_rgba: [f32; 4],
    /// `[fog_r, fog_g, fog_b, fog_strength]`.
    pub fog_color: [f32; 4],
    /// `[fog_near_mm, fog_far_mm, enable_water_reflections (0/1), reflection_strength]`.
    pub params: [f32; 4],
    /// `[water_quality_mode (0/1/2), dudv_uv_add, dudv_scale (0.005), dudv_spec_scale (0.04)]`.
    pub enhance_params: [f32; 4],
    /// `[spec_mult (0.1), spec_uv_mult (0.85), shoreline_depth_mm (400.0), 0.0]`.
    pub caustics_and_shore: [f32; 4],
    /// `[base_uv_offset_u, base_uv_offset_v, kWorldScale (1/3000), 0.0]`.
    pub base_uv_offset: [f32; 4],
}

impl Default for ForestWaterUniforms {
    fn default() -> Self {
        Self {
            view_proj: Mat4::IDENTITY.to_cols_array_2d(),
            inv_proj: Mat4::IDENTITY.to_cols_array_2d(),
            origin_spacing: [
                FOREST_WATER_ORIGIN_MM[0],
                FOREST_WATER_ORIGIN_MM[1],
                FOREST_WATER_ORIGIN_MM[2],
                FOREST_WATER_GRID_SPACING_MM,
            ],
            cam_pos: [
                FOREST_WATER_ORIGIN_MM[0],
                FOREST_WATER_ORIGIN_MM[1] - 1_500.0,
                FOREST_WATER_ORIGIN_MM[2],
                1.0,
            ],
            light_dir: [
                FOREST_WATER_LIGHT_DIR[0],
                FOREST_WATER_LIGHT_DIR[1],
                FOREST_WATER_LIGHT_DIR[2],
                0.0,
            ],
            light_rgba: [
                FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[0] * FOREST_WATER_LIGHT_BASE_RGB[0],
                FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[1] * FOREST_WATER_LIGHT_BASE_RGB[1],
                FOREST_WATER_DEFAULT_SPOTLIGHT_RGB[2] * FOREST_WATER_LIGHT_BASE_RGB[2],
                FOREST_WATER_LIGHT_ALPHA,
            ],
            ambient_rgba: [
                FOREST_WATER_AMBIENT_RGB[0],
                FOREST_WATER_AMBIENT_RGB[1],
                FOREST_WATER_AMBIENT_RGB[2],
                FOREST_WATER_AMBIENT_ALPHA,
            ],
            fog_color: [70.0 / 255.0, 70.0 / 255.0, 70.0 / 255.0, 1.0],
            params: [10_000.0, 17_635.0, 0.0, 0.75],
            enhance_params: [0.0, 0.0, 0.005, 0.04],
            caustics_and_shore: [0.1, 0.85, WATER_SHORELINE_DEPTH_EXTERIOR_MM, 0.0],
            base_uv_offset: [0.0, 0.0, WATER_WORLD_SCALE, 0.0],
        }
    }
}

/// GPU pipeline & mesh buffers for the Stage 4 Forest Pond (`HH_Class_Water_90` `0x00297230`).
pub struct ForestPondWaterPipeline {
    pub pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub uniform_buffer: wgpu::Buffer,
    pub grid_height_buffer: wgpu::Buffer,
    pub bind_group: std::sync::RwLock<wgpu::BindGroup>,
    pub vertex_buffer: wgpu::Buffer,
    pub index_buffer: wgpu::Buffer,
    pub index_count: u32,
    pub grid_nx: usize,
    pub grid_nz: usize,
    needs_refraction: std::sync::atomic::AtomicBool,
}

impl ForestPondWaterPipeline {
    /// Creates the 52×34 Stage 4 Forest Pond pipeline sharing the planar reflection target from
    /// [`super::LakeWaterPipeline`] and utility DuDv/caustics textures from [`WaterUtilityTextures`].
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        reflection_view: &wgpu::TextureView,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        Self::new_with_grid(
            device,
            hdr_format,
            depth_format,
            reflection_view,
            refraction_view,
            depth_view,
            utility,
            FOREST_WATER_GRID_NX,
            FOREST_WATER_GRID_NZ,
            cache,
        )
    }

    /// Creates a wave-grid water pipeline (`HH_Class_Water_90` 52×34 or `HH_Class_Water_80` 35×35)
    /// sharing the planar reflection target and DuDv/caustics utility textures (`SH2-199`, `SH2-394`).
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_grid(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        reflection_view: &wgpu::TextureView,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
        grid_nx: usize,
        grid_nz: usize,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let grid_nx = grid_nx.max(2);
        let grid_nz = grid_nz.max(2);
        let vertex_count = grid_nx * grid_nz;

        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Wave-Grid Water Shader (Water_90 / Water_80)"),
            source: wgpu::ShaderSource::Wgsl(include_str!("forest_pond.wgsl").into()),
        });

        let uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Wave-Grid Water Uniforms"),
            contents: bytemuck::bytes_of(&ForestWaterUniforms::default()),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let zero_heights = vec![0.0f32; vertex_count];
        let grid_height_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Wave-Grid Water Height Buffer"),
            contents: bytemuck::cast_slice(&zero_heights),
            usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Forest Pond Water Bind Group Layout"),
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
                    visibility: wgpu::ShaderStages::VERTEX,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Storage { read_only: true },
                        has_dynamic_offset: false,
                        min_binding_size: None,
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
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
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
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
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
            &grid_height_buffer,
            reflection_view,
            refraction_view,
            depth_view,
            utility,
        );

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Forest Pond Water Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Stage 4 Forest Pond Water Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<ForestWaterVertex>() as wgpu::BufferAddress,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute {
                        offset: 0,
                        shader_location: 0,
                        format: wgpu::VertexFormat::Uint32x2,
                    }],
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

        // Build `grid_nx × grid_nz` vertex grid (`HH_Class_Water_90` 52×34 or `HH_Class_Water_80` 35×35).
        let mut vertices = Vec::with_capacity(vertex_count);
        for gz in 0..grid_nz {
            for gx in 0..grid_nx {
                vertices.push(ForestWaterVertex {
                    grid_xy: [gx as u32, gz as u32],
                });
            }
        }
        let mut indices = Vec::with_capacity((grid_nx - 1) * (grid_nz - 1) * 6);
        for gz in 0..(grid_nz - 1) {
            for gx in 0..(grid_nx - 1) {
                let i0 = (gx + gz * grid_nx) as u16;
                let i1 = i0 + 1;
                let i2 = i0 + grid_nx as u16;
                let i3 = i2 + 1;
                indices.extend_from_slice(&[i0, i2, i1, i1, i2, i3]);
            }
        }

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Wave-Grid Water Vertex Buffer"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Wave-Grid Water Index Buffer"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        Self {
            pipeline,
            bind_group_layout,
            uniform_buffer,
            grid_height_buffer,
            bind_group: std::sync::RwLock::new(bind_group),
            vertex_buffer,
            index_buffer,
            index_count: indices.len() as u32,
            grid_nx,
            grid_nz,
            needs_refraction: std::sync::atomic::AtomicBool::new(false),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn create_bind_group(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        uniform_buffer: &wgpu::Buffer,
        grid_height_buffer: &wgpu::Buffer,
        reflection_view: &wgpu::TextureView,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Forest Pond Water Bind Group"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: grid_height_buffer.as_entire_binding(),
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
                    resource: wgpu::BindingResource::TextureView(refraction_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(&utility.dudv_view),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(&utility.caustics_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::Sampler(&utility.wrap_linear_sampler),
                },
            ],
        })
    }

    /// Rebuilds the bind group after window resize or lazy water refraction target toggle.
    pub fn rebuild_bind_group(
        &self,
        device: &wgpu::Device,
        reflection_view: &wgpu::TextureView,
        refraction_view: &wgpu::TextureView,
        depth_view: &wgpu::TextureView,
        utility: &WaterUtilityTextures,
    ) {
        let bg = Self::create_bind_group(
            device,
            &self.bind_group_layout,
            &self.uniform_buffer,
            &self.grid_height_buffer,
            reflection_view,
            refraction_view,
            depth_view,
            utility,
        );
        if let Ok(mut guard) = self.bind_group.write() {
            *guard = bg;
        }
    }

    /// Uploads updated [`ForestWaterUniforms`] to the GPU.
    pub fn update_uniforms(&self, queue: &wgpu::Queue, uniforms: &ForestWaterUniforms) {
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

    /// Uploads the wave heightfield (`52×34` for `Water_90` or `35×35` for `Water_80`).
    pub fn update_heights(&self, queue: &wgpu::Queue, heights_mm: &[f32]) {
        if heights_mm.len() == self.grid_nx * self.grid_nz {
            queue.write_buffer(
                &self.grid_height_buffer,
                0,
                bytemuck::cast_slice(heights_mm),
            );
        }
    }

    /// Encodes the Stage 4 Forest Pond water draw call inside an active read-only-depth render pass.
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
}

#[cfg(test)]
mod tests {
    fn eval_water_hyperbolic_fog(view_z: f32, fog_near: f32, fog_far: f32) -> f32 {
        let span = (fog_far - fog_near).max(1e-4);
        if fog_near > 1e-4 && fog_far > fog_near + 1e-4 {
            let persp_fa = -(fog_far * fog_near) / span;
            let persp_fb = fog_far / span;
            (persp_fa / view_z.max(1e-4) + persp_fb).clamp(0.0, 1.0)
        } else {
            ((view_z - fog_near) / span).clamp(0.0, 1.0)
        }
    }

    #[test]
    fn all_three_water_shaders_use_ps2_hyperbolic_view_z_depth_fog() {
        let shaders = [
            ("shader.wgsl", include_str!("shader.wgsl")),
            ("forest_pond.wgsl", include_str!("forest_pond.wgsl")),
            ("indoor_water.wgsl", include_str!("indoor_water.wgsl")),
        ];
        for (name, src) in shaders {
            assert!(
                src.contains(
                    "fn ps2_hyperbolic_depth_fog(view_z: f32, fog_near: f32, fog_far: f32) -> f32"
                ),
                "{name} must define ps2_hyperbolic_depth_fog"
            );
            assert!(
                src.contains("let view_z = abs(in.clip_ndc.w);")
                    && src.contains("ps2_hyperbolic_depth_fog(view_z,"),
                "{name} must evaluate hyperbolic fog from view_z = abs(in.clip_ndc.w)"
            );
            assert!(
                !src.contains("(dist - fog_") && !src.contains("(dist - u_water.fog_"),
                "{name} must not use linear Euclidean dist for water depth fog (SH2-349)"
            );
        }

        // Golden-vector agreement with `SLUS_202.28` `sh2gfw_Set_DepthFog` (`0x00175df0`):
        let (near, far) = (1_000.0f32, 10_000.0f32);
        let coeffs = crate::fog::DepthFogCoeffs::from_ps2_params(far, near, 1.0, 0.0);
        let harmonic_mid = 2.0 * near * far / (near + far);
        for (z, expected) in [(near, 0.0), (harmonic_mid, 0.5), (far, 1.0)] {
            let w = eval_water_hyperbolic_fog(z, near, far);
            let gs = (coeffs.persp_fa / z + coeffs.persp_fb).clamp(0.0, 1.0);
            assert!(
                (w - expected).abs() < 1e-5,
                "z={z}: w={w} expected={expected}"
            );
            assert!((w - gs).abs() < 1e-5, "z={z}: w={w} gs={gs}");
        }
        // Degenerate `fog_near == 0.0` falls back cleanly to linear `[0, 1]`.
        assert!((eval_water_hyperbolic_fog(500.0, 0.0, 1000.0) - 0.5).abs() < 1e-5);
    }
}
