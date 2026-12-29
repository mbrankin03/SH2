//! Pass 1.5 (two-pass stencil shadow volumes + soft/bilateral blur) and Pass 1.5b (single-hit
//! floor drop shadows) encoding (`SLUS_202.28` `sh2gfw_ShadowControl_Main` `0x00176ac0`,
//! `Draw_Character_And_Shadow` `0x001a0500`, `sh2shd_exe_drop_shadow` `0x001a4890`).
//!
//! When `enable_fog && !shadow_before_character` (normal 1:1 PS2 `Check_DrawOrder ==
//! CharacterBeforeShadow`), this pass runs **after** [`crate::fog::FogComputePipeline`] and
//! composites directly onto `fog_color_view` so shadows darken the already-fogged framebuffer
//! identically to PS2 VU1/GS hardware fog + `sh2gfw_ShadowControl_Main`. When `!enable_fog` or
//! `shadow_before_character` (`0x000a007d` / `0x00090016`), it runs on `hdr_color_view` prior to
//! Pass 1.6 deferred characters.

use sh2_core::events::stageparts::MapPartVisibilityFilter;

use crate::frustum::Frustum;
use crate::{MapDrawItem, RenderContext, SkeletalDrawItem};

/// Per-frame shadow-pass dispatch state shared between [`RenderContext::encode_scene_passes`]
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
    pub shadow_before_character: bool,
}

impl RenderContext {
    /// Encodes Pass 1.5 (stencil shadow volumes + soft/bilateral blur) and Pass 1.5b (single-hit
    /// floor drop shadows) onto `target_color_view` (`&self.fog_color_view` when `shadow_after_fog`
    /// or `&self.hdr_color_view` otherwise), populating `self.screen_shadow_view` for Pass 2b
    /// decal/transparent/hair/blood cohesion (`SH2-442`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_shadow_passes(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target_color_view: &wgpu::TextureView,
        dispatch: ShadowPassDispatch,
        maps: &[MapDrawItem<'_>],
        skeletal_meshes: &[SkeletalDrawItem<'_>],
        vis_filter: Option<&MapPartVisibilityFilter>,
        main_frustum: Option<&Frustum>,
    ) {
        let drop_verts = self
            .drop_shadow_vertex_count
            .load(std::sync::atomic::Ordering::Relaxed);
        let drop_active =
            drop_verts > 0 && !self.pcss_enabled.load(std::sync::atomic::Ordering::Relaxed);

        // Include opaque skeletal meshes in the stencil depth prepass whenever characters were
        // already rendered in Pass 1b (`!shadow_before_character`), matching the PS2/PC hardware
        // Z-buffer (`Draw_Character_And_Shadow` `0x001a0500`) so BG/actor shadows behind foreground
        // characters or FPS hands/weapons never bleed onto them (`SH2-406`).
        let shadow_skeletal: &[SkeletalDrawItem<'_>] = if dispatch.shadow_before_character {
            &[]
        } else {
            skeletal_meshes
        };

        if dispatch.stencil_active {
            let geo_bg = self.geometry_bind_group();
            if self
                .soft_shadow_blur_enabled
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                let bilateral_bg = if self
                    .depth_aware_shadow_blur
                    .load(std::sync::atomic::Ordering::Relaxed)
                {
                    Some(&self.shadow_bilateral_bind_group)
                } else {
                    None
                };
                self.stencil_shadow_pipeline
                    .encode_soft_stencil_blur_pass_multi(
                        encoder,
                        target_color_view,
                        &self.screen_shadow_view,
                        &self.stencil_depth_view,
                        &self.shadow_mask_view,
                        &self.shadow_mask_bind_group,
                        bilateral_bg,
                        &self.shadow_blur_pipeline,
                        self.shadow_composite_mode(),
                        &geo_bg,
                        &self.shadow_darken_bind_group,
                        maps,
                        shadow_skeletal,
                        &self.skeletal_bone_bind_groups,
                        vis_filter,
                        &self.shadow_volume_buffer,
                        dispatch.stencil_verts,
                        main_frustum,
                    );
            } else {
                self.stencil_shadow_pipeline
                    .encode_stencil_volume_pass_multi(
                        encoder,
                        target_color_view,
                        &self.screen_shadow_view,
                        &self.stencil_depth_view,
                        &geo_bg,
                        &self.shadow_darken_bind_group,
                        maps,
                        shadow_skeletal,
                        &self.skeletal_bone_bind_groups,
                        vis_filter,
                        &self.shadow_volume_buffer,
                        dispatch.stencil_verts,
                        main_frustum,
                    );
            }
            self.screen_shadow_dirty
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }

        // 1.5b. Single-hit order-independent floor drop shadows (`SLUS_202.28` `0x001a4890`
        // GS `DATE=1, DATM=0`; SH2:EE `IDirect3DDevice8.cpp:2031-2052`, `SH2-423`).
        if drop_active {
            let geo_bg = self.geometry_bind_group();
            self.stencil_shadow_pipeline.encode_drop_shadow_pass_multi(
                encoder,
                target_color_view,
                &self.screen_shadow_view,
                dispatch.stencil_active,
                &self.stencil_depth_view,
                &self.shadow_mask_view,
                &self.shadow_mask_bind_group,
                &geo_bg,
                &self.shadow_darken_bind_group,
                maps,
                shadow_skeletal,
                &self.skeletal_bone_bind_groups,
                vis_filter,
                &self.drop_shadow_buffer,
                drop_verts,
                main_frustum,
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
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
        }
    }
}
