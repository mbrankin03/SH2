//! [`RenderContext`] initialization (`new_headless` and `from_device`).

use std::sync::{Arc, RwLock};

use crate::{effects, fog, pipeline, post, shadow, skeletal};

mod adapter;
mod bind_groups;
mod samplers;

pub use adapter::{select_memory_hints, select_required_device_features};

use super::buffers::create_initial_buffers;
use super::initial_textures::create_initial_textures;
use super::{RenderContext, RendererConfig};
use adapter::request_headless_adapter;
use bind_groups::create_initial_bind_groups;
use samplers::create_default_samplers_and_textures;

impl RenderContext {
    /// Creates a headless [`RenderContext`] using platform-appropriate [`wgpu::MemoryHints`].
    pub fn new_headless(config: RendererConfig) -> Option<Self> {
        Self::new_headless_with_memory_hints(config, false)
    }

    /// Creates a headless [`RenderContext`] with explicit Handheld / Low-RAM memory-hint control
    /// (`SH2-298`).
    pub fn new_headless_with_memory_hints(
        config: RendererConfig,
        low_ram_profile: bool,
    ) -> Option<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });

        let adapter = request_headless_adapter(&instance)?;

        let required_features = select_required_device_features(adapter.features());

        let memory_hints = select_memory_hints(cfg!(target_os = "android"), low_ram_profile);
        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("SH2 Render Device"),
                required_features,
                required_limits: wgpu::Limits::default(),
                memory_hints,
            },
            None,
        ))
        .ok()?;

        let device = Arc::new(device);
        let queue = Arc::new(queue);

        Some(Self::from_device(instance, adapter, device, queue, config))
    }

    /// Returns `true` when the active `wgpu` adapter is a CPU/software rasterizer (e.g. Mesa
    /// Lavapipe or WARP), used by golden SSIM tests to select the deterministic software tier
    /// (`SH2-293`).
    #[must_use]
    pub fn is_software_adapter(&self) -> bool {
        self.adapter.get_info().device_type == wgpu::DeviceType::Cpu
    }

    pub fn from_device(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        device: Arc<wgpu::Device>,
        queue: Arc<wgpu::Queue>,
        config: RendererConfig,
    ) -> Self {
        let scene_depth_format = adapter::select_scene_depth_stencil_format(&device);
        let (
            (depth_texture, depth_view, depth_sample_view),
            (hdr_color_texture, hdr_color_view),
            (fog_color_texture, fog_color_view),
            (ldr_output_texture, ldr_output_view),
            (prev_frame_texture, prev_frame_view),
        ) = Self::create_offscreen_targets(
            &device,
            config.width,
            config.height,
            scene_depth_format,
        );

        let msaa4x_supported =
            pipeline::supports_msaa4x(&adapter, Self::HDR_FORMAT, scene_depth_format);
        let msaa8x_supported =
            pipeline::supports_msaa8x(&adapter, &device, Self::HDR_FORMAT, scene_depth_format);
        let geometry_pipeline = pipeline::GeometryPipeline::new_with_msaa(
            &device,
            Self::HDR_FORMAT,
            scene_depth_format,
            msaa4x_supported,
            msaa8x_supported,
        );
        let msaa_resolve_pipeline = msaa4x_supported.then(|| {
            pipeline::MsaaResolvePipeline::new(
                &device,
                Self::HDR_FORMAT,
                scene_depth_format,
                msaa8x_supported,
            )
        });
        let skeletal_pipeline = skeletal::SkeletalPipeline::new_with_msaa(
            &device,
            Self::HDR_FORMAT,
            scene_depth_format,
            &geometry_pipeline.bind_group_layout,
            &geometry_pipeline.texture_bind_group_layout,
            msaa4x_supported,
            msaa8x_supported,
        );
        let debug_line_pipeline = pipeline::DebugLinePipeline::new(
            &device,
            Self::HDR_FORMAT,
            scene_depth_format,
            &geometry_pipeline.bind_group_layout,
        );
        let fog_pipeline = fog::FogComputePipeline::new(&device);
        let screen_fog_pipeline = fog::ScreenFogPipeline::new(&device, Self::HDR_FORMAT);
        let fog_particle_pipeline =
            fog::FogParticlePipeline::new(&device, Self::HDR_FORMAT, scene_depth_format);
        let spotlight_shadow_pipeline =
            fog::SpotlightShadowPipeline::new(&device, Self::DEPTH_FORMAT);
        let pcss_shadow_pipeline = shadow::PcssShadowPipeline::new(
            &device,
            Self::DEPTH_FORMAT,
            &skeletal_pipeline.bone_bind_group_layout,
        );
        let shadow_atlas_pipeline = shadow::ShadowAtlasPipeline::new(
            &device,
            Self::DEPTH_FORMAT,
            &skeletal_pipeline.bone_bind_group_layout,
        );
        let clustered_light_pipeline = crate::light::ClusteredLightPipeline::new(&device);
        let shadow_darken_bind_group_layout =
            shadow::StencilShadowPipeline::create_darken_bind_group_layout(&device);
        let shadow_blur_pipeline = shadow::ShadowBlurPipeline::new(
            &device,
            Self::HDR_FORMAT,
            scene_depth_format,
            &shadow_darken_bind_group_layout,
        );
        shadow_blur_pipeline.update_uniforms(
            &queue,
            (shadow::PS2_DEFAULT_ROOM_SHADOW_COLOR as f32) / 128.0,
        );
        let stencil_shadow_pipeline = shadow::StencilShadowPipeline::new(
            &device,
            Self::HDR_FORMAT,
            scene_depth_format,
            &geometry_pipeline.bind_group_layout,
            &shadow_blur_pipeline.bind_group_layout,
            shadow_darken_bind_group_layout,
        );
        let textures = create_initial_textures(&device, &queue, config, &shadow_blur_pipeline);
        let lens_flare_pipeline = effects::LensFlarePipeline::new(&device, Self::HDR_FORMAT);
        let spray_mist_pipeline =
            effects::SprayMistPipeline::new(&device, Self::HDR_FORMAT, scene_depth_format);
        let water_utility_textures = crate::water::WaterUtilityTextures::new(&device, &queue);
        let water_pipeline = crate::water::LakeWaterPipeline::new(
            &device,
            Self::HDR_FORMAT,
            scene_depth_format,
            &textures.dummy_hdr_color_view,
            &depth_sample_view,
            &water_utility_textures,
        );
        let forest_water_pipeline = crate::water::ForestPondWaterPipeline::new(
            &device,
            Self::HDR_FORMAT,
            scene_depth_format,
            &water_pipeline.reflection_view,
            &textures.dummy_hdr_color_view,
            &depth_sample_view,
            &water_utility_textures,
        );
        let toluca_water_pipeline = crate::water::ForestPondWaterPipeline::new_with_grid(
            &device,
            Self::HDR_FORMAT,
            scene_depth_format,
            &water_pipeline.reflection_view,
            &textures.dummy_hdr_color_view,
            &depth_sample_view,
            &water_utility_textures,
            sh2_core::effects::LAKE_WATER_GRID_NX,
            sh2_core::effects::LAKE_WATER_GRID_NZ,
        );
        let indoor_water_pipeline = crate::water::IndoorWaterPipeline::new(
            &device,
            &queue,
            Self::HDR_FORMAT,
            scene_depth_format,
            &textures.dummy_hdr_color_view,
            &depth_sample_view,
            &water_utility_textures,
        );
        let mirror_pipeline = crate::mirror::PlanarMirrorPipeline::new_with_msaa(
            &device,
            &queue,
            Self::HDR_FORMAT,
            scene_depth_format,
            &geometry_pipeline.bind_group_layout,
            msaa4x_supported,
            msaa8x_supported,
        );
        let dust_pipeline =
            effects::DustParticlePipeline::new(&device, Self::HDR_FORMAT, scene_depth_format);
        let billboard_fx_pipeline =
            effects::BillboardFxPipeline::new(&device, Self::HDR_FORMAT, scene_depth_format);
        let rain_pipeline =
            effects::RainParticlePipeline::new(&device, Self::HDR_FORMAT, scene_depth_format);
        let blood_pipeline =
            effects::BloodEffectPipeline::new(&device, Self::HDR_FORMAT, scene_depth_format);
        let gtao_pipeline = post::ContactGtaoPipeline::new(&device, &queue);
        let smaa_pipeline = post::SmaaPipeline::new(&device, &queue);
        let post_pipeline = post::PostProcessPipeline::new(&device, &queue);
        let hdr_output_pipeline = post::HdrOutputPipeline::new(&device, &queue);

        let buffers = create_initial_buffers(&device);
        let boatmask_pipeline = crate::water::BoatMaskPipeline::new(
            &device,
            &queue,
            Self::HDR_FORMAT,
            scene_depth_format,
            &buffers.camera_buffer,
        );

        let bind_groups = create_initial_bind_groups(
            &device,
            &depth_sample_view,
            &buffers,
            &textures,
            &geometry_pipeline,
            &skeletal_pipeline,
            &spotlight_shadow_pipeline,
            &pcss_shadow_pipeline,
            &shadow_atlas_pipeline,
            &clustered_light_pipeline,
            &stencil_shadow_pipeline,
            &lens_flare_pipeline,
            &spray_mist_pipeline,
            &rain_pipeline,
            &dust_pipeline,
            &billboard_fx_pipeline,
            &blood_pipeline,
            &fog_particle_pipeline,
            &screen_fog_pipeline,
        );

        let shadow_bilateral_bind_group = shadow_blur_pipeline.create_bilateral_bind_group(
            &device,
            &textures.shadow_mask_view,
            &depth_sample_view,
            &buffers.camera_buffer,
        );

        let (fog_bind_group, post_bind_group_fog, post_bind_group_direct) =
            Self::create_compute_bind_groups(
                &device,
                &fog_pipeline,
                &post_pipeline,
                &buffers.fog_buffer,
                &buffers.camera_buffer,
                &buffers.spotlight_buffer,
                &buffers.post_buffer,
                &depth_sample_view,
                &hdr_color_view,
                &fog_color_view,
                &textures.shadow_depth_view,
                &textures.fog_noise_view,
                &textures.fog_noise_sampler,
                &ldr_output_view,
                &prev_frame_view,
                &buffers.cluster_uniform_buffer,
                &buffers.cluster_lights_buffer,
                &buffers.cluster_grid_buffer,
                &buffers.cluster_light_indices_buffer,
                &buffers.shadow_atlas_uniform_buffer,
                &textures.dummy_depth_view,
            );

        let defaults = create_default_samplers_and_textures(&device, &queue, &geometry_pipeline);

        let mut ctx = Self {
            instance,
            adapter,
            device,
            queue,
            config,
            depth_format: scene_depth_format,
            hdr_format: Self::HDR_FORMAT,
            output_format: Self::OUTPUT_FORMAT,
            depth_texture,
            depth_view,
            depth_sample_view,
            hdr_color_texture,
            hdr_color_view,
            gtao_resources: RwLock::new(None),
            fog_color_texture,
            fog_color_view,
            ldr_output_texture,
            ldr_output_view,
            prev_frame_texture,
            prev_frame_view,
            water_refraction_target: RwLock::new(None),
            water_utility_textures,
            geometry_pipeline,
            msaa_resolve_pipeline,
            msaa_resources: RwLock::new(None),
            msaa4x_supported,
            msaa8x_supported,
            msaa_sample_count: std::sync::atomic::AtomicU32::new(1),
            skeletal_pipeline,
            debug_line_pipeline,
            fog_pipeline,
            screen_fog_pipeline,
            fog_particle_pipeline,
            spotlight_shadow_pipeline,
            pcss_shadow_pipeline,
            shadow_atlas_pipeline,
            clustered_light_pipeline,
            stencil_shadow_pipeline,
            shadow_blur_pipeline,
            lens_flare_pipeline,
            spray_mist_pipeline,
            water_pipeline,
            forest_water_pipeline,
            toluca_water_pipeline,
            indoor_water_pipeline,
            boatmask_pipeline,
            mirror_pipeline,
            dust_pipeline,
            billboard_fx_pipeline,
            rain_pipeline,
            blood_pipeline,
            gtao_pipeline,
            smaa_pipeline,
            smaa_resources: RwLock::new(None),
            hdr_output_pipeline,
            hdr_output_resources: RwLock::new(None),
            post_pipeline,
            camera_buffer: buffers.camera_buffer,
            water_camera_buffer: buffers.water_camera_buffer,
            mirror_camera_buffer: buffers.mirror_camera_buffer,
            mirror_decal_camera_buffer: buffers.mirror_decal_camera_buffer,
            shifted_map_camera_buffer: buffers.shifted_map_camera_buffer,
            shifted_map_spotlight_buffer: buffers.shifted_map_spotlight_buffer,
            shifted_map_pcss_shadow_buffer: buffers.shifted_map_pcss_shadow_buffer,
            spotlight_buffer: buffers.spotlight_buffer,
            spotlight_shadow_buffer: buffers.spotlight_shadow_buffer,
            pcss_shadow_buffer: buffers.pcss_shadow_buffer,
            shadow_atlas_uniform_buffer: buffers.shadow_atlas_uniform_buffer,
            shadow_atlas_pass_buffer: buffers.shadow_atlas_pass_buffer,
            cluster_uniform_buffer: buffers.cluster_uniform_buffer,
            cluster_lights_buffer: buffers.cluster_lights_buffer,
            cluster_aabbs_buffer: buffers.cluster_aabbs_buffer,
            cluster_grid_buffer: buffers.cluster_grid_buffer,
            cluster_light_indices_buffer: buffers.cluster_light_indices_buffer,
            shadow_darken_buffer: buffers.shadow_darken_buffer,
            shadow_volume_buffer: buffers.shadow_volume_buffer,
            drop_shadow_buffer: buffers.drop_shadow_buffer,
            lens_flare_buffer: buffers.lens_flare_buffer,
            lighthouse_beacon_buffer: buffers.lighthouse_beacon_buffer,
            spray_mist_buffer: buffers.spray_mist_buffer,
            dust_buffer: buffers.dust_buffer,
            billboard_fx_additive_buffer: buffers.billboard_fx_additive_buffer,
            billboard_fx_alpha_buffer: buffers.billboard_fx_alpha_buffer,
            rain_uniform_buffer: buffers.rain_uniform_buffer,
            rain_instance_buffer: buffers.rain_instance_buffer,
            blood_buffer: buffers.blood_buffer,
            fog_buffer: buffers.fog_buffer,
            fog_particle_buffer: buffers.fog_particle_buffer,
            post_buffer: buffers.post_buffer,
            debug_line_buffer: buffers.debug_line_buffer,
            shadow_depth_texture: textures.shadow_depth_texture,
            shadow_depth_view: textures.shadow_depth_view,
            dummy_depth_texture: textures.dummy_depth_texture,
            dummy_depth_view: textures.dummy_depth_view,
            dummy_hdr_color_texture: textures.dummy_hdr_color_texture,
            dummy_hdr_color_view: textures.dummy_hdr_color_view,
            pcss_shadow_target: RwLock::new(None),
            shadow_atlas_target: RwLock::new(None),
            stencil_depth_texture: textures.stencil_depth_texture,
            stencil_depth_view: textures.stencil_depth_view,
            shadow_mask_texture: textures.shadow_mask_texture,
            shadow_mask_view: textures.shadow_mask_view,
            shadow_mask_bind_group: textures.shadow_mask_bind_group,
            screen_shadow_texture: textures.screen_shadow_texture,
            screen_shadow_view: textures.screen_shadow_view,
            dummy_shadow_mask_texture: textures.dummy_shadow_mask_texture,
            dummy_shadow_mask_view: textures.dummy_shadow_mask_view,
            shadow_bilateral_bind_group,
            fog_noise_texture: textures.fog_noise_texture,
            fog_noise_view: textures.fog_noise_view,
            fog_noise_sampler: textures.fog_noise_sampler,
            lens_flare_texture: textures.lens_flare_texture,
            lens_flare_view: textures.lens_flare_view,
            lighthouse_beacon_texture: textures.lighthouse_beacon_texture,
            lighthouse_beacon_view: textures.lighthouse_beacon_view,
            spray_mist_texture: textures.spray_mist_texture,
            spray_mist_view: textures.spray_mist_view,
            dust_texture: textures.dust_texture,
            dust_view: textures.dust_view,
            blood_texture: textures.blood_texture,
            blood_view: textures.blood_view,
            specular_sphere_texture: textures.specular_sphere_texture,
            specular_sphere_view: textures.specular_sphere_view,
            specular_sphere_sampler: textures.specular_sphere_sampler,
            geometry_bind_group: RwLock::new(bind_groups.geometry_bind_group),
            water_geometry_bind_group: RwLock::new(bind_groups.water_geometry_bind_group),
            mirror_geometry_bind_group: RwLock::new(bind_groups.mirror_geometry_bind_group),
            mirror_decal_geometry_bind_group: RwLock::new(
                bind_groups.mirror_decal_geometry_bind_group,
            ),
            shifted_map_geometry_bind_group: RwLock::new(
                bind_groups.shifted_map_geometry_bind_group,
            ),
            spotlight_shadow_bind_group: bind_groups.spotlight_shadow_bind_group,
            pcss_shadow_bind_group: bind_groups.pcss_shadow_bind_group,
            shadow_atlas_dynamic_bind_group: bind_groups.shadow_atlas_dynamic_bind_group,
            clustered_compute_bind_group: bind_groups.clustered_compute_bind_group,
            shadow_darken_bind_group: bind_groups.shadow_darken_bind_group,
            lens_flare_bind_group: bind_groups.lens_flare_bind_group,
            lighthouse_beacon_bind_group: bind_groups.lighthouse_beacon_bind_group,
            spray_mist_bind_group: bind_groups.spray_mist_bind_group,
            dust_bind_group: bind_groups.dust_bind_group,
            mirror_dust_bind_group: bind_groups.mirror_dust_bind_group,
            billboard_fx_bind_groups: bind_groups.billboard_fx_bind_groups,
            mirror_billboard_fx_bind_groups: bind_groups.mirror_billboard_fx_bind_groups,
            rain_bind_group: bind_groups.rain_bind_group,
            blood_bind_group: bind_groups.blood_bind_group,
            mirror_blood_bind_group: bind_groups.mirror_blood_bind_group,
            fog_particle_bind_group: bind_groups.fog_particle_bind_group,
            mirror_fog_particle_bind_group: bind_groups.mirror_fog_particle_bind_group,
            screen_fog_bind_group: bind_groups.screen_fog_bind_group,
            fog_bind_group: RwLock::new(Arc::new(fog_bind_group)),
            post_bind_group_fog,
            post_bind_group_direct,
            skeletal_light_buffers: bind_groups.skeletal_light_buffers,
            skeletal_light_bind_groups: RwLock::new(bind_groups.skeletal_light_bind_groups),
            skeletal_light_active_slots: std::sync::atomic::AtomicUsize::new(0),
            skeletal_bone_buffers: bind_groups.skeletal_bone_buffers,
            skeletal_bone_bind_groups: bind_groups.skeletal_bone_bind_groups,
            skeletal_transparent_index_buffer: bind_groups.skeletal_transparent_index_buffer,
            skeletal_reflection_transparent_index_buffer: bind_groups
                .skeletal_reflection_transparent_index_buffer,
            skeletal_transparent_sort_pool: std::sync::Mutex::new(
                crate::scene::skeletal_pass::SkeletalTransparentSortPool::default(),
            ),
            last_spotlight_uniforms: std::sync::Mutex::new(
                crate::light::SpotlightUniforms::default(),
            ),
            gameplay_char_light_pool: std::sync::Mutex::new(None),
            jms_gun_light: std::sync::atomic::AtomicU32::new(0.0_f32.to_bits()),
            filter_retain_frozen: std::sync::atomic::AtomicBool::new(false),
            prev_frame_motion_blur_active: std::sync::atomic::AtomicBool::new(false),
            prev_frame_retain_capture_pending: std::sync::atomic::AtomicBool::new(false),
            prev_frame_valid: std::sync::atomic::AtomicBool::new(false),
            post_updated_this_frame: std::sync::atomic::AtomicBool::new(false),
            fog_particle_count: std::sync::atomic::AtomicU32::new(0),
            screen_fog_active: std::sync::atomic::AtomicBool::new(false),
            shadow_volume_vertex_count: std::sync::atomic::AtomicU32::new(0),
            drop_shadow_vertex_count: std::sync::atomic::AtomicU32::new(0),
            lens_flare_quad_count: std::sync::atomic::AtomicU32::new(0),
            lighthouse_beacon_active: std::sync::atomic::AtomicBool::new(false),
            spray_mist_particle_count: std::sync::atomic::AtomicU32::new(0),
            dust_particle_count: std::sync::atomic::AtomicU32::new(0),
            billboard_fx_batches: std::sync::Mutex::new(effects::FxDrawBatches::default()),
            rain_segment_count: std::sync::atomic::AtomicU32::new(0),
            blood_quad_count: std::sync::atomic::AtomicU32::new(0),
            blood_subtractive_mode: std::sync::atomic::AtomicBool::new(true),
            pcss_enabled: std::sync::atomic::AtomicBool::new(false),
            pcss_skip_player_mesh: std::sync::atomic::AtomicBool::new(false),
            clustered_lighting_enabled: std::sync::atomic::AtomicBool::new(false),
            cluster_aabbs_dirty: std::sync::atomic::AtomicBool::new(true),
            clustered_light_count: std::sync::atomic::AtomicU32::new(0),
            atlas_hero_slot_is_primary: std::sync::atomic::AtomicBool::new(false),
            clustered_lights_scratch: std::sync::Mutex::new(Vec::new()),
            last_atlas_pass_items: std::sync::Mutex::new(Vec::new()),
            last_cluster_frustum_key: std::sync::Mutex::new([0; 6]),
            lake_water_enabled: std::sync::atomic::AtomicBool::new(false),
            forest_water_enabled: std::sync::atomic::AtomicBool::new(false),
            toluca_water_enabled: std::sync::atomic::AtomicBool::new(false),
            indoor_water_enabled: std::sync::atomic::AtomicBool::new(false),
            boatmask_enabled: std::sync::atomic::AtomicBool::new(false),
            water_reflection_pass_enabled: std::sync::atomic::AtomicBool::new(false),
            volumetric_god_rays_enabled: std::sync::atomic::AtomicBool::new(false),
            contact_gtao_enabled: std::sync::atomic::AtomicBool::new(false),
            smaa_quality: std::sync::atomic::AtomicU8::new(post::SmaaQuality::Off as u8),
            hdr_output_enabled: std::sync::atomic::AtomicBool::new(false),
            soft_shadow_blur_enabled: std::sync::atomic::AtomicBool::new(true),
            depth_aware_shadow_blur: std::sync::atomic::AtomicBool::new(false),
            drop_shadow_blur_enabled: std::sync::atomic::AtomicBool::new(false),
            screen_shadow_dirty: std::sync::atomic::AtomicBool::new(false),
            last_shadow_blur_opacity: std::sync::atomic::AtomicU32::new(
                ((shadow::PS2_DEFAULT_ROOM_SHADOW_COLOR as f32) / 128.0).to_bits(),
            ),
            shadow_composite_mode: std::sync::atomic::AtomicU8::new(1),
            shadow_draw_order: std::sync::atomic::AtomicU8::new(
                shadow::ShadowDrawOrder::CharacterBeforeShadow as u8,
            ),
            clear_color_rgba: std::sync::atomic::AtomicU32::new(u32::from_le_bytes(
                post::PS2_DEFAULT_NIGHT_CLEAR_RGBA,
            )),
            lens_flare_smoother: std::sync::Mutex::new(effects::LensFlareSmoother::default()),
            last_shadow_view_proj: std::sync::Mutex::new(buffers.initial_shadow_vp),
            last_pcss_view_proj: std::sync::Mutex::new(buffers.initial_pcss_vp),
            last_pcss_params: std::sync::Mutex::new(buffers.initial_pcss_params),
            last_camera_uniforms: std::sync::Mutex::new(pipeline::CameraUniforms::default()),
            planar_mirror: std::sync::Mutex::new(None),
            map_visibility_filter: std::sync::Mutex::new(None),
            room_translations: std::sync::Mutex::new(Vec::new()),
            shifted_map_extra_slots: RwLock::new(Vec::new()),
            active_shifted_map_bgs: RwLock::new(Vec::new()),
            mirror_glass_overlay_enabled: std::sync::atomic::AtomicBool::new(false),
            water_plane_height_mm: std::sync::atomic::AtomicU32::new(
                crate::water::DEFAULT_WATER_HEIGHT_MM.to_bits(),
            ),
            default_sampler: defaults.default_sampler,
            clamp_sampler: defaults.clamp_sampler,
            repeat_u_clamp_v_sampler: defaults.repeat_u_clamp_v_sampler,
            clamp_u_repeat_v_sampler: defaults.clamp_u_repeat_v_sampler,
            bilinear_repeat_sampler: defaults.bilinear_repeat_sampler,
            bilinear_clamp_sampler: defaults.bilinear_clamp_sampler,
            bilinear_repeat_u_clamp_v_sampler: defaults.bilinear_repeat_u_clamp_v_sampler,
            bilinear_clamp_u_repeat_v_sampler: defaults.bilinear_clamp_u_repeat_v_sampler,
            default_view: defaults.default_view,
            default_normal_view: defaults.default_normal_view,
            default_texture_bind_group: defaults.default_texture_bind_group,
        };
        ctx.upload_billboard_fx_texture(
            effects::FxTextureSlot::SolidWhite,
            &[255, 255, 255, 255],
            1,
            1,
        );
        ctx
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::Ordering;

    #[test]
    fn headless_render_context_defaults_to_strict_vanilla_ps2() {
        let Some(ctx) = RenderContext::new_headless(RendererConfig::default()) else {
            return;
        };
        assert!(
            !ctx.pcss_enabled.load(Ordering::Relaxed),
            "pcss_enabled must default to false for strict Vanilla PS2 parity"
        );
        assert!(
            !ctx.clustered_lighting_enabled.load(Ordering::Relaxed),
            "clustered_lighting_enabled must default to false for strict Vanilla PS2 parity"
        );
        assert!(
            !ctx.volumetric_god_rays_enabled.load(Ordering::Relaxed),
            "volumetric_god_rays_enabled must default to false for strict Vanilla PS2 parity"
        );
        assert!(
            !ctx.contact_gtao_enabled.load(Ordering::Relaxed),
            "contact_gtao_enabled must default to false for strict Vanilla PS2 parity"
        );
        assert_eq!(
            ctx.smaa_quality(),
            crate::post::SmaaQuality::Off,
            "smaa_quality must default to Off for strict Vanilla PS2 parity"
        );
        assert_eq!(
            ctx.msaa_sample_count(),
            1,
            "msaa_sample_count must default to 1 for strict Vanilla PS2 parity"
        );
        assert!(
            !ctx.is_msaa_allocated(),
            "MSAA targets must remain unallocated (0 VRAM) when sample_count == 1"
        );
        assert!(
            !ctx.is_hdr_output_enabled(),
            "hdr_output_enabled must default to false for strict Vanilla PS2 parity"
        );
        assert!(!ctx.lake_water_enabled.load(Ordering::Relaxed));
        assert!(!ctx.water_reflection_pass_enabled.load(Ordering::Relaxed));
    }
}
