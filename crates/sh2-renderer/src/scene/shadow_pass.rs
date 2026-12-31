//! Pass 1.5 (two-pass stencil shadow volumes + soft/bilateral blur) and Pass 1.5b (single-hit
//! floor drop shadows) encoding (`SLUS_202.28` `sh2gfw_ShadowControl_Main` `0x00176ac0`,
//! `Draw_Character_And_Shadow` `0x001a0500`, `sh2shd_exe_drop_shadow` `0x001a4890`).
//!
//! All shadow passes test directly against the unified Pass 1 scene depth-stencil buffer
//! (`self.depth_view`, `SH2-444`) with zero duplicate opaque-only depth prepasses.
//!
//! When `enable_fog && !shadow_before_character` (normal 1:1 PS2 `Check_DrawOrder ==
//! CharacterBeforeShadow`), this pass runs **after** [`crate::fog::FogComputePipeline`] and
//! composites directly onto `fog_color_view` so shadows darken the already-fogged framebuffer
//! identically to PS2 VU1/GS hardware fog + `sh2gfw_ShadowControl_Main` (`SH2-442`). When
//! `!enable_fog` or `shadow_before_character` (`0x000a007d` / `0x00090016`), it runs on
//! `hdr_color_view` prior to Pass 1.6 deferred characters.

use crate::RenderContext;

/// Per-frame shadow-pass dispatch state shared between [`RenderContext::encode_scene_multi_map_with_debug_lines`]
/// and [`RenderContext::dispatch_compute_passes`].
#[derive(Debug, Clone, Copy)]
pub(super) struct ShadowPassDispatch {
    /// `true` when `enable_fog && !shadow_before_character` (Pass 1.5/1.5b composites onto
    /// `fog_color_view` after `FogComputePipeline`, matching PS2 `0x001a0500`).
    pub shadow_after_fog: bool,
    /// `true` when extruded `.kg1`/`.kg2` stencil shadow volumes are active this frame.
    pub stencil_active: bool,
    /// Active vertex count in `self.shadow_volume_buffer`.
    pub stencil_verts: u32,
    /// `true` when `Check_DrawOrder` (`0x001a08a0`) returned `ShadowBeforeCharacter`.
    #[allow(dead_code)]
    pub shadow_before_character: bool,
}

impl RenderContext {
    /// Computes and uploads [`crate::light::ClusterGridUniforms`] into `cluster_uniform_buffer`
    /// ahead of Pass 0a (`SH2-330`), returning `Some(rebuild_aabbs)` when the cull pass should run.
    pub(super) fn prepare_cluster_grid_uniforms(&self) -> Option<bool> {
        let light_count = self
            .clustered_light_count
            .load(std::sync::atomic::Ordering::Relaxed);
        let cam = self.last_camera_uniforms.lock().ok()?;
        let vp = glam::Mat4::from_cols_array_2d(&cam.view_proj);
        let inv_proj = glam::Mat4::from_cols_array_2d(&cam.inv_proj);
        let view = inv_proj * vp;
        let near_h = inv_proj * glam::Vec4::new(0.0, 0.0, 1.0, 1.0);
        let far_h = inv_proj * glam::Vec4::new(0.0, 0.0, 0.0, 1.0);
        let z_near = if near_h.w.abs() > 1e-6 {
            (near_h.z / near_h.w).abs().max(1.0)
        } else {
            25.0
        };
        let z_far = if far_h.w.abs() > 1e-6 {
            (far_h.z / far_h.w).abs().max(z_near + 100.0)
        } else {
            50_000.0
        };
        let frustum_key = [
            self.config.width.max(1),
            self.config.height.max(1),
            z_near.to_bits(),
            z_far.to_bits(),
            inv_proj.x_axis.x.to_bits(),
            inv_proj.y_axis.y.to_bits(),
        ];
        let mut rebuild_aabbs = self
            .cluster_aabbs_dirty
            .swap(false, std::sync::atomic::Ordering::Relaxed);
        if let Ok(mut key_guard) = self.last_cluster_frustum_key.lock() {
            if *key_guard != frustum_key {
                *key_guard = frustum_key;
                rebuild_aabbs = true;
            }
        }
        let cluster_u = crate::light::ClusterGridUniforms {
            view: view.to_cols_array_2d(),
            inv_proj: cam.inv_proj,
            screen_and_z: [
                self.config.width.max(1) as f32,
                self.config.height.max(1) as f32,
                z_near,
                z_far,
            ],
            counts: [
                light_count,
                1,
                crate::light::CLUSTER_GRID_X,
                crate::light::CLUSTER_GRID_Y,
            ],
        };
        self.queue.write_buffer(
            &self.cluster_uniform_buffer,
            0,
            bytemuck::bytes_of(&cluster_u),
        );
        Some(rebuild_aabbs)
    }

