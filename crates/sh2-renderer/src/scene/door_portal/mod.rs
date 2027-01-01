//! Phase 3 stenciled doorway portal render pass (`native-upgrade`, `SH2-515`).
//!
//! Renders an adjacent preloaded indoor room strictly inside a verified doorway opening quad
//! using a generalized rigid `Mat4` [`RigidRoomTransform`] and blended [`FogUniforms`].
//! Compatible with `SH2-510` lazy `mirror_stencil_depth`: allocates **zero** GPU pipelines,
//! buffers, or `Depth24PlusStencil8` targets when disabled or when no verified portal is active.

mod pipelines;

use std::sync::Arc;

use sh2_assets::formats::map::BatchGroup;
use sh2_core::events::stageparts::MapPartVisibilityFilter;

use crate::context::targets::MirrorStencilDepthTarget;
use crate::fog::FogUniforms;
use crate::gpu_map::GpuMap;
use crate::{RenderContext, RigidRoomTransform};

use pipelines::{DoorPortalGpuPipelines, PortalQuadVertex};

/// Active frame specification for rendering an adjacent indoor room strictly inside a verified
/// doorway opening quad (`SH2-515`).
#[derive(Clone)]
pub struct DoorPortalDrawSpec {
    /// World-space doorway quad corners `[bl, br, tr, tl]` in the source room (PS2 mm).
    pub quad_vertices: [[f32; 3]; 4],
    /// Rigid `Mat4` transform aligning destination room geometry into the source doorway frame.
    pub dest_to_source: RigidRoomTransform,
    /// Preloaded adjacent room GPU geometry.
    pub dest_map: Arc<GpuMap>,
    /// Per-material texture bind groups for `dest_map`.
    pub dest_texture_bind_groups: Vec<Arc<wgpu::BindGroup>>,
    /// Optional `stageparts` / `EvDispControlModelExec` visibility filter for `dest_map` so
    /// hidden destination batches never leak through the portal opening.
    pub vis_filter: Option<MapPartVisibilityFilter>,
    /// Portal-scoped fog uniform buffer contents.
    ///
    /// Note: `geometry.wgsl`'s `fs_opaque` and `fs_main` do **not** read `fog.*` (depth fog is
    /// composited post-Pass-1 by `FogComputePipeline` onto `hdr_color_view`; only
    /// `fs_transparent_fogged` reads `fog.*` directly). Opaque/decal portal pixels therefore
    /// inherit the frame's blended Pass-2 depth fog uniforms rather than being individually
    /// fogged by `dest_fog`.
    pub dest_fog: FogUniforms,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PortalGeoBgKey {
    has_shadow_atlas: bool,
    width: u32,
    height: u32,
}

/// Lazily initialized GPU state stored on [`RenderContext::door_portal`].
pub(crate) struct DoorPortalLazyResources {
    pub(self) pipelines: DoorPortalGpuPipelines,
    pub(self) stencil_depth: Option<MirrorStencilDepthTarget>,
    pub(self) cached_geo_bg: Option<(PortalGeoBgKey, wgpu::BindGroup)>,
    pub(self) active_spec: Option<DoorPortalDrawSpec>,
    pub(self) uploaded_quad: Option<[[f32; 3]; 4]>,
}

impl RenderContext {
    /// Returns `true` when lazy Phase 3 doorway portal GPU resources are currently allocated.
    #[must_use]
    pub fn is_door_portal_allocated(&self) -> bool {
        self.door_portal.lock().is_ok_and(|g| g.is_some())
    }

    /// Returns `true` when the lazy Phase 3 doorway portal `Depth24PlusStencil8` target is
    /// currently allocated in VRAM (`SH2-510` / `SH2-515`).
    #[must_use]
    pub fn is_door_portal_stencil_depth_allocated(&self) -> bool {
        self.door_portal
            .lock()
            .is_ok_and(|g| g.as_ref().is_some_and(|r| r.stencil_depth.is_some()))
    }

