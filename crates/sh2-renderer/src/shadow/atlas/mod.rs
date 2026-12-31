//! Multi-Light `4096x4096` `Depth32Float` Shadow Atlas pipeline & WGSL PCSS/volumetric sampling
//! (`SH2-11`, extending `SH2-81`'s single-flashlight PCSS foundation).
//!
//! Renders up to [`MAX_SHADOW_ATLAS_SLOTS`] active shadow-casting lights into a single
//! `4096x4096` depth texture in one render pass using per-tile viewports, scissor rects,
//! frustum culling, and dynamic-offset uniform bindings.

pub mod allocator;
pub use allocator::{
    ShadowAtlasAllocator, ShadowAtlasRect, ShadowTileSize, MAX_SHADOW_ATLAS_SLOTS,
    SHADOW_ATLAS_MIN_TILE, SHADOW_ATLAS_SIZE,
};

use bytemuck::{Pod, Zeroable};

use crate::frustum::Frustum;
use crate::{MapDrawItem, SkeletalDrawItem};
use sh2_assets::formats::map::BatchGroup;

/// Per-slot dynamic uniform stride in bytes (`256`-byte aligned for WebGPU/`wgpu` `min_uniform_buffer_offset_alignment`, `native-upgrade` `SH2-11`).
pub const SHADOW_ATLAS_PASS_UNIFORM_STRIDE: u64 = 256;

/// GPU metadata for one allocated tile inside the `4096x4096` shadow atlas (`96` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ShadowAtlasSlotGpu {
    /// Light perspective view-projection matrix transforming PS2 world mm -> shadow clip space.
    pub light_view_proj: [[f32; 4]; 4],
    /// Normalized atlas tile rectangle `[u_min, v_min, u_scale, v_scale]`.
    pub uv_rect: [f32; 4],
    /// - `x`: Effective shadow opacity (`0.0..=1.0`, incorporating per-room SH2:EE opacity)
    /// - `y`: Light emitter radius in tile-local UV space (`0.024` default for PCSS penumbras)
    /// - `z`: Depth bias scale (`1.0` default)
    /// - `w`: Slot active flag (`1.0` = active, `0.0` = disabled)
    pub params: [f32; 4],
}

impl Default for ShadowAtlasSlotGpu {
    fn default() -> Self {
        Self {
            light_view_proj: glam::Mat4::IDENTITY.to_cols_array_2d(),
            uv_rect: [0.0, 0.0, 0.5, 0.5],
            params: [170.0 / 255.0, 0.024, 1.0, 0.0],
        }
    }
}

/// Unified GPU uniform block describing all active tiles in the `4096x4096` shadow atlas (`1552` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ShadowAtlasUniforms {
    /// Per-tile light matrices, UV rectangles, and PCSS parameters.
    pub slots: [ShadowAtlasSlotGpu; MAX_SHADOW_ATLAS_SLOTS],
    /// `[active_slot_count, atlas_size, enabled (0/1), reserved]`.
    pub meta: [u32; 4],
}

impl Default for ShadowAtlasUniforms {
    fn default() -> Self {
        Self {
            slots: [ShadowAtlasSlotGpu::default(); MAX_SHADOW_ATLAS_SLOTS],
            meta: [0, SHADOW_ATLAS_SIZE, 0, 0],
        }
    }
}

/// CPU-side draw descriptor for rendering one light's shadow tile during the atlas depth pass.
#[derive(Debug, Clone, Copy)]
pub struct ShadowAtlasPassItem {
    /// Allocated texel rectangle inside the `4096x4096` atlas.
    pub rect: ShadowAtlasRect,
    /// Light view-projection matrix (`world_mm -> shadow clip`).
    pub light_view_proj: glam::Mat4,
    /// Whether animated skeletal meshes should cast shadows into this tile.
    pub include_skeletal: bool,
    /// Optional skeletal mesh index to skip (e.g. `Some(0)` to prevent James's own chest/arm
    /// polygons from clipping the near plane of his chest-mounted flashlight).
    pub skip_skeletal_index: Option<usize>,
}

