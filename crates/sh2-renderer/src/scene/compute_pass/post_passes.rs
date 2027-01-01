//! Post-processing compute dispatch extracted from `scene/compute_pass/mod.rs` (`SH2-469`):
//! Pre-Grain SMAA 1x (`SH2-86`), [`crate::post::PostProcessPipeline`], 16-bit linear scRGB
//! [`crate::post::HdrOutputPipeline`] (`SH2-97`), and conditional SDR/HDR `prev_frame_texture`
//! feedback copies (`sh2gfw_Filter_Blur` `0x00177440` / `sh2gfw_Filter_Retain` `0x00179b10`).

use std::sync::atomic::Ordering;
use std::sync::Arc;

use crate::RenderContext;

impl RenderContext {
    /// Dispatches Pre-Grain SMAA 1x (`SH2-86`), [`crate::post::PostProcessPipeline`], optional
    /// 16-bit linear scRGB [`crate::post::HdrOutputPipeline`] (`SH2-97`), and conditional
    /// SDR/HDR `prev_frame_texture` feedback copies (`sh2gfw_Filter_Blur` / `Filter_Retain`).
    pub fn dispatch_post_passes(&self, encoder: &mut wgpu::CommandEncoder) {
        let workgroups_x = self.config.width.div_ceil(16);
        let workgroups_y = self.config.height.div_ceil(16);
        let extent = wgpu::Extent3d {
            width: self.config.width.max(1),
            height: self.config.height.max(1),
            depth_or_array_layers: 1,
        };

        let smaa_post_bg = self.encode_smaa_pass(encoder, workgroups_x, workgroups_y);
        let smaa_applied = smaa_post_bg.is_some();

        {
            let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("Post Process Compute Pass"),
                timestamp_writes: None,
            });
            cpass.set_pipeline(&self.post_pipeline.pipeline);
            let post_bind_group: &wgpu::BindGroup = match smaa_post_bg.as_deref() {
                Some(bg) => bg,
                None if self.config.enable_fog => &self.post_bind_group_fog,
                None => &self.post_bind_group_direct,
            };
            cpass.set_bind_group(0, post_bind_group, &[]);
            cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
        }

        // True 16-bit linear scRGB HDR output pass (`native-upgrade`, `SH2-97`, `SH2-469`):
        // runs only when an HDR `Rgba16Float` swapchain is active, preserving `0.000 nit` OLED
        // blacks, calibrated high-nit peaks, and full PS2 DoF/Glow/Blur/Retain parity.
        let hdr_active = self.is_hdr_output_enabled();
        if hdr_active {
            self.ensure_hdr_output_allocated();
            // Dispatch-time guard (`SH2-469`): never let `hdr_output.wgsl` read `prev_frame_hdr_in`
            // until a live HDR frame has actually been copied into `hdr.prev_frame_texture`.
            let hdr_prev_valid = self.hdr_prev_frame_valid.load(Ordering::Relaxed);
            self.hdr_output_pipeline
                .set_prev_frame_valid(&self.queue, hdr_prev_valid);
            if let Ok(hdr_guard) = self.hdr_output_resources.read() {
                if let Some(ref hdr) = *hdr_guard {
                    let mut cpass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                        label: Some("HDR scRGB Output Compute Pass (SH2-97)"),
                        timestamp_writes: None,
                    });
                    cpass.set_pipeline(&self.hdr_output_pipeline.pipeline);
                    let hdr_bg = if smaa_applied {
                        hdr.smaa_bind_group
                            .as_ref()
                            .unwrap_or(if self.config.enable_fog {
                                &hdr.fog_bind_group
                            } else {
                                &hdr.direct_bind_group
                            })
                    } else if self.config.enable_fog {
                        &hdr.fog_bind_group
                    } else {
                        &hdr.direct_bind_group
                    };
                    cpass.set_bind_group(0, hdr_bg, &[]);
                    cpass.dispatch_workgroups(workgroups_x, workgroups_y, 1);
                }
            }
        }

        self.encode_prev_frame_feedback_copy(encoder, extent, hdr_active);
    }

    /// Pre-Grain SMAA 1x (`native-upgrade`, `SH2-86`, zero-copy `SH2-504`): runs BEFORE
    /// `PostProcessPipeline` so alpha-cutout foliage (`SH2-70`) and high-contrast edges are
    /// antialiased while the 30 Hz film-grain overlay remains crisp on top. Skipped when
    /// `SmaaQuality::Off`.
    ///
    /// Returns the cached zero-copy [`crate::post::PostProcessPipeline`] bind group reading
    /// `smaa.output_view` directly (eliminating the full-resolution `Rgba16Float` copy back into
    /// `fog_color_texture` / `hdr_color_texture`, ~132 MB/frame saved at 4K).
    fn encode_smaa_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        workgroups_x: u32,
        workgroups_y: u32,
    ) -> Option<Arc<wgpu::BindGroup>> {
        if self.smaa_quality() == crate::post::SmaaQuality::Off {
            return None;
        }
        self.ensure_smaa_allocated();
        if let Ok(smaa_guard) = self.smaa_resources.read() {
            if let Some(ref res) = *smaa_guard {
                let (edge_bg, weights_bg, blend_bg) = if self.config.enable_fog {
                    &res.smaa.fog_bind_groups
                } else {
                    &res.smaa.direct_bind_groups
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
                return Some(Arc::clone(&res.post_bind_group));
            }
        }
        None
    }

    /// Copies finished LDR (and, when active, `Rgba16Float` scRGB HDR) output into its
    /// `prev_frame_texture` only when temporal feedback is active (`sh2gfw_Filter_Blur`
    /// `0x00177440` with `motion_blur_strength > 0.001`) or once on the transition into
    /// `POST_FLAG_FILTER_RETAIN` (`sh2gfw_Filter_Retain` `0x00179b10`) (`SH2-225`, `SH2-469`).
    fn encode_prev_frame_feedback_copy(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        extent: wgpu::Extent3d,
        hdr_active: bool,
    ) {
        let retain_frozen = self.filter_retain_frozen.load(Ordering::Relaxed);
        let should_copy_prev_frame = if retain_frozen {
            self.prev_frame_retain_capture_pending
                .swap(false, Ordering::Relaxed)
        } else {
            self.prev_frame_motion_blur_active.load(Ordering::Relaxed)
        };
        if should_copy_prev_frame {
            encoder.copy_texture_to_texture(
                wgpu::TexelCopyTextureInfo {
                    texture: &self.ldr_output_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                wgpu::TexelCopyTextureInfo {
                    texture: &self.prev_frame_texture,
                    mip_level: 0,
                    origin: wgpu::Origin3d::ZERO,
                    aspect: wgpu::TextureAspect::All,
                },
                extent,
            );
            if hdr_active {
                if let Ok(hdr_guard) = self.hdr_output_resources.read() {
                    if let Some(ref hdr) = *hdr_guard {
                        encoder.copy_texture_to_texture(
                            wgpu::TexelCopyTextureInfo {
                                texture: &hdr.output_texture,
                                mip_level: 0,
                                origin: wgpu::Origin3d::ZERO,
                                aspect: wgpu::TextureAspect::All,
                            },
                            wgpu::TexelCopyTextureInfo {
                                texture: &hdr.prev_frame_texture,
                                mip_level: 0,
                                origin: wgpu::Origin3d::ZERO,
                                aspect: wgpu::TextureAspect::All,
                            },
                            extent,
                        );
                        self.hdr_prev_frame_valid.store(true, Ordering::Relaxed);
                    }
                }
            } else {
                self.hdr_prev_frame_valid.store(false, Ordering::Relaxed);
            }
            self.prev_frame_valid.store(true, Ordering::Relaxed);
        } else if !retain_frozen {
            self.prev_frame_valid.store(false, Ordering::Relaxed);
            self.hdr_prev_frame_valid.store(false, Ordering::Relaxed);
        }
    }
}
