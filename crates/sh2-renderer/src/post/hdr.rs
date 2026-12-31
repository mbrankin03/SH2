//! True 16-bit Linear scRGB HDR Output Pipeline (`native-upgrade`, `SH2-97`).
//!
//! In `wgpu 23.0`, configuring a Vulkan/Wayland/Android/DXGI swapchain with
//! [`wgpu::TextureFormat::Rgba16Float`] automatically negotiates
//! `VK_COLOR_SPACE_EXTENDED_SRGB_LINEAR_EXT` (scRGB linear, where `1.0 = 80 nits` SDR reference
//! white and `peak_nits / 80.0` represents calibrated peak brightness).
//!
//! Strictly gated behind `VideoOptions::hdr_output` (`false` in `Ps2Authentic`). When disabled,
//! the standard 8-bit `ldr_output_texture` SDR pipeline runs untouched.

use bytemuck::{Pod, Zeroable};

/// scRGB linear reference white in nits (`1.0 == 80.0 nits`, IEC 61966-2-2 / Vulkan `EXTENDED_SRGB_LINEAR_EXT`).
pub const SCRGB_REFERENCE_WHITE_NITS: f32 = 80.0;

/// Default shoulder compression knee ratio relative to paper-white (`0.85`, `native-upgrade`).
pub const DEFAULT_HDR_SHOULDER_KNEE_RATIO: f32 = 0.85;

/// Bitflag in the GPU `HdrOutputUniforms::flags.x` word (`offset 16`) marking `prev_frame_hdr_in`
/// as initialized with a captured HDR scRGB frame (`SH2-469` dispatch-time guard).
pub const HDR_FLAG_PREV_FRAME_VALID: u32 = 1;

/// Converts luminance in nits to scRGB linear units (`nits / 80.0`).
#[must_use]
pub fn nits_to_scrgb(nits: f32) -> f32 {
    (nits / SCRGB_REFERENCE_WHITE_NITS).max(0.0)
}

/// Converts scRGB linear units to luminance in nits (`scrgb * 80.0`).
#[must_use]
pub fn scrgb_to_nits(scrgb: f32) -> f32 {
    (scrgb * SCRGB_REFERENCE_WHITE_NITS).max(0.0)
}

/// CPU reference implementation of the HDR scRGB output transfer curve in `hdr_output.wgsl`
/// for deterministic golden-vector unit testing (`SH2-97`).
#[must_use]
pub fn evaluate_hdr_scrgb_luminance(scene_val: f32, peak_nits: f32, paper_white_nits: f32) -> f32 {
    if scene_val <= 0.0 || !scene_val.is_finite() {
        return 0.0;
    }
    let linear = if scene_val <= 1.0 {
        scene_val.powf(2.2)
    } else {
        1.0 + (scene_val - 1.0) * 2.2
    };
    let peak_scrgb = peak_nits.max(SCRGB_REFERENCE_WHITE_NITS) / SCRGB_REFERENCE_WHITE_NITS;
    let pw_scrgb = paper_white_nits.max(SCRGB_REFERENCE_WHITE_NITS) / SCRGB_REFERENCE_WHITE_NITS;
    let expanded = if linear > 0.50 {
        let peak_ratio = (peak_scrgb / pw_scrgb.max(1.0)).max(1.0);
        let hi_gain = 1.0 + (peak_ratio - 1.0) * 0.35;
        0.50 + (linear - 0.50) * hi_gain
    } else {
        linear
    };
    let knee = pw_scrgb * DEFAULT_HDR_SHOULDER_KNEE_RATIO;
    let scaled = expanded * pw_scrgb;
    let mut mapped = if scaled <= knee {
        scaled
    } else {
        let headroom = (peak_scrgb - knee).max(0.01);
        let excess = scaled - knee;
        knee + headroom * (excess / (excess + headroom))
    };
    let guard_knee = peak_scrgb * 0.85;
    if mapped > guard_knee {
        let ch_headroom = (peak_scrgb - guard_knee).max(0.01);
        mapped = peak_scrgb - ch_headroom * (-((mapped - guard_knee) / ch_headroom)).exp();
    }
    mapped
}

