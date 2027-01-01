//! Multi-pass skeletal render pipeline supporting per-primitive backface culling,
//! planar mirror winding inversion, and 1:1 PS2/PC back-to-front sorted hair transparency
//! (`SH2-37`, `SH2-206`).

use std::num::NonZeroU64;

use super::material::SkeletalMaterialUniforms;
use super::mesh::SkeletalVertex;
use super::shader::WGSL_SKINNING_SHADER;

/// Render pass stage for skeletal character submeshes (`SH2-37`, `SH2-206`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkeletalPassStage {
    /// Opaque submeshes (`is_transparent == false`): depth-write enabled, `BlendState::REPLACE`,
    /// hardware `alpha > 0` alpha-test (`SLUS_202.28` `InitEnv1` `0x002a9780` `TEST_1 = 0x5000d` /
    /// `sh2pc.exe` `FUN_004ffde0` `0x004ffde0`, bypassed via `_reserved[3] = 0.0` for the 4 exempt
    /// `chara_id` models `0x0403 | 0x0426 | 0x0712 | 0x0722`).
    Opaque,
    /// Primary 4096-bucket back-to-front sorted transparent hair/eyelash pass
    /// (`is_transparent == true`, `depth_write_enabled: true`): single-pass `alpha > 0` in Vanilla
    /// PS2 (`SH2-348`), or `alpha >= 0.5` core pass in Enhanced/4K (`SH2-206`, `SH2-223`).
    TransparentSorted,
    /// Enhanced/4K fringe pass (`is_transparent == true`, `0.5/255 <= alpha < 0.5`,
    /// `depth_write_enabled: false`, `SH2-223`): skipped in Vanilla PS2 mode (`SH2-348`).
    TransparentSortedFringe,
    /// Post-depth-fog primary 4096-bucket back-to-front sorted transparent hair/eyelash pass
    /// (`is_transparent == true`, `depth_write_enabled: true`, in-shader depth fog; single-pass
    /// `alpha > 0` in Vanilla PS2, `alpha >= 0.5` core in Enhanced/4K).
    TransparentSortedFogged,
    /// Post-depth-fog Enhanced/4K fringe pass (`is_transparent == true`,
    /// `0.5/255 <= alpha < 0.5`, `depth_write_enabled: false`, in-shader depth fog; skipped in
    /// Vanilla PS2 mode, `SH2-348`).
    TransparentSortedFoggedFringe,
}

/// Rendering pipeline collection for skeletal character meshes with GPU Linear Blend Skinning (LBS).
pub struct SkeletalPipeline {
    /// Bind group layout `@group(1)` for the 128-bone `SkeletonBoneUniforms` buffer.
    pub bone_bind_group_layout: wgpu::BindGroupLayout,
    /// Bind group layout `@group(3)` for dynamic-offset per-primitive [`SkeletalMaterialUniforms`].
    pub material_bind_group_layout: wgpu::BindGroupLayout,
    /// `[DoubleSided, CullBack, CullFront]` pipelines for [`SkeletalPassStage::Opaque`].
    opaque_pipelines: [wgpu::RenderPipeline; 3],
    /// Opt-in 4x MSAA `[DoubleSided, CullBack, CullFront]` pipelines for [`SkeletalPassStage::Opaque`]
    /// (`alpha_to_coverage_enabled: false`, `SH2-433`).
    opaque_msaa4x_pipelines: Option<[wgpu::RenderPipeline; 3]>,
    /// Opt-in 8x MSAA `[DoubleSided, CullBack, CullFront]` pipelines for [`SkeletalPassStage::Opaque`]
    /// (`alpha_to_coverage_enabled: false`, `SH2-433`).
    opaque_msaa8x_pipelines: Option<[wgpu::RenderPipeline; 3]>,
    /// `[DoubleSided, CullBack, CullFront]` pipelines for [`SkeletalPassStage::TransparentSorted`].
    transparent_sorted_pipelines: [wgpu::RenderPipeline; 3],
    /// `[DoubleSided, CullBack, CullFront]` pipelines for [`SkeletalPassStage::TransparentSortedFringe`].
    transparent_sorted_fringe_pipelines: [wgpu::RenderPipeline; 3],
    /// `[DoubleSided, CullBack, CullFront]` pipelines for [`SkeletalPassStage::TransparentSortedFogged`].
    transparent_sorted_fogged_pipelines: [wgpu::RenderPipeline; 3],
    /// `[DoubleSided, CullBack, CullFront]` pipelines for [`SkeletalPassStage::TransparentSortedFoggedFringe`].
    transparent_sorted_fogged_fringe_pipelines: [wgpu::RenderPipeline; 3],
    /// Stenciled planar mirror `[DoubleSided, CullBack]` pipelines (`FrontFace::Cw`, `Depth24PlusStencil8`, `stencil == 1`).
    mirror_opaque_pipelines: [wgpu::RenderPipeline; 2],
    mirror_transparent_sorted_pipelines: [wgpu::RenderPipeline; 2],
    mirror_transparent_sorted_fringe_pipelines: [wgpu::RenderPipeline; 2],
}

