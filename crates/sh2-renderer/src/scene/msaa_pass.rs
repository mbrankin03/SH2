//! Opt-in 4x/8x MSAA + Alpha-to-Coverage main geometry pass and Reverse-Z depth resolve (`SH2-433`).
//!
//! Splits Pass 1 cleanly when `sample_count` is `4` or `8`:
//! - Optional 1x -> Nx mirror color seed (only in planar-mirror rooms when `active_mirror.is_some()`),
//! - Pass 1A (Nx MSAA): mirror depth prime, `.map` opaque + alpha-cutout (`alpha_to_coverage = true`),
//!   and opaque skeletal characters (`alpha_to_coverage = false`), resolving color into `hdr_color_view`,
//! - Pass 1-Resolve: fullscreen Reverse-Z nearest (`max`) depth resolve from Nx `msaa_depth_view`
//!   into single-sample `depth_view` so `FogComputePipeline`, water, shadows, and overlays work
//!   unchanged,
//! - Pass 1B (1x, only if needed): single-sample overlays (decals/transparent when `!enable_fog`,
//!   drop shadows, dust, billboard FX, rain, boatmask, debug lines).

use std::sync::atomic::Ordering;

use sh2_assets::formats::map::BatchGroup;
use sh2_core::events::stageparts::MapPartVisibilityFilter;

use crate::frustum::Frustum;
use crate::mirror::PlanarMirrorSpec;
use crate::{RenderContext, SkeletalDrawItem};

