//! Core [`RenderContext`] struct definition, configuration, and submodule wiring.

mod buffers;
mod dds_fast_path;
mod init;
mod initial_textures;
pub(crate) mod targets;
mod textures;
mod uniforms;

use std::sync::{Arc, RwLock};

use crate::{effects, fog, pipeline, post, shadow, skeletal, water, GpuSkeletalMesh};

pub use dds_fast_path::{
    prepare_4k_map_normal_cpu, prepare_4k_map_normal_cpu_for_layout,
    prepare_map_texture_from_map_tex, prepare_map_texture_from_map_tex_with_atlas_mode,
    prepare_map_texture_from_map_tex_with_policy, prepare_precompressed_dds_cpu,
    prepare_precompressed_dds_cpu_with_atlas_mode,
};
pub use init::{
    compute_adapter_fingerprint, compute_shader_fingerprint, decode_validated_cache,
    default_pipeline_cache_path, encode_cache_blob, has_valid_pipeline_cache_on_disk,
    select_memory_hints, select_required_device_features, write_cache_atomic, CacheRejectReason,
    PipelineCacheLoadStatus, PIPELINE_CACHE_HEADER_BYTES, PIPELINE_CACHE_MAGIC,
    PIPELINE_CACHE_MAX_BYTES, PIPELINE_CACHE_VERSION,
};
pub use textures::{
    downsample_rgba8_to_max_dim, generate_normal_roughness_mipmap_chain_rgba,
    prepare_astc_texture_cpu, prepare_map_texture_cpu, prepare_map_texture_cpu_owned,
    prepare_map_texture_cpu_with_atlas_mode, prepare_map_texture_cpu_with_policy,
    prepare_mipmapped_texture_cpu, prepare_mipmapped_texture_cpu_owned,
    prepare_normal_roughness_texture_cpu, prepare_normal_roughness_texture_cpu_owned,
    prepare_normal_roughness_texture_cpu_with_atlas_mode, MapCutoutMipPolicy, PreparedGpuTexture,
    TextureCompressionLayout, RGBA8_FALLBACK_MAX_DIM,
};
pub(crate) use uniforms::select_map_bind_group_and_frustum;
pub use uniforms::{perspective_rh_reverse_z, RigidRoomTransform};

#[derive(Debug, Clone, Copy)]
pub struct RendererConfig {
    pub width: u32,
    pub height: u32,
    pub enable_hdr: bool,
    pub enable_fog: bool,
    pub enable_post: bool,
}

impl Default for RendererConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            enable_hdr: true,
            enable_fog: true,
            enable_post: true,
        }
    }
}

/// Tuple representing a skeletal mesh draw call: (mesh, bone_skin_matrices, optional_texture_bind_groups)
pub type SkeletalDrawItem<'a> = (
    &'a GpuSkeletalMesh,
    &'a [[[f32; 4]; 4]],
    Option<&'a [Arc<wgpu::BindGroup>]>,
);

pub struct RenderContext {
    pub instance: wgpu::Instance,
    pub adapter: wgpu::Adapter,
    pub device: Arc<wgpu::Device>,
    pub queue: Arc<wgpu::Queue>,
    pub config: RendererConfig,
    /// Optional on-disk Vulkan [`wgpu::PipelineCache`] (`native-upgrade`, `SH2-328`).
    pub(crate) pipeline_cache: Option<Arc<wgpu::PipelineCache>>,
    /// Configured on-disk cache path for startup/shutdown flushes (`native-upgrade`, `SH2-328`).
    pub(crate) pipeline_cache_path: Option<std::path::PathBuf>,
    /// Adapter/driver fingerprint bound to [`Self::pipeline_cache`] (`native-upgrade`, `SH2-328`).
    pub(crate) pipeline_cache_adapter_fp: u64,
    /// Outcome of initial pipeline cache loading (`WarmHit` vs `ColdMiss` / `Rebuilt`, `SH2-328`).
    pub(crate) pipeline_cache_status: PipelineCacheLoadStatus,
    /// Wall-clock milliseconds spent building startup GPU pipelines (`SH2-328`).
    pub(crate) pipeline_build_elapsed_ms: f64,

    pub depth_format: wgpu::TextureFormat,
    pub hdr_format: wgpu::TextureFormat,
    pub output_format: wgpu::TextureFormat,