impl SkeletalPipeline {
    /// Raw WGSL skinning and PS2/PC material shader source.
    pub const WGSL_SKINNING_SHADER: &'static str = WGSL_SKINNING_SHADER;

    /// Compiles all cull-mode and transparency-stage skeletal pipelines sharing a single WGSL module.
    pub fn new(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        common_bind_group_layout: &wgpu::BindGroupLayout,
        texture_bind_group_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        Self::new_with_msaa(
            device,
            hdr_format,
            depth_format,
            common_bind_group_layout,
            texture_bind_group_layout,
            false,
            false,
            None,
        )
    }

    /// Compiles all cull-mode and transparency-stage skeletal pipelines, optionally including 4x/8x
    /// MSAA opaque variants when supported (`SH2-433`).
    #[allow(clippy::too_many_arguments)]
    pub fn new_with_msaa(
        device: &wgpu::Device,
        hdr_format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        common_bind_group_layout: &wgpu::BindGroupLayout,
        texture_bind_group_layout: &wgpu::BindGroupLayout,
        msaa4x_supported: bool,
        msaa8x_supported: bool,
        cache: Option<&wgpu::PipelineCache>,
    ) -> Self {
        let bone_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Skeletal Bone Uniform Bind Group Layout"),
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

        let material_bind_group_layout =
            device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                label: Some("Skeletal Material Dynamic Uniform Bind Group Layout"),
                entries: &[wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: true,
                        min_binding_size: NonZeroU64::new(std::mem::size_of::<
                            SkeletalMaterialUniforms,
                        >() as u64),
                    },
                    count: None,
                }],
            });

        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Skeletal Render Pipeline Layout"),
            bind_group_layouts: &[
                Some(common_bind_group_layout),
                Some(&bone_bind_group_layout),
                Some(texture_bind_group_layout),
                Some(&material_bind_group_layout),
            ],
            immediate_size: 0,
        });

        let shader_src = format!(
            "{}\n{}\n{}\n{}",
            crate::shadow::WGSL_PCSS_FUNCTIONS,
            crate::shadow::WGSL_SHADOW_ATLAS_FUNCTIONS,
            crate::light::WGSL_CLUSTERED_LIGHT_FUNCTIONS,
            Self::WGSL_SKINNING_SHADER
        );
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Skeletal WGSL Shader"),
            source: wgpu::ShaderSource::Wgsl(shader_src.into()),
        });

        let build_cull_triplet = |label_prefix: &str,
                                  fs_entry: &str,
                                  blend: wgpu::BlendState,
                                  depth_write_enabled: bool,
                                  sample_count: u32|
         -> [wgpu::RenderPipeline; 3] {
            let cull_modes = [
                ("DoubleSided", None),
                ("CullBack", Some(wgpu::Face::Back)),
                ("CullFront", Some(wgpu::Face::Front)),
            ];
            cull_modes.map(|(cull_name, cull_mode)| {
                let label = format!("Skeletal {label_prefix} Pipeline ({cull_name})");
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(&label),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs_main"),
                        buffers: &[Some(SkeletalVertex::desc())],
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fs_entry),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: hdr_format,
                            blend: Some(blend),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        strip_index_format: None,
                        front_face: wgpu::FrontFace::Ccw,
                        cull_mode,
                        polygon_mode: wgpu::PolygonMode::Fill,
                        unclipped_depth: false,
                        conservative: false,
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: depth_format,
                        depth_write_enabled: Some(depth_write_enabled),
                        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                        stencil: wgpu::StencilState::default(),
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState {
                        count: sample_count,
                        mask: !0,
                        alpha_to_coverage_enabled: false,
                    },
                    multiview_mask: None,
                    cache,
                })
            })
        };

        let opaque_pipelines =
            build_cull_triplet("Opaque", "fs_opaque", wgpu::BlendState::REPLACE, true, 1);
        let opaque_msaa4x_pipelines = msaa4x_supported.then(|| {
            build_cull_triplet(
                "Opaque 4x MSAA",
                "fs_opaque",
                wgpu::BlendState::REPLACE,
                true,
                4,
            )
        });
        let opaque_msaa8x_pipelines = msaa8x_supported.then(|| {
            build_cull_triplet(
                "Opaque 8x MSAA",
                "fs_opaque",
                wgpu::BlendState::REPLACE,
                true,
                8,
            )
        });
        let transparent_sorted_pipelines = build_cull_triplet(
            "Transparent Sorted",
            "fs_transparent_sorted",
            wgpu::BlendState::ALPHA_BLENDING,
            true,
            1,
        );
        let transparent_sorted_fringe_pipelines = build_cull_triplet(
            "Transparent Sorted Fringe",
            "fs_transparent_sorted_fringe",
            wgpu::BlendState::ALPHA_BLENDING,
            false,
            1,
        );
        let transparent_sorted_fogged_pipelines = build_cull_triplet(
            "Transparent Sorted Fogged",
            "fs_transparent_sorted_fogged",
            wgpu::BlendState::ALPHA_BLENDING,
            true,
            1,
        );
        let transparent_sorted_fogged_fringe_pipelines = build_cull_triplet(
            "Transparent Sorted Fogged Fringe",
            "fs_transparent_sorted_fogged_fringe",
            wgpu::BlendState::ALPHA_BLENDING,
            false,
            1,
        );

        let stencil_equal_keep = wgpu::StencilFaceState {
            compare: wgpu::CompareFunction::Equal,
            fail_op: wgpu::StencilOperation::Keep,
            depth_fail_op: wgpu::StencilOperation::Keep,
            pass_op: wgpu::StencilOperation::Keep,
        };
        let build_mirror_pair = |label_prefix: &str,
                                 fs_entry: &str,
                                 blend: wgpu::BlendState,
                                 depth_write_enabled: bool|
         -> [wgpu::RenderPipeline; 2] {
            let cull_modes = [("DoubleSided", None), ("CullBack", Some(wgpu::Face::Back))];
            cull_modes.map(|(cull_name, cull_mode)| {
                let label = format!("Skeletal Mirror {label_prefix} Pipeline ({cull_name})");
                device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(&label),
                    layout: Some(&pipeline_layout),
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vs_main"),
                        buffers: &[Some(SkeletalVertex::desc())],
                        compilation_options: Default::default(),
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fs_entry),
                        targets: &[Some(wgpu::ColorTargetState {
                            format: hdr_format,
                            blend: Some(blend),
                            write_mask: wgpu::ColorWrites::ALL,
                        })],
                        compilation_options: Default::default(),
                    }),
                    primitive: wgpu::PrimitiveState {
                        topology: wgpu::PrimitiveTopology::TriangleList,
                        strip_index_format: None,
                        front_face: wgpu::FrontFace::Cw,
                        cull_mode,
                        polygon_mode: wgpu::PolygonMode::Fill,
                        unclipped_depth: false,
                        conservative: false,
                    },
                    depth_stencil: Some(wgpu::DepthStencilState {
                        format: crate::shadow::StencilShadowPipeline::STENCIL_FORMAT,
                        depth_write_enabled: Some(depth_write_enabled),
                        depth_compare: Some(wgpu::CompareFunction::GreaterEqual),
                        stencil: wgpu::StencilState {
                            front: stencil_equal_keep,
                            back: stencil_equal_keep,
                            read_mask: 0xff,
                            write_mask: 0x00,
                        },
                        bias: wgpu::DepthBiasState::default(),
                    }),
                    multisample: wgpu::MultisampleState::default(),
                    multiview_mask: None,
                    cache,
                })
            })
        };

        let mirror_opaque_pipelines =
            build_mirror_pair("Opaque", "fs_opaque", wgpu::BlendState::REPLACE, true);
        let mirror_transparent_sorted_pipelines = build_mirror_pair(
            "Transparent Sorted",
            "fs_transparent_sorted",
            wgpu::BlendState::ALPHA_BLENDING,
            true,
        );
        let mirror_transparent_sorted_fringe_pipelines = build_mirror_pair(
            "Transparent Sorted Fringe",
            "fs_transparent_sorted_fringe",
            wgpu::BlendState::ALPHA_BLENDING,
            false,
        );

        Self {
            bone_bind_group_layout,
            material_bind_group_layout,
            opaque_pipelines,
            opaque_msaa4x_pipelines,
            opaque_msaa8x_pipelines,
            transparent_sorted_pipelines,
            transparent_sorted_fringe_pipelines,
            transparent_sorted_fogged_pipelines,
            transparent_sorted_fogged_fringe_pipelines,
            mirror_opaque_pipelines,
            mirror_transparent_sorted_pipelines,
            mirror_transparent_sorted_fringe_pipelines,
        }
    }

    /// Selects the stenciled planar mirror pipeline (`FrontFace::Cw`, `Depth24PlusStencil8`, `stencil == 1`).
    #[inline]
    pub fn select_mirror_pipeline(
        &self,
        stage: SkeletalPassStage,
        backface_culling: bool,
    ) -> &wgpu::RenderPipeline {
        let slot = usize::from(backface_culling);
        match stage {
            SkeletalPassStage::Opaque => &self.mirror_opaque_pipelines[slot],
            SkeletalPassStage::TransparentSorted | SkeletalPassStage::TransparentSortedFogged => {
                &self.mirror_transparent_sorted_pipelines[slot]
            }
            SkeletalPassStage::TransparentSortedFringe
            | SkeletalPassStage::TransparentSortedFoggedFringe => {
                &self.mirror_transparent_sorted_fringe_pipelines[slot]
            }
        }
    }

    /// Selects the render pipeline matching `stage`, `backface_culling` (`ModelPrimitive::backface_culling != 0`),
    /// and `is_mirror_duplicate` (where negative-determinant planar reflection across `X = -20000.0` flips
    /// front-facing CCW triangles to CW, requiring `Face::Front` culling instead of `Face::Back`).
    #[inline]
    pub fn select_pipeline(
        &self,
        stage: SkeletalPassStage,
        backface_culling: bool,
        is_mirror_duplicate: bool,
    ) -> &wgpu::RenderPipeline {
        let cull_slot = match (backface_culling, is_mirror_duplicate) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 2,
        };
        match stage {
            SkeletalPassStage::Opaque => &self.opaque_pipelines[cull_slot],
            SkeletalPassStage::TransparentSorted => &self.transparent_sorted_pipelines[cull_slot],
            SkeletalPassStage::TransparentSortedFringe => {
                &self.transparent_sorted_fringe_pipelines[cull_slot]
            }
            SkeletalPassStage::TransparentSortedFogged => {
                &self.transparent_sorted_fogged_pipelines[cull_slot]
            }
            SkeletalPassStage::TransparentSortedFoggedFringe => {
                &self.transparent_sorted_fogged_fringe_pipelines[cull_slot]
            }
        }
    }

    /// Selects the 4x or 8x MSAA opaque skeletal pipeline (`SH2-433`), or `None` if unsupported.
    #[inline]
    pub fn select_opaque_msaa_pipeline(
        &self,
        sample_count: u32,
        backface_culling: bool,
        is_mirror_duplicate: bool,
    ) -> Option<&wgpu::RenderPipeline> {
        let cull_slot = match (backface_culling, is_mirror_duplicate) {
            (false, _) => 0,
            (true, false) => 1,
            (true, true) => 2,
        };
        let pipes = match sample_count {
            4 => self.opaque_msaa4x_pipelines.as_ref(),
            8 => self.opaque_msaa8x_pipelines.as_ref(),
            _ => None,
        };
        pipes.map(|p| &p[cull_slot])
    }
}
