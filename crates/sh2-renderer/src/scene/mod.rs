//! Scene render pass orchestration for [`RenderContext`]: shadow depth passes, planar water &
//! mirror reflections, main HDR geometry/skeletal/effects pass, stencil shadows, lens flares,
//! and compute fog/post-processing dispatch.

mod compute_pass;
mod main_pass;
mod mirror_pass;
mod msaa_pass;
pub(crate) mod skeletal_pass;
mod water_pass;

use std::sync::Arc;
use wgpu::util::DeviceExt;

use crate::frustum::Frustum;
use crate::gpu_map::GpuMap;
use crate::{RenderContext, SkeletalDrawItem};
use sh2_assets::formats::map::MapFile;

/// Borrowed static `.map` geometry paired with its per-material diffuse texture bind groups
/// for unified single-pass multi-tile outdoor scene rendering (`SH2-183`).
#[derive(Clone, Copy)]
pub struct MapDrawItem<'a> {
    /// Compiled static level geometry for a room or outdoor tile.
    pub gpu_map: &'a GpuMap,
    /// Per-material diffuse texture bind groups indexed by [`crate::GpuMapBatch::material_index`].
    pub texture_bind_groups: Option<&'a [Arc<wgpu::BindGroup>]>,
}

impl<'a> MapDrawItem<'a> {
    /// Creates a [`MapDrawItem`] pairing `gpu_map` with optional per-material texture bind groups.
    #[inline]
    #[must_use]
    pub const fn new(
        gpu_map: &'a GpuMap,
        texture_bind_groups: Option<&'a [Arc<wgpu::BindGroup>]>,
    ) -> Self {
        Self {
            gpu_map,
            texture_bind_groups,
        }
    }
}

impl RenderContext {
    /// Render a pre-compiled `GpuMap` room into the framebuffers and run the compute passes.
    pub fn render_gpu_map(&self, gpu_map: &GpuMap) {
        self.render_scene(Some(gpu_map), None, &[]);
    }

    /// Convenience method for rendering directly from `MapFile`, compiling to `GpuMap`.
    pub fn render_map(&self, map: &MapFile) {
        let gpu_map = GpuMap::from_map(&self.device, map);
        self.render_gpu_map(&gpu_map);
    }

    /// Renders static world level map batches and dynamic animated skeletal meshes in a unified pass.
    pub fn render_scene(
        &self,
        gpu_map: Option<&GpuMap>,
        map_texture_bind_groups: Option<&[Arc<wgpu::BindGroup>]>,
        skeletal_meshes: &[SkeletalDrawItem],
    ) {
        self.render_scene_with_debug_lines(gpu_map, map_texture_bind_groups, skeletal_meshes, &[]);
    }

    /// Encodes static world level map batches and dynamic animated skeletal meshes into an
    /// existing `CommandEncoder` without submitting (`SH2-182`).
    pub fn encode_scene(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu_map: Option<&GpuMap>,
        map_texture_bind_groups: Option<&[Arc<wgpu::BindGroup>]>,
        skeletal_meshes: &[SkeletalDrawItem],
    ) {
        self.encode_scene_with_debug_lines(
            encoder,
            gpu_map,
            map_texture_bind_groups,
            skeletal_meshes,
            &[],
        );
    }