    pub depth_texture: wgpu::Texture,
    /// Combined depth+stencil attachment view (`TextureAspect::All`) shared by Pass 1 geometry,
    /// Pass 1.5 stencil shadow volumes, Pass 1.5b drop shadows, and post-fog overlays (`SH2-444`).
    pub depth_view: wgpu::TextureView,
    /// Depth-only sampling view (`TextureAspect::DepthOnly`) bound as `texture_depth_2d` in fog,
    /// post-processing, GTAO, water, fog-particle, and lens-flare shaders (`SH2-444`).
    pub depth_sample_view: wgpu::TextureView,

    pub hdr_color_texture: wgpu::Texture,
    pub hdr_color_view: wgpu::TextureView,

    /// Lazily allocated Contact GTAO intermediate HDR target and bind group (`native-upgrade`, `SH2-102`, `SH2-295`).
    pub gtao_resources: RwLock<Option<targets::GtaoTargetResources>>,

    pub fog_color_texture: wgpu::Texture,
    pub fog_color_view: wgpu::TextureView,

    pub ldr_output_texture: wgpu::Texture,
    pub ldr_output_view: wgpu::TextureView,

    /// Previous-frame LDR feedback texture (`Rgba8Unorm`) for PS2 `sh2gfw_Filter_Retain`
    /// (`0x00179b10`, `ALPHA_1 = 0x8000000062`) pause-freeze and `sh2gfw_Filter_Blur`
    /// (`0x00177440`, `ALPHA_1 = 0x44`) temporal motion blur.
    pub prev_frame_texture: wgpu::Texture,
    pub prev_frame_view: wgpu::TextureView,

    /// Lazily allocated pre-water scene HDR color copy (`Rgba16Float`, `TEXTURE_BINDING | COPY_DST`)
    /// for SH2:EE DuDv water refraction (`WaterEnhancement.cpp` `WaterEnhancedGrabScreen`, `SH2-104`, `SH2-295`).
    pub water_refraction_target: RwLock<Option<targets::TextureTarget>>,

    /// Shared embedded 128×128 SH2:EE DuDv & Caustics utility textures and samplers (`SH2-104`).
    pub water_utility_textures: water::WaterUtilityTextures,

    pub geometry_pipeline: pipeline::GeometryPipeline,
    /// Fullscreen Reverse-Z depth resolve & mirror color-seed pipelines for opt-in 4x MSAA (`SH2-433`).
    pub msaa_resolve_pipeline: Option<pipeline::MsaaResolvePipeline>,
    /// Lazily allocated 4x MSAA HDR color & depth targets (`native-upgrade`, `SH2-433`).
    pub msaa_resources: RwLock<Option<pipeline::MsaaTargetResources>>,
    /// True when the active GPU adapter supports 4x MSAA + resolve on `HDR_FORMAT` + `DEPTH_FORMAT`.
    pub msaa4x_supported: bool,
    /// True when the active device & adapter support 8x MSAA + resolve on `HDR_FORMAT` + `DEPTH_FORMAT`.
    pub msaa8x_supported: bool,
    /// Active hardware MSAA sample count (`1` = Vanilla PS2 / Off, `4` = 4x, `8` = 8x, `SH2-433`).
    pub msaa_sample_count: std::sync::atomic::AtomicU32,
    pub skeletal_pipeline: skeletal::SkeletalPipeline,
    pub debug_line_pipeline: pipeline::DebugLinePipeline,
    pub fog_pipeline: fog::FogComputePipeline,
    pub screen_fog_pipeline: fog::ScreenFogPipeline,
    pub fog_particle_pipeline: fog::FogParticlePipeline,
    pub spotlight_shadow_pipeline: fog::SpotlightShadowPipeline,
    pub pcss_shadow_pipeline: shadow::PcssShadowPipeline,
    pub shadow_atlas_pipeline: shadow::ShadowAtlasPipeline,
    pub clustered_light_pipeline: crate::light::ClusteredLightPipeline,
    pub stencil_shadow_pipeline: shadow::StencilShadowPipeline,
    pub shadow_blur_pipeline: shadow::ShadowBlurPipeline,
    pub lens_flare_pipeline: effects::LensFlarePipeline,
    pub spray_mist_pipeline: effects::SprayMistPipeline,
    pub water_pipeline: water::LakeWaterPipeline,
    /// Stage 4 Forest / Cemetery pond water surface pipeline (`HH_Class_Water_90` `0x00297230`, `SH2-199`).
    pub forest_water_pipeline: water::ForestPondWaterPipeline,
    /// Stage 38 Toluca Lake water surface pipeline (`HH_Class_Water_80` `0x00296b90` / `sh2pc.exe` `0x004d56a0`, `SH2-394`).
    pub toluca_water_pipeline: water::ForestPondWaterPipeline,
    /// Flooded Lakeview Hotel Basement & indoor water pipeline (`HH_Class_Water_10..15`, `SH2-104`).
    pub indoor_water_pipeline: water::IndoorWaterPipeline,
    /// Toluca Lake rowboat interior water depth-occlusion mask (`Effect2/hh_class_boatmask.c`, `SH2-283`).
    pub boatmask_pipeline: water::BoatMaskPipeline,
    pub mirror_pipeline: crate::mirror::PlanarMirrorPipeline,
    pub dust_pipeline: effects::DustParticlePipeline,
    pub billboard_fx_pipeline: effects::BillboardFxPipeline,
    pub rain_pipeline: effects::RainParticlePipeline,
    pub blood_pipeline: effects::BloodEffectPipeline,
    pub gtao_pipeline: post::ContactGtaoPipeline,
    pub smaa_pipeline: post::SmaaPipeline,
    pub smaa_resources: RwLock<Option<targets::SmaaTargetResources>>,
    pub hdr_output_pipeline: post::HdrOutputPipeline,
    pub hdr_output_resources: RwLock<Option<post::HdrOutputResources>>,
    pub post_pipeline: post::PostProcessPipeline,