/// GPU uniform block for [`HdrOutputPipeline`] (`16` bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct HdrOutputUniforms {
    /// `[peak_nits, paper_white_nits, shoulder_knee_ratio, hdr_contrast]`.
    pub params: [f32; 4],
}

impl Default for HdrOutputUniforms {
    fn default() -> Self {
        Self {
            params: [1000.0, 200.0, DEFAULT_HDR_SHOULDER_KNEE_RATIO, 1.0],
        }
    }
}

impl HdrOutputUniforms {
    /// Builds calibrated [`HdrOutputUniforms`] with default `1.0` Gamma 2.2 contrast.
    #[must_use]
    pub fn new(peak_nits: f32, paper_white_nits: f32) -> Self {
        Self::with_contrast(peak_nits, paper_white_nits, 1.0)
    }

    /// Builds calibrated [`HdrOutputUniforms`] from peak nits, paper-white nits, and contrast (`0.80..=1.25`).
    #[must_use]
    pub fn with_contrast(peak_nits: f32, paper_white_nits: f32, hdr_contrast: f32) -> Self {
        Self {
            params: [
                peak_nits.clamp(400.0, 1600.0),
                paper_white_nits.clamp(100.0, 300.0),
                DEFAULT_HDR_SHOULDER_KNEE_RATIO,
                hdr_contrast.clamp(0.80, 1.25),
            ],
        }
    }
}

/// Borrowed GPU resources used to build a [`HdrOutputPipeline`] bind group (`SH2-469`).
pub struct HdrBindGroupInputs<'a> {
    pub post_buffer: &'a wgpu::Buffer,
    pub src_view: &'a wgpu::TextureView,
    pub dst_view: &'a wgpu::TextureView,
    pub noise_view: &'a wgpu::TextureView,
    pub noise_sampler: &'a wgpu::Sampler,
    pub depth_view: &'a wgpu::TextureView,
    pub camera_buffer: &'a wgpu::Buffer,
    pub prev_frame_hdr_view: &'a wgpu::TextureView,
}

/// Shared GPU views and buffers used to allocate [`HdrOutputResources`] (`SH2-469`, `SH2-504`).
pub struct HdrOutputTargetInputs<'a> {
    pub post_buffer: &'a wgpu::Buffer,
    pub fog_color_view: &'a wgpu::TextureView,
    pub hdr_color_view: &'a wgpu::TextureView,
    /// Optional Pre-Grain SMAA output view for zero-copy SMAA -> HDR scRGB wiring (`SH2-504`).
    pub smaa_output_view: Option<&'a wgpu::TextureView>,
    pub noise_view: &'a wgpu::TextureView,
    pub noise_sampler: &'a wgpu::Sampler,
    pub depth_view: &'a wgpu::TextureView,
    pub camera_buffer: &'a wgpu::Buffer,
}

/// Compute pipeline converting HDR scene radiance into calibrated `Rgba16Float` scRGB output (`SH2-97`).
pub struct HdrOutputPipeline {
    pub pipeline: wgpu::ComputePipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
    pub uniform_buffer: wgpu::Buffer,
    /// Cached `HDR_FLAG_PREV_FRAME_VALID` state (`0`/`1`, `2` = uninitialized) to skip redundant writes.
    last_prev_valid_flag: std::sync::atomic::AtomicU8,
}

impl HdrOutputPipeline {
    /// WGSL compute shader source (exposed for `shader_validation_tests`).
    pub const WGSL_SHADER: &'static str = include_str!("hdr_output.wgsl");

