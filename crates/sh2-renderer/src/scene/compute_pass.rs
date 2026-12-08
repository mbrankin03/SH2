//! Post-geometry compute passes: Volumetric Fog, post-depth-fog Toluca Lake water & 3D fog
//! particles, ACES/PS2 Post-Processing, and `prev_frame_texture` feedback copy.

use sh2_assets::formats::map::BatchGroup;
use sh2_core::events::stageparts::MapPartVisibilityFilter;

use crate::frustum::Frustum;
use crate::mirror::PlanarMirrorSpec;
use crate::{MapDrawItem, RenderContext, SkeletalDrawItem};

impl RenderContext {
    /// Dispatches the Volumetric Fog, post-fog map Transparent pass, water, skeletal hair,
    /// 3D fog particles, screen fog, and ACES/PS2 Post-Processing compute passes.
    pub(super) fn dispatch_compute_passes(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        maps: &[MapDrawItem<'_>],
        skeletal_meshes: &[SkeletalDrawItem<'_>],
        vis_filter: Option<&MapPartVisibilityFilter>,
        main_frustum: Option<&Frustum>,
        active_mirror: Option<PlanarMirrorSpec>,
    ) {
        let workgroups_x = self.config.width.div_ceil(16);
        let workgroups_y = self.config.height.div_ceil(16);

        // Subtle grime Contact GTAO (`native-upgrade`, `SH2-102`): runs immediately BEFORE
        // `FogComputePipeline` so crevice darkening naturally fades into distance fog and sits
        // beneath PS2 film grain. Skipped completely in `Ps2Authentic` / `Sh2ee`.
        if self
            .contact_gtao_enabled
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("Contact GTAO Compute Pass (SH2-102)"),
                    timestamp_writes: None,
                });
                cpass.set_pipeline(&self.gtao_pipeline.pipeline);
                cpass.set_bind_group(0, &self.gtao_bind_group, &[]);
                cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
            }
            encoder.copy_texture_to_texture(
                wgpu::ImageCopyTexture {
                    texture: &self.gtao_color_texture,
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

        if self.config.enable_fog {
            {
                let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                    label: Some("Volumetric Fog Compute Pass"),
                    timestamp_writes: None,
                });
                cpass.set_pipeline(&self.fog_pipeline.pipeline);
                cpass.set_bind_group(0, &self.fog_bind_group, &[]);
                cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
            }

            // Render static level `BatchGroup::Transparent` batches (chain-link fences, foliage,
            // road-edge strips) onto `fog_color_view` AFTER `FogComputePipeline` with in-shader
            // PS2 depth fog (`fs_transparent_fogged`) and depth-write enabled (`sh2pc.exe`
            // `FUN_005b4cc0` `0x005b4cc0`, `D3DRS_FOGENABLE = 1`, `D3DRS_ZWRITEENABLE = 1`).
            // Compositing over already-fogged opaque background eliminates dark ghost silhouettes
            // on `cb64` chain-link fences and `ca12` foliage (`SH2-229`) while keeping `cb57`
            // road strips fogged at their own `view_z` (`SH2-209`).
            if !maps.is_empty() {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Map Transparent Post-Depth-Fog Pass"),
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
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                let decal_bg = if active_mirror.is_some_and(|m| m.should_clip_post_fog_decals()) {
                    &self.mirror_decal_geometry_bind_group
                } else {
                    &self.geometry_bind_group
                };
                for item in maps {
                    self.draw_map_batches_for_group_with_camera(
                        &mut rpass,
                        item.gpu_map,
                        item.texture_bind_groups,
                        BatchGroup::Decal,
                        &self.geometry_pipeline.decal_fogged_pipeline,
                        decal_bg,
                        vis_filter,
                        main_frustum,
                    );
                }
                for item in maps {
                    self.draw_map_batches_for_group_with_camera(
                        &mut rpass,
                        item.gpu_map,
                        item.texture_bind_groups,
                        BatchGroup::Transparent,
                        &self.geometry_pipeline.transparent_fogged_pipeline,
                        &self.geometry_bind_group,
                        vis_filter,
                        main_frustum,
                    );
                }
            }

            // Render `Effect2/hh_class_blood_*.c` subtractive blood pools, footprints, & sprays
            // (`SLUS_202.28` `0x00253eb0` / `0x00254ea0` / `0x00255c20`, `ALPHA_1 = 0x8000000042`)
            // AFTER `FogComputePipeline` and `BatchGroup::Decal`/`Transparent` onto `fog_color_view`
            // so blood is never double-fogged and renders above static `.map` floor decals (`SH2-243`).
            self.encode_blood_pass(encoder, &self.fog_color_view);

            // Render Toluca Lake, Forest Pond, and Flooded Hotel Basement water surfaces (`SH2-80`,
            // `SH2-104`, `SH2-199`) AFTER `FogComputePipeline` when depth fog is enabled so water
            // is never double-fogged (`SH2-168`), with pre-water refraction copy and read-only depth.
            self.encode_water_surface_pass(encoder, &self.fog_color_texture, &self.fog_color_view);

            // Render ALL 4096-bucket back-to-front sorted skeletal transparent hair/eyelash
            // triangles (`alpha_u8 >= 1`, `depth_write_enabled: true`) AFTER `FogComputePipeline`
            // (and Toluca Lake water) and BEFORE `FogParticlePipeline` + `ScreenFogPipeline` with
            // in-shader depth fog at each hair fragment's own `view_z` (`SLUS_202.28`
            // `Model3DrawVu0Parts` `0x0012bd50`, `SortTriangleNormal` `0x0012a790`, `SortEnvPrim`
            // `0x00128550` / `0x002a9580`; `sh2pc.exe` `FUN_00503800` `0x00503800`, `FUN_005041c0`,
            // `FUN_00504310`), so hair layers composite back-to-front cleanly, 3D fog billboards
            // behind hair are depth-occluded, and no `a == 255` vs `a <= 254` fog seam occurs (`SH2-206`).
            if !skeletal_meshes.is_empty()
                && self.has_transparent_skeletal_primitives(skeletal_meshes)
            {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Skeletal Transparent Sorted Post-Depth-Fog Pass"),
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
                        stencil_ops: None,
                    }),
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                self.draw_skeletal_transparent_post_fog(&mut rpass, skeletal_meshes);
            }

            // Render Lying Figure acid-spit & Hyper Spray 3D mist billboards (`enEfctDrawPoisonFog`
            // `0x0014efa0`, `enEfctDrawSpray` `0x00150000`, `sh2pc.exe` `FUN_004a4190` `0x004a4190`)
            // AFTER `ShadowBeforeCharacter` deferred characters and AFTER `FogComputePipeline` with
            // depth testing against the final scene depth buffer (`SH2-228`).
            self.encode_spray_mist_pass(encoder, &self.fog_color_view);

            // Render localized 3D proximity fog particle billboards (`fogMakePacket` `0x0016bb70`,
            // `sh2pc.exe` `FUN_00486fc0` `0x00486fc0` `sh2pc_00480000.c:4277,4307`:
            // `D3DRS_FOGENABLE (0x1c) = 0`) AFTER depth fog so dark `FOGCOL` never darkens them.
            let particle_count = self
                .fog_particle_count
                .load(std::sync::atomic::Ordering::Relaxed);
            if particle_count > 0 {
                let byte_len = (particle_count as usize
                    * std::mem::size_of::<crate::fog::GpuFogParticle>())
                    as wgpu::BufferAddress;
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("3D Fog Particle Post-Depth-Fog Pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.fog_color_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rpass.set_pipeline(&self.fog_particle_pipeline.pipeline);
                rpass.set_bind_group(0, &self.fog_particle_bind_group, &[]);
                rpass.set_vertex_buffer(0, self.fog_particle_buffer.slice(0..byte_len));
                rpass.draw(0..6, 0..particle_count);
            }

            // Render 1:1 fullscreen `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`,
            // `Fog/fog.c:2635-2637`; `sh2pc.exe` `FUN_00487210` `0x00487210`,
            // `sh2pc_00480000.c:5817-5819`, frontmost OT entry `0xffffffffffffffff`) AFTER
            // Toluca Lake water, `TransparentFringeFogged` hair fringe, and 3D fog particles so
            // opaque hair (`Opaque`/`TransparentCore`) and translucent hair (`TransparentFringeFogged`)
            // receive identical screen-fog compositing (`SH2-197`).
            if self
                .screen_fog_active
                .load(std::sync::atomic::Ordering::Relaxed)
            {
                let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("Screen Fog Overlay Pass (fog_view_screen_fog)"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &self.fog_color_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                });
                rpass.set_pipeline(&self.screen_fog_pipeline.pipeline);
                rpass.set_bind_group(0, &self.screen_fog_bind_group, &[]);
                rpass.draw(0..3, 0..1);
            }

            // Render additive 7-sprite screen-space lens flares (`SLUS_202.28`
            // `Spack_All_Draw` `0x001a0630` -> `Kari_LensFlare_DrawExec` `0x00186fd0`,
            // `Lens/kari_lf_draw.c:809`) AFTER `draw_skeletal_transparent_post_fog`,
            // spray mist, 3D fog particles, and screen fog so translucent hair (`hhh_jms.mdl`
            // `transp[0]`) never overwrites the additive flashlight halo (`SH2-81`, `SH2-275`).
            self.encode_lens_flare_pass(encoder, &self.fog_color_view);
        } else {
            // Even when `FogComputePipeline` is disabled, draw `Effect2` blood, spray/acid-spit
            // billboards, and screen-space lens flares AFTER `BatchGroup::Decal` and
            // `ShadowBeforeCharacter` deferred characters so neither static decals nor characters
            // overwrite them (`SH2-228`, `SH2-243`, `SH2-275`).
            self.encode_blood_pass(encoder, &self.hdr_color_view);
            self.encode_spray_mist_pass(encoder, &self.hdr_color_view);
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
            let (edge_bg, weights_bg, blend_bg) = if self.config.enable_fog {
                &self.smaa_resources.fog_bind_groups
            } else {
                &self.smaa_resources.direct_bind_groups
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
                    texture: &self.smaa_resources.output_texture,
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
            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("HDR scRGB Output Compute Pass (SH2-97)"),
                timestamp_writes: None,
            });
            cpass.set_pipeline(&self.hdr_output_pipeline.pipeline);
            let hdr_bg = if self.config.enable_fog {
                &self.hdr_output_resources.fog_bind_group
            } else {
                &self.hdr_output_resources.direct_bind_group
            };
            cpass.set_bind_group(0, hdr_bg, &[]);
            cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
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

    /// Encodes the depth-tested `Effect2/hh_class_blood_*.c` subtractive / alpha-fallback blood
    /// pass (`SLUS_202.28` `0x00253eb0` / `0x00254ea0` / `0x00255c20`, `ALPHA_1 = 0x8000000042`;
    /// `sh2pc.exe` `0x004cdc20`, `D3DBLENDOP_REVSUBTRACT`) into `color_view` against the scene
    /// depth buffer (`SH2-79`, `SH2-243`).
    fn encode_blood_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
    ) {
        let blood_count = self
            .blood_quad_count
            .load(std::sync::atomic::Ordering::Relaxed);
        if blood_count == 0 {
            return;
        }
        let byte_len = (blood_count as usize * std::mem::size_of::<crate::effects::GpuBloodQuad>())
            as wgpu::BufferAddress;
        let pipe = if self
            .blood_subtractive_mode
            .load(std::sync::atomic::Ordering::Relaxed)
        {
            &self.blood_pipeline.subtractive_pipeline
        } else {
            &self.blood_pipeline.alpha_pipeline
        };
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Effect2 Blood Post-Fog Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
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
        rpass.set_pipeline(pipe);
        rpass.set_bind_group(0, &self.blood_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.blood_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..blood_count);
    }

    /// Encodes the depth-tested Hyper Spray & Lying Figure acid-spit billboard pass
    /// (`enEfctDrawPoisonFog` `0x0014efa0`, `enEfctDrawSpray` `0x00150000`, `sh2pc.exe`
    /// `FUN_004a4190` `0x004a4190`) into `color_view` against the final scene depth buffer (`SH2-228`).
    fn encode_spray_mist_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
    ) {
        let spray_count = self
            .spray_mist_particle_count
            .load(std::sync::atomic::Ordering::Relaxed);
        if spray_count == 0 {
            return;
        }
        let byte_len = (spray_count as usize
            * std::mem::size_of::<crate::effects::GpuSprayParticle>())
            as wgpu::BufferAddress;
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Spray / Acid Spit Post-Character Mist Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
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
        rpass.set_pipeline(&self.spray_mist_pipeline.pipeline);
        rpass.set_bind_group(0, &self.spray_mist_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.spray_mist_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..spray_count);
    }

    /// Encodes the additive 7-sprite screen-space lens flare pass (`SLUS_202.28`
    /// `Spack_All_Draw` `0x001a0630` -> `Kari_LensFlare_DrawExec` `0x00186fd0`,
    /// `Lens/kari_lf_draw.c:809`) into `color_view` after all opaque/transparent character,
    /// mist, and fog passes (`SH2-81`, `SH2-275`).
    fn encode_lens_flare_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
    ) {
        let flare_count = self
            .lens_flare_quad_count
            .load(std::sync::atomic::Ordering::Relaxed);
        if flare_count == 0 {
            return;
        }
        let byte_len = (flare_count as usize
            * std::mem::size_of::<crate::effects::GpuLensFlareQuad>())
            as wgpu::BufferAddress;
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Lens Flare Additive Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: color_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
        });
        rpass.set_pipeline(&self.lens_flare_pipeline.pipeline);
        rpass.set_bind_group(0, &self.lens_flare_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.lens_flare_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..flare_count);
    }
}