    pub camera_buffer: wgpu::Buffer,
    /// Dedicated reflected camera uniform buffer for Toluca Lake water reflections (`SH2-182`).
    pub water_camera_buffer: wgpu::Buffer,
    /// Dedicated reflected camera uniform buffer for stenciled planar mirrors (`SH2-182`).
    pub mirror_camera_buffer: wgpu::Buffer,
    /// Dedicated main-camera uniform buffer with `clip_plane` set to the active mirror plane so
    /// post-fog decals behind `th09`'s vanity mirror (`Z > 20750.0`) are clipped without mutating
    /// [`Self::camera_buffer`] mid-encoder (`SH2-257`).
    pub mirror_decal_camera_buffer: wgpu::Buffer,
    /// Dedicated main-camera uniform buffer shifted by `-offset` for translated companion indoor
    /// rooms (`FUN_0047d260`, e.g. `ps67..=ps69` Labyrinth elevator shaft in `sh2pc.exe` `0x0058341e`).
    pub shifted_map_camera_buffer: wgpu::Buffer,
    /// Shifted spotlight uniform buffer paired with [`Self::shifted_map_camera_buffer`] so dynamic
    /// beam attenuation tracks translated companion geometry instead of dimming past beam range.
    pub shifted_map_spotlight_buffer: wgpu::Buffer,
    /// Shifted PCSS shadow uniform buffer paired with [`Self::shifted_map_camera_buffer`].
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

