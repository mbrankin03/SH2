//! Stenciled planar mirror render pass (`SH2-101`, unified single-encoder pass `SH2-182`)
//! and mirror skeletal draw helper.

use std::sync::Arc;

use sh2_assets::formats::map::BatchGroup;
use sh2_core::events::stageparts::MapPartVisibilityFilter;

use crate::frustum::Frustum;
use crate::gpu_map::GpuMap;
use crate::mirror::PlanarMirrorSpec;
use crate::skeletal::SkeletalPassStage;
use crate::{RenderContext, SkeletalDrawItem};

/// Pre-uploaded camera state for Pass 0d (Stenciled Planar Mirror Pass, `SH2-330`).
pub(super) struct PreparedPlanarMirror {
    spec: PlanarMirrorSpec,
    refl_frustum: Option<Frustum>,
}

impl RenderContext {
    /// Pre-pass upload helper for Pass 0d (`SH2-330`): computes reflected mirror camera uniforms,
    /// uploads [`Self::mirror_camera_buffer`] and (when required) [`Self::mirror_decal_camera_buffer`]
    /// ahead of Pass 0a, and sorts transparent skeletal reflection runs before any render pass begins.
    pub(super) fn prepare_planar_mirror_pass(
        &self,
        skeletal_meshes: &[SkeletalDrawItem],
    ) -> Option<PreparedPlanarMirror> {
        let mirror_spec = self.planar_mirror.lock().ok().and_then(|g| *g)?;
        let main_cam = self.last_camera_uniforms.lock().map(|g| *g).ok()?;

        let refl_cam = crate::mirror::reflected_camera_uniforms(&main_cam, &mirror_spec);
        let refl_vp = glam::Mat4::from_cols_array_2d(&refl_cam.view_proj);
        let refl_frustum = Frustum::from_view_proj(refl_vp);
        self.queue
            .write_buffer(&self.mirror_camera_buffer, 0, bytemuck::bytes_of(&refl_cam));
        if mirror_spec.should_clip_post_fog_decals() {
            let mut decal_cam = main_cam;
            decal_cam.clip_plane = mirror_spec.clip_plane(0.5);
            self.queue.write_buffer(
                &self.mirror_decal_camera_buffer,
                0,
                bytemuck::bytes_of(&decal_cam),
            );
        }
        if !skeletal_meshes.is_empty() {
            self.prepare_skeletal_reflection_transparent_sort(skeletal_meshes, &refl_vp);
        }
        Some(PreparedPlanarMirror {
            spec: mirror_spec,
            refl_frustum,
        })
    }

