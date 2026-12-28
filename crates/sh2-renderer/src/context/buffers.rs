//! Initial GPU uniform and vertex/instance buffers allocated by [`RenderContext::from_device`].

use wgpu::util::DeviceExt;

use crate::{effects, fog, light, pipeline, post, shadow};

use super::RenderContext;

pub(super) struct InitialBuffers {
    pub camera_buffer: wgpu::Buffer,
    pub water_camera_buffer: wgpu::Buffer,
    pub mirror_camera_buffer: wgpu::Buffer,
    pub mirror_decal_camera_buffer: wgpu::Buffer,
    pub shifted_map_camera_buffer: wgpu::Buffer,
    pub shifted_map_spotlight_buffer: wgpu::Buffer,
    pub shifted_map_pcss_shadow_buffer: wgpu::Buffer,
    pub spotlight_buffer: wgpu::Buffer,
    pub spotlight_shadow_buffer: wgpu::Buffer,
    pub pcss_shadow_buffer: wgpu::Buffer,
    pub shadow_atlas_uniform_buffer: wgpu::Buffer,
    pub shadow_atlas_pass_buffer: wgpu::Buffer,
    pub cluster_uniform_buffer: wgpu::Buffer,
    pub cluster_lights_buffer: wgpu::Buffer,
    pub cluster_aabbs_buffer: wgpu::Buffer,
    pub cluster_grid_buffer: wgpu::Buffer,
    pub cluster_light_indices_buffer: wgpu::Buffer,
    pub shadow_darken_buffer: wgpu::Buffer,
    pub shadow_volume_buffer: wgpu::Buffer,
    pub drop_shadow_buffer: wgpu::Buffer,
    pub lens_flare_buffer: wgpu::Buffer,
    pub lighthouse_beacon_buffer: wgpu::Buffer,
    pub spray_mist_buffer: wgpu::Buffer,
    pub dust_buffer: wgpu::Buffer,
    pub billboard_fx_additive_buffer: wgpu::Buffer,
    pub billboard_fx_alpha_buffer: wgpu::Buffer,
    pub rain_uniform_buffer: wgpu::Buffer,
    pub rain_instance_buffer: wgpu::Buffer,
    pub blood_buffer: wgpu::Buffer,
    pub fog_buffer: wgpu::Buffer,
    pub fog_particle_buffer: wgpu::Buffer,
    pub post_buffer: wgpu::Buffer,
    pub debug_line_buffer: wgpu::Buffer,
    pub initial_shadow_vp: [[f32; 4]; 4],
    pub initial_pcss_vp: [[f32; 4]; 4],
    pub initial_pcss_params: [f32; 4],
}