    pub shadow_depth_texture: wgpu::Texture,
    pub shadow_depth_view: wgpu::TextureView,
    /// 1x1 `Depth32Float` placeholder bound when lazy PCSS / Shadow Atlas targets are unallocated (`SH2-295`).
    pub dummy_depth_texture: wgpu::Texture,
    pub dummy_depth_view: wgpu::TextureView,
    /// 1x1 `Rgba16Float` placeholder bound when the lazy water refraction target is unallocated (`SH2-295`).
    pub dummy_hdr_color_texture: wgpu::Texture,
    pub dummy_hdr_color_view: wgpu::TextureView,
    /// Lazily allocated 2048x2048 Native PCSS shadow depth target (`SH2-81`, `SH2-295`).
    pub pcss_shadow_target: RwLock<Option<targets::TextureTarget>>,
    /// Lazily allocated 4096x4096 Clustered Forward+ shadow atlas depth target (`SH2-11`, `SH2-295`).
    pub shadow_atlas_target: RwLock<Option<targets::TextureTarget>>,
    /// Lazily allocated `Depth24PlusStencil8` target used exclusively by Pass 0d (Stenciled
    /// Planar Mirror Pass in `er01`/`ap84`/`th09`; `native-upgrade`, `SH2-510`).
    pub mirror_stencil_depth: std::sync::Mutex<Option<targets::MirrorStencilDepthTarget>>,
    /// Lazily allocated doorway portal GPU pipelines, uniform buffers, and stencil-depth target
    /// (`native-upgrade`, `SH2-515`). Remains strictly `None` (0 extra VRAM) unless
    /// `seamless_door_streaming` is enabled and a verified portal opening is active.
    pub(crate) door_portal:
        std::sync::Mutex<Option<crate::scene::door_portal::DoorPortalLazyResources>>,
    pub shadow_mask_texture: wgpu::Texture,
    pub shadow_mask_view: wgpu::TextureView,
    pub shadow_mask_bind_group: wgpu::BindGroup,
    /// Full-resolution Pass 1.5/1.5b effective shadow darkening texture (`Rgba8Unorm`:
    /// `.r` = shadow alpha, `.g` = subtractive mode, `.b` = `apply_to_skeletal`) sampled by Pass 2b
    /// hair/decal/blood shaders and Contact GTAO (`SH2-442`).
    pub screen_shadow_texture: wgpu::Texture,
    pub screen_shadow_view: wgpu::TextureView,
    /// 1x1 zeroed `[0, 0, 0, 0]` shadow mask bound in water/mirror reflection bind groups (`SH2-442`).
    pub dummy_shadow_mask_texture: wgpu::Texture,
    pub dummy_shadow_mask_view: wgpu::TextureView,
    /// Bind group for opt-in `EnhancedEditionSoft` depth-aware bilateral shadow composite (`SH2-442`).
    pub shadow_bilateral_bind_group: wgpu::BindGroup,
    pub fog_noise_texture: wgpu::Texture,
    pub fog_noise_view: wgpu::TextureView,
    pub fog_noise_sampler: wgpu::Sampler,
    pub lens_flare_texture: wgpu::Texture,
    pub lens_flare_view: wgpu::TextureView,
    pub lighthouse_beacon_texture: wgpu::Texture,
    pub lighthouse_beacon_view: wgpu::TextureView,
    pub spray_mist_texture: wgpu::Texture,
    pub spray_mist_view: wgpu::TextureView,
    pub dust_texture: wgpu::Texture,
    pub dust_view: wgpu::TextureView,
    pub blood_texture: wgpu::Texture,
    pub blood_view: wgpu::TextureView,
    pub specular_sphere_texture: wgpu::Texture,
    pub specular_sphere_view: wgpu::TextureView,
    pub specular_sphere_sampler: wgpu::Sampler,

    pub geometry_bind_group: RwLock<Arc<wgpu::BindGroup>>,
    /// Geometry bind group bound to [`Self::water_camera_buffer`] for single-encoder water reflections (`SH2-182`).
    pub water_geometry_bind_group: RwLock<Arc<wgpu::BindGroup>>,
    /// Geometry bind group bound to [`Self::mirror_camera_buffer`] for single-encoder mirror reflections (`SH2-182`).
    pub mirror_geometry_bind_group: RwLock<Arc<wgpu::BindGroup>>,
    /// Geometry bind group bound to [`Self::mirror_decal_camera_buffer`] for mirror-clipped decals (`SH2-257`).
    pub mirror_decal_geometry_bind_group: RwLock<Arc<wgpu::BindGroup>>,
    /// Geometry bind group bound to [`Self::shifted_map_camera_buffer`] for translated companion rooms (`FUN_0047d260`).
    pub shifted_map_geometry_bind_group: RwLock<Arc<wgpu::BindGroup>>,
    pub spotlight_shadow_bind_group: wgpu::BindGroup,
    pub pcss_shadow_bind_group: wgpu::BindGroup,
    pub shadow_atlas_dynamic_bind_group: wgpu::BindGroup,
    pub clustered_compute_bind_group: wgpu::BindGroup,
    pub shadow_darken_bind_group: wgpu::BindGroup,
    pub lens_flare_bind_group: wgpu::BindGroup,
    pub lighthouse_beacon_bind_group: wgpu::BindGroup,
    pub spray_mist_bind_group: wgpu::BindGroup,
    pub dust_bind_group: wgpu::BindGroup,
    pub mirror_dust_bind_group: wgpu::BindGroup,
    pub billboard_fx_bind_groups: [wgpu::BindGroup; effects::FX_TEXTURE_SLOT_COUNT],
    pub mirror_billboard_fx_bind_groups: [wgpu::BindGroup; effects::FX_TEXTURE_SLOT_COUNT],
    pub rain_bind_group: wgpu::BindGroup,
    pub blood_bind_group: wgpu::BindGroup,
    pub mirror_blood_bind_group: wgpu::BindGroup,
    pub fog_particle_bind_group: wgpu::BindGroup,
    pub mirror_fog_particle_bind_group: wgpu::BindGroup,
    pub screen_fog_bind_group: wgpu::BindGroup,
    pub fog_bind_group: RwLock<Arc<wgpu::BindGroup>>,
    pub post_bind_group_fog: wgpu::BindGroup,
    pub post_bind_group_direct: wgpu::BindGroup,