    /// Renders static world level map batches, dynamic animated skeletal meshes, and 3D debug lines
    /// (skeleton joints, wireframe overlays, bounding boxes) in a unified pass and submits once.
    pub fn render_scene_with_debug_lines(
        &self,
        gpu_map: Option<&GpuMap>,
        map_texture_bind_groups: Option<&[Arc<wgpu::BindGroup>]>,
        skeletal_meshes: &[SkeletalDrawItem],
        debug_lines: &[sh2_debug::DebugLineVertex],
    ) {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Scene Render Encoder"),
            });
        self.encode_scene_with_debug_lines(
            &mut encoder,
            gpu_map,
            map_texture_bind_groups,
            skeletal_meshes,
            debug_lines,
        );
        self.queue.submit(std::iter::once(encoder.finish()));
    }

    /// Encodes all 3D scene passes (spotlight & PCSS shadows, water & planar mirror reflections,
    /// main geometry/skeletal/effects pass, stencil shadows, lens flares, fog, and post-processing)
    /// into a single `CommandEncoder` without submitting (`SH2-182`).
    pub fn encode_scene_with_debug_lines(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        gpu_map: Option<&GpuMap>,
        map_texture_bind_groups: Option<&[Arc<wgpu::BindGroup>]>,
        skeletal_meshes: &[SkeletalDrawItem],
        debug_lines: &[sh2_debug::DebugLineVertex],
    ) {
        let single;
        let maps: &[MapDrawItem<'_>] = if let Some(map) = gpu_map {
            single = [MapDrawItem::new(map, map_texture_bind_groups)];
            &single
        } else {
            &[]
        };
        self.encode_scene_multi_map_with_debug_lines(encoder, maps, skeletal_meshes, debug_lines);
    }

    /// Renders multiple static [`GpuMap`] tiles (e.g. streamed outdoor `ca*` / `cb*` tiles) and
    /// dynamic animated skeletal meshes in a single unified pass (`SH2-183`).
    pub fn render_scene_multi_map(
        &self,
        maps: &[MapDrawItem<'_>],
        skeletal_meshes: &[SkeletalDrawItem],
    ) {
        self.render_scene_multi_map_with_debug_lines(maps, skeletal_meshes, &[]);
    }

    /// Renders multiple static [`GpuMap`] tiles, dynamic animated skeletal meshes, and 3D debug
    /// lines in a single unified pass and submits once (`SH2-183`).
    pub fn render_scene_multi_map_with_debug_lines(
        &self,
        maps: &[MapDrawItem<'_>],
        skeletal_meshes: &[SkeletalDrawItem],
        debug_lines: &[sh2_debug::DebugLineVertex],
    ) {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Multi-Map Scene Render Encoder"),
            });
        self.encode_scene_multi_map_with_debug_lines(
            &mut encoder,
            maps,
            skeletal_meshes,
            debug_lines,
        );
        self.queue.submit(std::iter::once(encoder.finish()));
    }

    /// Encodes multiple static [`GpuMap`] tiles and dynamic animated skeletal meshes into an
    /// existing `CommandEncoder` without submitting (`SH2-183`).
    pub fn encode_scene_multi_map(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        maps: &[MapDrawItem<'_>],
        skeletal_meshes: &[SkeletalDrawItem],
    ) {
        self.encode_scene_multi_map_with_debug_lines(encoder, maps, skeletal_meshes, &[]);
    }

    /// Encodes all 3D scene passes across multiple static [`GpuMap`] tiles (e.g. streamed outdoor
    /// `ca*` / `cb*` tiles) into a single `CommandEncoder` with frustum culling (`SH2-183`).
    pub fn encode_scene_multi_map_with_debug_lines(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        maps: &[MapDrawItem<'_>],
        skeletal_meshes: &[SkeletalDrawItem],
        debug_lines: &[sh2_debug::DebugLineVertex],
    ) {
        // Upload debug lines into the persistent buffer (or allocate an overflow buffer if exceeding capacity)
        let overflow_debug_line_buffer = if debug_lines.len() > Self::MAX_DEBUG_LINE_VERTICES {
            Some(
                self.device
                    .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("Overflow Debug Line Vertex Buffer"),
                        contents: bytemuck::cast_slice(debug_lines),
                        usage: wgpu::BufferUsages::VERTEX,
                    }),
            )
        } else {
            if !debug_lines.is_empty() {
                self.queue.write_buffer(
                    &self.debug_line_buffer,
                    0,
                    bytemuck::cast_slice(debug_lines),
                );
            }
            None
        };

        // Upload skeletal bone matrices up-front into per-draw-item GPU slots (`SH2-228`) so
        // BOTH the PCSS spotlight shadow pass and main scene pass observe exact posed skeletons
        // without clobbering when multiple enemies share one `GpuSkeletalMesh` (`SH2-81`).
        self.upload_skeletal_bone_slots(skeletal_meshes);
        self.prepare_skeletal_light_slots(skeletal_meshes);

        // Snapshot the active `.map` `geo_id` visibility filter and main-camera frustum once per frame.
        let vis_filter = self.map_visibility_filter();
        let main_view_proj = self
            .last_camera_uniforms
            .lock()
            .ok()
            .map(|cam| glam::Mat4::from_cols_array_2d(&cam.view_proj));
        let main_frustum = main_view_proj.and_then(Frustum::from_view_proj);
        // Update shifted companion-map camera uniforms once per frame when active (`FUN_0047d260`,
        // e.g. `ps67..=ps69` Labyrinth elevator shaft scroll in `sh2pc.exe` `0x0058341e`).
        let _ = self.prepare_shifted_map_camera(maps);
        if let Some(ref vp) = main_view_proj {
            self.prepare_skeletal_transparent_sort(skeletal_meshes, vp);
        }

        // 0. Spotlight Shadow Depth Passes:
        //    0a. 512x512 volumetric god-ray occlusion shadow map (`SH2-32`)
        if self.config.enable_fog
            && self
                .volumetric_god_rays_enabled
                .load(std::sync::atomic::Ordering::Relaxed)
        {
            let shadow_frustum = self
                .last_shadow_view_proj
                .lock()
                .ok()
                .and_then(|vp| Frustum::from_view_proj(glam::Mat4::from_cols_array_2d(&vp)));
            self.spotlight_shadow_pipeline.encode_pass_multi(
                encoder,
                &self.shadow_depth_view,
                &self.spotlight_shadow_bind_group,
                maps,
                vis_filter.as_ref(),
                shadow_frustum.as_ref(),
            );
        }
        //    0a.5. Clustered Forward+ 3D light grid culling & 4096x4096 multi-light shadow atlas (`SH2-11`)
        let clustered_active = self.is_clustered_lighting_enabled();
        let mut atlas_handled_hero_pcss = false;
        if clustered_active {
            let light_count = self
                .clustered_light_count
                .load(std::sync::atomic::Ordering::Relaxed);
            if let Ok(cam) = self.last_camera_uniforms.lock() {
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
                self.clustered_light_pipeline.encode_cull_pass(
                    encoder,
                    &self.clustered_compute_bind_group,
                    rebuild_aabbs,
                );
            }

            if let Ok(items) = self.last_atlas_pass_items.lock() {
                if !items.is_empty() {
                    self.ensure_shadow_atlas_allocated();
                    if let Ok(atlas_guard) = self.shadow_atlas_target.read() {
                        if let Some(ref atlas) = *atlas_guard {
                            self.shadow_atlas_pipeline.encode_atlas_pass(
                                encoder,
                                &atlas.view,
                                &self.shadow_atlas_dynamic_bind_group,
                                &items,
                                maps,
                                skeletal_meshes,
                                &self.skeletal_bone_bind_groups,
                                vis_filter.as_ref(),
                            );
                            atlas_handled_hero_pcss = self
                                .atlas_hero_slot_is_primary
                                .load(std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                }
            }
        }

        //    0b. 2048x2048 Native PCSS spotlight shadow map (static map + animated skeletal self-shadowing, `SH2-81`)
        //    Skipped when the 4096x4096 shadow atlas (`SH2-11`) already rendered Hero Slot 0.
        if self.pcss_enabled.load(std::sync::atomic::Ordering::Relaxed) && !atlas_handled_hero_pcss
        {
            self.ensure_pcss_shadow_allocated();
            let pcss_frustum = self
                .last_pcss_view_proj
                .lock()
                .ok()
                .and_then(|vp| Frustum::from_view_proj(glam::Mat4::from_cols_array_2d(&vp)));
            let skip_player = if self
                .pcss_skip_player_mesh
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                Some(0)
            } else {
                None
            };
            if let Ok(pcss_guard) = self.pcss_shadow_target.read() {
                if let Some(ref pcss) = *pcss_guard {
                    self.pcss_shadow_pipeline.encode_pass_multi(
                        encoder,
                        &pcss.view,
                        &self.pcss_shadow_bind_group,
                        maps,
                        skeletal_meshes,
                        &self.skeletal_bone_bind_groups,
                        vis_filter.as_ref(),
                        pcss_frustum.as_ref(),
                        skip_player,
                    );
                }
            }
        }

        // 0c. Native-Upgrade Toluca Lake Planar Reflection Pass (`SH2-80`)
        self.encode_water_reflection_pass(encoder, maps, skeletal_meshes, vis_filter.as_ref());

        // 0d. Stenciled Planar Mirror Render Pass (`SH2-101` / `SH2-151`, indoor rooms only)
        let primary_map = maps.first().map(|m| m.gpu_map);
        let primary_tex_bgs = maps.first().and_then(|m| m.texture_bind_groups);
        let active_mirror = self.encode_planar_mirror_pass(
            encoder,
            primary_map,
            primary_tex_bgs,
            skeletal_meshes,
            vis_filter.as_ref(),
        );

        // Determine PS2 `Check_DrawOrder` (`0x001a08a0`): on maps `0x000a007d` / `0x00090016`
        // during gameplay, stencil shadows are composited onto the static room BEFORE characters.
        let stencil_verts = self
            .shadow_volume_vertex_count
            .load(std::sync::atomic::Ordering::Relaxed);
        let stencil_active =
            stencil_verts > 0 && !self.pcss_enabled.load(std::sync::atomic::Ordering::Relaxed);
        let shadow_before_character = stencil_active
            && self.shadow_draw_order() == crate::shadow::ShadowDrawOrder::ShadowBeforeCharacter;

        // 1. Main HDR Geometry, Skeletal, Decals, Transparent, Effects, and Debug Lines Pass
        self.encode_main_geometry_pass(
            encoder,
            maps,
            skeletal_meshes,
            debug_lines,
            overflow_debug_line_buffer.as_ref(),
            vis_filter.as_ref(),
            main_frustum.as_ref(),
            active_mirror,
            shadow_before_character,
        );

        // 1.2. Dedicated Water Surface Pass when depth-fog compute pass is disabled (`SH2-104`).
        if !self.config.enable_fog {
            self.encode_water_surface_pass(encoder, &self.hdr_color_texture, &self.hdr_color_view);
        }

        // 1.5. PS2 / SH2:EE Two-Pass Stencil Shadow Volume + 4-Pass Soft Blur (`0x001767e0`, `0x00175f90`)
        // Include opaque skeletal meshes in the stencil depth prepass whenever characters were
        // already rendered in Pass 1b (`!shadow_before_character`), matching the PS2/PC hardware
        // Z-buffer (`Draw_Character_And_Shadow` `0x001a0500`) so BG/actor shadows behind foreground
        // characters or FPS hands/weapons never bleed onto them (`SH2-406`).
        let drop_verts = self
            .drop_shadow_vertex_count
            .load(std::sync::atomic::Ordering::Relaxed);
        let drop_active =
            drop_verts > 0 && !self.pcss_enabled.load(std::sync::atomic::Ordering::Relaxed);

        if stencil_active {
            let geo_bg = self.geometry_bind_group();
            let stencil_skeletal: &[SkeletalDrawItem<'_>] = if shadow_before_character {
                &[]
            } else {
                skeletal_meshes
            };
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
                        &self.hdr_color_view,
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
                        stencil_skeletal,
                        &self.skeletal_bone_bind_groups,
                        vis_filter.as_ref(),
                        &self.shadow_volume_buffer,
                        stencil_verts,
                        main_frustum.as_ref(),
                    );
            } else {
                self.stencil_shadow_pipeline
                    .encode_stencil_volume_pass_multi(
                        encoder,
                        &self.hdr_color_view,
                        &self.screen_shadow_view,
                        &self.stencil_depth_view,
                        &geo_bg,
                        &self.shadow_darken_bind_group,
                        maps,
                        stencil_skeletal,
                        &self.skeletal_bone_bind_groups,
                        vis_filter.as_ref(),
                        &self.shadow_volume_buffer,
                        stencil_verts,
                        main_frustum.as_ref(),
                    );
            }
            self.screen_shadow_dirty
                .store(true, std::sync::atomic::Ordering::Relaxed);
        }

        // 1.5b. Single-hit order-independent floor drop shadows (`SLUS_202.28` `0x001a4890`
        // GS `DATE=1, DATM=0`; SH2:EE `IDirect3DDevice8.cpp:2031-2052`, `SH2-423`).
        if drop_active {
            let geo_bg = self.geometry_bind_group();
            let drop_skeletal: &[SkeletalDrawItem<'_>] = if shadow_before_character {
                &[]
            } else {
                skeletal_meshes
            };
            self.stencil_shadow_pipeline.encode_drop_shadow_pass_multi(
                encoder,
                &self.hdr_color_view,
                &self.screen_shadow_view,
                stencil_active,
                &self.stencil_depth_view,
                &self.shadow_mask_view,
                &self.shadow_mask_bind_group,
                &geo_bg,
                &self.shadow_darken_bind_group,
                maps,
                drop_skeletal,
                &self.skeletal_bone_bind_groups,
                vis_filter.as_ref(),
                &self.drop_shadow_buffer,
                drop_verts,
                main_frustum.as_ref(),
            );
            self.screen_shadow_dirty
                .store(true, std::sync::atomic::Ordering::Relaxed);
        } else if !stencil_active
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

        // 1.6. Deferred skeletal character pass when `Check_DrawOrder` (`0x001a08a0`) returned
        // `ShadowBeforeCharacter` (`0x000a007d` / `0x00090016` during gameplay).
        if shadow_before_character && !skeletal_meshes.is_empty() {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PS2 Check_DrawOrder Deferred Character Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &self.hdr_color_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.draw_skeletal_meshes(&mut rpass, skeletal_meshes);
        }

        // 2. Volumetric Fog, Post-Fog Transparent, Lens Flares & Post-Processing Compute Passes
        // (`Spack_All_Draw` `0x001a0630`: `Kari_LensFlare_DrawExec` `0x00186fd0` runs AFTER
        // character transparent passes and fog, `SH2-275`).
        self.dispatch_compute_passes(
            encoder,
            maps,
            skeletal_meshes,
            vis_filter.as_ref(),
            main_frustum.as_ref(),
            active_mirror,
        );
    }
}
