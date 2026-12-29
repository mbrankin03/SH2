//! Main-pass skeletal mesh draw helper for [`RenderContext`].

mod actor_lights;
mod helpers;
mod matrix1;

pub(crate) use helpers::{
    apply_character_light_pool_for_actor, classify_character_light_actor,
    is_reflected_skin_matrices, SkeletalTransparentSortPool,
};
#[cfg(test)]
pub(crate) use helpers::{
    apply_character_light_pool_to_uniforms, apply_character_light_pool_to_uniforms_with_scratch,
    CharacterLightActorKind,
};

#[cfg(test)]
use crate::skeletal::SortedTransparentRun;
use crate::skeletal::{GpuSkeletalMesh, SkeletalPassStage, SkeletonBoneUniforms};
use crate::{RenderContext, SkeletalDrawItem};

impl RenderContext {
    /// Evaluates `Model3UpdateLightEnv` (`SLUS_202.28` `0x00128e00`) per skeletal character using
    /// the active gameplay [`crate::light::CharacterLightPool`] (`UpdateFake_DirandColor`
    /// `0x0012f450`, `UpdateParallels` `0x00126d30`, `UpdateExtras` `0x00127360`), populating
    /// `self.skeletal_light_buffers[i]` prior to the main render pass.
    pub(super) fn prepare_skeletal_light_slots(&self, skeletal_meshes: &[SkeletalDrawItem<'_>]) {
        let pool_snapshot = self
            .gameplay_char_light_pool
            .lock()
            .ok()
            .and_then(|g| g.clone());
        let jms_gun_light = f32::from_bits(
            self.jms_gun_light
                .load(std::sync::atomic::Ordering::Relaxed),
        );
        let has_active_gun = jms_gun_light - crate::light::GUN_LIGHT_JMS_BASE_OFFSET
            > helpers::GUN_LIGHT_ACTIVE_EPSILON;
        if pool_snapshot.is_none() && !has_active_gun {
            self.skeletal_light_active_slots
                .store(0, std::sync::atomic::Ordering::Relaxed);
            return;
        }
        let base_uniforms = self
            .last_spotlight_uniforms
            .lock()
            .map(|g| *g)
            .unwrap_or_default();

        let count = skeletal_meshes.len().min(Self::MAX_SKELETAL_LIGHT_SLOTS);
        let mut scratch_pool = pool_snapshot
            .as_ref()
            .map(|(base_pool, _, _)| base_pool.clone());
        for (i, (mesh, matrices, _)) in skeletal_meshes.iter().take(count).enumerate() {
            let u = if let (Some((ref base_pool, is_night, is_cutscene)), Some(ref mut scratch)) =
                (&pool_snapshot, &mut scratch_pool)
            {
                // Root bone skinning matrix translation in PS2 world mm (row-major `[row][col]`).
                let char_pos = matrices
                    .first()
                    .map(|m| glam::Vec3::new(m[0][3], m[1][3], m[2][3]))
                    .unwrap_or(glam::Vec3::ZERO);
                let actor_kind = classify_character_light_actor(
                    mesh.is_james,
                    &mesh.model_name,
                    base_pool.frame_ctx.is_bfw_maria,
                );
                let is_reflected = is_reflected_skin_matrices(matrices);

                apply_character_light_pool_for_actor(
                    base_uniforms,
                    base_pool,
                    scratch,
                    char_pos,
                    *is_night,
                    *is_cutscene,
                    actor_kind,
                    is_reflected,
                    jms_gun_light,
                )
            } else {
                helpers::apply_directional_gun_flash_without_pool(
                    base_uniforms,
                    mesh.is_james,
                    jms_gun_light,
                )
            };

            self.queue
                .write_buffer(&self.skeletal_light_buffers[i], 0, bytemuck::bytes_of(&u));
        }
        self.skeletal_light_active_slots
            .store(count, std::sync::atomic::Ordering::Relaxed);
    }

    /// Uploads each skeletal draw item's skinning matrices into its dedicated per-slot bone
    /// uniform buffer (`SH2-228`) so multiple concurrent enemies/props sharing one
    /// `GpuSkeletalMesh` never overwrite each other's GPU matrices.
    pub(super) fn upload_skeletal_bone_slots(&self, skeletal_meshes: &[SkeletalDrawItem<'_>]) {
        for (i, (mesh, matrices, _)) in skeletal_meshes.iter().enumerate() {
            if let Some(buf) = self.skeletal_bone_buffers.get(i) {
                let uniforms = SkeletonBoneUniforms::from_matrices(matrices);
                self.queue
                    .write_buffer(buf, 0, bytemuck::bytes_of(&uniforms));
            } else if is_reflected_skin_matrices(matrices) {
                mesh.update_mirror_bone_matrices(&self.queue, matrices);
            } else {
                mesh.update_bone_matrices(&self.queue, matrices);
            }
        }
    }

    /// Selects the per-slot bone bind group for draw item `idx`, falling back to `mesh`'s
    /// internal buffers when `idx >= MAX_SKELETAL_BONE_SLOTS`.
    pub(super) fn skeletal_bone_bind_group<'a>(
        &'a self,
        idx: usize,
        mesh: &'a GpuSkeletalMesh,
        is_reflected: bool,
    ) -> &'a wgpu::BindGroup {
        if let Some(bg) = self.skeletal_bone_bind_groups.get(idx) {
            bg
        } else if is_reflected {
            &mesh.mirror_bone_bind_group
        } else {
            &mesh.bone_bind_group
        }
    }

