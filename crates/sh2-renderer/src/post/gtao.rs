//! Subtle Grime Contact GTAO compute pipeline (`native-upgrade`, `SH2-102`).
//!
//! Dispatched immediately BEFORE [`crate::fog::FogComputePipeline`] so tight crevice contact
//! shadows naturally fade into distance fog and sit beneath PS2 LCG film grain.
//!
//! Strictly gated behind `VideoOptions::contact_gtao` (`Ps2Authentic = false`,
//! `Sh2ee = false`, `NativeEnhanced = true`). All tuning constants below are explicitly
//! documented `native-upgrade` parameters with no PS2 binary counterpart.

use bytemuck::{Pod, Zeroable};

/// Default tight contact crevice radius in PS2 world mm (~22 cm, `native-upgrade` parameter).
pub const DEFAULT_GTAO_RADIUS_MM: f32 = 220.0;

/// Default subtle grime darkening strength in `[0.0, 1.0]` (`native-upgrade` parameter).
pub const DEFAULT_GTAO_STRENGTH: f32 = 0.42;

/// Default occlusion contrast exponent (`native-upgrade` parameter).
pub const DEFAULT_GTAO_POWER: f32 = 1.35;

/// Default horizon cosine bias preventing self-occlusion on flat walls/floors (`native-upgrade` parameter).
pub const DEFAULT_GTAO_NORMAL_BIAS: f32 = 0.05;

/// Default view-distance fade start in PS2 world mm (12 m, `native-upgrade` parameter).
pub const DEFAULT_GTAO_FADE_START_MM: f32 = 12_000.0;

/// Default view-distance fade end in PS2 world mm (18 m, `native-upgrade` parameter).
pub const DEFAULT_GTAO_FADE_END_MM: f32 = 18_000.0;

/// GPU uniform block for [`ContactGtaoPipeline`] (`32` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ContactGtaoUniforms {
    /// `[radius_mm, strength, power, normal_bias]` (`native-upgrade` tuning).
    pub params: [f32; 4],
    /// `[fade_start_mm, fade_end_mm, min_screen_px, max_screen_px]`.
    pub distance_and_clamp: [f32; 4],
}

impl Default for ContactGtaoUniforms {
    fn default() -> Self {
        Self {
            params: [
                DEFAULT_GTAO_RADIUS_MM,
                DEFAULT_GTAO_STRENGTH,
                DEFAULT_GTAO_POWER,
                DEFAULT_GTAO_NORMAL_BIAS,
            ],
            distance_and_clamp: [
                DEFAULT_GTAO_FADE_START_MM,
                DEFAULT_GTAO_FADE_END_MM,
                3.0,
                48.0,
            ],
        }
    }
}

/// Screen-space Contact GTAO compute pipeline (`SH2-102`, `native-upgrade`).
pub struct ContactGtaoPipeline {
    pub pipeline: wgpu::ComputePipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub uniform_buffer: wgpu::Buffer,
}

impl ContactGtaoPipeline {
    /// WGSL compute shader source (exposed for `shader_validation_tests`).
    pub const WGSL_SHADER: &'static str = include_str!("gtao.wgsl");

    /// Creates the Contact GTAO compute pipeline and default uniform buffer.
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Contact GTAO Compute Shader (SH2-102)"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Contact GTAO Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 3,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
            ],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Contact GTAO Pipeline Layout"),
            bind_group_layouts: &[&bind_group_layout],
            push_constant_ranges: &[],
        });

        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("Contact GTAO Compute Pipeline"),
            layout: Some(&pipeline_layout),
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache: None,
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Contact GTAO Uniform Buffer"),
            size: std::mem::size_of::<ContactGtaoUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &uniform_buffer,
            0,
            bytemuck::bytes_of(&ContactGtaoUniforms::default()),
        );

        Self {
            pipeline,
            bind_group_layout,
            uniform_buffer,
        }
    }

    /// Creates a bind group wiring `camera_buffer`, `depth_view`, `hdr_color_view` (read), and
    /// `gtao_color_view` (write).
    pub fn create_bind_group(
        &self,
        device: &wgpu::Device,
        camera_buffer: &wgpu::Buffer,
        depth_view: &wgpu::TextureView,
        hdr_color_view: &wgpu::TextureView,
        gtao_color_view: &wgpu::TextureView,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Contact GTAO Bind Group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(hdr_color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(gtao_color_view),
                },
            ],
        })
    }

    /// Uploads updated [`ContactGtaoUniforms`] to the GPU.
    pub fn update_uniforms(&self, queue: &wgpu::Queue, uniforms: &ContactGtaoUniforms) {
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(uniforms));
    }
}