    /// Creates the HDR scRGB output compute pipeline and default calibration uniform buffer.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("HDR scRGB Output Compute Shader (SH2-97)"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("HDR scRGB Output Bind Group Layout"),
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
                    ty: wgpu::BindingType::StorageTexture {
                        access: wgpu::StorageTextureAccess::WriteOnly,
                        format: wgpu::TextureFormat::Rgba16Float,
                        view_dimension: wgpu::TextureViewDimension::D2,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 4,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 6,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Depth,
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 7,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                // Previous-frame `Rgba16Float` scRGB feedback texture for `sh2gfw_Filter_Retain`
                // (`0x00179b10`) and `sh2gfw_Filter_Blur` (`0x00177440`) / `Dark_Blur` (`0x00177680`).
                wgpu::BindGroupLayoutEntry {
                    binding: 8,
                    visibility: wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: false },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("HDR scRGB Output Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        let pipeline = device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
            label: Some("HDR scRGB Output Compute Pipeline (SH2-97)"),
            layout: Some(&layout),
            module: &shader,
            entry_point: Some("main"),
            compilation_options: Default::default(),
            cache,
        });

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("HDR scRGB Output Uniform Buffer (SH2-97)"),
            // 16 bytes `params: vec4<f32>` + 16 bytes `flags: vec4<u32>` (`SH2-469`).
            size: (std::mem::size_of::<HdrOutputUniforms>() + std::mem::size_of::<[u32; 4]>())
                as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &uniform_buffer,
            0,
            bytemuck::bytes_of(&HdrOutputUniforms::default()),
        );
        queue.write_buffer(
            &uniform_buffer,
            std::mem::size_of::<HdrOutputUniforms>() as u64,
            bytemuck::bytes_of(&[0u32; 4]),
        );

        Self {
            pipeline,
            bind_group_layout,
            uniform_buffer,
            last_prev_valid_flag: std::sync::atomic::AtomicU8::new(0),
        }
    }

    /// Uploads updated HDR calibration parameters (`peak_nits`, `paper_white_nits`) to the GPU.
    pub fn update_uniforms(&self, queue: &wgpu::Queue, uniforms: &HdrOutputUniforms) {
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(uniforms));
    }

    /// Updates the dispatch-time `HDR_FLAG_PREV_FRAME_VALID` bit (`offset 16`) only when it changes
    /// so `post/hdr_output.wgsl` never reads uninitialized `prev_frame_hdr_in` (`SH2-469`).
    pub fn set_prev_frame_valid(&self, queue: &wgpu::Queue, valid: bool) {
        let next = u8::from(valid);
        let prev = self
            .last_prev_valid_flag
            .swap(next, std::sync::atomic::Ordering::Relaxed);
        if prev != next {
            let flags = [if valid { HDR_FLAG_PREV_FRAME_VALID } else { 0 }, 0, 0, 0];
            queue.write_buffer(
                &self.uniform_buffer,
                std::mem::size_of::<HdrOutputUniforms>() as u64,
                bytemuck::bytes_of(&flags),
            );
        }
    }

    /// Creates a bind group wiring all HDR scRGB compute inputs (`SH2-97`, `SH2-469`).
    pub fn create_bind_group(
        &self,
        device: &wgpu::Device,
        inputs: HdrBindGroupInputs<'_>,
    ) -> wgpu::BindGroup {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("HDR scRGB Output Bind Group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: inputs.post_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: self.uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(inputs.src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(inputs.dst_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(inputs.noise_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(inputs.noise_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: wgpu::BindingResource::TextureView(inputs.depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: inputs.camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: wgpu::BindingResource::TextureView(inputs.prev_frame_hdr_view),
                },
            ],
        })
    }
}

/// Resolution-dependent `Rgba16Float` HDR output and previous-frame feedback targets (`SH2-97`, `SH2-469`).
pub struct HdrOutputResources {
    pub output_texture: wgpu::Texture,
    pub output_view: wgpu::TextureView,
    /// Previous-frame `Rgba16Float` scRGB feedback target for `sh2gfw_Filter_Retain` (`0x00179b10`)
    /// and `sh2gfw_Filter_Blur` (`0x00177440`) / `Filter_Dark_Blur` (`0x00177680`).
    /// Allocated lazily alongside `output_texture` so SDR / Vanilla PS2 pays 0 VRAM.
    pub prev_frame_texture: wgpu::Texture,
    pub prev_frame_view: wgpu::TextureView,
    pub fog_bind_group: wgpu::BindGroup,
    pub direct_bind_group: wgpu::BindGroup,
    /// Zero-copy bind group sampling `smaa.output_view` directly when Pre-Grain SMAA 1x is active (`SH2-504`).
    pub smaa_bind_group: Option<wgpu::BindGroup>,
}