pub(super) fn create_initial_buffers(device: &wgpu::Device) -> InitialBuffers {
    let camera_uniforms = pipeline::CameraUniforms::default();
    let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Camera Uniform Buffer"),
        contents: bytemuck::bytes_of(&camera_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let water_camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Water Reflection Camera Uniform Buffer"),
        contents: bytemuck::bytes_of(&camera_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let mirror_camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Planar Mirror Camera Uniform Buffer"),
        contents: bytemuck::bytes_of(&camera_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let mirror_decal_camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Planar Mirror Decal Clip Camera Uniform Buffer"),
        contents: bytemuck::bytes_of(&camera_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let shifted_map_camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Shifted Companion Map Camera Uniform Buffer"),
        contents: bytemuck::bytes_of(&camera_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let spotlight_uniforms = light::SpotlightUniforms::default();
    let shifted_map_spotlight_buffer =
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Shifted Companion Map Spotlight Uniform Buffer"),
            contents: bytemuck::bytes_of(&spotlight_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
    let spotlight_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Spotlight Uniform Buffer"),
        contents: bytemuck::bytes_of(&spotlight_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let initial_shadow_vp =
        fog::compute_spotlight_view_proj(&spotlight_uniforms).to_cols_array_2d();
    let spotlight_shadow_uniforms = fog::SpotlightShadowUniforms {
        light_view_proj: initial_shadow_vp,
    };
    let spotlight_shadow_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Spotlight Shadow Uniform Buffer"),
        contents: bytemuck::bytes_of(&spotlight_shadow_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let initial_pcss_vp =
        shadow::compute_pcss_spotlight_view_proj(&spotlight_uniforms).to_cols_array_2d();
    let initial_pcss_uniforms = shadow::PcssShadowUniforms {
        light_view_proj: initial_pcss_vp,
        ..shadow::PcssShadowUniforms::default()
    };
    let pcss_shadow_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("PCSS Shadow Uniform Buffer"),
        contents: bytemuck::bytes_of(&initial_pcss_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let shifted_map_pcss_shadow_buffer =
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Shifted Companion Map PCSS Shadow Uniform Buffer"),
            contents: bytemuck::bytes_of(&initial_pcss_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

    let shadow_atlas_uniforms = shadow::ShadowAtlasUniforms::default();
    let shadow_atlas_uniform_buffer =
        device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Shadow Atlas Uniform Buffer (SH2-11)"),
            contents: bytemuck::bytes_of(&shadow_atlas_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
    let shadow_atlas_pass_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Shadow Atlas Dynamic Pass Uniform Buffer (SH2-11)"),
        size: (shadow::MAX_SHADOW_ATLAS_SLOTS as u64) * shadow::SHADOW_ATLAS_PASS_UNIFORM_STRIDE,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let cluster_uniforms = light::ClusterGridUniforms::default();
    let cluster_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Clustered Forward+ Grid Uniform Buffer (SH2-11)"),
        contents: bytemuck::bytes_of(&cluster_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });
    let cluster_lights_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Clustered Forward+ Light Storage Buffer (SH2-11)"),
        size: (light::MAX_CLUSTER_LIGHTS * std::mem::size_of::<light::GpuClusterLight>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let cluster_aabbs_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Clustered Forward+ AABB Storage Buffer (SH2-11)"),
        size: ((light::CLUSTER_TOTAL_COUNT as usize) * std::mem::size_of::<light::ClusterAabbGpu>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let cluster_grid_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Clustered Forward+ Grid Cell Storage Buffer (SH2-11)"),
        size: ((light::CLUSTER_TOTAL_COUNT as usize)
            * std::mem::size_of::<light::ClusterGridCellGpu>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });
    let cluster_light_indices_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Clustered Forward+ Light Index Storage Buffer (SH2-11)"),
        size: (light::CLUSTER_INDEX_BUFFER_LEN * std::mem::size_of::<u32>()) as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::STORAGE,
        mapped_at_creation: false,
    });

    let shadow_darken_uniforms = shadow::ShadowDarkenUniforms::default();
    let shadow_darken_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Shadow Darken Uniform Buffer"),
        contents: bytemuck::bytes_of(&shadow_darken_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let shadow_volume_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("PS2 Stencil Shadow Volume Vertex Buffer"),
        size: (shadow::MAX_SHADOW_VOLUME_VERTICES
            * std::mem::size_of::<shadow::ShadowVolumeVertex>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let drop_shadow_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("PS2 Floor Drop Shadow Vertex Buffer"),
        size: (shadow::MAX_SHADOW_VOLUME_VERTICES
            * std::mem::size_of::<shadow::ShadowVolumeVertex>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let lens_flare_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Lens Flare Quad Instance Buffer"),
        size: (effects::MAX_GPU_LENS_FLARE_QUADS * std::mem::size_of::<effects::GpuLensFlareQuad>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let lighthouse_beacon_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Toluca Lake Lighthouse Beacon Quad Buffer (SH2-428)"),
        size: std::mem::size_of::<effects::GpuLensFlareQuad>() as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let spray_mist_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Hyper Spray Mist Instance Buffer"),
        size: (effects::MAX_GPU_SPRAY_PARTICLES * std::mem::size_of::<effects::GpuSprayParticle>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let dust_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Airborne Dust Mote Instance Buffer"),
        size: (effects::MAX_GPU_DUST_PARTICLES * std::mem::size_of::<effects::GpuDustParticle>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let billboard_fx_additive_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Billboard FX Additive Instance Buffer"),
        size: (effects::MAX_GPU_FX_QUADS * std::mem::size_of::<effects::GpuFxQuad>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let billboard_fx_alpha_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Billboard FX Alpha Instance Buffer"),
        size: (effects::MAX_GPU_FX_QUADS * std::mem::size_of::<effects::GpuFxQuad>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let rain_uniforms = effects::RainUniforms::default();
    let rain_uniform_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Rain Particle Uniform Buffer"),
        contents: bytemuck::bytes_of(&rain_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let rain_instance_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Rain Particle Instance Buffer"),
        size: (effects::MAX_GPU_RAIN_SEGMENTS * std::mem::size_of::<effects::GpuRainSegment>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let blood_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Effect2 Blood Quad Instance Buffer"),
        size: (effects::MAX_GPU_BLOOD_QUADS * std::mem::size_of::<effects::GpuBloodQuad>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let fog_uniforms = fog::FogUniforms {
        shadow_view_proj: initial_shadow_vp,
        ..fog::FogUniforms::default()
    };
    let fog_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Fog Uniform Buffer"),
        contents: bytemuck::bytes_of(&fog_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let fog_particle_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Fog Particle Instance Buffer"),
        size: (fog::MAX_GPU_FOG_PARTICLES * std::mem::size_of::<fog::GpuFogParticle>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    let post_uniforms = post::PostUniformsGpu::from_uniforms(&post::PostUniforms::default());
    let post_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Post Uniform Buffer"),
        contents: bytemuck::bytes_of(&post_uniforms),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
    });

    let debug_line_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("Persistent Debug Line Vertex Buffer"),
        size: (RenderContext::MAX_DEBUG_LINE_VERTICES
            * std::mem::size_of::<sh2_debug::DebugLineVertex>())
            as wgpu::BufferAddress,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });

    InitialBuffers {
        camera_buffer,
        water_camera_buffer,
        mirror_camera_buffer,
        mirror_decal_camera_buffer,
        shifted_map_camera_buffer,
        shifted_map_spotlight_buffer,
        shifted_map_pcss_shadow_buffer,
        spotlight_buffer,
        spotlight_shadow_buffer,
        pcss_shadow_buffer,
        shadow_atlas_uniform_buffer,
        shadow_atlas_pass_buffer,
        cluster_uniform_buffer,
        cluster_lights_buffer,
        cluster_aabbs_buffer,
        cluster_grid_buffer,
        cluster_light_indices_buffer,
        shadow_darken_buffer,
        shadow_volume_buffer,
        drop_shadow_buffer,
        lens_flare_buffer,
        lighthouse_beacon_buffer,
        spray_mist_buffer,
        dust_buffer,
        billboard_fx_additive_buffer,
        billboard_fx_alpha_buffer,
        rain_uniform_buffer,
        rain_instance_buffer,
        blood_buffer,
        fog_buffer,
        fog_particle_buffer,
        post_buffer,
        debug_line_buffer,
        initial_shadow_vp,
        initial_pcss_vp,
        initial_pcss_params: initial_pcss_uniforms.params,
    }
}
