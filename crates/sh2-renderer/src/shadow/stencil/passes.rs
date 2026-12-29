use crate::gpu_map::GpuMap;
use sh2_assets::formats::map::BatchGroup;

use super::super::blur;
use super::super::volume::ShadowVolumeVertex;
use super::StencilShadowPipeline;

impl StencilShadowPipeline {
    /// Encodes the two-pass stencil shadow volume pass + darkening quad onto `hdr_color_view`
    /// (`0x445540`) using the dedicated `Depth24PlusStencil8` target.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_stencil_volume_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        stencil_depth_view: &wgpu::TextureView,
        camera_bind_group: &wgpu::BindGroup,
        darken_bind_group: &wgpu::BindGroup,
        gpu_map: Option<&GpuMap>,
        vis_filter: Option<&sh2_core::events::stageparts::MapPartVisibilityFilter>,
        volume_buffer: &wgpu::Buffer,
        volume_vertex_count: u32,
        frustum: Option<&crate::Frustum>,
    ) {
        let single;
        let maps: &[crate::MapDrawItem<'_>] = if let Some(m) = gpu_map {
            single = [crate::MapDrawItem::new(m, None)];
            &single
        } else {
            &[]
        };
        self.encode_stencil_volume_pass_multi(
            encoder,
            hdr_color_view,
            screen_shadow_view,
            stencil_depth_view,
            camera_bind_group,
            darken_bind_group,
            maps,
            &[],
            &[],
            vis_filter,
            volume_buffer,
            volume_vertex_count,
            frustum,
        );
    }

    /// Multi-tile variant of [`Self::encode_stencil_volume_pass`] (`SH2-183`), also priming
    /// `stencil_depth_view` with opaque skeletal meshes (`SH2-406`) when `skeletal_meshes` is
    /// non-empty (`Check_DrawOrder == CharacterBeforeShadow`), and populating `screen_shadow_view`
    /// for Pass 2b cohesion (`SH2-442`).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_stencil_volume_pass_multi(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        stencil_depth_view: &wgpu::TextureView,
        camera_bind_group: &wgpu::BindGroup,
        darken_bind_group: &wgpu::BindGroup,
        maps: &[crate::MapDrawItem<'_>],
        skeletal_meshes: &[crate::SkeletalDrawItem<'_>],
        skeletal_bone_bind_groups: &[wgpu::BindGroup],
        vis_filter: Option<&sh2_core::events::stageparts::MapPartVisibilityFilter>,
        volume_buffer: &wgpu::Buffer,
        volume_vertex_count: u32,
        frustum: Option<&crate::Frustum>,
    ) {
        if volume_vertex_count == 0 {
            return;
        }

        // Pass A: Depth prepass (static maps + opaque skeletal meshes) + Z-fail stencil counting
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PS2 Stencil Shadow Volume Count Pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: stencil_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Store,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            self.encode_depth_prepass_maps(
                &mut rpass,
                camera_bind_group,
                darken_bind_group,
                maps,
                vis_filter,
                frustum,
            );
            self.encode_depth_prepass_skeletal(
                &mut rpass,
                camera_bind_group,
                skeletal_meshes,
                skeletal_bone_bind_groups,
            );

            let byte_len =
                (volume_vertex_count as usize * std::mem::size_of::<ShadowVolumeVertex>()) as u64;
            rpass.set_pipeline(&self.volume_stencil_pipeline);
            rpass.set_bind_group(0, camera_bind_group, &[]);
            rpass.set_bind_group(1, darken_bind_group, &[]);
            rpass.set_vertex_buffer(0, volume_buffer.slice(0..byte_len));
            rpass.draw(0..volume_vertex_count, 0..1);
        }

        // Pass B: Full-screen darkening quad where stencil != 0 + MRT `screen_shadow_view` (`SH2-442`)
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PS2 Stencil Shadow Darkening Quad Pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: hdr_color_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: screen_shadow_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: stencil_depth_view,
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

            rpass.set_pipeline(&self.darken_quad_pipeline);
            rpass.set_bind_group(0, darken_bind_group, &[]);
            rpass.set_stencil_reference(0);
            rpass.draw(0..3, 0..1);
        }
    }

    fn encode_depth_prepass_maps<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        camera_bind_group: &'a wgpu::BindGroup,
        darken_bind_group: &'a wgpu::BindGroup,
        maps: &[crate::MapDrawItem<'a>],
        vis_filter: Option<&sh2_core::events::stageparts::MapPartVisibilityFilter>,
        frustum: Option<&crate::Frustum>,
    ) {
        let mut bound = false;
        for item in maps {
            let map = item.gpu_map;
            let opaque = map.batches_for_group(BatchGroup::Opaque);
            if opaque.is_empty() {
                continue;
            }
            if let Some(f) = frustum {
                if !map.intersects_frustum(f) {
                    continue;
                }
            }
            let (Some(vbuf), Some(ibuf)) = (&map.vertex_buffer, &map.index_buffer) else {
                continue;
            };
            if !bound {
                rpass.set_pipeline(&self.depth_prepass_pipeline);
                rpass.set_bind_group(0, camera_bind_group, &[]);
                rpass.set_bind_group(1, darken_bind_group, &[]);
                bound = true;
            }
            rpass.set_vertex_buffer(0, vbuf.slice(..));
            rpass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
            for batch in opaque {
                if !map.is_batch_visible_with(batch, vis_filter) {
                    continue;
                }
                if let Some(f) = frustum {
                    if !f.intersects_aabb(batch.bounds_min, batch.bounds_max) {
                        continue;
                    }
                }
                if let Some(index_range) = batch.index_range() {
                    rpass.draw_indexed(index_range, batch.base_vertex, 0..1);
                }
            }
        }
    }

    /// Renders opaque skeletal character/FPS-hand meshes into `stencil_depth_view` (`SH2-406`)
    /// so Z-fail stencil shadow volumes behind characters/foreground FPS hands never paint over
    /// foreground skeletal pixels (`Draw_Character_And_Shadow` `0x001a0500` hardware Z-buffer).
    fn encode_depth_prepass_skeletal<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        camera_bind_group: &'a wgpu::BindGroup,
        skeletal_meshes: &'a [crate::SkeletalDrawItem<'a>],
        skeletal_bone_bind_groups: &'a [wgpu::BindGroup],
    ) {
        if skeletal_meshes.is_empty() {
            return;
        }
        let mut bound = false;
        for (i, (mesh, matrices, _)) in skeletal_meshes.iter().enumerate() {
            let is_reflected = crate::scene::skeletal_pass::is_reflected_skin_matrices(matrices);
            let has_opaque = mesh.primitives.iter().any(|p| {
                !p.is_transparent && p.draw_range(mesh.player_visibility, is_reflected).is_some()
            });
            if !has_opaque {
                continue;
            }
            if !bound {
                rpass.set_pipeline(&self.skeletal_depth_prepass_pipeline);
                rpass.set_bind_group(0, camera_bind_group, &[]);
                bound = true;
            }
            let bone_bg = skeletal_bone_bind_groups.get(i).unwrap_or(if is_reflected {
                &mesh.mirror_bone_bind_group
            } else {
                &mesh.bone_bind_group
            });
            rpass.set_bind_group(1, bone_bg, &[]);
            rpass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
            rpass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            for prim in &mesh.primitives {
                if prim.is_transparent {
                    continue;
                }
                if let Some(range) = prim.draw_range(mesh.player_visibility, is_reflected) {
                    rpass.draw_indexed(range, 0, 0..1);
                }
            }
        }
    }

    /// Encodes Z-fail stencil counting, extracts the binary stencil mask into `mask_view`, and
    /// executes the PS2 4-pass ping-pong soft shadow blur + dual GS composite mode
    /// (`SLUS_202.28` `shdw_shadow_filter_main` `0x001767e0`, `sh2gfw_Set_FilterData` `0x00175f90`).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_soft_stencil_blur_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        stencil_depth_view: &wgpu::TextureView,
        mask_view: &wgpu::TextureView,
        mask_bind_group: &wgpu::BindGroup,
        bilateral_bind_group: Option<&wgpu::BindGroup>,
        blur_pipeline: &blur::ShadowBlurPipeline,
        composite_mode: blur::ShadowCompositeMode,
        camera_bind_group: &wgpu::BindGroup,
        darken_bind_group: &wgpu::BindGroup,
        gpu_map: Option<&GpuMap>,
        vis_filter: Option<&sh2_core::events::stageparts::MapPartVisibilityFilter>,
        volume_buffer: &wgpu::Buffer,
        volume_vertex_count: u32,
        frustum: Option<&crate::Frustum>,
    ) {
        let single;
        let maps: &[crate::MapDrawItem<'_>] = if let Some(m) = gpu_map {
            single = [crate::MapDrawItem::new(m, None)];
            &single
        } else {
            &[]
        };
        self.encode_soft_stencil_blur_pass_multi(
            encoder,
            hdr_color_view,
            screen_shadow_view,
            stencil_depth_view,
            mask_view,
            mask_bind_group,
            bilateral_bind_group,
            blur_pipeline,
            composite_mode,
            camera_bind_group,
            darken_bind_group,
            maps,
            &[],
            &[],
            vis_filter,
            volume_buffer,
            volume_vertex_count,
            frustum,
        );
    }

    /// Multi-tile variant of [`Self::encode_soft_stencil_blur_pass`] (`SH2-183`), also priming
    /// `stencil_depth_view` with opaque skeletal meshes (`SH2-406`) when `skeletal_meshes` is
    /// non-empty (`Check_DrawOrder == CharacterBeforeShadow`). When `bilateral_bind_group` is
    /// `Some`, executes the opt-in depth-aware bilateral soft composite (`EnhancedEditionSoft`);
    /// when `None`, executes the exact 1:1 PS2 4-pass 256×256 GS filter (`ClassicPs2Stencil`, `SH2-442`).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_soft_stencil_blur_pass_multi(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        stencil_depth_view: &wgpu::TextureView,
        mask_view: &wgpu::TextureView,
        mask_bind_group: &wgpu::BindGroup,
        bilateral_bind_group: Option<&wgpu::BindGroup>,
        blur_pipeline: &blur::ShadowBlurPipeline,
        composite_mode: blur::ShadowCompositeMode,
        camera_bind_group: &wgpu::BindGroup,
        darken_bind_group: &wgpu::BindGroup,
        maps: &[crate::MapDrawItem<'_>],
        skeletal_meshes: &[crate::SkeletalDrawItem<'_>],
        skeletal_bone_bind_groups: &[wgpu::BindGroup],
        vis_filter: Option<&sh2_core::events::stageparts::MapPartVisibilityFilter>,
        volume_buffer: &wgpu::Buffer,
        volume_vertex_count: u32,
        frustum: Option<&crate::Frustum>,
    ) {
        if volume_vertex_count == 0 {
            return;
        }

        // Pass A: Depth prepass (static maps + opaque skeletal meshes) + Z-fail stencil counting
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PS2 Soft Stencil Shadow Volume Count Pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: stencil_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Store,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });

            self.encode_depth_prepass_maps(
                &mut rpass,
                camera_bind_group,
                darken_bind_group,
                maps,
                vis_filter,
                frustum,
            );
            self.encode_depth_prepass_skeletal(
                &mut rpass,
                camera_bind_group,
                skeletal_meshes,
                skeletal_bone_bind_groups,
            );

            let byte_len =
                (volume_vertex_count as usize * std::mem::size_of::<ShadowVolumeVertex>()) as u64;
            rpass.set_pipeline(&self.volume_stencil_pipeline);
            rpass.set_bind_group(0, camera_bind_group, &[]);
            rpass.set_bind_group(1, darken_bind_group, &[]);
            rpass.set_vertex_buffer(0, volume_buffer.slice(0..byte_len));
            rpass.draw(0..volume_vertex_count, 0..1);
        }

        // Pass B: Extract binary stencil mask (stencil != 0 -> 1.0)
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PS2 Soft Stencil Mask Extract Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: mask_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: stencil_depth_view,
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
            rpass.set_pipeline(&blur_pipeline.mask_extract_pipeline);
            rpass.set_stencil_reference(0);
            rpass.draw(0..3, 0..1);
        }

        // Pass C: Depth-aware bilateral composite (`EnhancedEditionSoft`, `SH2-442`) OR exact 1:1
        // PS2 4-pass ping-pong bilinear blur + dual GS composite (`0x001767e0` + `0x00175f90`).
        if let Some(bilateral_bg) = bilateral_bind_group {
            blur_pipeline.encode_bilateral_composite(
                encoder,
                bilateral_bg,
                hdr_color_view,
                screen_shadow_view,
                composite_mode,
            );
        } else {
            blur_pipeline.encode_blur_and_composite(
                encoder,
                mask_bind_group,
                hdr_color_view,
                screen_shadow_view,
                composite_mode,
            );
        }
    }

    /// Encodes single-hit order-independent floor drop shadows (`SLUS_202.28` `0x001a4890`
    /// GS `DATE=1, DATM=0`; SH2:EE `IDirect3DDevice8.cpp:2031-2052`, `SH2-423`):
    /// 1. Primes `stencil_depth_view` (`Depth24PlusStencil8`) with static maps and opaque skeletal
    ///    meshes so drop shadows are depth-occluded by foreground walls and characters.
    /// 2. Draws flattened `.kg1` triangles into `mask_view` using `BlendOperation::Max` so
    ///    overlapping layers take `max(alpha)` rather than compounding `1 - (1 - a)^N -> 1.0`.
    /// 3. Composites `mask_view` onto `hdr_color_view` once via `ALPHA_BLENDING`.
    #[allow(clippy::too_many_arguments)]
    pub fn encode_drop_shadow_pass_multi(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        preserve_screen_shadow: bool,
        stencil_depth_view: &wgpu::TextureView,
        mask_view: &wgpu::TextureView,
        mask_bind_group: &wgpu::BindGroup,
        camera_bind_group: &wgpu::BindGroup,
        darken_bind_group: &wgpu::BindGroup,
        maps: &[crate::MapDrawItem<'_>],
        skeletal_meshes: &[crate::SkeletalDrawItem<'_>],
        skeletal_bone_bind_groups: &[wgpu::BindGroup],
        vis_filter: Option<&sh2_core::events::stageparts::MapPartVisibilityFilter>,
        drop_buffer: &wgpu::Buffer,
        drop_vertex_count: u32,
        frustum: Option<&crate::Frustum>,
    ) {
        if drop_vertex_count == 0 {
            return;
        }

        // Pass A: Depth prepass into `Depth24PlusStencil8`
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PS2 Drop Shadow Depth Prepass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: stencil_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            self.encode_depth_prepass_maps(
                &mut rpass,
                camera_bind_group,
                darken_bind_group,
                maps,
                vis_filter,
                frustum,
            );
            self.encode_depth_prepass_skeletal(
                &mut rpass,
                camera_bind_group,
                skeletal_meshes,
                skeletal_bone_bind_groups,
            );
        }

        // Pass B: Max-alpha mask rasterization (single-hit, order-independent)
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PS2 Drop Shadow Max-Alpha Mask Pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: mask_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: stencil_depth_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let byte_len =
                (drop_vertex_count as usize * std::mem::size_of::<ShadowVolumeVertex>()) as u64;
            rpass.set_pipeline(&self.drop_mask_pipeline);
            rpass.set_bind_group(0, camera_bind_group, &[]);
            rpass.set_bind_group(1, darken_bind_group, &[]);
            rpass.set_vertex_buffer(0, drop_buffer.slice(0..byte_len));
            rpass.draw(0..drop_vertex_count, 0..1);
        }

        // Pass C: Single fullscreen composite onto HDR scene color target + MRT `screen_shadow_view` (`SH2-442`)
        {
            let shadow_load_op = if preserve_screen_shadow {
                wgpu::LoadOp::Load
            } else {
                wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT)
            };
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PS2 Drop Shadow Single-Hit Composite Pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: hdr_color_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: screen_shadow_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: shadow_load_op,
                            store: wgpu::StoreOp::Store,
                        },
                    }),
                ],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            rpass.set_pipeline(&self.drop_composite_pipeline);
            rpass.set_bind_group(0, mask_bind_group, &[]);
            rpass.set_bind_group(1, darken_bind_group, &[]);
            rpass.draw(0..3, 0..1);
        }
    }
}