impl HdrOutputResources {
    /// Creates the full-resolution `Rgba16Float` scRGB output + previous-frame feedback textures
    /// and fog/direct bind groups.
    pub fn new(
        device: &wgpu::Device,
        pipeline: &HdrOutputPipeline,
        width: u32,
        height: u32,
        inputs: HdrOutputTargetInputs<'_>,
    ) -> Self {
        let size = wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        };
        let output_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("HDR scRGB Output Texture (SH2-97)"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let output_view = output_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let prev_frame_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("HDR scRGB Previous Frame Feedback Texture (SH2-469)"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba16Float,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let prev_frame_view =
            prev_frame_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let fog_bind_group = pipeline.create_bind_group(
            device,
            HdrBindGroupInputs {
                post_buffer: inputs.post_buffer,
                src_view: inputs.fog_color_view,
                dst_view: &output_view,
                noise_view: inputs.noise_view,
                noise_sampler: inputs.noise_sampler,
                depth_view: inputs.depth_view,
                camera_buffer: inputs.camera_buffer,
                prev_frame_hdr_view: &prev_frame_view,
            },
        );
        let direct_bind_group = pipeline.create_bind_group(
            device,
            HdrBindGroupInputs {
                post_buffer: inputs.post_buffer,
                src_view: inputs.hdr_color_view,
                dst_view: &output_view,
                noise_view: inputs.noise_view,
                noise_sampler: inputs.noise_sampler,
                depth_view: inputs.depth_view,
                camera_buffer: inputs.camera_buffer,
                prev_frame_hdr_view: &prev_frame_view,
            },
        );
        let smaa_bind_group = inputs.smaa_output_view.map(|smaa_view| {
            pipeline.create_bind_group(
                device,
                HdrBindGroupInputs {
                    post_buffer: inputs.post_buffer,
                    src_view: smaa_view,
                    dst_view: &output_view,
                    noise_view: inputs.noise_view,
                    noise_sampler: inputs.noise_sampler,
                    depth_view: inputs.depth_view,
                    camera_buffer: inputs.camera_buffer,
                    prev_frame_hdr_view: &prev_frame_view,
                },
            )
        });
        Self {
            output_texture,
            output_view,
            prev_frame_texture,
            prev_frame_view,
            fog_bind_group,
            direct_bind_group,
            smaa_bind_group,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hdr_scrgb_curve_preserves_true_oled_black_and_high_nit_peaks() {
        assert_eq!(std::mem::size_of::<HdrOutputUniforms>(), 16);

        // True 0.000 nit OLED black
        assert_eq!(evaluate_hdr_scrgb_luminance(0.0, 1000.0, 200.0), 0.0);

        // Near-black shadow detail is strictly positive and monotonic (zero black crush)
        let s_low = evaluate_hdr_scrgb_luminance(0.02, 1000.0, 200.0);
        let s_mid = evaluate_hdr_scrgb_luminance(0.05, 1000.0, 200.0);
        assert!(s_low > 0.0 && s_mid > s_low);

        // Diffuse white (1.0) expands smoothly with peak headroom, flashlight (3.0) lifts further,
        // and extreme sparks (50.0) approach 1000 nits without clipping above peak_nits.
        let white_400 = scrgb_to_nits(evaluate_hdr_scrgb_luminance(1.0, 400.0, 200.0));
        let white_1000 = scrgb_to_nits(evaluate_hdr_scrgb_luminance(1.0, 1000.0, 200.0));
        let flash_nits = scrgb_to_nits(evaluate_hdr_scrgb_luminance(3.0, 1000.0, 200.0));
        let spark_nits = scrgb_to_nits(evaluate_hdr_scrgb_luminance(50.0, 1000.0, 200.0));
        assert!(white_400 > 170.0 && white_400 < white_1000);
        assert!(white_1000 > 200.0 && white_1000 < 400.0);
        assert!(flash_nits > 450.0 && flash_nits < 1000.0);
        assert!(spark_nits > 900.0 && spark_nits <= 1000.0);
    }
}
