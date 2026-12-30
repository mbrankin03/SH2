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
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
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
                // 5: Pass 1.5/1.5b screen-space shadow factor (`SH2-442`)
                wgpu::BindGroupLayoutEntry {
                    binding: 5,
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
            cache,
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

    /// Creates a bind group wiring `camera_buffer`, `depth_view`, `hdr_color_view` (read),
    /// `gtao_color_view` (write), and `screen_shadow_view` (read, `SH2-442`).
    pub fn create_bind_group(
        &self,
        device: &wgpu::Device,
        camera_buffer: &wgpu::Buffer,
        depth_view: &wgpu::TextureView,
        hdr_color_view: &wgpu::TextureView,
        gtao_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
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
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::TextureView(screen_shadow_view),
                },
            ],
        })
    }

    /// Uploads updated [`ContactGtaoUniforms`] to the GPU.
    pub fn update_uniforms(&self, queue: &wgpu::Queue, uniforms: &ContactGtaoUniforms) {
        queue.write_buffer(&self.uniform_buffer, 0, bytemuck::bytes_of(uniforms));
    }
}

/// Evaluates the Jimenez et al. (2016) single-slice GTAO visibility integral matching `gtao.wgsl`.
///
/// - `n_angle`: signed projected normal angle in `[-π/2, π/2]` (`> 0` when tilting toward `+offset_px`).
/// - `max_h_neg`: max horizon cosine `dot(dir, view_dir)` sampled along `-offset_px` (`max_h2` in WGSL).
/// - `max_h_pos`: max horizon cosine `dot(dir, view_dir)` sampled along `+offset_px` (`max_h1` in WGSL).
#[must_use]
pub fn evaluate_gtao_slice_visibility(n_angle: f32, max_h_neg: f32, max_h_pos: f32) -> f32 {
    let half_pi = std::f32::consts::FRAC_PI_2;
    let cos_n = n_angle.cos();
    let sin_n = n_angle.sin();
    let h1 = n_angle + (-max_h_neg.clamp(-1.0, 1.0).acos() - n_angle).max(-half_pi);
    let h2 = n_angle + (max_h_pos.clamp(-1.0, 1.0).acos() - n_angle).min(half_pi);
    let integrate = |h: f32| 0.25 * (-(2.0 * h - n_angle).cos() + cos_n + 2.0 * h * sin_n);
    (integrate(h1) + integrate(h2)).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flat_angled_plane_at_60_deg_has_no_false_self_occlusion() {
        // Plane tilted 60° toward `+offset_px`:
        // `view_dir = (0, 0, 1)`, `normal = (sin 60°, 0, cos 60°)` -> `n_angle = +60°`.
        // Tangent along `+offset_px` is `(cos 60°, 0, -sin 60°)` -> `cos_pos = -sin 60°`.
        // Tangent along `-offset_px` is `(-cos 60°, 0, +sin 60°)` -> `cos_neg = +sin 60°`.
        let n_pos = 60.0_f32.to_radians();
        let vis_pos = evaluate_gtao_slice_visibility(n_pos, n_pos.sin(), -n_pos.sin());
        assert!(
            (vis_pos - 1.0).abs() < 1e-4,
            "60° flat angled plane (+side) must be unoccluded (~1.0), got {vis_pos}"
        );

        // Symmetric plane tilted -60° toward `-offset_px`:
        let n_neg = -60.0_f32.to_radians();
        let vis_neg = evaluate_gtao_slice_visibility(n_neg, -n_pos.sin(), n_pos.sin());
        assert!(
            (vis_neg - 1.0).abs() < 1e-4,
            "60° flat angled plane (-side) must be unoccluded (~1.0), got {vis_neg}"
        );

        // Concave 90° corner facing the camera (`n_angle = 0`, both walls rising at 45° toward viewer):
        let corner_vis = evaluate_gtao_slice_visibility(
            0.0,
            45.0_f32.to_radians().sin(),
            45.0_f32.to_radians().sin(),
        );
        assert!(
            corner_vis < 0.6,
            "90° concave crevice must produce clear occlusion (<0.6), got {corner_vis}"
        );
    }
}
