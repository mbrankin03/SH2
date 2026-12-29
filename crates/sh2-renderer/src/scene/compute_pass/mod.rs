//! Post-geometry compute passes: Volumetric Fog, post-depth-fog Toluca Lake water & 3D fog
//! particles, ACES/PS2 Post-Processing, and `prev_frame_texture` feedback copy.

mod overlays;
pub(crate) use overlays::BillboardFxPassFilter;

use sh2_assets::formats::map::BatchGroup;
use sh2_core::events::stageparts::MapPartVisibilityFilter;

use crate::frustum::Frustum;
use crate::mirror::PlanarMirrorSpec;
use crate::{MapDrawItem, RenderContext, SkeletalDrawItem};

impl RenderContext {
    /// Draws post-depth-fog static map `BatchGroup::Decal` and `BatchGroup::Transparent` batches
    /// into an already-open depth-attached render pass (`SH2-209`, `SH2-229`, `SH2-296`).
    fn draw_post_fog_maps_in_pass<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        maps: &'a [MapDrawItem<'a>],
        geo_bg: &'a wgpu::BindGroup,
        decal_bg: &'a wgpu::BindGroup,
        vis_filter: Option<&MapPartVisibilityFilter>,
        main_frustum: Option<&Frustum>,
    ) {
        let shifted_bgs = self.active_shifted_map_bgs();
        for item in maps {
            let (item_bg, item_frustum) = crate::context::select_map_bind_group_and_frustum(
                item.gpu_map.base_room_id,
                &shifted_bgs,
                decal_bg,
                main_frustum,
            );
            self.draw_map_batches_for_group_with_camera(
                rpass,
                item.gpu_map,
                item.texture_bind_groups,
                BatchGroup::Decal,
                &self.geometry_pipeline.decal_fogged_pipeline,
                item_bg,
                vis_filter,
                item_frustum,
            );
        }
        for item in maps {
            let (item_bg, item_frustum) = crate::context::select_map_bind_group_and_frustum(
                item.gpu_map.base_room_id,
                &shifted_bgs,
                geo_bg,
                main_frustum,
            );
            self.draw_map_batches_for_group_with_camera(
                rpass,
                item.gpu_map,
                item.texture_bind_groups,
                BatchGroup::Transparent,
                &self.geometry_pipeline.transparent_fogged_pipeline,
                item_bg,
                vis_filter,
                item_frustum,
            );
        }
    }

    /// Dispatches the Volumetric Fog, post-fog shadow composite (`shadow_after_fog`), post-fog
    /// map Transparent pass, water, skeletal hair, 3D fog particles, screen fog, and ACES/PS2
    /// Post-Processing compute passes.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn dispatch_compute_passes(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        maps: &[MapDrawItem<'_>],
        skeletal_meshes: &[SkeletalDrawItem<'_>],
        vis_filter: Option<&MapPartVisibilityFilter>,
        main_frustum: Option<&Frustum>,
        active_mirror: Option<PlanarMirrorSpec>,
        shadow_dispatch: super::shadow_pass::ShadowPassDispatch,
    ) {
        let workgroups_x = self.config.width.div_ceil(16);
        let workgroups_y = self.config.height.div_ceil(16);

        // Subtle grime Contact GTAO (`native-upgrade`, `SH2-102`): runs immediately BEFORE
        // `FogComputePipeline` so crevice darkening naturally fades into distance fog and sits
        // beneath PS2 film grain. Skipped completely in `Ps2Authentic` / `Sh2ee`.
        // When `shadow_after_fog` is true, Pass 1.5/1.5b has not written `screen_shadow_view`
        // for this frame yet, so bind `bind_group_pre_shadow` (1x1 zero fallback) to avoid
        // 1-frame stale shadow ghosting during camera motion (`SH2-442`).
        if self
            .contact_gtao_enabled
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            self.ensure_gtao_allocated();
            if let Ok(gtao_guard) = self.gtao_resources.read() {
                if let Some(ref gtao) = *gtao_guard {
                    let gtao_bg = if shadow_dispatch.shadow_after_fog {
                        &gtao.bind_group_pre_shadow
                    } else {
                        &gtao.bind_group
                    };
                    {
                        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                            label: Some("Contact GTAO Compute Pass (SH2-102)"),
                            timestamp_writes: None,
                        });
                        cpass.set_pipeline(&self.gtao_pipeline.pipeline);
                        cpass.set_bind_group(0, gtao_bg, &[]);
                        cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
                    }
                    encoder.copy_texture_to_texture(
                        wgpu::ImageCopyTexture {
                            texture: &gtao.color_texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::ImageCopyTexture {
                            texture: &self.hdr_color_texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d {
                            width: self.config.width.max(1),
                            height: self.config.height.max(1),
                            depth_or_array_layers: 1,
                        },
                    );
                }
            }
        }

        if self.config.enable_fog {
            let fog_bg = self.fog_bind_group();
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("Volumetric Fog Compute Pass"),
                    timestamp_writes: None,
                });
                cpass.set_pipeline(&self.fog_pipeline.pipeline);
                cpass.set_bind_group(0, &*fog_bg, &[]);
                cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
            }

            // 1:1 PS2 Shadow-After-Fog Order (`SLUS_202.28` `Draw_Character_And_Shadow` `0x001a0500`,
            // `sh2gfw_ShadowControl_Main` `0x00176ac0`): darken the already-fogged `fog_color_view`
            // and populate `screen_shadow_view` before Pass 2b decals/transparent/hair/blood so
            // dense distance fog never washes out stencil or drop shadows (`SH2-442`).
            if shadow_dispatch.shadow_after_fog {
                self.encode_shadow_passes(encoder, &self.fog_color_view, shadow_dispatch);
            }

            // Merged depth-attached post-fog pass group (`fog_color_view` + `depth_view`, `SH2-296`):
            // - Map `BatchGroup::Decal` + `BatchGroup::Transparent` (`SH2-209`, `SH2-229`)
            // - `Effect2/hh_class_blood_*.c` blood pools/footprints/sprays (`SH2-243`)
            // - [If water active: end pass -> `encode_water_surface_pass` (refraction copy +
            //   read-only depth) -> reopen depth-attached pass]
            // - 4096-bucket back-to-front sorted skeletal transparent hair/eyelashes (`SH2-206`)
            // - Additive `FxTextureSlot::Fire` (`ru21` flames, fog-faded via `fs_additive_fogged`;
            //   after hair cards per `Draw_Character_And_Shadow` `0x001a0500`, `SH2-424`)
            // - Hyper Spray / Lying Figure acid-spit mist billboards (`SH2-228`)
            let has_maps = !maps.is_empty();
            let has_blood = self
                .blood_quad_count
                .load(std::sync::atomic::Ordering::Relaxed)
                > 0;
            let has_skel_transparent = !skeletal_meshes.is_empty()
                && self.has_transparent_skeletal_primitives(skeletal_meshes);
            let has_post_fog_fire = self.billboard_fx_batches.lock().is_ok_and(|g| {
                g.additive
                    .iter()
                    .any(|b| b.slot == crate::effects::FxTextureSlot::Fire)
            });
            let has_spray = self
                .spray_mist_particle_count
                .load(std::sync::atomic::Ordering::Relaxed)
                > 0;
            let has_post_fog_fx = self
                .billboard_fx_batches
                .lock()
                .is_ok_and(|g| !g.post_fog_alpha.is_empty());
            let water_active = self.is_water_surface_active();
            let geo_bg = self.geometry_bind_group();
            let decal_bg = if active_mirror.is_some_and(|m| m.should_clip_post_fog_decals()) {
                self.mirror_decal_geometry_bind_group()
            } else {
                std::sync::Arc::clone(&geo_bg)
            };

            if !water_active {
                if has_maps
                    || has_blood
                    || has_skel_transparent
                    || has_post_fog_fire
                    || has_spray
                    || has_post_fog_fx
                {
                    let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Post-Depth-Fog Depth-Tested Merged Pass (SH2-296)"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &self.fog_color_view,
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
                            stencil_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            }),
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    if has_maps {
                        self.draw_post_fog_maps_in_pass(
                            &mut rpass,
                            maps,
                            &geo_bg,
                            &decal_bg,
                            vis_filter,
                            main_frustum,
                        );
                    }
                    if has_post_fog_fx {
                        self.draw_post_fog_billboard_fx_in_pass(&mut rpass);
                    }
                    if has_blood {
                        self.draw_blood_in_pass(&mut rpass);
                    }
                    if has_skel_transparent {
                        self.draw_skeletal_transparent_post_fog(&mut rpass, skeletal_meshes);
                    }
                    if has_post_fog_fire {
                        self.draw_billboard_fx_in_pass(
                            &mut rpass,
                            BillboardFxPassFilter::PostFogFire,
                        );
                    }
                    if has_spray {
                        self.draw_spray_mist_in_pass(&mut rpass);
                    }
                }
            } else {
                if has_maps || has_blood || has_post_fog_fx {
                    let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Post-Depth-Fog Pre-Water Pass (SH2-296)"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &self.fog_color_view,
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
                            stencil_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            }),
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    if has_maps {
                        self.draw_post_fog_maps_in_pass(
                            &mut rpass,
                            maps,
                            &geo_bg,
                            &decal_bg,
                            vis_filter,
                            main_frustum,
                        );
                    }
                    if has_post_fog_fx {
                        self.draw_post_fog_billboard_fx_in_pass(&mut rpass);
                    }
                    if has_blood {
                        self.draw_blood_in_pass(&mut rpass);
                    }
                }

                // Toluca Lake, Forest Pond, and Flooded Hotel Basement water surfaces (`SH2-80`,
                // `SH2-104`, `SH2-199`) require `copy_texture_to_texture` + read-only depth.
                self.encode_water_surface_pass(
                    encoder,
                    &self.fog_color_texture,
                    &self.fog_color_view,
                );

                if has_skel_transparent || has_post_fog_fire || has_spray {
                    let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        label: Some("Post-Depth-Fog Post-Water Pass (SH2-296)"),
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view: &self.fog_color_view,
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
                            stencil_ops: Some(wgpu::Operations {
                                load: wgpu::LoadOp::Load,
                                store: wgpu::StoreOp::Store,
                            }),
                        }),
                        timestamp_writes: None,
                        occlusion_query_set: None,
                    });
                    if has_skel_transparent {
                        self.draw_skeletal_transparent_post_fog(&mut rpass, skeletal_meshes);
                    }
                    if has_post_fog_fire {
                        self.draw_billboard_fx_in_pass(
                            &mut rpass,
                            BillboardFxPassFilter::PostFogFire,
                        );
                    }
                    if has_spray {
                        self.draw_spray_mist_in_pass(&mut rpass);
                    }
                }
            }

            self.encode_post_fog_depthless_overlays(encoder);
        } else {
            // Even when `FogComputePipeline` is disabled, draw unfogged post-fog billboard FX
            // (e.g. `ru73` `0x004413ad` black pit cover quad), `Effect2` blood, and spray/acid-spit
            // billboards in 1 merged depth-attached pass (`SH2-296`, `SH2-407`), followed by
            // depthless lens flares (`SH2-228`, `SH2-243`, `SH2-275`).
            let has_post_fog_fx = self
                .billboard_fx_batches
                .lock()
                .is_ok_and(|g| !g.post_fog_alpha.is_empty());
            let has_blood = self
                .blood_quad_count
                .load(std::sync::atomic::Ordering::Relaxed)
                > 0;
            let has_spray = self
                .spray_mist_particle_count
                .load(std::sync::atomic::Ordering::Relaxed)
                > 0;
            if has_post_fog_fx || has_blood || has_spray {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Fog-Disabled Post-FX + Blood + Spray Merged Pass (SH2-296)"),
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
                        stencil_ops: Some(wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        }),
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                if has_post_fog_fx {
                    self.draw_post_fog_billboard_fx_in_pass(&mut rpass);
                }
                if has_blood {
                    self.draw_blood_in_pass(&mut rpass);
                }
                if has_spray {
                    self.draw_spray_mist_in_pass(&mut rpass);
                }
            }
            self.encode_lens_flare_pass(encoder, &self.hdr_color_view);
        }

        if self.config.enable_post {
            self.dispatch_post_passes(encoder);
        }
    }

    /// Dispatches Pre-Grain SMAA 1x (`SH2-86`), [`crate::post::PostProcessPipeline`], and the
    /// conditional `prev_frame_texture` feedback copy (`sh2gfw_Filter_Blur` / `Filter_Retain`).
    pub fn dispatch_post_passes(&self, encoder: &mut wgpu::CommandEncoder) {
        let workgroups_x = self.config.width.div_ceil(16);
        let workgroups_y = self.config.height.div_ceil(16);

        // Pre-Grain SMAA 1x (`native-upgrade`, `SH2-86`): runs BEFORE `PostProcessPipeline`
        // so alpha-cutout foliage (`SH2-70`) and high-contrast geometry edges are antialiased
        // while the 30 Hz film-grain overlay remains crisp on top. Skipped when `Off`.
        if self.smaa_quality() != crate::post::SmaaQuality::Off {
            self.ensure_smaa_allocated();
            if let Ok(smaa_guard) = self.smaa_resources.read() {
                if let Some(ref smaa) = *smaa_guard {
                    let (edge_bg, weights_bg, blend_bg) = if self.config.enable_fog {
                        &smaa.fog_bind_groups
                    } else {
                        &smaa.direct_bind_groups
                    };
                    {
                        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                            label: Some("SMAA Edge Detection Compute Pass (SH2-86)"),
                            timestamp_writes: None,
                        });
                        cpass.set_pipeline(&self.smaa_pipeline.edge_pipeline);
                        cpass.set_bind_group(0, edge_bg, &[]);
                        cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
                    }
                    {
                        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                            label: Some("SMAA Blending Weights Compute Pass (SH2-86)"),
                            timestamp_writes: None,
                        });
                        cpass.set_pipeline(&self.smaa_pipeline.weights_pipeline);
                        cpass.set_bind_group(0, weights_bg, &[]);
                        cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
                    }
                    {
                        let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                            label: Some("SMAA Neighborhood Blend Compute Pass (SH2-86)"),
                            timestamp_writes: None,
                        });
                        cpass.set_pipeline(&self.smaa_pipeline.blend_pipeline);
                        cpass.set_bind_group(0, blend_bg, &[]);
                        cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
                    }
                    let dst_tex = if self.config.enable_fog {
                        &self.fog_color_texture
                    } else {
                        &self.hdr_color_texture
                    };
                    encoder.copy_texture_to_texture(
                        wgpu::ImageCopyTexture {
                            texture: &smaa.output_texture,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::ImageCopyTexture {
                            texture: dst_tex,
                            mip_level: 0,
                            origin: wgpu::Origin3d::ZERO,
                            aspect: wgpu::TextureAspect::All,
                        },
                        wgpu::Extent3d {
                            width: self.config.width.max(1),
                            height: self.config.height.max(1),
                            depth_or_array_layers: 1,
                        },
                    );
                }
            }
        }

        {
            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Post Process Compute Pass"),
                timestamp_writes: None,
            });
            cpass.set_pipeline(&self.post_pipeline.pipeline);
            let post_bind_group = if self.config.enable_fog {
                &self.post_bind_group_fog
            } else {
                &self.post_bind_group_direct
            };
            cpass.set_bind_group(0, post_bind_group, &[]);
            cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
        }

        // True 16-bit linear scRGB HDR output pass (`native-upgrade`, `SH2-97`): runs only when
        // an HDR `Rgba16Float` swapchain is active, preserving `0.000 nit` OLED blacks and
        // calibrated high-nit specular highlights.
        if self.is_hdr_output_enabled() {
            self.ensure_hdr_output_allocated();
            if let Ok(hdr_guard) = self.hdr_output_resources.read() {
                if let Some(ref hdr) = *hdr_guard {
                    let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("HDR scRGB Output Compute Pass (SH2-97)"),
                        timestamp_writes: None,
                    });
                    cpass.set_pipeline(&self.hdr_output_pipeline.pipeline);
                    let hdr_bg = if self.config.enable_fog {
                        &hdr.fog_bind_group
                    } else {
                        &hdr.direct_bind_group
                    };
                    cpass.set_bind_group(0, hdr_bg, &[]);
                    cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
                }
            }
        }

        // Copy finished LDR output into `prev_frame_texture` only when temporal feedback is
        // active (`sh2gfw_Filter_Blur` `0x00177440` with `motion_blur_strength > 0.001`), or
        // once on the transition into `POST_FLAG_FILTER_RETAIN` (`sh2gfw_Filter_Retain`
        // `0x00179b10`) to avoid an unconditional full-resolution GPU copy every frame (`SH2-225`).
        let retain_frozen = self
            .filter_retain_frozen
            .load(std::sync::atomic::Ordering::Relaxed);
        let should_copy_prev_frame = if retain_frozen {
            self.prev_frame_retain_capture_pending
                .swap(false, std::sync::atomic::Ordering::Relaxed)
        } else {
            self.prev_frame_motion_blur_active
                .load(std::sync::atomic::Ordering::Relaxed)
        };
        if should_copy_prev_frame {
            encoder.copy_texture_to_texture(
                wgpu::ImageCopyTexture {
                    texture: &self.ldr_output_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::ImageCopyTexture {
                    texture: &self.prev_frame_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::Extent3d {
                    width: self.config.width.max(1),
                    height: self.config.height.max(1),
                    depth_or_array_layers: 1,
                },
            );
            self.prev_frame_valid
                .store(true, std::sync::atomic::Ordering::Relaxed);
        } else if !retain_frozen {
            self.prev_frame_valid
                .store(false, std::sync::atomic::Ordering::Relaxed);
        }
    }
}
