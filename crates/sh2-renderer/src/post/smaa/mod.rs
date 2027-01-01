//! Pre-Grain Sub-Pixel Morphological Anti-Aliasing (SMAA 1x) compute pipeline (`native-upgrade`, `SH2-86`).
//!
//! Runs after scene/fog rendering and **before** [`crate::post::PostProcessPipeline`] so
//! alpha-cutout foliage (`SH2-70`), chain-link fences, and high-contrast geometry edges are
//! antialiased while the 30 Hz film-grain overlay remains crisp on top.
//!
//! Strictly gated behind `VideoOptions::anti_aliasing` (`Off` in `Ps2Authentic` and `Sh2ee`,
//! `SmaaHigh` in `NativeEnhanced`). All SMAA preset thresholds below are explicitly documented
//! `native-upgrade` parameters (Jimenez et al. SMAA 1x) with no PS2 binary counterpart.

use bytemuck::{Pod, Zeroable};

/// SMAA 1x Low preset edge-detection threshold (`native-upgrade` parameter, Jimenez et al.).
pub const SMAA_LOW_THRESHOLD: f32 = 0.12;
/// SMAA 1x Low preset maximum orthogonal search steps (`native-upgrade` parameter).
pub const SMAA_LOW_MAX_SEARCH_STEPS: f32 = 8.0;

/// SMAA 1x High preset edge-detection threshold (`native-upgrade` parameter, Jimenez et al.).
pub const SMAA_HIGH_THRESHOLD: f32 = 0.08;
/// SMAA 1x High preset maximum orthogonal search steps (`native-upgrade` parameter).
pub const SMAA_HIGH_MAX_SEARCH_STEPS: f32 = 16.0;

/// SMAA 1x Ultra preset edge-detection threshold (`native-upgrade` parameter, Jimenez et al.).
pub const SMAA_ULTRA_THRESHOLD: f32 = 0.05;
/// SMAA 1x Ultra preset maximum orthogonal search steps (`native-upgrade` parameter).
pub const SMAA_ULTRA_MAX_SEARCH_STEPS: f32 = 32.0;

/// Local contrast adaptation factor (`2.0`, Jimenez et al. SMAA 1x).
pub const SMAA_LOCAL_CONTRAST_FACTOR: f32 = 2.0;
/// Sharp corner rounding suppression factor (`0.25`, Jimenez et al. SMAA 1x).
pub const SMAA_CORNER_ROUNDING_FACTOR: f32 = 0.25;

/// Runtime quality selector for [`SmaaPipeline`] (`SH2-86`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[repr(u8)]
pub enum SmaaQuality {
    /// Disabled (strict 1:1 Vanilla PS2 / SH2:EE).
    #[default]
    Off = 0,
    /// Fast Pre-Grain SMAA 1x (`threshold = 0.12`, `max_search_steps = 8`).
    Low = 1,
    /// High-precision Pre-Grain SMAA 1x (`threshold = 0.08`, `max_search_steps = 16`).
    High = 2,
    /// Ultra Pre-Grain SMAA 1x (`threshold = 0.05`, `max_search_steps = 32`).
    Ultra = 3,
}

impl SmaaQuality {
    /// Converts a raw `u8` atomic representation back into [`SmaaQuality`].
    #[must_use]
    pub const fn from_u8(v: u8) -> Self {
        match v {
            1 => Self::Low,
            2 => Self::High,
            3 => Self::Ultra,
            _ => Self::Off,
        }
    }

    /// Returns the GPU uniform payload for this quality tier.
    #[must_use]
    pub const fn uniforms(self) -> SmaaUniforms {
        match self {
            Self::Off | Self::Low => SmaaUniforms {
                params: [
                    SMAA_LOW_THRESHOLD,
                    SMAA_LOW_MAX_SEARCH_STEPS,
                    SMAA_LOCAL_CONTRAST_FACTOR,
                    SMAA_CORNER_ROUNDING_FACTOR,
                ],
            },
            Self::High => SmaaUniforms {
                params: [
                    SMAA_HIGH_THRESHOLD,
                    SMAA_HIGH_MAX_SEARCH_STEPS,
                    SMAA_LOCAL_CONTRAST_FACTOR,
                    SMAA_CORNER_ROUNDING_FACTOR,
                ],
            },
            Self::Ultra => SmaaUniforms {
                params: [
                    SMAA_ULTRA_THRESHOLD,
                    SMAA_ULTRA_MAX_SEARCH_STEPS,
                    SMAA_LOCAL_CONTRAST_FACTOR,
                    SMAA_CORNER_ROUNDING_FACTOR,
                ],
            },
        }
    }
}