    /// Installs or clears the active Phase 3 doorway portal specification.
    ///
    /// Passing `None` releases any lazily allocated `Depth24PlusStencil8` target immediately and
    /// drops the entire portal bundle when clearing (`0` extra VRAM while idle/disabled).
    pub fn set_door_portal(&self, spec: Option<DoorPortalDrawSpec>) {
        let Ok(mut guard) = self.door_portal.lock() else {
            return;
        };
        let Some(new_spec) = spec else {
            *guard = None;
            return;
        };
        let state = guard.get_or_insert_with(|| DoorPortalLazyResources {
            pipelines: DoorPortalGpuPipelines::new(
                &self.device,
                &self.geometry_pipeline,
                self.hdr_format,
                self.depth_format,
                self.msaa4x_supported,
                self.msaa8x_supported,
                self.pipeline_cache.as_deref(),
            ),
            stencil_depth: None,
            cached_geo_bg: None,
            active_spec: None,
            uploaded_quad: None,
        });
        if state.uploaded_quad != Some(new_spec.quad_vertices) {
            let verts = new_spec
                .quad_vertices
                .map(|position| PortalQuadVertex { position });
            self.queue.write_buffer(
                &state.pipelines.quad_vertex_buffer,
                0,
                bytemuck::cast_slice(&verts),
            );
            state.uploaded_quad = Some(new_spec.quad_vertices);
        }
        state.active_spec = Some(new_spec);
    }

    /// Immediately drops all lazily allocated doorway portal GPU resources (`0` extra VRAM).
    pub fn clear_door_portal_targets(&self) {
        if let Ok(mut guard) = self.door_portal.lock() {
            *guard = None;
        }
    }

    /// Invalidates the cached portal geometry bind group (called when `shadow_atlas_target`
    /// is released so a subsequent reallocation never reuses a stale `TextureView`).
    pub(crate) fn invalidate_door_portal_geo_bg(&self) {
        if let Ok(mut guard) = self.door_portal.lock() {
            if let Some(ref mut state) = *guard {
                state.cached_geo_bg = None;
            }
        }
    }