    /// Byte stride between adjacent [`crate::light::SpotlightUniforms`] slots in
    /// [`Self::skeletal_light_buffer`] (`>= 512`, aligned to
    /// `device.limits().min_uniform_buffer_offset_alignment`; `SH2-513`).
    pub(crate) skeletal_light_stride: u32,
    /// Current slot capacity of [`Self::skeletal_light_buffer`] (`SH2-513`).
    pub(crate) skeletal_light_capacity: std::sync::atomic::AtomicUsize,
    /// Single growable dynamic-offset uniform buffer holding per-character
    /// `Model3UpdateLightEnv` (`SLUS_202.28` `0x00128e00`) light slots (`SH2-513`).
    pub(crate) skeletal_light_buffer: RwLock<wgpu::Buffer>,
    /// Single Group-0 bind group binding [`Self::skeletal_light_buffer`] at `@binding(1)`
    /// with `has_dynamic_offset: true` (`SH2-513`).
    pub(crate) skeletal_light_bind_group: RwLock<Arc<wgpu::BindGroup>>,
    /// Reusable CPU staging buffer for uploading all active skeletal light slots in a single
    /// `queue.write_buffer` call (`SH2-513`).
    pub(crate) skeletal_light_upload_scratch: std::sync::Mutex<Vec<u8>>,
    pub(crate) skeletal_light_active_slots: std::sync::atomic::AtomicUsize,
    /// Per-draw-item skeletal bone matrix buffers and bind groups (`SH2-228`) so multiple
    /// concurrent enemies/props sharing one `GpuSkeletalMesh` (e.g. multiple Lying Figures
    /// in Stage 5 Town East) never clobber each other's bone buffers or mirror-cull state.
    pub(crate) skeletal_bone_buffers: Vec<wgpu::Buffer>,
    pub(crate) skeletal_bone_bind_groups: Vec<wgpu::BindGroup>,
    /// Per-frame shared GPU index buffers and per-draw-item sorted run tables for back-to-front
    /// transparent skeletal Ordering Table sorting (`SH2-228`), preventing clobbering when
    /// multiple concurrent non-reflected instances share one `GpuSkeletalMesh`.
    pub(crate) skeletal_transparent_index_buffer: wgpu::Buffer,
    pub(crate) skeletal_reflection_transparent_index_buffer: wgpu::Buffer,
    pub(crate) skeletal_transparent_sort_pool:
        std::sync::Mutex<crate::scene::skeletal_pass::SkeletalTransparentSortPool>,
    pub(crate) last_spotlight_uniforms: std::sync::Mutex<crate::light::SpotlightUniforms>,
    /// Optional gameplay `(CharacterLightPool, is_night, is_cutscene)` evaluated per skeletal mesh.
    pub(crate) gameplay_char_light_pool:
        std::sync::Mutex<Option<(crate::light::CharacterLightPool, bool, bool)>>,
    /// James-only character-pass gun muzzle flash intensity (`sh2gfw_Get_JmsGunLight` `0x0028e240`,
    /// `gun_light + 0.075` floor) stored as `f32::to_bits()` (`SH2-284`).
    pub(crate) jms_gun_light: std::sync::atomic::AtomicU32,
    /// True while `POST_FLAG_FILTER_RETAIN` (`sh2gfw_Filter_Retain` `0x00179b10`) is active,
    /// freezing `prev_frame_texture` updates until pause-retain is released.
    pub(crate) filter_retain_frozen: std::sync::atomic::AtomicBool,
    /// True while temporal motion blur (`sh2gfw_Filter_Blur` / `motion_blur_strength > 0.001`)
    /// requires copying `ldr_output_texture` into `prev_frame_texture` each frame (`SH2-225`).
    pub(crate) prev_frame_motion_blur_active: std::sync::atomic::AtomicBool,
    /// One-shot capture flag set when `POST_FLAG_FILTER_RETAIN` transitions `false -> true` so
    /// the paused/frozen frame is captured into `prev_frame_texture` even when per-frame copies
    /// are skipped (`SH2-225`).
    pub(crate) prev_frame_retain_capture_pending: std::sync::atomic::AtomicBool,
    /// True iff `prev_frame_texture` currently holds a valid, up-to-date captured frame (reset to
    /// `false` on resize or whenever per-frame copies are skipped so `shader.wgsl` never reads a
    /// black or stale frame on the first active blur/retain frame; `SH2-225`).
    pub(crate) prev_frame_valid: std::sync::atomic::AtomicBool,
    /// True iff `hdr.prev_frame_texture` currently holds a valid captured `Rgba16Float` scRGB
    /// frame. Checked at dispatch time in `post_passes.rs` and passed via `HDR_FLAG_PREV_FRAME_VALID`
    /// so allocating HDR after `update_post()` never reads uninitialized VRAM (`SH2-469`).
    pub(crate) hdr_prev_frame_valid: std::sync::atomic::AtomicBool,
    /// Tracks whether `update_post` already ran for the current frame so `frame.rs` does not
    /// redundantly re-upload post uniforms after `combat_arena` already updated them pre-encode.
    pub(crate) post_updated_this_frame: std::sync::atomic::AtomicBool,