    /// Encodes Pass 0d (Stenciled Planar Mirror Render Pass) into `encoder` using camera uniforms
    /// pre-uploaded by [`Self::prepare_planar_mirror_pass`] (`SH2-182`, `SH2-330`).
    ///
    /// Returns `Some(mirror_spec)` when the mirror pass ran (so the caller should use
    /// `LoadOp::Load` on `hdr_color_view` and prime `depth_view` with the mirror opening depth
    /// before drawing opaque room geometry).
    pub(super) fn encode_planar_mirror_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        prepared: Option<&PreparedPlanarMirror>,
        gpu_map: Option<&GpuMap>,
        map_texture_bind_groups: Option<&[Arc<wgpu::BindGroup>]>,
        skeletal_meshes: &[SkeletalDrawItem],
        vis_filter: Option<&MapPartVisibilityFilter>,
    ) -> Option<PlanarMirrorSpec> {
        let Some(prepared) = prepared else {
            // Release lazy Pass 0d `Depth24PlusStencil8` target on frames without an active
            // planar mirror so non-mirror rooms retain 0 VRAM (`native-upgrade`, `SH2-510`).
            self.clear_mirror_targets();
            return None;
        };
        let mirror_spec = prepared.spec;
        let refl_frustum = prepared.refl_frustum.as_ref();

        let width = self.config.width.max(1);
        let height = self.config.height.max(1);
        let mut stencil_guard = match self.mirror_stencil_depth.lock() {
            Ok(g) => g,
            Err(poisoned) => poisoned.into_inner(),
        };
        if stencil_guard
            .as_ref()
            .is_none_or(|t| t.width != width || t.height != height)
        {
            *stencil_guard = Some(Self::create_mirror_stencil_depth_target(
                &self.device,
                width,
                height,
            ));
        }
        let stencil_view = &stencil_guard
            .as_ref()
            .expect("mirror stencil depth target just initialized")
            .view;

        let mut rpass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Stenciled Planar Mirror Pass"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &self.hdr_color_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(self.room_clear_color()),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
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

        let mirror_geo_bg = self.mirror_geometry_bind_group();
        // Step 1: Write stencil = 1 inside the mirror surface footprint.
        let mut drew_decal_mask = false;
        if let Some(map) = gpu_map {
            if let (Some(batch), Some(vbuf), Some(ibuf)) = (
                map.resolve_mirror_decal_batch(&mirror_spec),
                &map.vertex_buffer,
                &map.index_buffer,
            ) {
                if map.is_batch_visible_with(batch, vis_filter) {
                    if let Some(index_range) = batch.index_range() {
                        rpass.set_pipeline(&self.mirror_pipeline.map_stencil_mask_pipeline);
                        rpass.set_bind_group(0, &*mirror_geo_bg, &[0]);
                        rpass.set_vertex_buffer(0, vbuf.slice(..));
                        rpass.set_index_buffer(ibuf.slice(..), wgpu::IndexFormat::Uint32);
                        rpass.draw_indexed(index_range, batch.base_vertex, 0..1);
                        drew_decal_mask = true;
                    }
                }
            }
        }
        if !drew_decal_mask {
            rpass.set_pipeline(&self.mirror_pipeline.stencil_mask_pipeline);
            rpass.set_bind_group(0, &*mirror_geo_bg, &[0]);
            rpass.set_vertex_buffer(0, self.mirror_pipeline.quad_vertex_buffer.slice(..));
            rpass.set_index_buffer(
                self.mirror_pipeline.quad_index_buffer.slice(..),
                wgpu::IndexFormat::Uint32,
            );
            rpass.draw_indexed(0..6, 0, 0..1);
        }

        // Step 2: Render reflected opaque map geometry, skeletal meshes, decals, and
        // semi-transparent batches where stencil == 1 (`SH2-101`, `SH2-397`).
        if let Some(map) = gpu_map {
            self.draw_map_batches_for_group_with_camera(
                &mut rpass,
                map,
                map_texture_bind_groups,
                BatchGroup::Opaque,
                &self.geometry_pipeline.mirror_reflected_pipeline,
                &mirror_geo_bg,
                vis_filter,
                refl_frustum,
            );
        }
        if !skeletal_meshes.is_empty() {
            self.draw_skeletal_meshes_mirror(&mut rpass, skeletal_meshes);
        }
        if let Some(map) = gpu_map {
            self.draw_map_batches_for_group_with_camera(
                &mut rpass,
                map,
                map_texture_bind_groups,
                BatchGroup::Decal,
                &self.geometry_pipeline.mirror_decal_pipeline,
                &mirror_geo_bg,
                vis_filter,
                refl_frustum,
            );
            self.draw_map_batches_for_group_with_camera(
                &mut rpass,
                map,
                map_texture_bind_groups,
                BatchGroup::Transparent,
                &self.geometry_pipeline.mirror_transparent_pipeline,
                &mirror_geo_bg,
                vis_filter,
                refl_frustum,
            );
        }
        // Step 3: Reflect blood decals, airborne dust motes, 3D proximity fog particles, and
        // billboard / 3D FX quads inside the mirror stencil (`stencil == 1`, `SH2-397`).
        self.draw_blood_mirror(&mut rpass);
        self.draw_dust_mirror(&mut rpass);
        self.draw_fog_particles_mirror(&mut rpass);
        self.draw_billboard_fx_mirror(&mut rpass);

        Some(mirror_spec)
    }

    /// Renders active `Effect2` blood decals/pools/footprints inside the planar mirror pass
    /// (`stencil == 1`, `mirror_camera_buffer`, `SH2-397`).
    pub(super) fn draw_blood_mirror<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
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
            &self.blood_pipeline.mirror_subtractive_pipeline
        } else {
            &self.blood_pipeline.mirror_alpha_pipeline
        };
        rpass.set_pipeline(pipe);
        rpass.set_bind_group(0, &self.mirror_blood_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.blood_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..blood_count);
    }

    /// Renders active airborne dust motes (`hh_class_dust_00.c`) inside the planar mirror pass
    /// (`stencil == 1`, `mirror_camera_buffer`, `SH2-397`).
    pub(super) fn draw_dust_mirror<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        let dust_count = self
            .dust_particle_count
            .load(std::sync::atomic::Ordering::Relaxed);
        if dust_count == 0 {
            return;
        }
        let byte_len = (dust_count as usize
            * std::mem::size_of::<crate::effects::GpuDustParticle>())
            as wgpu::BufferAddress;
        rpass.set_pipeline(&self.dust_pipeline.mirror_pipeline);
        rpass.set_bind_group(0, &self.mirror_dust_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.dust_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..dust_count);
    }

    /// Renders active 3D proximity fog particle billboards (`fogMakePacket` `0x0016bb70`) inside
    /// the planar mirror pass (`stencil == 1`, hardware Reverse-Z depth test, `SH2-397`).
    pub(super) fn draw_fog_particles_mirror<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        let particle_count = self
            .fog_particle_count
            .load(std::sync::atomic::Ordering::Relaxed);
        if particle_count == 0 {
            return;
        }
        let byte_len = (particle_count as usize * std::mem::size_of::<crate::fog::GpuFogParticle>())
            as wgpu::BufferAddress;
        rpass.set_pipeline(&self.fog_particle_pipeline.mirror_pipeline);
        rpass.set_bind_group(0, &self.mirror_fog_particle_bind_group, &[]);
        rpass.set_vertex_buffer(0, self.fog_particle_buffer.slice(0..byte_len));
        rpass.draw(0..6, 0..particle_count);
    }

    /// Renders active alpha & additive [`crate::effects::BillboardFxPipeline`] batches using
    /// `mirror_camera_buffer` and `stencil == 1` inside the planar mirror pass.
    pub(super) fn draw_billboard_fx_mirror<'a>(&'a self, rpass: &mut wgpu::RenderPass<'a>) {
        if let Ok(fx_batches) = self.billboard_fx_batches.lock() {
            if fx_batches.alpha.is_empty() && fx_batches.additive.is_empty() {
                return;
            }
            let stride = std::mem::size_of::<crate::effects::GpuFxQuad>() as u64;
            if !fx_batches.alpha.is_empty() {
                rpass.set_pipeline(&self.billboard_fx_pipeline.mirror_pipeline_alpha);
                for batch in &fx_batches.alpha {
                    let byte_start = u64::from(batch.start) * stride;
                    let byte_end = u64::from(batch.start + batch.count) * stride;
                    rpass.set_bind_group(
                        0,
                        &self.mirror_billboard_fx_bind_groups[batch.slot as usize],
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
                for batch in &fx_batches.additive {
                    let pipeline = if batch.slot == crate::effects::FxTextureSlot::Fire {
                        &self
                            .billboard_fx_pipeline
                            .mirror_pipeline_additive_fire_fogged
                    } else {
                        &self.billboard_fx_pipeline.mirror_pipeline_additive
                    };
                    rpass.set_pipeline(pipeline);
                    let byte_start = u64::from(batch.start) * stride;
                    let byte_end = u64::from(batch.start + batch.count) * stride;
                    rpass.set_bind_group(
                        0,
                        &self.mirror_billboard_fx_bind_groups[batch.slot as usize],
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

    pub(super) fn draw_skeletal_meshes_mirror<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        skeletal_meshes: &'a [SkeletalDrawItem<'a>],
    ) {
        let stages: &[SkeletalPassStage] = if self.is_vanilla_ps2_lighting() {
            &[
                SkeletalPassStage::Opaque,
                SkeletalPassStage::TransparentSorted,
            ]
        } else {
            &[
                SkeletalPassStage::Opaque,
                SkeletalPassStage::TransparentSorted,
                SkeletalPassStage::TransparentSortedFringe,
            ]
        };
        for &stage in stages {
            let want_transparent = stage != SkeletalPassStage::Opaque;
            let has_any = skeletal_meshes.iter().any(|(mesh, _, _)| {
                mesh.primitives
                    .iter()
                    .any(|p| p.is_transparent == want_transparent && p.index_count > 0)
            });
            if !has_any {
                continue;
            }
            let mirror_geo_bg = self.mirror_geometry_bind_group();
            let mut active_cull: Option<bool> = None;
            rpass.set_bind_group(0, &*mirror_geo_bg, &[0]);
            // Lock `skeletal_transparent_sort_pool` ONCE per transparent stage and borrow
            // `&[SortedTransparentRun]` directly (0 alloc, 0 copy, 1 lock; `SH2-296`).
            let sort_pool_guard = want_transparent
                .then(|| self.skeletal_transparent_sort_pool.lock().ok())
                .flatten();
            for (i, (mesh, matrices, texture_groups)) in skeletal_meshes.iter().enumerate() {
                let is_reflected = super::skeletal_pass::is_reflected_skin_matrices(matrices);
                let bone_bg = self.skeletal_bone_bind_group(i, mesh, is_reflected);
                rpass.set_bind_group(1, bone_bg, &[]);
                rpass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));
                let mut current_tex: Option<u16> = None;

                let pooled_runs = if want_transparent {
                    sort_pool_guard.as_deref().and_then(|pool| {
                        pool.reflection_item_runs
                            .get(i)
                            .filter(|runs| !runs.is_empty())
                    })
                } else {
                    None
                };
                if let Some(sorted_runs) = pooled_runs {
                    rpass.set_index_buffer(
                        self.skeletal_reflection_transparent_index_buffer.slice(..),
                        wgpu::IndexFormat::Uint32,
                    );
                    for run in sorted_runs {
                        let Some(prim) = mesh.primitives.get(run.prim_idx as usize) else {
                            continue;
                        };
                        if active_cull != Some(prim.backface_culling) {
                            rpass.set_pipeline(
                                self.skeletal_pipeline
                                    .select_mirror_pipeline(stage, prim.backface_culling),
                            );
                            active_cull = Some(prim.backface_culling);
                        }
                        let tex_idx = prim.texture_index;
                        if current_tex != Some(tex_idx) {
                            let bg = match texture_groups {
                                Some(groups) if (tex_idx as usize) < groups.len() => {
                                    &groups[tex_idx as usize]
                                }
                                _ => &self.default_texture_bind_group,
                            };
                            rpass.set_bind_group(2, &**bg, &[]);
                            current_tex = Some(tex_idx);
                        }
                        rpass.set_bind_group(
                            3,
                            &*mesh.material_bind_group,
                            &[prim.material_dynamic_offset],
                        );
                        rpass.draw_indexed(
                            run.first_index..(run.first_index + run.index_count),
                            0,
                            0..1,
                        );
                    }
                    continue;
                }

                rpass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                for prim in &mesh.primitives {
                    if prim.is_transparent != want_transparent {
                        continue;
                    }
                    // Always draw the full character (including head & hair) inside the mirror reflection.
                    if let Some(range) = prim.draw_range(mesh.player_visibility, true) {
                        if active_cull != Some(prim.backface_culling) {
                            rpass.set_pipeline(
                                self.skeletal_pipeline
                                    .select_mirror_pipeline(stage, prim.backface_culling),
                            );
                            active_cull = Some(prim.backface_culling);
                        }
                        let tex_idx = prim.texture_index;
                        if current_tex != Some(tex_idx) {
                            let bg = match texture_groups {
                                Some(groups) if (tex_idx as usize) < groups.len() => {
                                    &groups[tex_idx as usize]
                                }
                                _ => &self.default_texture_bind_group,
                            };
                            rpass.set_bind_group(2, &**bg, &[]);
                            current_tex = Some(tex_idx);
                        }
                        rpass.set_bind_group(
                            3,
                            &*mesh.material_bind_group,
                            &[prim.material_dynamic_offset],
                        );
                        rpass.draw_indexed(range, 0, 0..1);
                    }
                }
            }
        }
    }
}
