//! Post-fog effect overlay render passes: Effect2 blood pools/sprays, Hyper Spray / acid-spit
//! mist billboards, and additive 7-sprite screen-space lens flares.

use crate::RenderContext;

impl RenderContext {
    /// Encodes the depth-tested `Effect2/hh_class_blood_*.c` subtractive / alpha-fallback blood
    /// pass (`SLUS_202.28` `0x00253eb0` / `0x00254ea0` / `0x00255c20`, `ALPHA_1 = 0x8000000042`;
    /// `sh2pc.exe` `0x004cdc20`, `D3DBLENDOP_REVSUBTRACT`) into `color_view` against the scene
    /// depth buffer (`SH2-79`, `SH2-243`).
    pub(super) fn encode_blood_pass(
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
    pub(super) fn encode_spray_mist_pass(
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
    pub(super) fn encode_lens_flare_pass(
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