/// Computes a right-handed `[0, 1]` perspective view-projection matrix for any spotlight
/// (flashlight, `DrawEnvData` BG spotlight, or `.dds` cutscene spotlight) in PS2 mm coordinates.
#[must_use]
pub fn compute_spot_shadow_view_proj(
    pos_mm: glam::Vec3,
    dir: glam::Vec3,
    outer_cos: f32,
    near_mm: f32,
    far_mm: f32,
) -> glam::Mat4 {
    let norm_dir = dir.normalize_or(glam::Vec3::NEG_Z);
    let up = if norm_dir.y.abs() > 0.95 {
        glam::Vec3::X
    } else {
        glam::Vec3::Y
    };
    let view = glam::Mat4::look_to_rh(pos_mm, norm_dir, up);
    let clamped_cos = outer_cos.clamp(0.05, 0.99);
    let half_angle = clamped_cos.acos();
    let fov_y = (half_angle * 2.15).clamp(0.26, 2.25);
    let z_near = near_mm.max(40.0);
    let z_far = far_mm.max(z_near + 500.0);
    let proj = glam::Mat4::perspective_rh(fov_y, 1.0, z_near, z_far);
    proj * view
}

/// Reusable WGSL shadow atlas structs & PCSS / volumetric shadow sampling functions (`SH2-11`).
///
/// Expects `@group(0) @binding(10) var<uniform> shadow_atlas_u: ShadowAtlasUniforms;` and
/// `@group(0) @binding(11) var shadow_atlas_tex: texture_depth_2d;` to be bound in group 0
/// (or matching bindings in `FogComputePipeline`).
pub const WGSL_SHADOW_ATLAS_FUNCTIONS: &str = r#"
struct ShadowAtlasSlotGpu {
    light_view_proj: mat4x4<f32>,
    uv_rect: vec4<f32>,
    params: vec4<f32>,
};

struct ShadowAtlasUniforms {
    slots: array<ShadowAtlasSlotGpu, 16>,
    info: vec4<u32>,
};

fn atlas_load_depth_clamped(
    tile_uv: vec2<f32>,
    uv_rect: vec4<f32>,
    dims: vec2<i32>,
) -> f32 {
    let atlas_uv = uv_rect.xy + clamp(tile_uv, vec2<f32>(0.001), vec2<f32>(0.999)) * uv_rect.zw;
    let min_px = vec2<i32>(floor(uv_rect.xy * vec2<f32>(dims)));
    let max_px = clamp(
        vec2<i32>(floor((uv_rect.xy + uv_rect.zw) * vec2<f32>(dims))) - vec2<i32>(1, 1),
        min_px,
        dims - vec2<i32>(1, 1),
    );
    let coord = clamp(vec2<i32>(floor(atlas_uv * vec2<f32>(dims))), min_px, max_px);
    return textureLoad(shadow_atlas_tex, coord, 0);
}

// Evaluates contact-hardening PCSS visibility for shadow atlas tile `slot_idx` in `[1 - opacity, 1]`.
fn evaluate_atlas_pcss_visibility(
    slot_idx: u32,
    world_pos: vec3<f32>,
    surf_normal: vec3<f32>,
    light_dir: vec3<f32>,
) -> f32 {
    if (shadow_atlas_u.info.z == 0u || slot_idx >= shadow_atlas_u.info.x || slot_idx >= 16u) {
        return 1.0;
    }
    let slot = shadow_atlas_u.slots[slot_idx];
    if (slot.params.w < 0.5 || slot.params.x <= 0.001) {
        return 1.0;
    }

    let n_dot_l = clamp(dot(surf_normal, light_dir), 0.0, 1.0);
    let biased_pos = world_pos + surf_normal * (12.0 + 18.0 * (1.0 - n_dot_l));
    let clip = slot.light_view_proj * vec4<f32>(biased_pos, 1.0);
    if (clip.w <= 0.001) {
        return 1.0;
    }

    let ndc = clip.xyz / clip.w;
    let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
    if (uv.x < 0.0 || uv.x > 1.0 || uv.y < 0.0 || uv.y > 1.0 || ndc.z < 0.0 || ndc.z > 1.0) {
        return 1.0;
    }

    let dims_u = textureDimensions(shadow_atlas_tex);
    let dims = vec2<i32>(i32(dims_u.x), i32(dims_u.y));
    let receiver_depth = ndc.z;
    let depth_bias = (0.00035 + 0.0008 * (1.0 - n_dot_l)) * max(slot.params.z, 0.5);
    let light_size = max(slot.params.y, 0.004);
    let phi = pcss_hash12(world_pos.xz * 0.13 + world_pos.yy * 0.07 + vec2<f32>(f32(slot_idx) * 1.7)) * 6.2831853;

    // 1. Blocker search (8-tap Vogel disk for secondary tiles, 16-tap for hero slot 0)
    var blocker_sum = 0.0;
    var blocker_count = 0.0;
    let taps = select(8u, 16u, slot_idx == 0u);
    let search_radius = light_size * 0.65;
    for (var i = 0u; i < taps; i = i + 1u) {
        let offset = pcss_vogel_disk(i, taps, phi) * search_radius;
        let sample_d = atlas_load_depth_clamped(uv + offset, slot.uv_rect, dims);
        if (sample_d + depth_bias < receiver_depth) {
            blocker_sum = blocker_sum + sample_d;
            blocker_count = blocker_count + 1.0;
        }
    }
    if (blocker_count < 0.5) {
        return 1.0;
    }

    // 2. Contact-hardening penumbra radius estimation
    let avg_blocker = blocker_sum / blocker_count;
    let penumbra_ratio = clamp((receiver_depth - avg_blocker) / max(avg_blocker, 0.001), 0.02, 1.0);
    let filter_radius = clamp(penumbra_ratio * light_size, 0.0008, 0.032);

    // 3. Variable-radius rotated PCF
    var lit_sum = 0.0;
    for (var i = 0u; i < taps; i = i + 1u) {
        let offset = pcss_vogel_disk(i, taps, phi + 1.13) * filter_radius;
        let sample_d = atlas_load_depth_clamped(uv + offset, slot.uv_rect, dims);
        lit_sum = lit_sum + select(0.0, 1.0, receiver_depth - depth_bias <= sample_d);
    }

    let raw_vis = lit_sum / f32(taps);
    let edge_dist = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
    let border_fade = smoothstep(0.0, 0.04, edge_dist);
    let opacity = clamp(slot.params.x, 0.0, 1.0) * border_fade;
    return mix(1.0 - opacity, 1.0, raw_vis);
}
"#;