/// GPU uniform block for [`SmaaPipeline`] (`16` bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct SmaaUniforms {
    /// `[edge_threshold, max_search_steps, local_contrast_factor, corner_rounding_factor]`.
    pub params: [f32; 4],
}

impl Default for SmaaUniforms {
    fn default() -> Self {
        SmaaQuality::High.uniforms()
    }
}

/// CPU reference implementation of the analytical SMAA trapezoid coverage formula in `weights.wgsl`
/// for deterministic golden-vector unit testing (`SH2-86`).
#[must_use]
pub fn compute_smaa_trapezoid_area(
    d_neg: f32,
    d_pos: f32,
    c1_neg: bool,
    c1_pos: bool,
    c2_neg: bool,
    c2_pos: bool,
) -> (f32, f32) {
    let span = (d_neg + d_pos + 1.0).max(1.0);
    let t = (d_neg + 0.5) / span;
    let mut a_neg = 0.0f32;
    let mut a_pos = 0.0f32;

    if c1_neg && c2_pos && !c1_pos && !c2_neg {
        if t < 0.5 {
            a_neg = 0.5 * (1.0 - 2.0 * t);
        } else {
            a_pos = 0.5 * (2.0 * t - 1.0);
        }
        return (a_neg, a_pos);
    }
    if c1_pos && c2_neg && !c1_neg && !c2_pos {
        if t < 0.5 {
            a_pos = 0.5 * (1.0 - 2.0 * t);
        } else {
            a_neg = 0.5 * (2.0 * t - 1.0);
        }
        return (a_neg, a_pos);
    }

    if c1_neg && !c2_neg {
        a_neg = a_neg.max(0.5 * (1.0 - t));
    } else if c2_neg && !c1_neg {
        a_neg = a_neg.max(0.5 * t);
    } else if c1_neg && c2_neg {
        a_neg = a_neg.max(0.5 * (2.0 * t - 1.0).abs());
    }

    if c1_pos && !c2_pos {
        a_pos = a_pos.max(0.5 * (1.0 - t));
    } else if c2_pos && !c1_pos {
        a_pos = a_pos.max(0.5 * t);
    } else if c1_pos && c2_pos {
        a_pos = a_pos.max(0.5 * (2.0 * t - 1.0).abs());
    }

    (a_neg.clamp(0.0, 0.5), a_pos.clamp(0.0, 0.5))
}

/// Three-pass Pre-Grain SMAA 1x compute pipeline (`SH2-86`).
pub struct SmaaPipeline {
    pub edge_pipeline: wgpu::ComputePipeline,
    pub weights_pipeline: wgpu::ComputePipeline,
    pub blend_pipeline: wgpu::ComputePipeline,
    pub edge_bind_group_layout: wgpu::BindGroupLayout,
    pub weights_bind_group_layout: wgpu::BindGroupLayout,
    pub blend_bind_group_layout: wgpu::BindGroupLayout,
    pub uniform_buffer: wgpu::Buffer,
}

impl SmaaPipeline {
    /// Pass 1 WGSL shader source (exposed for `shader_validation_tests`).
    pub const EDGE_WGSL: &'static str = include_str!("edge.wgsl");
    /// Pass 2 WGSL shader source (exposed for `shader_validation_tests`).
    pub const WEIGHTS_WGSL: &'static str = include_str!("weights.wgsl");
    /// Pass 3 WGSL shader source (exposed for `shader_validation_tests`).
    pub const BLEND_WGSL: &'static str = include_str!("blend.wgsl");

