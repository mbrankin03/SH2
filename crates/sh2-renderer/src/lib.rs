//! sh2-renderer: Modern wgpu/Vulkan pipeline, 32-bit float depth, volumetric compute fog.

pub mod blitter;
mod context;
pub mod effects;
pub mod fmv;
pub mod fog;
pub mod frustum;
pub mod glb_model;
pub mod gpu_map;
pub mod light;
mod lighting_ops;
pub mod mirror;
pub mod pipeline;
pub mod post;
pub mod scene;
pub mod shadow;
pub mod skeletal;
pub mod tile_pool;
pub mod water;

#[cfg(test)]
mod shader_validation_tests;

pub use blitter::SurfaceBlitter;
pub use context::{
    downsample_rgba8_to_max_dim, generate_normal_roughness_mipmap_chain_rgba,
    perspective_rh_reverse_z, prepare_4k_map_normal_cpu, prepare_astc_texture_cpu,
    prepare_map_texture_cpu, prepare_map_texture_cpu_owned,
    prepare_map_texture_cpu_with_atlas_mode, prepare_map_texture_cpu_with_policy,
    prepare_map_texture_from_map_tex, prepare_map_texture_from_map_tex_with_atlas_mode,
    prepare_map_texture_from_map_tex_with_policy, prepare_mipmapped_texture_cpu,
    prepare_mipmapped_texture_cpu_owned, prepare_normal_roughness_texture_cpu,
    prepare_normal_roughness_texture_cpu_owned,
    prepare_normal_roughness_texture_cpu_with_atlas_mode, prepare_precompressed_dds_cpu,
    prepare_precompressed_dds_cpu_with_atlas_mode, select_memory_hints,
    select_required_device_features, MapCutoutMipPolicy, PreparedGpuTexture, RenderContext,
    RendererConfig, SkeletalDrawItem, TextureCompressionLayout, RGBA8_FALLBACK_MAX_DIM,
};
pub use fmv::{FmvUniforms, FmvVideoPipeline, GpuYuvVideoSurface};
pub use frustum::Frustum;
pub use glb_model::{
    evaluate_glb_skin_matrices, glb_vertex_to_skeletal, GlbGpuModel, GlbGpuPrimitive, GlbGpuTexture,
};
pub use gpu_map::{GpuMap, GpuMapBatch};
pub use scene::MapDrawItem;
pub use skeletal::{
    classify_primitive_body_region, cranial_bone_mask, dilate_transparent_border_rgb,
    discover_pose_presets, dominant_vertex_bone, find_cranial_root_bone,
    is_alpha_test_disabled_chara, is_default_active_pose, partition_first_person_triangles,
    refine_4k_chr_texture_from_sources, scaled_border_dilation_passes, GpuSkeletalMesh,
    GpuSkeletalPrimitive, PoseVariantPreset, SkeletalBodyRegion, SkeletalMaterialUniforms,
    SkeletalPassStage, SkeletalPipeline, SkeletalVertex, SkeletonBoneUniforms, MAX_SKELETON_BONES,
};
pub use tile_pool::{
    extract_indoor_area_prefix, GpuOutdoorTilePool, IndoorCachedGpuTexture, IndoorMapTextureCache,
    IndoorMapTextureKey, ResidentOutdoorTile, SeedTileTexture, INDOOR_TEX_CACHE_DESKTOP_BYTES,
    INDOOR_TEX_CACHE_LOW_RAM_BYTES,
};
