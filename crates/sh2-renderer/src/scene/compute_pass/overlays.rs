//! Post-fog effect overlay render pass draw helpers: Effect2 blood pools/sprays, Hyper Spray /
//! acid-spit mist billboards, 3D fog particles, screen fog, and additive 7-sprite lens flares.

use crate::RenderContext;

impl RenderContext {
    /// Draws `SH2-100` alpha-blended & additive 3D FX batches (e.g. `ru21` burning staircase
    /// fire, smoke, insects, muzzle flash) with per-sheet `.tbn2` bind groups. When `enable_fog`
    /// is active, called in Pass 2b immediately after `draw_skeletal_transparent_post_fog` so
    /// flames never split between opaque hair caps and transparent hair cards (`SLUS_202.28`
    /// `Draw_Character_And_Shadow` `0x001a0500` precedes `EFCTKickPacket`; `SH2-424`).
    pub(crate) fn draw_billboard_fx_in_pass<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        if let Ok(fx_batches) = self.billboard_fx_batches.lock() {
            if !fx_batches.alpha.is_empty() || !fx_batches.additive.is_empty() {
                let stride = std::mem::size_of::<crate::effects::GpuFxQuad>() as u64;
                if !fx_batches.alpha.is_empty() {
                    rpass.set_pipeline(&self.billboard_fx_pipeline.pipeline_alpha);
                    for batch in &fx_batches.alpha {
                        let byte_start = u64::from(batch.start) * stride;
                        let byte_end = u64::from(batch.start + batch.count) * stride;
                        rpass.set_bind_group(
                            0,
                            &self.billboard_fx_bind_groups[batch.slot as usize],
                            &[],
                        );
                        rpass.set_vertex_buffer(
                            0,
                            self.billboard_fx_alpha_buffer.slice(byte_start..byte_end),
                        );
                        rpass.draw(0..6, 0..batch.count);
                    }
                }
                if !fx_batches.additive.is_empty() {
                    rpass.set_pipeline(&self.billboard_fx_pipeline.pipeline_additive);
                    for batch in &fx_batches.additive {
                        let byte_start = u64::from(batch.start) * stride;
                        let byte_end = u64::from(batch.start + batch.count) * stride;
                        rpass.set_bind_group(
                            0,
                            &self.billboard_fx_bind_groups[batch.slot as usize],
                            &[],
                        );
                        rpass.set_vertex_buffer(
                            0,
                            self.billboard_fx_additive_buffer
                                .slice(byte_start..byte_end),
                        );
                        rpass.draw(0..6, 0..batch.count);
                    }
                }
            }
        }
    }

    /// Draws depth-tested post-fog unfogged (`D3DRS_FOGENABLE = 0`) 3D FX quads (e.g. `ru73`
    /// Vanilla stairwell black pit cover quad `sh2pc.exe` `0x004413ad..0x0044159d`) into an
    /// already-open post-fog depth-attached render pass (`SH2-407`).
    pub(super) fn draw_post_fog_billboard_fx_in_pass<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
    ) {
        if let Ok(fx_batches) = self.billboard_fx_batches.lock() {
            if !fx_batches.post_fog_alpha.is_empty() {
                rpass.set_pipeline(&self.billboard_fx_pipeline.pipeline_alpha);
                let stride = std::mem::size_of::<crate::effects::GpuFxQuad>() as u64;
                for batch in &fx_batches.post_fog_alpha {
                    if batch.count == 0 {
                        continue;
                    }
                    rpass.set_bind_group(
                        0,
                        &self.billboard_fx_bind_groups[batch.slot as usize],
                        &[],
                    );
                    let byte_start = u64::from(batch.start) * stride;
                    let byte_end = byte_start + u64::from(batch.count) * stride;
                    rpass.set_vertex_buffer(
                        0,
                        self.billboard_fx_alpha_buffer.slice(byte_start..byte_end),
                    );
                    rpass.draw(0..6, 0..batch.count);
                }
            }
        }
    }

    /// Draws `Effect2/hh_class_blood_*.c` subtractive / alpha-fallback blood quads (`SLUS_202.28`
    /// `0x00253eb0` / `0x00254ea0` / `0x00255c20`, `ALPHA_1 = 0x8000000042`; `sh2pc.exe`
    /// `0x004cdc20`, `D3DBLENDOP_REVSUBTRACT`) into an already-open depth-attached render pass
    /// (`SH2-79`, `SH2-243`, `SH2-296`).
    pub(super) fn draw_blood_in_pass<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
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
        rpass.set_pipeline(pipe);
        rpass.set_bind_group(0, &self.blood_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.blood_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..blood_count);
    }

    /// Draws depth-tested Hyper Spray & Lying Figure acid-spit mist billboards
    /// (`enEfctDrawPoisonFog` `0x0014efa0`, `enEfctDrawSpray` `0x00150000`, `sh2pc.exe`
    /// `FUN_004a4190` `0x004a4190`) into an already-open depth-attached render pass (`SH2-228`, `SH2-296`).
    pub(super) fn draw_spray_mist_in_pass<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        let spray_count = self
            .spray_mist_particle_count
            .load(std::sync::atomic::Ordering::Relaxed);
        if spray_count == 0 {
            return;
        }
        let byte_len = (spray_count as usize
            * std::mem::size_of::<crate::effects::GpuSprayParticle>())
            as wgpu::BufferAddress;
        rpass.set_pipeline(&self.spray_mist_pipeline.pipeline);
        rpass.set_bind_group(0, &self.spray_mist_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.spray_mist_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..spray_count);
    }

    /// Draws localized 3D proximity fog particle billboards (`fogMakePacket` `0x0016bb70`,
    /// `sh2pc.exe` `FUN_00486fc0` `0x00486fc0`) into an already-open depthless render pass (`SH2-296`).
    pub(super) fn draw_fog_particles_in_pass<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        particle_count: u32,
    ) {
        if particle_count == 0 {
            return;
        }
        let byte_len = (particle_count as usize * std::mem::size_of::<crate::fog::GpuFogParticle>())
            as wgpu::BufferAddress;
        rpass.set_pipeline(&self.fog_particle_pipeline.pipeline);
        rpass.set_bind_group(0, &self.fog_particle_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.fog_particle_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..particle_count);
    }

    /// Draws 1:1 fullscreen `fog_view_screen_fog` (`SLUS_202.28` `0x0016c1c0`, `sh2pc.exe`
    /// `FUN_00487210` `0x00487210`) into an already-open depthless render pass (`SH2-197`, `SH2-296`).
    pub(super) fn draw_screen_fog_in_pass<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        rpass.set_pipeline(&self.screen_fog_pipeline.pipeline);
        rpass.set_bind_group(0, &self.screen_fog_bind_group, &[]);
        rpass.draw(0..3, 0..1);
    }

    /// Draws additive 7-sprite screen-space lens flares (`SLUS_202.28` `Spack_All_Draw` `0x001a0630`
    /// -> `Kari_LensFlare_DrawExec` `0x00186fd0`, `Lens/kari_lf_draw.c:809`) into an already-open
    /// depthless render pass (`SH2-81`, `SH2-275`, `SH2-296`).
    pub(super) fn draw_lens_flare_in_pass<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        flare_count: u32,
    ) {
        if flare_count == 0 {
            return;
        }
        let byte_len = (flare_count as usize
            * std::mem::size_of::<crate::effects::GpuLensFlareQuad>())
            as wgpu::BufferAddress;
        rpass.set_pipeline(&self.lens_flare_pipeline.pipeline);
        rpass.set_bind_group(0, &self.lens_flare_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.lens_flare_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..flare_count);
    }

    /// Draws additive Toluca Lake lighthouse beacon (`sh2pc.exe` Effect2 Class `56` `0x004dbb60`,
    /// `flear.tbn2`) reusing [`crate::effects::LensFlarePipeline`] (`SH2-428`).
    pub(super) fn draw_lighthouse_beacon_in_pass<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        let byte_len =
            std::mem::size_of::<crate::effects::GpuLensFlareQuad>() as wgpu::BufferAddress;
        rpass.set_pipeline(&self.lens_flare_pipeline.pipeline);
        rpass.set_bind_group(0, &self.lighthouse_beacon_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.lighthouse_beacon_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..1);
    }

    /// Encodes the merged depthless post-fog overlay pass (`fog_color_view`, `depth_stencil: None`,
    /// `SH2-296`): 3D Fog Particles -> Screen Fog (`fog_view_screen_fog`, `SH2-197`) -> Additive
    /// 7-Sprite Lens Flares (`SH2-81`, `SH2-275`) -> Lighthouse Beacon (`SH2-428`).
    pub(super) fn encode_post_fog_depthless_overlays(&self, encoder: &mut wgpu::CommandEncoder) {
        let particle_count = self
            .fog_particle_count
            .load(std::sync::atomic::Ordering::Relaxed);
        let screen_fog_active = self
            .screen_fog_active
            .load(std::sync::atomic::Ordering::Relaxed);
        let flare_count = self
            .lens_flare_quad_count
            .load(std::sync::atomic::Ordering::Relaxed);
        let beacon_active = self
            .lighthouse_beacon_active
            .load(std::sync::atomic::Ordering::Relaxed);
        if particle_count == 0 && !screen_fog_active && flare_count == 0 && !beacon_active {
            return;
        }
        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Post-Depth-Fog Depthless Overlay Pass (SH2-296)"),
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
        if particle_count > 0 {
            self.draw_fog_particles_in_pass(&mut rpass, particle_count);
        }
        if screen_fog_active {
            self.draw_screen_fog_in_pass(&mut rpass);
        }
        if flare_count > 0 {
            self.draw_lens_flare_in_pass(&mut rpass, flare_count);
        }
        if beacon_active {
            self.draw_lighthouse_beacon_in_pass(&mut rpass);
        }
    }

    /// Encodes a standalone depthless lens flare / lighthouse beacon pass into `color_view`
    /// (used by the fog-disabled branch).
    pub(super) fn encode_lens_flare_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
    ) {
        let flare_count = self
            .lens_flare_quad_count
            .load(std::sync::atomic::Ordering::Relaxed);
        let beacon_active = self
            .lighthouse_beacon_active
            .load(std::sync::atomic::Ordering::Relaxed);
        if flare_count == 0 && !beacon_active {
            return;
        }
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
        if flare_count > 0 {
            self.draw_lens_flare_in_pass(&mut rpass, flare_count);
        }
        if beacon_active {
            self.draw_lighthouse_beacon_in_pass(&mut rpass);
        }
    }
}