    /// Creates all three SMAA compute pipelines and the uniform buffer.
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let uniform_entry = wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let tex_entry = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let storage_entry = |binding, format| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::StorageTexture {
                access: wgpu::StorageTextureAccess::WriteOnly,
                format,
                view_dimension: wgpu::TextureViewDimension::D2,
            },
            count: None,
        };

        let edge_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("SMAA Edge Bind Group Layout"),
                entries: &[
                    uniform_entry,
                    tex_entry(1),
                    storage_entry(2, wgpu::TextureFormat::Rgba8Unorm),
                ],
            });
        let weights_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("SMAA Weights Bind Group Layout"),
                entries: &[
                    uniform_entry,
                    tex_entry(1),
                    storage_entry(2, wgpu::TextureFormat::Rgba8Unorm),
                ],
            });
        let blend_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("SMAA Blend Bind Group Layout"),
                entries: &[
                    tex_entry(0),
                    tex_entry(1),
                    storage_entry(2, wgpu::TextureFormat::Rgba16Float),
                ],
            });

        let make_pipe = |label, wgsl: &str, bgl: &wgpu::BindGroupLayout| {
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some(label),
                source: wgpu::ShaderSource::Wgsl(wgsl.into()),
            });
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: Some(label),
                bind_group_layouts: &[Some(bgl)],
                immediate_size: 0,
            });
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(label),
                layout: Some(&layout),
                module: &shader,
                entry_point: Some("main"),
                compilation_options: Default::default(),
                cache,
            })
        };

        let edge_pipeline = make_pipe(
            "SMAA Edge Compute Pipeline (SH2-86)",
            Self::EDGE_WGSL,
            &edge_bind_group_layout,
        );
        let weights_pipeline = make_pipe(
            "SMAA Weights Compute Pipeline (SH2-86)",
            Self::WEIGHTS_WGSL,
            &weights_bind_group_layout,
        );
        let blend_pipeline = make_pipe(
            "SMAA Blend Compute Pipeline (SH2-86)",
            Self::BLEND_WGSL,
            &blend_bind_group_layout,
        );

        let uniform_buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("SMAA Uniform Buffer (SH2-86)"),
            size: std::mem::size_of::<SmaaUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(
            &uniform_buffer,
            0,
            bytemuck::bytes_of(&SmaaUniforms::default()),
        );

        Self {
            edge_pipeline,
            weights_pipeline,
            blend_pipeline,
            edge_bind_group_layout,
            weights_bind_group_layout,
            blend_bind_group_layout,
            uniform_buffer,
        }
    }

    /// Uploads updated [`SmaaUniforms`] parameters to the GPU.
    pub fn update_uniforms(&self, queue: &wgpu::Queue, uniforms: &SmaaUniforms) {
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(uniforms));
    }

    /// Allocates the three full-resolution SMAA intermediate/output textures.
    #[allow(clippy::type_complexity)]
    pub fn create_targets(
        device: &wgpu::Device,
        width: u32,
        height: u32,
    ) -> (
        (wgpu::Texture, wgpu::TextureView),
        (wgpu::Texture, wgpu::TextureView),
        (wgpu::Texture, wgpu::TextureView),
    ) {
        let extent = wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        };
        let make = |label, format, usage| {
            let tex = device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: extent,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
            (tex, view)
        };
        let edges = make(
            "SMAA Edges Texture (SH2-86)",
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let weights = make(
            "SMAA Weights Texture (SH2-86)",
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::STORAGE_BINDING | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let output = make(
            "SMAA HDR Output Texture (SH2-86)",
            wgpu::TextureFormat::Rgba16Float,
            wgpu::TextureUsages::STORAGE_BINDING
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
        );
        (edges, weights, output)
    }

    /// Creates the three bind groups for running SMAA on `src_view`.
    pub fn create_bind_groups(
        &self,
        device: &wgpu::Device,
        src_view: &wgpu::TextureView,
        edges_view: &wgpu::TextureView,
        weights_view: &wgpu::TextureView,
        output_view: &wgpu::TextureView,
    ) -> (wgpu::BindGroup, wgpu::BindGroup, wgpu::BindGroup) {
        let edge_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SMAA Edge Bind Group"),
            layout: &self.edge_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(edges_view),
                },
            ],
        });
        let weights_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SMAA Weights Bind Group"),
            layout: &self.weights_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(edges_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(weights_view),
                },
            ],
        });
        let blend_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("SMAA Blend Bind Group"),
            layout: &self.blend_bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(src_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(weights_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(output_view),
                },
            ],
        });
        (edge_bg, weights_bg, blend_bg)
    }
}