    /// Encodes Pass 0e (Stenciled Doorway Portal Pass) strictly inside `quad_vertices` using the
    /// destination room's rigid `Mat4` transform and blended `FogUniforms`.
    ///
    /// Returns `true` when the portal pass executed (so Pass 1 preserves `hdr_color_view` with
    /// `LoadOp::Load` and primes portal-plane depth before drawing the source room).
    pub(super) fn encode_door_portal_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        preserve_existing_hdr: bool,
    ) -> bool {
        let Ok(mut guard) = self.door_portal.lock() else {
            return false;
        };
        let Some(ref mut state) = *guard else {
            return false;
        };
        let Some(spec) = state.active_spec.clone() else {
            state.stencil_depth = None;
            return false;
        };

        let (Ok(cam), Ok(spot), Ok(pcss_vp_arr), Ok(pcss_params)) = (
            self.last_camera_uniforms.lock(),
            self.last_spotlight_uniforms.lock(),
            self.last_pcss_view_proj.lock(),
            self.last_pcss_params.lock(),
        ) else {
            return false;
        };
        let portal_cam = spec.dest_to_source.apply_to_camera(&cam);
        let portal_spot = spec.dest_to_source.apply_to_spotlight(&spot);
        let portal_pcss = spec
            .dest_to_source
            .apply_to_pcss(glam::Mat4::from_cols_array_2d(&pcss_vp_arr), *pcss_params);

        self.queue.write_buffer(
            &state.pipelines.camera_buffer,
            0,
            bytemuck::bytes_of(&portal_cam),
        );
        self.queue.write_buffer(
            &state.pipelines.spotlight_buffer,
            0,
            bytemuck::bytes_of(&portal_spot),
        );
        self.queue.write_buffer(
            &state.pipelines.pcss_shadow_buffer,
            0,
            bytemuck::bytes_of(&portal_pcss),
        );
        self.queue.write_buffer(
            &state.pipelines.fog_buffer,
            0,
            bytemuck::bytes_of(&spec.dest_fog),
        );

        let width = self.config.width.max(1);
        let height = self.config.height.max(1);
        if state
            .stencil_depth
            .as_ref()
            .is_none_or(|t| t.width != width || t.height != height)
        {
            state.stencil_depth = Some(Self::create_mirror_stencil_depth_target(
                &self.device,
                width,
                height,
            ));
        }
        let stencil_view = &state
            .stencil_depth
            .as_ref()
            .expect("door portal stencil depth initialized")
            .view;

        let shadow_guard = self.shadow_atlas_target.read().ok();
        let atlas_target = shadow_guard.as_deref().and_then(|g| g.as_ref());
        let bg_key = PortalGeoBgKey {
            has_shadow_atlas: atlas_target.is_some(),
            width,
            height,
        };
        if state
            .cached_geo_bg
            .as_ref()
            .is_none_or(|(k, _)| *k != bg_key)
        {
            let atlas_view = atlas_target.map_or(&self.dummy_depth_view, |t| &t.view);
            let bg = Self::create_geometry_bind_group_with_views(
                &self.device,
                &self.geometry_pipeline,
                "Door Portal Geometry Bind Group (SH2-515)",
                &state.pipelines.camera_buffer,
                &state.pipelines.spotlight_buffer,
                &state.pipelines.pcss_shadow_buffer,
                &self.shadow_depth_view,
                &self.specular_sphere_view,
                &self.specular_sphere_sampler,
                &state.pipelines.fog_buffer,
                &self.cluster_uniform_buffer,
                &self.cluster_lights_buffer,
                &self.cluster_grid_buffer,
                &self.shadow_atlas_uniform_buffer,
                atlas_view,
                &self.cluster_light_indices_buffer,
                &self.screen_shadow_view,
            );
            state.cached_geo_bg = Some((bg_key, bg));
        }
        let (_, portal_geo_bg) = state
            .cached_geo_bg
            .as_ref()
            .expect("door portal geometry bind group initialized");
        let main_geo_bg = self.geometry_bind_group();

        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Stenciled Doorway Portal Pass (SH2-515)"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.hdr_color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if preserve_existing_hdr {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(self.room_clear_color())
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: stencil_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(0),
                    store: wgpu::StoreOp::Discard,
                }),
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });

        rpass.set_stencil_reference(1);
        rpass.set_pipeline(&state.pipelines.stencil_mask_pipeline);
        rpass.set_bind_group(0, &*main_geo_bg, &[0]);
        rpass.set_vertex_buffer(0, state.pipelines.quad_vertex_buffer.slice(..));
        rpass.set_index_buffer(
            state.pipelines.quad_index_buffer.slice(..),
            wgpu::IndexFormat::Uint32,
        );
        rpass.draw_indexed(0..6, 0, 0..1);

        let tex_bgs = (!spec.dest_texture_bind_groups.is_empty())
            .then_some(spec.dest_texture_bind_groups.as_slice());
        let vis_filter = spec.vis_filter.as_ref();
        self.draw_map_batches_for_group_with_camera(
            &mut rpass,
            &spec.dest_map,
            tex_bgs,
            BatchGroup::Opaque,
            &state.pipelines.opaque_pipeline,
            portal_geo_bg,
            vis_filter,
            None,
        );
        self.draw_map_batches_for_group_with_camera(
            &mut rpass,
            &spec.dest_map,
            tex_bgs,
            BatchGroup::Decal,
            &state.pipelines.decal_pipeline,
            portal_geo_bg,
            vis_filter,
            None,
        );
        self.draw_map_batches_for_group_with_camera(
            &mut rpass,
            &spec.dest_map,
            tex_bgs,
            BatchGroup::Transparent,
            &state.pipelines.transparent_pipeline,
            portal_geo_bg,
            vis_filter,
            None,
        );
        true
    }

    /// Primes doorway portal-plane depth inside Pass 1 (`sample_count = 1`, `4`, or `8`) so
    /// pixels inside an open doorway retain the portal room color written by Pass 0e while the
    /// surrounding room wall remains intact (`SH2-151` pattern).
    pub(super) fn prime_door_portal_depth<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        main_geo_bg: &'a wgpu::BindGroup,
        sample_count: u32,
    ) {
        let Ok(guard) = self.door_portal.lock() else {
            return;
        };
        let Some(ref state) = *guard else {
            return;
        };
        if state.active_spec.is_none() {
            return;
        }
        let pipe = if sample_count > 1 {
            let Some(msaa_pipe) = state.pipelines.depth_write_msaa_pipeline(sample_count) else {
                return;
            };
            msaa_pipe
        } else {
            &state.pipelines.depth_write_pipeline
        };
        rpass.set_pipeline(pipe);
        rpass.set_bind_group(0, main_geo_bg, &[0]);
        rpass.set_vertex_buffer(0, state.pipelines.quad_vertex_buffer.slice(..));
        rpass.set_index_buffer(
            state.pipelines.quad_index_buffer.slice(..),
            wgpu::IndexFormat::Uint32,
        );
        rpass.draw_indexed(0..6, 0, 0..1);
    }
}

#[cfg(test)]
mod tests;
