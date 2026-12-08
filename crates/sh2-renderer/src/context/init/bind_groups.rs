//! Initial bind group and skeletal per-frame pool allocation for [`RenderContext`].

use crate::{effects, fog, pipeline, shadow, skeletal};

use super::super::buffers::InitialBuffers;
use super::super::initial_textures::InitialTextures;
use super::super::RenderContext;

pub(super) struct InitialBindGroups {
    pub(super) geometry_bind_group: wgpu::BindGroup,
    pub(super) water_geometry_bind_group: wgpu::BindGroup,
    pub(super) mirror_geometry_bind_group: wgpu::BindGroup,
    pub(super) mirror_decal_geometry_bind_group: wgpu::BindGroup,
    pub(super) spotlight_shadow_bind_group: wgpu::BindGroup,
    pub(super) pcss_shadow_bind_group: wgpu::BindGroup,
    pub(super) shadow_atlas_dynamic_bind_group: wgpu::BindGroup,
    pub(super) clustered_compute_bind_group: wgpu::BindGroup,
    pub(super) shadow_darken_bind_group: wgpu::BindGroup,
    pub(super) lens_flare_bind_group: wgpu::BindGroup,
    pub(super) spray_mist_bind_group: wgpu::BindGroup,
    pub(super) dust_bind_group: wgpu::BindGroup,
    pub(super) billboard_fx_bind_groups: [wgpu::BindGroup; effects::FX_TEXTURE_SLOT_COUNT],
    pub(super) rain_bind_group: wgpu::BindGroup,
    pub(super) blood_bind_group: wgpu::BindGroup,
    pub(super) fog_particle_bind_group: wgpu::BindGroup,
    pub(super) screen_fog_bind_group: wgpu::BindGroup,
    pub(super) skeletal_light_buffers: Vec<wgpu::Buffer>,
    pub(super) skeletal_light_bind_groups: Vec<wgpu::BindGroup>,
    pub(super) skeletal_bone_buffers: Vec<wgpu::Buffer>,
    pub(super) skeletal_bone_bind_groups: Vec<wgpu::BindGroup>,
    pub(super) skeletal_transparent_index_buffer: wgpu::Buffer,
    pub(super) skeletal_reflection_transparent_index_buffer: wgpu::Buffer,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn create_initial_bind_groups(
    device: &wgpu::Device,
    depth_view: &wgpu::TextureView,
    buffers: &InitialBuffers,
    textures: &InitialTextures,
    geometry_pipeline: &pipeline::GeometryPipeline,
    skeletal_pipeline: &skeletal::SkeletalPipeline,
    spotlight_shadow_pipeline: &fog::SpotlightShadowPipeline,
    pcss_shadow_pipeline: &shadow::PcssShadowPipeline,
    shadow_atlas_pipeline: &shadow::ShadowAtlasPipeline,
    clustered_light_pipeline: &crate::light::ClusteredLightPipeline,
    stencil_shadow_pipeline: &shadow::StencilShadowPipeline,
    lens_flare_pipeline: &effects::LensFlarePipeline,
    spray_mist_pipeline: &effects::SprayMistPipeline,
    rain_pipeline: &effects::RainParticlePipeline,
    dust_pipeline: &effects::DustParticlePipeline,
    billboard_fx_pipeline: &effects::BillboardFxPipeline,
    blood_pipeline: &effects::BloodEffectPipeline,
    fog_particle_pipeline: &fog::FogParticlePipeline,
    screen_fog_pipeline: &fog::ScreenFogPipeline,
) -> InitialBindGroups {
    let create_geometry_bind_group = |label: &'static str, cam_buf: &wgpu::Buffer| {
        device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(label),
            layout: &geometry_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: cam_buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: buffers.spotlight_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: buffers.pcss_shadow_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&textures.pcss_shadow_depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&textures.specular_sphere_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&textures.specular_sphere_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: buffers.fog_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: buffers.cluster_uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: buffers.cluster_lights_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: buffers.cluster_grid_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: buffers.shadow_atlas_uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::TextureView(&textures.shadow_atlas_depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: buffers.cluster_light_indices_buffer.as_entire_binding(),
                },
            ],
        })
    };
    let geometry_bind_group =
        create_geometry_bind_group("Geometry Bind Group", &buffers.camera_buffer);
    let water_geometry_bind_group = create_geometry_bind_group(
        "Water Reflection Geometry Bind Group",
        &buffers.water_camera_buffer,
    );
    let mirror_geometry_bind_group = create_geometry_bind_group(
        "Planar Mirror Geometry Bind Group",
        &buffers.mirror_camera_buffer,
    );
    let mirror_decal_geometry_bind_group = create_geometry_bind_group(
        "Planar Mirror Decal Clip Geometry Bind Group",
        &buffers.mirror_decal_camera_buffer,
    );

    let spotlight_shadow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Spotlight Shadow Bind Group"),
        layout: &spotlight_shadow_pipeline.bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffers.spotlight_shadow_buffer.as_entire_binding(),
        }],
    });

    let pcss_shadow_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("PCSS Shadow Bind Group"),
        layout: &pcss_shadow_pipeline.bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffers.pcss_shadow_buffer.as_entire_binding(),
        }],
    });

    let shadow_atlas_dynamic_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Shadow Atlas Dynamic Pass Bind Group (SH2-11)"),
        layout: &shadow_atlas_pipeline.bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffers.shadow_atlas_pass_buffer,
                offset: 0,
                size: std::num::NonZeroU64::new(
                    std::mem::size_of::<shadow::PcssShadowUniforms>() as u64
                ),
            }),
        }],
    });

    let clustered_compute_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Clustered Forward+ Compute Bind Group (SH2-11)"),
        layout: &clustered_light_pipeline.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffers.cluster_uniform_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: buffers.cluster_lights_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: buffers.cluster_aabbs_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: buffers.cluster_grid_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: buffers.cluster_light_indices_buffer.as_entire_binding(),
            },
        ],
    });

    let shadow_darken_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Shadow Darken Bind Group"),
        layout: &stencil_shadow_pipeline.darken_bind_group_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: buffers.shadow_darken_buffer.as_entire_binding(),
        }],
    });

    let lens_flare_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Lens Flare Texture Bind Group"),
        layout: &lens_flare_pipeline.texture_bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&textures.lens_flare_view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&textures.fog_noise_sampler),
            },
        ],
    });

    let spray_mist_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Hyper Spray Mist Bind Group"),
        layout: &spray_mist_pipeline.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffers.camera_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&textures.spray_mist_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&textures.fog_noise_sampler),
            },
        ],
    });

    let rain_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Rain Particle Bind Group"),
        layout: &rain_pipeline.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffers.camera_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: buffers.rain_uniform_buffer.as_entire_binding(),
            },
        ],
    });

    let dust_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Airborne Dust Mote Bind Group"),
        layout: &dust_pipeline.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffers.camera_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&textures.dust_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&textures.fog_noise_sampler),
            },
        ],
    });

    let billboard_fx_bind_groups: [wgpu::BindGroup; effects::FX_TEXTURE_SLOT_COUNT] =
        std::array::from_fn(|i| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(&format!("Billboard FX Bind Group Slot {i}")),
                layout: &billboard_fx_pipeline.bind_group_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: buffers.camera_buffer.as_entire_binding(),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::TextureView(&textures.dust_view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&textures.fog_noise_sampler),
                    },
                ],
            })
        });

    let blood_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Effect2 Blood Bind Group"),
        layout: &blood_pipeline.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffers.camera_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&textures.blood_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&textures.fog_noise_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: buffers.fog_buffer.as_entire_binding(),
            },
        ],
    });

    let fog_particle_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Fog Particle Bind Group"),
        layout: &fog_particle_pipeline.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffers.camera_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&textures.fog_noise_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&textures.fog_noise_sampler),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::TextureView(depth_view),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: buffers.fog_buffer.as_entire_binding(),
            },
        ],
    });

    let screen_fog_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Screen Fog Bind Group"),
        layout: &screen_fog_pipeline.bind_group_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: buffers.fog_buffer.as_entire_binding(),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&textures.fog_noise_view),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::Sampler(&textures.fog_noise_sampler),
            },
        ],
    });

    let mut skeletal_light_buffers = Vec::with_capacity(RenderContext::MAX_SKELETAL_LIGHT_SLOTS);
    let mut skeletal_light_bind_groups =
        Vec::with_capacity(RenderContext::MAX_SKELETAL_LIGHT_SLOTS);
    for slot in 0..RenderContext::MAX_SKELETAL_LIGHT_SLOTS {
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(&format!("Skeletal CharacterLightPool Slot {slot} Buffer")),
            size: std::mem::size_of::<crate::light::SpotlightUniforms>() as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!(
                "Skeletal CharacterLightPool Slot {slot} Bind Group"
            )),
            layout: &geometry_pipeline.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: buffers.camera_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: buf.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: buffers.pcss_shadow_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(&textures.pcss_shadow_depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&textures.specular_sphere_view),
                },
                wgpu::BindGroupEntry {
                    binding: 5,
                    resource: wgpu::BindingResource::Sampler(&textures.specular_sphere_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 6,
                    resource: buffers.fog_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 7,
                    resource: buffers.cluster_uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 8,
                    resource: buffers.cluster_lights_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 9,
                    resource: buffers.cluster_grid_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 10,
                    resource: buffers.shadow_atlas_uniform_buffer.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 11,
                    resource: wgpu::BindingResource::TextureView(&textures.shadow_atlas_depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 12,
                    resource: buffers.cluster_light_indices_buffer.as_entire_binding(),
                },
            ],
        });
        skeletal_light_buffers.push(buf);
        skeletal_light_bind_groups.push(bg);
    }

    let mut skeletal_bone_buffers = Vec::with_capacity(RenderContext::MAX_SKELETAL_BONE_SLOTS);
    let mut skeletal_bone_bind_groups = Vec::with_capacity(RenderContext::MAX_SKELETAL_BONE_SLOTS);
    for slot in 0..RenderContext::MAX_SKELETAL_BONE_SLOTS {
        let buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some(&format!("Skeletal Bone Pool Slot {slot} Buffer")),
            size: std::mem::size_of::<crate::skeletal::SkeletonBoneUniforms>()
                as wgpu::BufferAddress,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some(&format!("Skeletal Bone Pool Slot {slot} Bind Group")),
            layout: &skeletal_pipeline.bone_bind_group_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: buf.as_entire_binding(),
            }],
        });
        skeletal_bone_buffers.push(buf);
        skeletal_bone_bind_groups.push(bg);
    }

    let transparent_idx_bytes =
        (RenderContext::MAX_SKELETAL_TRANSPARENT_INDICES * std::mem::size_of::<u32>()) as u64;
    let skeletal_transparent_index_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Skeletal Per-Frame Sorted Transparent Index Buffer"),
        size: transparent_idx_bytes,
        usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let skeletal_reflection_transparent_index_buffer =
        device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Skeletal Per-Frame Reflection Sorted Transparent Index Buffer"),
            size: transparent_idx_bytes,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

    InitialBindGroups {
        geometry_bind_group,
        water_geometry_bind_group,
        mirror_geometry_bind_group,
        mirror_decal_geometry_bind_group,
        spotlight_shadow_bind_group,
        pcss_shadow_bind_group,
        shadow_atlas_dynamic_bind_group,
        clustered_compute_bind_group,
        shadow_darken_bind_group,
        lens_flare_bind_group,
        spray_mist_bind_group,
        dust_bind_group,
        billboard_fx_bind_groups,
        rain_bind_group,
        blood_bind_group,
        fog_particle_bind_group,
        screen_fog_bind_group,
        skeletal_light_buffers,
        skeletal_light_bind_groups,
        skeletal_bone_buffers,
        skeletal_bone_bind_groups,
        skeletal_transparent_index_buffer,
        skeletal_reflection_transparent_index_buffer,
    }
}