    /// Runs the 1:1 PS2/PC 4096-bucket back-to-front Ordering Table sort (`SLUS_202.28`
    /// `Model3DrawVu0Parts` `0x0012bd50` / `SortTriangleNormal` `0x0012a790`; `sh2pc.exe`
    /// `FUN_005041c0` `0x005041c0` + `FUN_00504310` `0x00504310`) for every skeletal draw item's
    /// transparent hair/eyelash triangles against `view_proj` into the per-draw-item GPU index
    /// pool (`SH2-206`, `SH2-228`).
    pub(super) fn prepare_skeletal_transparent_sort(
        &self,
        skeletal_meshes: &[SkeletalDrawItem<'_>],
        view_proj: &glam::Mat4,
    ) {
        if let Ok(mut pool) = self.skeletal_transparent_sort_pool.lock() {
            let SkeletalTransparentSortPool {
                ref mut main_indices,
                ref mut main_item_runs,
                ref mut sort_scratch,
                ref mut active_prims_scratch,
                ..
            } = *pool;
            if SkeletalTransparentSortPool::prepare_pass(
                main_indices,
                main_item_runs,
                sort_scratch,
                active_prims_scratch,
                skeletal_meshes,
                view_proj,
                false,
                Self::MAX_SKELETAL_TRANSPARENT_INDICES,
            ) {
                self.queue.write_buffer(
                    &self.skeletal_transparent_index_buffer,
                    0,
                    bytemuck::cast_slice(main_indices),
                );
            }
        }
    }

    /// Runs the 1:1 4096-bucket back-to-front Ordering Table sort against a planar mirror or water
    /// reflection camera `refl_vp` (`force_full_body = true`), uploading into the per-draw-item
    /// reflection GPU index pool so neither main-camera nor sibling-instance sorted ranges are
    /// clobbered within the same `CommandEncoder` (`SH2-206`, `SH2-228`).
    pub(super) fn prepare_skeletal_reflection_transparent_sort(
        &self,
        skeletal_meshes: &[SkeletalDrawItem<'_>],
        refl_vp: &glam::Mat4,
    ) {
        if let Ok(mut pool) = self.skeletal_transparent_sort_pool.lock() {
            let SkeletalTransparentSortPool {
                ref mut reflection_indices,
                ref mut reflection_item_runs,
                ref mut sort_scratch,
                ref mut active_prims_scratch,
                ..
            } = *pool;
            if SkeletalTransparentSortPool::prepare_pass(
                reflection_indices,
                reflection_item_runs,
                sort_scratch,
                active_prims_scratch,
                skeletal_meshes,
                refl_vp,
                true,
                Self::MAX_SKELETAL_TRANSPARENT_INDICES,
            ) {
                self.queue.write_buffer(
                    &self.skeletal_reflection_transparent_index_buffer,
                    0,
                    bytemuck::cast_slice(reflection_indices),
                );
            }
        }
    }

    /// Copies the latest back-to-front sorted runs for draw item `idx` from the per-frame pool.
    #[cfg(test)]
    pub(super) fn copy_pooled_transparent_runs(
        &self,
        idx: usize,
        reflection: bool,
        out_runs: &mut Vec<SortedTransparentRun>,
    ) -> bool {
        out_runs.clear();
        let Ok(pool) = self.skeletal_transparent_sort_pool.lock() else {
            return false;
        };
        let table = if reflection {
            &pool.reflection_item_runs
        } else {
            &pool.main_item_runs
        };
        if let Some(runs) = table.get(idx) {
            if !runs.is_empty() {
                out_runs.extend_from_slice(runs);
                return true;
            }
        }
        false
    }

    pub(super) fn draw_skeletal_meshes<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        skeletal_meshes: &'a [SkeletalDrawItem<'a>],
    ) {
        // When screen-space `FogComputePipeline` is enabled, Pass 1 draws `Opaque` skeletal
        // submeshes only; transparent `tprim` hair/eyelash triangles render in the post-depth-fog
        // 4096-bucket back-to-front sorted pass (`TransparentSortedFogged` single-pass in Vanilla
        // PS2, plus `TransparentSortedFoggedFringe` in Enhanced/4K) immediately after
        // `FogComputePipeline` and BEFORE `billboard_fx` fire/smoke (`SH2-424`), `FogParticlePipeline`,
        // and `ScreenFogPipeline` (`SLUS_202.28` `0x0012bd50` / `0x002a9580`, `sh2pc.exe`
        // `0x00503800:2406-2414` `ZWRITEENABLE=1`/`ALPHABLENDENABLE=1`/`FOGENABLE=1`,
        // `0x005041c0` / `0x00504310`, `SH2-192`, `SH2-206`, `SH2-348`).
        let stages: &[SkeletalPassStage] = if self.config.enable_fog {
            &[SkeletalPassStage::Opaque]
        } else if self.is_vanilla_ps2_lighting() {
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
        let geo_bg = self.geometry_bind_group();
        self.draw_skeletal_meshes_stages(rpass, skeletal_meshes, &geo_bg, false, true, stages, 1);
    }

    /// Draws only opaque skeletal submeshes using the 4x or 8x MSAA opaque pipeline (`SH2-433`).
    pub(super) fn draw_skeletal_meshes_opaque_msaa<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        skeletal_meshes: &'a [SkeletalDrawItem<'a>],
        sample_count: u32,
    ) {
        let geo_bg = self.geometry_bind_group();
        self.draw_skeletal_meshes_stages(
            rpass,
            skeletal_meshes,
            &geo_bg,
            false,
            true,
            &[SkeletalPassStage::Opaque],
            sample_count,
        );
    }

    /// Draws only transparent skeletal submeshes in the fog-disabled 1x post-resolve pass (`SH2-433`).
    pub(super) fn draw_skeletal_meshes_transparent_only<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        skeletal_meshes: &'a [SkeletalDrawItem<'a>],
    ) {
        let stages: &[SkeletalPassStage] = if self.is_vanilla_ps2_lighting() {
            &[SkeletalPassStage::TransparentSorted]
        } else {
            &[
                SkeletalPassStage::TransparentSorted,
                SkeletalPassStage::TransparentSortedFringe,
            ]
        };
        let geo_bg = self.geometry_bind_group();
        self.draw_skeletal_meshes_stages(rpass, skeletal_meshes, &geo_bg, false, true, stages, 1);
    }

    /// Returns `true` when at least one active skeletal primitive requires the post-depth-fog
    /// [`SkeletalPassStage::TransparentSortedFogged`] pass (`SH2-192`, `SH2-206`).
    pub(super) fn has_transparent_skeletal_primitives(
        &self,
        skeletal_meshes: &[SkeletalDrawItem<'_>],
    ) -> bool {
        skeletal_meshes.iter().any(|(mesh, matrices, _)| {
            let is_reflected = is_reflected_skin_matrices(matrices);
            mesh.primitives.iter().any(|p| {
                p.is_transparent && p.draw_range(mesh.player_visibility, is_reflected).is_some()
            })
        })
    }

    /// Draws all 4096-bucket back-to-front sorted skeletal transparent hair/eyelash triangles
    /// into `fog_color_view` immediately after `FogComputePipeline` and BEFORE `billboard_fx`
    /// (`SH2-424`) and `FogParticlePipeline`, evaluating depth fog in-shader at each fragment's
    /// own `view_z` (single-pass `TransparentSortedFogged` in Vanilla PS2, plus
    /// `TransparentSortedFoggedFringe` in Enhanced/4K; `SH2-192`, `SH2-206`, `SH2-348`).
    pub(super) fn draw_skeletal_transparent_post_fog<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        skeletal_meshes: &'a [SkeletalDrawItem<'a>],
    ) {
        let geo_bg = self.geometry_bind_group();
        let stages: &[SkeletalPassStage] = if self.is_vanilla_ps2_lighting() {
            &[SkeletalPassStage::TransparentSortedFogged]
        } else {
            &[
                SkeletalPassStage::TransparentSortedFogged,
                SkeletalPassStage::TransparentSortedFoggedFringe,
            ]
        };
        self.draw_skeletal_meshes_stages(rpass, skeletal_meshes, &geo_bg, false, true, stages, 1);
    }

    /// Draws skeletal meshes into a `Depth32Float` render pass using `common_bind_group` at
    /// bind group 0. When `invert_winding` is `true` (e.g. negative-determinant
    /// `mirrored_reflection_view_proj` in `water_pass.rs`), front/back culling is flipped
    /// (`CullFront` <-> `CullBack`) so reflected characters are not inside-out.
    pub(super) fn draw_skeletal_meshes_with_camera<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        skeletal_meshes: &'a [SkeletalDrawItem<'a>],
        common_bind_group: &wgpu::BindGroup,
        invert_winding: bool,
        use_per_char_light_slots: bool,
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
        self.draw_skeletal_meshes_stages(
            rpass,
            skeletal_meshes,
            common_bind_group,
            invert_winding,
            use_per_char_light_slots,
            stages,
            1,
        );
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_skeletal_meshes_stages<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        skeletal_meshes: &'a [SkeletalDrawItem<'a>],
        common_bind_group: &wgpu::BindGroup,
        invert_winding: bool,
        use_per_char_light_slots: bool,
        stages: &[SkeletalPassStage],
        msaa_sample_count: u32,
    ) {
        for &stage in stages {
            let want_transparent = stage != SkeletalPassStage::Opaque;
            let has_any = skeletal_meshes.iter().any(|(mesh, matrices, _)| {
                let is_reflected = is_reflected_skin_matrices(matrices);
                mesh.primitives.iter().any(|p| {
                    p.is_transparent == want_transparent
                        && p.draw_range(mesh.player_visibility, is_reflected || invert_winding)
                            .is_some()
                })
            });
            if !has_any {
                continue;
            }

            let active_light_slots = if use_per_char_light_slots {
                self.skeletal_light_active_slots
                    .load(std::sync::atomic::Ordering::Relaxed)
            } else {
                0
            };
            let mut active_pipeline_key: Option<(bool, bool)> = None;
            rpass.set_bind_group(0, common_bind_group, &[]);
            // Lock `skeletal_transparent_sort_pool` ONCE per transparent stage and borrow
            // `&[SortedTransparentRun]` directly (0 alloc, 0 copy, 1 lock; `SH2-296`).
            let sort_pool_guard = want_transparent
                .then(|| self.skeletal_transparent_sort_pool.lock().ok())
                .flatten();

            for (i, (mesh, matrices, texture_groups)) in skeletal_meshes.iter().enumerate() {
                if i < active_light_slots {
                    if let Some(slot_bg) = self.skeletal_light_bind_group(i) {
                        rpass.set_bind_group(0, &*slot_bg, &[]);
                    } else {
                        rpass.set_bind_group(0, common_bind_group, &[]);
                    }
                } else {
                    rpass.set_bind_group(0, common_bind_group, &[]);
                }
                let is_reflected = is_reflected_skin_matrices(matrices);
                let bone_bg = self.skeletal_bone_bind_group(i, mesh, is_reflected);
                rpass.set_bind_group(1, bone_bg, &[]);
                rpass.set_vertex_buffer(0, mesh.vertex_buffer.slice(..));

                let mut current_tex: Option<u16> = None;
                let use_flipped_cull = is_reflected ^ invert_winding;

                if want_transparent {
                    let pooled_runs = sort_pool_guard.as_deref().and_then(|pool| {
                        let table = if invert_winding {
                            &pool.reflection_item_runs
                        } else {
                            &pool.main_item_runs
                        };
                        table.get(i).filter(|runs| !runs.is_empty())
                    });
                    if let Some(sorted_runs) = pooled_runs {
                        let pooled_buf = if invert_winding {
                            &self.skeletal_reflection_transparent_index_buffer
                        } else {
                            &self.skeletal_transparent_index_buffer
                        };
                        rpass.set_index_buffer(pooled_buf.slice(..), wgpu::IndexFormat::Uint32);
                        for run in sorted_runs {
                            let Some(prim) = mesh.primitives.get(run.prim_idx as usize) else {
                                continue;
                            };
                            let pkey = (prim.backface_culling, use_flipped_cull);
                            if active_pipeline_key != Some(pkey) {
                                rpass.set_pipeline(self.skeletal_pipeline.select_pipeline(
                                    stage,
                                    prim.backface_culling,
                                    use_flipped_cull,
                                ));
                                active_pipeline_key = Some(pkey);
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
                }

                rpass.set_index_buffer(mesh.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
                for prim in &mesh.primitives {
                    if prim.is_transparent != want_transparent {
                        continue;
                    }
                    if let Some(range) =
                        prim.draw_range(mesh.player_visibility, is_reflected || invert_winding)
                    {
                        let pkey = (prim.backface_culling, use_flipped_cull);
                        if active_pipeline_key != Some(pkey) {
                            let pipe =
                                if msaa_sample_count > 1 && stage == SkeletalPassStage::Opaque {
                                    self.skeletal_pipeline
                                        .select_opaque_msaa_pipeline(
                                            msaa_sample_count,
                                            prim.backface_culling,
                                            use_flipped_cull,
                                        )
                                        .unwrap_or_else(|| {
                                            self.skeletal_pipeline.select_pipeline(
                                                stage,
                                                prim.backface_culling,
                                                use_flipped_cull,
                                            )
                                        })
                                } else {
                                    self.skeletal_pipeline.select_pipeline(
                                        stage,
                                        prim.backface_culling,
                                        use_flipped_cull,
                                    )
                                };
                            rpass.set_pipeline(pipe);
                            active_pipeline_key = Some(pkey);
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

#[cfg(test)]
mod sh2_446_tests;
#[cfg(test)]
mod tests;