/// Single-pass dynamic-offset multi-tile depth renderer for the `4096x4096` shadow atlas (`SH2-11`).
pub struct ShadowAtlasPipeline {
    /// Static `GpuMap` depth-only pipeline with dynamic-offset group 0 uniform.
    pub static_pipeline: wgpu::RenderPipeline,
    /// Skinned `GpuSkeletalMesh` (4-bone LBS) depth-only pipeline.
    pub skeletal_pipeline: wgpu::RenderPipeline,
    /// Dynamic-offset uniform bind group layout (`binding 0`: `light_view_proj`).
    pub bind_group_layout: wgpu::BindGroupLayout,
}

impl ShadowAtlasPipeline {
    /// Creates both static and skeletal depth-only shadow atlas pipelines.
    #[must_use]
    pub fn new(
        device: &wgpu::Device,
        depth_format: wgpu::TextureFormat,
        bone_bind_group_layout: &wgpu::BindGroupLayout,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let static_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shadow Atlas Static Depth Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::shadow::PcssShadowPipeline::WGSL_STATIC_SHADOW_SHADER.into(),
            ),
        });
        let skeletal_shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Shadow Atlas Skeletal Depth Shader"),
            source: wgpu::ShaderSource::Wgsl(
                crate::shadow::PcssShadowPipeline::WGSL_SKELETAL_SHADOW_SHADER.into(),
            ),
        });

        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Shadow Atlas Dynamic Depth Bind Group Layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: true,
                    min_binding_size: std::num::NonZeroU64::new(std::mem::size_of::<
                        crate::shadow::PcssShadowUniforms,
                    >() as u64),
                },
                count: None,
            }],
        });

        let static_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Shadow Atlas Static Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let skeletal_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Shadow Atlas Skeletal Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout), Some(bone_bind_group_layout)],
            immediate_size: 0,
        });

        let depth_stencil = Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Less),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 1.75,
                clamp: 0.0,
            },
        });

        let static_vb = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<sh2_assets::formats::map::MapVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[wgpu::VertexAttribute {
                offset: 0,
                shader_location: 0,
                format: wgpu::VertexFormat::Float32x3,
            }],
        }];

        let static_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Shadow Atlas Static Depth Pipeline"),
            layout: Some(&static_layout),
            vertex: wgpu::VertexState {
                module: &static_shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(static_vb[0].clone())],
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
            depth_stencil: depth_stencil.clone(),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        });

        // Match `SkeletalVertex` exact field offsets via `offset_of!` (`pos=0, bone_indices=40, weights=56`, 72-byte stride).
        let skeletal_vb = [wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<crate::skeletal::SkeletalVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: std::mem::offset_of!(crate::skeletal::SkeletalVertex, position) as u64,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::offset_of!(crate::skeletal::SkeletalVertex, bone_indices)
                        as u64,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Uint32x4,
                },
                wgpu::VertexAttribute {
                    offset: std::mem::offset_of!(crate::skeletal::SkeletalVertex, weights) as u64,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }];

        let skeletal_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Shadow Atlas Skeletal Depth Pipeline"),
            layout: Some(&skeletal_layout),
            vertex: wgpu::VertexState {
                module: &skeletal_shader,
                entry_point: Some("vs_main"),
                buffers: &[Some(skeletal_vb[0].clone())],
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
            depth_stencil,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache,
        });

        Self {
            static_pipeline,
            skeletal_pipeline,
            bind_group_layout,
        }
    }

    /// Encodes all active shadow-casting light tiles into the `4096x4096` shadow atlas in one
    /// depth-only render pass using per-tile viewports, scissor rects, and frustum culling.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_atlas_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        atlas_depth_view: &wgpu::TextureView,
        dynamic_bind_group: &wgpu::BindGroup,
        tiles: &[ShadowAtlasPassItem],
        maps: &[MapDrawItem<'_>],
        skeletal_meshes: &[SkeletalDrawItem],
        skeletal_bone_bind_groups: &[wgpu::BindGroup],
        vis_filter: Option<&sh2_core::events::stageparts::MapPartVisibilityFilter>,
    ) {
        if tiles.is_empty() {
            return;
        }
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Multi-Light Shadow Atlas Depth Pass (SH2-11)"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: atlas_depth_view,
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

        for (slot_idx, tile) in tiles.iter().take(MAX_SHADOW_ATLAS_SLOTS).enumerate() {
            let r = tile.rect;
            rpass.set_viewport(
                r.x as f32,
                r.y as f32,
                r.size as f32,
                r.size as f32,
                0.0,
                1.0,
            );
            rpass.set_scissor_rect(r.x, r.y, r.size, r.size);
            let dyn_offset = (slot_idx as u32) * (SHADOW_ATLAS_PASS_UNIFORM_STRIDE as u32);
            let frustum = Frustum::from_view_proj(tile.light_view_proj);

            let mut static_bound = false;
            for item in maps {
                let map = item.gpu_map;
                let opaque = map.batches_for_group(BatchGroup::Opaque);
                if opaque.is_empty() {
                    continue;
                }
                if let Some(ref f) = frustum {
                    if !map.intersects_frustum(f) {
                        continue;
                    }
                }
                let (Some(vbuf), Some(ibuf)) = (&map.vertex_buffer, &map.index_buffer) else {
                    continue;
                };
                if !static_bound {
                    rpass.set_pipeline(&self.static_pipeline);
                    rpass.set_bind_group(0, dynamic_bind_group, &[dyn_offset]);
                    static_bound = true;
                }
                rpass.set_vertex_buffer(0, vbuf.slice(..));
                rpass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
                for batch in opaque {
                    if !map.is_batch_visible_with(batch, vis_filter) {
                        continue;
                    }
                    if let Some(ref f) = frustum {
                        if !f.intersects_aabb(batch.bounds_min, batch.bounds_max) {
                            continue;
                        }
                    }
                    if let Some(index_range) = batch.index_range() {
                        rpass.draw_indexed(index_range, batch.base_vertex, 0..1);
                    }
                }
            }

            if tile.include_skeletal && !skeletal_meshes.is_empty() {
                rpass.set_pipeline(&self.skeletal_pipeline);
                rpass.set_bind_group(0, dynamic_bind_group, &[dyn_offset]);
                for (i, (mesh, _, _)) in skeletal_meshes.iter().enumerate() {
                    if tile.skip_skeletal_index == Some(i) {
                        continue;
                    }
                    let bone_bg = skeletal_bone_bind_groups
                        .get(i)
                        .unwrap_or(&mesh.bone_bind_group);
                    rpass.set_bind_group(1, bone_bg, &[]);
                    rpass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                    rpass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                    for prim in &mesh.primitives {
                        if prim.is_transparent || !prim.is_active || prim.index_count == 0 {
                            continue;
                        }
                        let start = prim.first_index;
                        let end = start + prim.index_count;
                        rpass.draw_indexed(start..end, 0, 0..1);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_atlas_gpu_structs_are_16_byte_aligned() {
        assert_eq!(std::mem::size_of::<ShadowAtlasSlotGpu>(), 96);
        assert_eq!(std::mem::size_of::<ShadowAtlasUniforms>(), 1552);
        assert_eq!(std::mem::size_of::<ShadowAtlasUniforms>() % 16, 0);
    }

    #[test]
    fn spot_shadow_view_proj_is_finite() {
        let vp = compute_spot_shadow_view_proj(
            glam::Vec3::new(-20000.0, -720.0, 20000.0),
            glam::Vec3::new(0.0, 0.2, -1.0),
            0.642,
            100.0,
            5000.0,
        );
        assert!(vp.is_finite());
    }
}