    /// Encodes Pass 1.5 (stencil shadow volumes + soft/bilateral blur) and Pass 1.5b (single-hit
    /// floor drop shadows) onto `target_color_view` (`&self.fog_color_view` when `shadow_after_fog`
    /// or `&self.hdr_color_view` otherwise) against the unified scene Z-buffer (`self.depth_view`,
    /// `SH2-444`), populating `self.screen_shadow_view` for Pass 2b decal/transparent/hair/blood
    /// cohesion (`SH2-442`).
    pub(super) fn encode_shadow_passes(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_color_view: &wgpu::TextureView,
        dispatch: ShadowPassDispatch,
    ) {
        let drop_verts = self
            .drop_shadow_vertex_count
            .load(std::sync::atomic::Ordering::Relaxed);
        let drop_active =
            drop_verts > 0 && !self.pcss_enabled.load(std::sync::atomic::Ordering::Relaxed);

        if dispatch.stencil_active {
            let geo_bg = self.geometry_bind_group();
            if self
                .soft_shadow_blur_enabled
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                let bilateral_ctx = self
                    .depth_aware_shadow_blur
                    .load(std::sync::atomic::Ordering::Relaxed)
                    .then(|| crate::shadow::BilateralSeparableCtx {
                        device: &self.device,
                        src_bind_group: &self.shadow_bilateral_bind_group,
                        depth_view: &self.depth_sample_view,
                        camera_buffer: &self.camera_buffer,
                        width: self.config.width,
                        height: self.config.height,
                    });
                self.stencil_shadow_pipeline.encode_soft_stencil_blur_pass(
                    encoder,
                    target_color_view,
                    &self.screen_shadow_view,
                    &self.depth_view,
                    &self.shadow_mask_view,
                    &self.shadow_mask_bind_group,
                    bilateral_ctx.as_ref(),
                    &self.shadow_blur_pipeline,
                    self.shadow_composite_mode(),
                    &geo_bg,
                    &self.shadow_darken_bind_group,
                    &self.shadow_volume_buffer,
                    dispatch.stencil_verts,
                );
            } else {
                self.stencil_shadow_pipeline.encode_stencil_volume_pass(
                    encoder,
                    target_color_view,
                    &self.screen_shadow_view,
                    &self.depth_view,
                    &geo_bg,
                    &self.shadow_darken_bind_group,
                    &self.shadow_volume_buffer,
                    dispatch.stencil_verts,
                );
            }
            self.screen_shadow_dirty
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }

        // 1.5b. Single-hit order-independent floor drop shadows (`SLUS_202.28` `0x001a4890`
        // GS `DATE=1, DATM=0`; SH2:EE `IDirect3DDevice8.cpp:2031-2052`, `SH2-423`, `SH2-444`).
        if drop_active {
            let bilateral_drop_ctx = (self
                .depth_aware_shadow_blur
                .load(std::sync::atomic::Ordering::Relaxed)
                && self
                    .drop_shadow_blur_enabled
                    .load(std::sync::atomic::Ordering::Relaxed))
            .then(|| crate::shadow::BilateralSeparableCtx {
                device: &self.device,
                src_bind_group: &self.shadow_bilateral_bind_group,
                depth_view: &self.depth_sample_view,
                camera_buffer: &self.camera_buffer,
                width: self.config.width,
                height: self.config.height,
            });
            let geo_bg = self.geometry_bind_group();
            self.stencil_shadow_pipeline.encode_drop_shadow_pass(
                encoder,
                target_color_view,
                &self.screen_shadow_view,
                dispatch.stencil_active,
                &self.depth_view,
                &self.shadow_mask_view,
                &self.shadow_mask_bind_group,
                bilateral_drop_ctx
                    .as_ref()
                    .map(|ctx| (&self.shadow_blur_pipeline, ctx)),
                &geo_bg,
                &self.shadow_darken_bind_group,
                &self.drop_shadow_buffer,
                drop_verts,
            );
            self.screen_shadow_dirty
                .store(true, std::sync::atomic::Ordering::Relaxed);
        } else if !dispatch.stencil_active
            && self
                .screen_shadow_dirty
                .swap(false, std::sync::atomic::Ordering::Relaxed)
        {
            // Clear stale Pass 1.5/1.5b shadow mask to `0.0` whenever shadows turn off or switch
            // to `NativePcss` so Pass 2b hair/decals/blood and Contact GTAO never read stale data (`SH2-442`).
            let _rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Clear Stale Screen Shadow Mask Pass (SH2-442)"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.screen_shadow_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
        }
    }
}
