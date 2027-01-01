//! Unified-Z render pass encoding for PS2 `.kg1`/`.kg2` stencil shadow volumes (`0x445540`),
//! 4-pass soft/bilateral stencil blur (`0x001767e0`, `SH2-442`), and single-hit floor drop
//! shadows (`0x5a7c90`).
//!
//! All three passes consume the unified scene depth-stencil target populated by Pass 1
//! (`depth_ops: Load` / read-only, `stencil_ops: Clear(0)`), eliminating duplicate opaque-only
//! depth prepasses (`SH2-444`) and matching the PS2/PC hardware Z-buffer (`Draw_Character_And_Shadow`
//! `0x001a0500`) across backface-culled walls, alpha-cutout foliage, and foreground characters,
//! while populating `screen_shadow_view` for Pass 2b decal/transparent/hair/blood cohesion (`SH2-442`).

use super::super::blur;
use super::super::volume::ShadowVolumeVertex;
use super::StencilShadowPipeline;

impl StencilShadowPipeline {
    /// Encodes the two-pass stencil shadow volume pass + darkening quad onto `hdr_color_view`
    /// and MRT `screen_shadow_view` (`0x445540`, `SH2-442`) directly against the unified scene
    /// `depth_stencil_view` (`LoadOp::Load` on depth, `LoadOp::Clear(0)` on stencil; `SH2-444`).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_stencil_volume_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        depth_stencil_view: &wgpu::TextureView,
        camera_bind_group: &wgpu::BindGroup,
        darken_bind_group: &wgpu::BindGroup,
        volume_buffer: &wgpu::Buffer,
        volume_vertex_count: u32,
    ) {
        if volume_vertex_count == 0 {
            return;
        }

        // Pass A: Z-fail stencil counting against the unified Pass 1 scene Z-buffer
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PS2 Stencil Shadow Volume Count Pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_stencil_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Store,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            let byte_len =
                (volume_vertex_count as usize * std::mem::size_of::<ShadowVolumeVertex>()) as u64;
            rpass.set_pipeline(&self.volume_stencil_pipeline);
            rpass.set_bind_group(0, camera_bind_group, &[0]);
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
                        depth_slice: None,
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: screen_shadow_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    }),
                ],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_stencil_view,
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

            rpass.set_pipeline(&self.darken_quad_pipeline);
            rpass.set_bind_group(0, darken_bind_group, &[]);
            rpass.set_stencil_reference(0);
            rpass.draw(0..3, 0..1);
        }
    }

    /// Encodes Z-fail stencil counting against the unified scene `depth_stencil_view`, extracts
    /// the binary stencil mask into `mask_view`, and executes either the opt-in 2-pass separable
    /// depth-aware bilateral soft composite (`EnhancedEditionSoft`, `SH2-442`, `SH2-445`) when
    /// `bilateral_ctx` is `Some` or the exact 1:1 PS2 4-pass ping-pong soft shadow blur + dual GS
    /// composite mode (`SLUS_202.28` `shdw_shadow_filter_main` `0x001767e0`, `sh2gfw_Set_FilterData`
    /// `0x00175f90`, `SH2-444`).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_soft_stencil_blur_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        depth_stencil_view: &wgpu::TextureView,
        mask_view: &wgpu::TextureView,
        mask_bind_group: &wgpu::BindGroup,
        bilateral_ctx: Option<&blur::BilateralSeparableCtx<'_>>,
        blur_pipeline: &blur::ShadowBlurPipeline,
        composite_mode: blur::ShadowCompositeMode,
        camera_bind_group: &wgpu::BindGroup,
        _darken_bind_group: &wgpu::BindGroup,
        volume_buffer: &wgpu::Buffer,
        volume_vertex_count: u32,
    ) {
        if volume_vertex_count == 0 {
            return;
        }

        // Pass A: Z-fail stencil counting against the unified Pass 1 scene Z-buffer
        {
            let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("PS2 Soft Stencil Shadow Volume Count Pass"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_stencil_view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Store,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            let byte_len =
                (volume_vertex_count as usize * std::mem::size_of::<ShadowVolumeVertex>()) as u64;
            rpass.set_pipeline(&self.volume_stencil_pipeline);
            rpass.set_bind_group(0, camera_bind_group, &[0]);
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
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_stencil_view,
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
            rpass.set_pipeline(&blur_pipeline.mask_extract_pipeline);
            rpass.set_stencil_reference(0);
            rpass.draw(0..3, 0..1);
        }

        // Pass C: 2-pass separable depth-aware bilateral composite (`EnhancedEditionSoft`, `SH2-445`)
        // OR exact 1:1 PS2 4-pass ping-pong bilinear blur + dual GS composite (`0x001767e0` + `0x00175f90`).
        if let Some(ctx) = bilateral_ctx {
            blur_pipeline.encode_bilateral_composite(
                encoder,
                ctx,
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
    /// GS `DATE=1, DATM=0`; SH2:EE `IDirect3DDevice8.cpp:2031-2052`, `SH2-423`, `SH2-444`):
    /// 1. Draws flattened `.kg1` triangles into `mask_view` using `BlendOperation::Max` tested
    ///    read-only against the unified scene `depth_stencil_view` populated by Pass 1 so
    ///    overlapping layers take `max(alpha)` without re-rendering room or skeletal depth.
    /// 2. Composites `mask_view` onto `hdr_color_view` and MRT `screen_shadow_view` (`SH2-442`)
    ///    either via the 2-pass separable bilateral soft blur (when `bilateral_drop` is `Some`,
    ///    i.e. `EnhancedEditionSoft` and `DropShadowEnv.blur_or_mode != 0`, `SH2-445`) or via
    ///    raw single-hit `ALPHA_BLENDING` (strict `ClassicPs2Stencil` / `Ps2Authentic`).
    #[allow(clippy::too_many_arguments)]
    pub fn encode_drop_shadow_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        hdr_color_view: &wgpu::TextureView,
        screen_shadow_view: &wgpu::TextureView,
        preserve_screen_shadow: bool,
        depth_stencil_view: &wgpu::TextureView,
        mask_view: &wgpu::TextureView,
        mask_bind_group: &wgpu::BindGroup,
        bilateral_drop: Option<(&blur::ShadowBlurPipeline, &blur::BilateralSeparableCtx<'_>)>,
        camera_bind_group: &wgpu::BindGroup,
        darken_bind_group: &wgpu::BindGroup,
        drop_buffer: &wgpu::Buffer,
        drop_vertex_count: u32,
    ) {
        if drop_vertex_count == 0 {
            return;
        }

        // Pass A: Max-alpha mask rasterization (single-hit, order-independent) against Pass 1 Z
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
                    depth_slice: None,
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth_stencil_view,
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
            let byte_len =
                (drop_vertex_count as usize * std::mem::size_of::<ShadowVolumeVertex>()) as u64;
            rpass.set_pipeline(&self.drop_mask_pipeline);
            rpass.set_bind_group(0, camera_bind_group, &[0]);
            rpass.set_vertex_buffer(0, drop_buffer.slice(0..byte_len));
            rpass.draw(0..drop_vertex_count, 0..1);
        }

        // Pass B: Softened 2-pass bilateral composite (`EnhancedEditionSoft` + `blur_or_mode != 0`,
        // `SH2-445`) OR exact raw single-hit fullscreen composite (`ClassicPs2Stencil` / `blur_or_mode == 0`).
        if let Some((blur_pipeline, ctx)) = bilateral_drop {
            blur_pipeline.encode_bilateral_drop_composite(
                encoder,
                ctx,
                hdr_color_view,
                screen_shadow_view,
                darken_bind_group,
                preserve_screen_shadow,
            );
            return;
        }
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
                        depth_slice: None,
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: screen_shadow_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: shadow_load_op,
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    }),
                ],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            rpass.set_pipeline(&self.drop_composite_pipeline);
            rpass.set_bind_group(0, mask_bind_group, &[]);
            rpass.set_bind_group(1, darken_bind_group, &[]);
            rpass.draw(0..3, 0..1);
        }
    }
}