/// Resolution-dependent textures and bind groups for [`SmaaPipeline`] (`SH2-86`).
pub struct SmaaResources {
    pub edges_texture: wgpu::Texture,
    pub edges_view: wgpu::TextureView,
    pub weights_texture: wgpu::Texture,
    pub weights_view: wgpu::TextureView,
    pub output_texture: wgpu::Texture,
    pub output_view: wgpu::TextureView,
    pub fog_bind_groups: (wgpu::BindGroup, wgpu::BindGroup, wgpu::BindGroup),
    pub direct_bind_groups: (wgpu::BindGroup, wgpu::BindGroup, wgpu::BindGroup),
}

impl SmaaResources {
    /// Creates all resolution-dependent SMAA targets and bind groups for both fog and direct paths.
    pub fn new(
        device: &wgpu::Device,
        pipeline: &SmaaPipeline,
        width: u32,
        height: u32,
        fog_color_view: &wgpu::TextureView,
        hdr_color_view: &wgpu::TextureView,
    ) -> Self {
        let (
            (edges_texture, edges_view),
            (weights_texture, weights_view),
            (output_texture, output_view),
        ) = SmaaPipeline::create_targets(device, width, height);
        let fog_bind_groups = pipeline.create_bind_groups(
            device,
            fog_color_view,
            &edges_view,
            &weights_view,
            &output_view,
        );
        let direct_bind_groups = pipeline.create_bind_groups(
            device,
            hdr_color_view,
            &edges_view,
            &weights_view,
            &output_view,
        );
        Self {
            edges_texture,
            edges_view,
            weights_texture,
            weights_view,
            output_texture,
            output_view,
            fog_bind_groups,
            direct_bind_groups,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smaa_trapezoid_area_z_and_l_patterns() {
        // Z-shape across a 4-pixel span: left half blends neg, right half blends pos.
        let (a_neg_0, a_pos_0) = compute_smaa_trapezoid_area(0.0, 3.0, true, false, false, true);
        assert!((a_neg_0 - 0.375).abs() < 1e-5);
        assert_eq!(a_pos_0, 0.0);

        let (a_neg_3, a_pos_3) = compute_smaa_trapezoid_area(3.0, 0.0, true, false, false, true);
        assert_eq!(a_neg_3, 0.0);
        assert!((a_pos_3 - 0.375).abs() < 1e-5);

        // L-shape single crossing: linear ramp from 0.5 at crossing end to 0.0 at open end.
        let (l_neg, l_pos) = compute_smaa_trapezoid_area(0.0, 1.0, true, false, false, false);
        assert!((l_neg - 0.375).abs() < 1e-5);
        assert_eq!(l_pos, 0.0);
    }

    #[test]
    fn smaa_quality_presets_and_uniform_size() {
        assert_eq!(std::mem::size_of::<SmaaUniforms>(), 16);
        assert_eq!(SmaaQuality::from_u8(0), SmaaQuality::Off);
        assert_eq!(SmaaQuality::from_u8(1), SmaaQuality::Low);
        assert_eq!(SmaaQuality::from_u8(2), SmaaQuality::High);
        assert_eq!(SmaaQuality::from_u8(3), SmaaQuality::Ultra);
        assert!(SmaaQuality::High.uniforms().params[0] < SmaaQuality::Low.uniforms().params[0]);
        assert!(SmaaQuality::High.uniforms().params[1] > SmaaQuality::Low.uniforms().params[1]);
        assert!(SmaaQuality::Ultra.uniforms().params[0] < SmaaQuality::High.uniforms().params[0]);
        assert!(SmaaQuality::Ultra.uniforms().params[1] > SmaaQuality::High.uniforms().params[1]);
    }
}