    pub fog_particle_count: std::sync::atomic::AtomicU32,
    /// Whether `fog_view_screen_fog` (`screen_fog_uv.w > 0.001`) is active for the current frame (`SH2-197`).
    pub screen_fog_active: std::sync::atomic::AtomicBool,
    pub shadow_volume_vertex_count: std::sync::atomic::AtomicU32,
    pub drop_shadow_vertex_count: std::sync::atomic::AtomicU32,
    pub lens_flare_quad_count: std::sync::atomic::AtomicU32,
    /// True when the Toluca Lake lighthouse beacon (`sh2pc.exe` Effect2 Class `56`, `flear.tbn2`)
    /// is visible in the current frame (`SH2-428`).
    pub lighthouse_beacon_active: std::sync::atomic::AtomicBool,
    pub spray_mist_particle_count: std::sync::atomic::AtomicU32,
    pub dust_particle_count: std::sync::atomic::AtomicU32,
    pub billboard_fx_batches: std::sync::Mutex<effects::FxDrawBatches>,
    pub rain_segment_count: std::sync::atomic::AtomicU32,
    pub blood_quad_count: std::sync::atomic::AtomicU32,
    pub blood_subtractive_mode: std::sync::atomic::AtomicBool,
    pub pcss_enabled: std::sync::atomic::AtomicBool,
    /// When `true`, skips `skeletal_meshes[0]` (the player carrying the chest-mounted flashlight)
    /// during standalone PCSS shadow depth rendering to prevent near-plane self-shadow artifacts.
    pub pcss_skip_player_mesh: std::sync::atomic::AtomicBool,
    /// True when Clustered Forward+ multi-light grid, 4096x4096 shadow atlas, and multi-light
    /// volumetric fog god rays (`native-upgrade`, `SH2-11`) are active.
    pub clustered_lighting_enabled: std::sync::atomic::AtomicBool,
    /// Dirty flag triggering `cs_build_aabbs` rebuild after resize or projection change (`SH2-11`).
    pub(crate) cluster_aabbs_dirty: std::sync::atomic::AtomicBool,
    /// Active light count uploaded into [`Self::cluster_lights_buffer`] (`SH2-11`).
    pub(crate) clustered_light_count: std::sync::atomic::AtomicU32,
    /// True when Shadow Atlas Slot 0 was allocated to the primary flashlight (`SH2-11`).
    pub(crate) atlas_hero_slot_is_primary: std::sync::atomic::AtomicBool,
    /// Reusable scratch buffer for packing [`crate::light::GpuClusterLight`] entries (`SH2-296`).
    pub(crate) clustered_lights_scratch: std::sync::Mutex<Vec<crate::light::GpuClusterLight>>,
    /// Last packed shadow atlas tiles to render in [`shadow::ShadowAtlasPipeline`] (`SH2-11`).
    pub(crate) last_atlas_pass_items: std::sync::Mutex<Vec<shadow::ShadowAtlasPassItem>>,
    /// Cached `(width, height, z_near, z_far, inv_proj_xx, inv_proj_yy)` for detecting cluster AABB rebuilds (`SH2-11`).
    pub(crate) last_cluster_frustum_key: std::sync::Mutex<[u32; 6]>,
    pub lake_water_enabled: std::sync::atomic::AtomicBool,
    /// True when the Stage 4 Forest / Cemetery pond (`HH_Class_Water_90` `0x00297ce0`, `SH2-199`) is active.
    pub forest_water_enabled: std::sync::atomic::AtomicBool,
    pub toluca_water_enabled: std::sync::atomic::AtomicBool,
    /// True when a Flooded Hotel Basement / indoor water surface (`HH_Class_Water_10..15`, `SH2-104`) is active.
    pub indoor_water_enabled: std::sync::atomic::AtomicBool,
    /// True when the Stage 38 Toluca Lake rowboat interior water occlusion mask (`hh_class_boatmask.c`, `SH2-283`) is active.
    pub boatmask_enabled: std::sync::atomic::AtomicBool,
    pub water_reflection_pass_enabled: std::sync::atomic::AtomicBool,
    /// True when `ModernVolumetric` + `volumetric_light` + `density > 0.0` require the 512x512 god-ray shadow pass (`SH2-32`).
    pub volumetric_god_rays_enabled: std::sync::atomic::AtomicBool,
    /// True when subtle grime Contact GTAO (`native-upgrade`, `SH2-102`) is active.
    pub contact_gtao_enabled: std::sync::atomic::AtomicBool,
    /// Active Pre-Grain SMAA 1x quality tier (`native-upgrade`, `SH2-86`; `0 = Off`, `1 = Low`, `2 = High`).
    pub smaa_quality: std::sync::atomic::AtomicU8,
    /// True when 16-bit scRGB HDR output (`native-upgrade`, `SH2-97`) is active.
    pub hdr_output_enabled: std::sync::atomic::AtomicBool,
    pub soft_shadow_blur_enabled: std::sync::atomic::AtomicBool,
    /// True when `ShadowQualityMode::EnhancedEditionSoft` is active (enables depth-aware bilateral
    /// soft shadow composite; `false` in `ClassicPs2Stencil` for 1:1 PS2 4-pass GS blur, `SH2-442`).
    pub depth_aware_shadow_blur: std::sync::atomic::AtomicBool,
    /// True when the active room's `DropShadowEnv.blur_or_mode != 0` (`SH2-445`), allowing
    /// `EnhancedEditionSoft` to soften floor drop shadows via the 2-pass bilateral blur.
    pub drop_shadow_blur_enabled: std::sync::atomic::AtomicBool,
    /// True when `screen_shadow_texture` contains non-zero shadow data from the previous frame and
    /// needs clearing if no stencil or drop shadows run this frame (`SH2-442`).
    pub screen_shadow_dirty: std::sync::atomic::AtomicBool,
    /// Last uploaded shadow blur opacity (`f32::to_bits()`) for syncing MRT composite flags (`SH2-442`).
    pub last_shadow_blur_opacity: std::sync::atomic::AtomicU32,
    pub shadow_composite_mode: std::sync::atomic::AtomicU8,
    pub shadow_draw_order: std::sync::atomic::AtomicU8,
    pub clear_color_rgba: std::sync::atomic::AtomicU32,
    pub(crate) lens_flare_smoother: std::sync::Mutex<effects::LensFlareSmoother>,
    pub(crate) last_shadow_view_proj: std::sync::Mutex<[[f32; 4]; 4]>,
    pub(crate) last_pcss_view_proj: std::sync::Mutex<[[f32; 4]; 4]>,
    pub(crate) last_pcss_params: std::sync::Mutex<[f32; 4]>,
    pub(crate) last_camera_uniforms: std::sync::Mutex<pipeline::CameraUniforms>,
    pub(crate) planar_mirror: std::sync::Mutex<Option<crate::mirror::PlanarMirrorSpec>>,
    /// Active `.map` `geo_id` part-group/variant visibility filter (`EvDispControlModelEntry`
    /// `SLUS_202.28` `0x001ad560` / `sh2pc.exe` `0x004a2f10`, `SetDispOnOffMask` `0x005b4760`).
    pub(crate) map_visibility_filter:
        std::sync::Mutex<Option<sh2_core::events::stageparts::MapPartVisibilityFilter>>,
    /// Per-room world-space rigid `Mat4` overrides (`FUN_0047d260`, e.g. `ps67..=ps69` elevator
    /// shaft, and `SH2-515` doorway portal transforms).
    pub(crate) room_translations: std::sync::Mutex<Vec<(u16, uniforms::RigidRoomTransform)>>,
    /// Lazy extra uniform/bind-group slots when multiple rooms carry distinct offsets in one frame.
    pub(crate) shifted_map_extra_slots: RwLock<Vec<uniforms::room_translations::ShiftedMapSlot>>,
    /// Per-frame mapping of `base_room_id -> shifted bind group` prepared by `prepare_shifted_map_camera`.
    pub(crate) active_shifted_map_bgs: RwLock<Vec<(u16, Arc<wgpu::BindGroup>)>>,
    pub mirror_glass_overlay_enabled: std::sync::atomic::AtomicBool,
    pub(crate) water_plane_height_mm: std::sync::atomic::AtomicU32,

