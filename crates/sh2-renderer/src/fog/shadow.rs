//! Spotlight shadow depth pass (`512x512` `Depth32Float`) for volumetric flashlight
//! god-ray occlusion inside [`crate::fog::FogComputePipeline`] (`SH2-32`).

use bytemuck::{Pod, Zeroable};

use crate::gpu_map::GpuMap;
use crate::light::SpotlightUniforms;
use sh2_assets::formats::map::BatchGroup;

/// Shadow map resolution in texels (512x512 gives crisp volumetric shafts at <0.1 ms GPU cost).
pub const SPOTLIGHT_SHADOW_MAP_SIZE: u32 = 512;

/// Uniform buffer for the spotlight shadow-map depth pass (64 bytes, 16-byte aligned).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SpotlightShadowUniforms {
    /// Spotlight perspective view-projection matrix transforming world mm -> shadow clip space.
    pub light_view_proj: [[f32; 4]; 4],
}

impl Default for SpotlightShadowUniforms {
    fn default() -> Self {
        Self {
            light_view_proj: glam::Mat4::IDENTITY.to_cols_array_2d(),
        }
    }
}

/// Computes the spotlight view-projection matrix from [`SpotlightUniforms`] for shadow depth rendering
/// and volumetric god-ray occlusion tests.
#[must_use]
pub fn compute_spotlight_view_proj(spot: &SpotlightUniforms) -> glam::Mat4 {
    let pos = glam::Vec3::new(spot.position[0], spot.position[1], spot.position[2]);
    let raw_dir = glam::Vec3::new(
        spot.direction_inner[0],
        spot.direction_inner[1],
        spot.direction_inner[2],
    );
    let dir = raw_dir.normalize_or(glam::Vec3::NEG_Z);
    let up = if dir.y.abs() > 0.95 {
        glam::Vec3::X
    } else {
        glam::Vec3::Y
    };
    let view = glam::Mat4::look_to_rh(pos, dir, up);
    // Outer cone half-angle -> full FOV (clamped to valid perspective range 15..120 deg)
    let outer_cos = spot.color_outer[3].clamp(-0.5, 0.99);
    let half_angle = outer_cos.acos();
    let fov_y = (half_angle * 2.15).clamp(0.26, 2.1);
    let proj = glam::Mat4::perspective_rh(fov_y, 1.0, 50.0, 18000.0);
    proj * view
}

/// Depth-only render pipeline for the spotlight shadow map.
pub struct SpotlightShadowPipeline {
    pub pipeline: wgpu::RenderPipeline,
    pub bind_group_layout: wgpu::BindGroupLayout,
}

impl SpotlightShadowPipeline {
    pub(crate) const WGSL_SHADOW_SHADER: &'static str = r#"
struct ShadowUniforms {
    light_view_proj: mat4x4<f32>,
};

@group(0) @binding(0) var<uniform> shadow_u: ShadowUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
};

@vertex
fn vs_main(in: VertexInput) -> @builtin(position) vec4<f32> {
    return shadow_u.light_view_proj * vec4<f32>(in.position, 1.0);
}
"#;

    /// Creates the depth-only spotlight shadow pipeline matching [`crate::gpu_map::GpuMap`] vertex stride.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        depth_format: wgpu::TextureFormat,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Spotlight Shadow Depth Shader"),
            source: wgpu::ShaderSource::Wgsl(Self::WGSL_SHADOW_SHADER.into()),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Spotlight Shadow Bind Group Layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Spotlight Shadow Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });

        // Match MapVertex stride, reading only @location(0) pos
        let vertex_buffers = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<sh2_assets::formats::map::MapVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            }],
        }];

        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Spotlight Shadow Depth Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(vertex_buffers[0].clone())],
                compilation_options: Default::default(),
            },
            fragment: None,
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                polygon_mode: wgpu::PolygonMode::Fill,
                unclipped_depth: false,
                conservative: false,
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: wgpu::StencilState::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 1.5,
                    clamp: 0.0,
                },
            }),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        });

        Self {
            pipeline,
            bind_group_layout,
        }
    }

    /// Encodes the spotlight shadow depth render pass for static opaque map geometry.
    ///
    /// Intentionally excludes `GpuSkeletalMesh` characters: James carries the flashlight at chest
    /// height with `near = 50.0` mm, so rendering skeletal meshes here would self-occlude the
    /// volumetric god-ray cone. Character surface shadows are rendered by [`crate::shadow::PcssShadowPipeline`].
    /// Encodes the 512x512 spotlight shadow depth pass across one or more static `GpuMap` tiles
    /// (`SH2-183`).
    pub fn encode_pass_multi(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        shadow_depth_view: &wgpu::TextureView,
        shadow_bind_group: &wgpu::BindGroup,
        maps: &[crate::MapDrawItem<'_>],
        vis_filter: Option<&sh2_core::events::stageparts::MapPartVisibilityFilter>,
        frustum: Option<&crate::Frustum>,
    ) {
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Spotlight Shadow Depth Pass"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: shadow_depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        let mut pipeline_bound = false;
        for item in maps {
            let map = item.gpu_map;
            let opaque = map.batches_for_group(BatchGroup::Opaque);
            if opaque.is_empty() {
                continue;
            }
            if let Some(f) = frustum {
                if !map.intersects_frustum(f) {
                    continue;
                }
            }
            let (Some(vbuf), Some(ibuf)) = (&map.vertex_buffer, &map.index_buffer) else {
                continue;
            };
            if !pipeline_bound {
                rpass.set_pipeline(&self.pipeline);
                rpass.set_bind_group(0, shadow_bind_group, &[]);
                pipeline_bound = true;
            }
            rpass.set_vertex_buffer(0, vbuf.slice(..));
            rpass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            for batch in opaque {
                if !map.is_batch_visible_with(batch, vis_filter) {
                    continue;
                }
                if let Some(f) = frustum {
                    if !f.intersects_aabb(batch.bounds_min, batch.bounds_max) {
                        continue;
                    }
                }
                if let Some(index_range) = batch.index_range() {
                    rpass.draw_indexed(index_range, batch.base_vertex, 0..1);
                }
            }
        }
    }

    pub fn encode_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        shadow_depth_view: &wgpu::TextureView,
        shadow_bind_group: &wgpu::BindGroup,
        gpu_map: Option<&GpuMap>,
        vis_filter: Option<&sh2_core::events::stageparts::MapPartVisibilityFilter>,
        frustum: Option<&crate::Frustum>,
    ) {
        let single;
        let maps: &[crate::MapDrawItem<'_>] = if let Some(m) = gpu_map {
            single = [crate::MapDrawItem::new(m, None)];
            &single
        } else {
            &[]
        };
        self.encode_pass_multi(
            encoder,
            shadow_depth_view,
            shadow_bind_group,
            maps,
            vis_filter,
            frustum,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spotlight_shadow_uniforms_alignment() {
        assert_eq!(std::mem::size_of::<SpotlightShadowUniforms>(), 64);
        assert_eq!(std::mem::align_of::<SpotlightShadowUniforms>(), 4);
    }

    #[test]
    fn compute_spotlight_view_proj_produces_finite_matrix() {
        let vp = compute_spotlight_view_proj(&SpotlightUniforms::default());
        assert!(vp.is_finite());
    }
}