impl RenderContext {
    /// Encodes Pass 1 using 4x or 8x MSAA + Alpha-to-Coverage with hardware color resolve and
    /// Reverse-Z nearest-sample depth resolve (`SH2-433`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn encode_main_geometry_pass_msaa(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        maps: &[crate::MapDrawItem<'_>],
        skeletal_meshes: &[SkeletalDrawItem],
        debug_lines: &[sh2_debug::DebugLineVertex],
        overflow_debug_line_buffer: Option<&wgpu::Buffer>,
        vis_filter: Option<&MapPartVisibilityFilter>,
        main_frustum: Option<&Frustum>,
        active_mirror: Option<PlanarMirrorSpec>,
        active_portal: bool,
        shadow_before_character: bool,
        sample_count: u32,
    ) -> bool {
        self.ensure_msaa_allocated(sample_count);
        let (
            Some(resolve_pipeline),
            Some(opaque_msaa_pipe),
            Some(depth_resolve_pipe),
            Some(color_seed_pipe),
        ) = (
            self.msaa_resolve_pipeline.as_ref(),
            self.geometry_pipeline
                .opaque_msaa_a2c_pipeline(sample_count),
            self.msaa_resolve_pipeline
                .as_ref()
                .and_then(|p| p.depth_resolve_pipeline(sample_count)),
            self.msaa_resolve_pipeline
                .as_ref()
                .and_then(|p| p.color_seed_pipeline(sample_count)),
        )
        else {
            return false;
        };
        let color_fog_resolve_pipe = resolve_pipeline.color_fog_resolve_pipeline(sample_count);
        let decal_msaa_pipe = self.geometry_pipeline.decal_msaa_pipeline(sample_count);
        let transparent_msaa_pipe = self
            .geometry_pipeline
            .transparent_msaa_pipeline(sample_count);
        let use_per_sample_fog_resolve = self.config.enable_fog
            && !shadow_before_character
            && !self.contact_gtao_enabled.load(Ordering::Relaxed)
            && color_fog_resolve_pipe.is_some()
            && decal_msaa_pipe.is_some()
            && transparent_msaa_pipe.is_some();

        let geo_bg = self.geometry_bind_group();
        let decal_bg = if active_mirror.is_some_and(|m| m.should_clip_post_fog_decals()) {
            self.mirror_decal_geometry_bind_group()
        } else {
            std::sync::Arc::clone(&geo_bg)
        };
        {
            let Ok(msaa_guard) = self.msaa_resources.read() else {
                return false;
            };
            let Some(ref msaa) = *msaa_guard else {
                return false;
            };
            if msaa.sample_count != sample_count {
                return false;
            }

            // If Pass 0d wrote a stenciled planar mirror reflection into `hdr_color_view`, seed
            // the Nx MSAA color buffer from `hdr_color_view` before Pass 1A loads it and resolves
            // back to `hdr_color_view` (avoids aliasing `hdr_color_view` as both texture & resolve).
            if active_mirror.is_some() || active_portal {
                let mut seed_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("MSAA Mirror Color Seed Pass (SH2-433)"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &msaa.color_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(self.room_clear_color()),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                seed_pass.set_pipeline(color_seed_pipe);
                seed_pass.set_bind_group(0, &msaa.color_seed_bind_group, &[]);
                seed_pass.draw(0..3, 0..1);
            }

            // Pass 1A: Nx MSAA Opaque + Alpha-Cutout (.map A2C) & Opaque Skeletal -> resolve to hdr_color_view.
            {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Scene Geometry & Skeletal MSAA + A2C Pass (SH2-433)"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &msaa.color_view,
                        resolve_target: if use_per_sample_fog_resolve {
                            None
                        } else {
                            Some(&self.hdr_color_view)
                        },
                        ops: wgpu::Operations {
                            load: if active_mirror.is_some() || active_portal {
                                wgpu::LoadOp::Load
                            } else {
                                wgpu::LoadOp::Clear(self.room_clear_color())
                            },
                            store: if use_per_sample_fog_resolve {
                                wgpu::StoreOp::Store
                            } else {
                                wgpu::StoreOp::Discard
                            },
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &msaa.depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0.0),
                            store: wgpu::StoreOp::Store,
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

                // 1a-0. Prime mirror-plane depth into Nx MSAA depth buffer.
                if let Some(mirror_spec) = active_mirror {
                    let (map_pipe_opt, quad_pipe_opt) = self
                        .mirror_pipeline
                        .depth_write_msaa_pipelines(sample_count);
                    let mut wrote_decal_depth = false;
                    if let (Some(map), Some(map_pipe)) =
                        (maps.first().map(|m| m.gpu_map), map_pipe_opt)
                    {
                        if let (Some(batch), Some(vbuf), Some(ibuf)) = (
                            map.resolve_mirror_decal_batch(&mirror_spec),
                            &map.vertex_buffer,
                            &map.index_buffer,
                        ) {
                            if map.is_batch_visible_with(batch, vis_filter) {
                                if let Some(index_range) = batch.index_range() {
                                    rpass.set_pipeline(map_pipe);
                                    rpass.set_bind_group(0, &*geo_bg, &[0]);
                                    rpass.set_vertex_buffer(0, vbuf.slice(..));
                                    rpass.set_index_buffer(
                                        ibuf.slice(..),
                                        wgpu::IndexFormat::Uint32,
                                    );
                                    rpass.draw_indexed(index_range, batch.base_vertex, 0..1);
                                    wrote_decal_depth = true;
                                }
                            }
                        }
                    }
                    if !wrote_decal_depth {
                        if let Some(quad_pipe) = quad_pipe_opt {
                            rpass.set_pipeline(quad_pipe);
                            rpass.set_bind_group(0, &*geo_bg, &[0]);
                            rpass.set_vertex_buffer(
                                0,
                                self.mirror_pipeline.quad_vertex_buffer.slice(..),
                            );
                            rpass.set_index_buffer(
                                self.mirror_pipeline.quad_index_buffer.slice(..),
                                wgpu::IndexFormat::Uint32,
                            );
                            rpass.draw_indexed(0..6, 0, 0..1);
                        }
                    }
                }
                if active_portal {
                    self.prime_door_portal_depth(&mut rpass, &geo_bg, sample_count);
                }

                // 1a. Static level Opaque + Alpha-Cutout batches with Nx MSAA + Alpha-to-Coverage.
                let shifted_bgs = self.active_shifted_map_bgs();
                for item in maps {
                    let (item_bg, item_frustum) = crate::context::select_map_bind_group_and_frustum(
                        item.gpu_map.base_room_id,
                        &shifted_bgs,
                        &geo_bg,
                        main_frustum,
                    );
                    self.draw_map_batches_for_group_with_camera(
                        &mut rpass,
                        item.gpu_map,
                        item.texture_bind_groups,
                        BatchGroup::Opaque,
                        opaque_msaa_pipe,
                        item_bg,
                        vis_filter,
                        item_frustum,
                    );
                }

                // 1b. Opaque skeletal character meshes at Nx MSAA (alpha_to_coverage = false).
                if !shadow_before_character && !skeletal_meshes.is_empty() {
                    self.draw_skeletal_meshes_opaque_msaa(
                        &mut rpass,
                        skeletal_meshes,
                        sample_count,
                    );
                }

                // 1c. When per-sample ClassicPs2 depth-fog resolve is active (`SH2-529`), draw
                // `BatchGroup::Decal` and `BatchGroup::Transparent` inside Pass 1A at Nx MSAA
                // so transparent surfaces behind a foreground character (e.g. `rr83` dark curtain
                // over bright opaque window) depth-test against each subsample's true depth
                // instead of being rejected at 1x by the resolved nearest character depth.
                if let (true, Some(decal_pipe), Some(trans_pipe)) = (
                    use_per_sample_fog_resolve,
                    decal_msaa_pipe,
                    transparent_msaa_pipe,
                ) {
                    for item in maps {
                        let (item_bg, item_frustum) =
                            crate::context::select_map_bind_group_and_frustum(
                                item.gpu_map.base_room_id,
                                &shifted_bgs,
                                &decal_bg,
                                main_frustum,
                            );
                        self.draw_map_batches_for_group_with_camera(
                            &mut rpass,
                            item.gpu_map,
                            item.texture_bind_groups,
                            BatchGroup::Decal,
                            decal_pipe,
                            item_bg,
                            vis_filter,
                            item_frustum,
                        );
                    }
                    for item in maps {
                        let (item_bg, item_frustum) =
                            crate::context::select_map_bind_group_and_frustum(
                                item.gpu_map.base_room_id,
                                &shifted_bgs,
                                &geo_bg,
                                main_frustum,
                            );
                        self.draw_map_batches_for_group_with_camera(
                            &mut rpass,
                            item.gpu_map,
                            item.texture_bind_groups,
                            BatchGroup::Transparent,
                            trans_pipe,
                            item_bg,
                            vis_filter,
                            item_frustum,
                        );
                    }
                }
            }

            // Pass 1-Resolve: Either per-sample ClassicPs2 depth-fog + nearest Reverse-Z depth
            // resolve -> `fog_color_view` + `depth_view` (`SH2-529`, eliminating MSAA silhouette
            // outlines), or depth-only Reverse-Z resolve -> `depth_view`.
            if let (true, Some(fog_resolve_pipe)) =
                (use_per_sample_fog_resolve, color_fog_resolve_pipe)
            {
                let mut resolve_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("MSAA Per-Sample Depth-Fog + Depth Resolve Pass (SH2-529)"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.fog_color_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(self.room_clear_color()),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0.0),
                            store: wgpu::StoreOp::Store,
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
                resolve_pass.set_pipeline(fog_resolve_pipe);
                resolve_pass.set_bind_group(0, &msaa.color_fog_resolve_bind_group, &[]);
                resolve_pass.draw(0..3, 0..1);
            } else {
                let mut resolve_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("MSAA Reverse-Z Depth Resolve Pass (SH2-433)"),
                    color_attachments: &[],
                    depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                        view: &self.depth_view,
                        depth_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0.0),
                            store: wgpu::StoreOp::Store,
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
                resolve_pass.set_pipeline(depth_resolve_pipe);
                resolve_pass.set_bind_group(0, &msaa.depth_resolve_bind_group, &[]);
                resolve_pass.draw(0..3, 0..1);
            }
        }

        // Pass 1B: 1x post-resolve overlay pass (skipped completely when no overlays are active).
        let needs_fog_disabled_skel_trans = !self.config.enable_fog
            && !shadow_before_character
            && !skeletal_meshes.is_empty()
            && self.has_transparent_skeletal_primitives(skeletal_meshes);
        let needs_overlays = !self.config.enable_fog && !maps.is_empty()
            || needs_fog_disabled_skel_trans
            || (active_mirror.is_some()
                && self.mirror_glass_overlay_enabled.load(Ordering::Relaxed))
            || self.dust_particle_count.load(Ordering::Relaxed) > 0
            || self.billboard_fx_batches.lock().is_ok_and(|g| {
                !g.alpha.is_empty()
                    || if self.config.enable_fog {
                        g.additive
                            .iter()
                            .any(|b| b.slot != crate::effects::FxTextureSlot::Fire)
                    } else {
                        !g.additive.is_empty()
                    }
            })
            || self.rain_segment_count.load(Ordering::Relaxed) > 0
            || self.boatmask_enabled.load(Ordering::Relaxed)
            || !debug_lines.is_empty();

        if needs_overlays {
            let overlay_target_view = if use_per_sample_fog_resolve {
                &self.fog_color_view
            } else {
                &self.hdr_color_view
            };
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Scene 1x Post-MSAA-Resolve Overlay Pass (SH2-433)"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: overlay_target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Discard,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            if needs_fog_disabled_skel_trans {
                self.draw_skeletal_meshes_transparent_only(&mut rpass, skeletal_meshes);
            }
            self.draw_main_pass_overlays(
                &mut rpass,
                maps,
                debug_lines,
                overflow_debug_line_buffer,
                vis_filter,
                main_frustum,
                active_mirror,
                &geo_bg,
            );
        }
        use_per_sample_fog_resolve
    }
}