    pub default_sampler: wgpu::Sampler,
    /// 16x anisotropic clamped sampler (`AddressMode::ClampToEdge`) for `[0, 1]`-bounded `.map`
    /// textures (`sh2pc.exe` `FUN_005b4cc0` `0x005b4cc0`, `D3DTSS_ADDRESSU/V = D3DTADDRESS_CLAMP`).
    pub clamp_sampler: wgpu::Sampler,
    /// 16x anisotropic sampler with `Repeat` U and `ClampToEdge` V.
    pub repeat_u_clamp_v_sampler: wgpu::Sampler,
    /// 16x anisotropic sampler with `ClampToEdge` U and `Repeat` V.
    pub clamp_u_repeat_v_sampler: wgpu::Sampler,
    /// 1x bilinear sampler (`anisotropy_clamp = 1`, `mipmap_filter = Nearest`) matching PS2
    /// `SLUS_202.28` `shGs_InitDefaultRegsEnv` (`0x001909e0`, `TEX1_1 = 0x60`: `MXL = 0`,
    /// `MMAG/MMIN = LINEAR`) and PC `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`) for single-level
    /// packed cutout `.map` atlases (`ob.map` `tid=4656`, etc.).
    pub bilinear_repeat_sampler: wgpu::Sampler,
    /// 1x bilinear clamped sampler (`ClampToEdge` U and V) for single-level cutout `.map` atlases.
    pub bilinear_clamp_sampler: wgpu::Sampler,
    /// 1x bilinear sampler (`Repeat` U, `ClampToEdge` V) for single-level cutout `.map` atlases.
    pub bilinear_repeat_u_clamp_v_sampler: wgpu::Sampler,
    /// 1x bilinear sampler (`ClampToEdge` U, `Repeat` V) for single-level cutout `.map` atlases.
    pub bilinear_clamp_u_repeat_v_sampler: wgpu::Sampler,
    pub default_view: wgpu::TextureView,
    /// 1x1 neutral tangent-space normal + matte roughness texture (`[128, 128, 255, 255]`) bound
    /// at `@binding(2)` whenever PBR normal mapping is inactive (`OriginalPs2` / `Sh2eeHd`).
    pub default_normal_view: wgpu::TextureView,
    pub default_texture_bind_group: Arc<wgpu::BindGroup>,
}

impl RenderContext {
    pub const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
    pub const HDR_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
    pub const OUTPUT_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
    /// Capacity of the reusable GPU vertex buffer for 3D debug line overlays (65,536 vertices = ~2 MB).
    pub const MAX_DEBUG_LINE_VERTICES: usize = 65_536;
    /// Initial slot capacity of the growable dynamic-offset per-character `Model3UpdateLightEnv`
    /// (`0x00128e00`) light uniform buffer (`SH2-513`, matches [`Self::MAX_SKELETAL_BONE_SLOTS`]).
    pub const INITIAL_SKELETAL_LIGHT_SLOTS: usize = 64;
    /// Maximum number of per-draw-item skeletal bone uniform slots (`SH2-228`, 64 × 8 KB = 512 KB).
    pub const MAX_SKELETAL_BONE_SLOTS: usize = 64;
    /// Maximum sorted transparent skeletal indices per pass in the shared per-frame pool (`SH2-228`,
    /// 65,536 × 4 B = 256 KB = 21,845 transparent triangles per pass).
    pub const MAX_SKELETAL_TRANSPARENT_INDICES: usize = 65_536;
}
