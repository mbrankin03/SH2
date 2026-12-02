//! Main-pass skeletal mesh draw helper for [`RenderContext`].

use crate::light::{
    CharacterLightPool, CharacterLightType, SpotlightUniforms, CHARACTER_POOL_LINEAR_SCALE,
    MODEL3_LIGHT_ENV_RADIUS_MM,
};
use crate::skeletal::{
    GpuSkeletalMesh, SkeletalPassStage, SkeletonBoneUniforms, SortedTransparentRun,
    TransparentSortSlot,
};
use crate::{RenderContext, SkeletalDrawItem};

/// Per-frame CPU scratch & per-draw-item sorted run tables backing `RenderContext`'s shared
/// transparent skeletal index buffers (`SH2-228`).
///
/// Indexing sorted runs by draw-item position `i` rather than per-mesh `TransparentSortSlot`
/// guarantees that multiple concurrent non-reflected instances sharing one `GpuSkeletalMesh`
/// (with `is_transparent == true` submeshes) each receive their own back-to-front sorted index
/// range without clobbering `TransparentSortSlot::Primary`.
#[derive(Debug, Default)]
pub(crate) struct SkeletalTransparentSortPool {
    main_indices: Vec<u32>,
    main_item_runs: Vec<Vec<SortedTransparentRun>>,
    reflection_indices: Vec<u32>,
    reflection_item_runs: Vec<Vec<SortedTransparentRun>>,
}

impl SkeletalTransparentSortPool {
    fn prepare_pass(
        indices: &mut Vec<u32>,
        item_runs: &mut Vec<Vec<SortedTransparentRun>>,
        skeletal_meshes: &[SkeletalDrawItem<'_>],
        view_proj: &glam::Mat4,
        force_all_full_body: bool,
        max_indices: usize,
    ) -> bool {
        indices.clear();
        if item_runs.len() < skeletal_meshes.len() {
            item_runs.resize_with(skeletal_meshes.len(), Vec::new);
        }
        for runs in item_runs.iter_mut() {
            runs.clear();
        }
        for (i, (mesh, matrices, _)) in skeletal_meshes.iter().enumerate() {
            let force_full = force_all_full_body || is_reflected_skin_matrices(matrices);
            let prev_len = indices.len();
            if mesh.sort_transparent_into(
                matrices,
                view_proj,
                force_full,
                indices,
                &mut item_runs[i],
            ) && indices.len() > max_indices
            {
                // Exceeded shared pool capacity; truncate this item so caller falls back to per-mesh buffer.
                indices.truncate(prev_len);
                item_runs[i].clear();
            }
        }
        !indices.is_empty()
    }
}

/// Returns `true` when the first bone's 3x3 linear basis has a negative determinant
/// (e.g. a planar mirror reflection across `X = -20000.0` in `er01.map`), which flips
/// triangle winding and requires front-face culling (`CullFront`).
///
/// Replaces the legacy pointer-equality `is_mirror_duplicate` heuristic (`SH2-228`), which
/// misclassified 2nd+ enemies sharing the same `GpuSkeletalMesh` (e.g. multiple Lying Figures
/// in Stage 5 Town East) as mirror reflections and rendered them inside-out.
#[must_use]
pub(crate) fn is_reflected_skin_matrices(matrices: &[[[f32; 4]; 4]]) -> bool {
    let Some(m) = matrices.first() else {
        return false;
    };
    let a = m[0][0];
    let b = m[0][1];
    let c = m[0][2];
    let d = m[1][0];
    let e = m[1][1];
    let f = m[1][2];
    let g = m[2][0];
    let h = m[2][1];
    let i = m[2][2];
    let det = a * (e * i - f * h) - b * (d * i - f * g) + c * (d * h - e * g);
    det < 0.0
}

/// Evaluates `Model3UpdateLightEnv` (`SLUS_202.28` `0x00128e00`) for a single skeletal character
/// against `base_pool`, returning per-character [`SpotlightUniforms`] without double-counting
/// parallel slot 0 (`skeletal/shader.rs:202-210` already applies `spotlight.color_outer` for
/// slot 0; auxiliary parallel slots `1..p_count` match `camera_wiring.rs:410` and `cutscene.rs:202`).
pub(crate) fn apply_character_light_pool_to_uniforms(
    base_uniforms: SpotlightUniforms,
    base_pool: &CharacterLightPool,
    char_pos: glam::Vec3,
    is_night: bool,
    is_cutscene: bool,
) -> SpotlightUniforms {
    let mut pool = base_pool.clone();
    pool.update_fake_lights(char_pos);
    pool.update_parallels();
    pool.update_extras_with_context(
        MODEL3_LIGHT_ENV_RADIUS_MM,
        char_pos,
        is_night,
        is_cutscene,
        false,
    );

    let mut u = base_uniforms;
    // Reset all parallel slots so stale auxiliary slots never leak when `p_count` shrinks,
    // and keep `parallel_dirs[0][3] == 0.0` so slot 0 is never double-counted with `color_outer`.
    u.parallel_dirs = [[0.0, 0.0, 1.0, 0.0]; 3];
    u.parallel_colors = [[0.0; 4]; 3];
    if let (Some(nlm), Some(lcm)) = (pool.nth_parallel_nlm(0), pool.nth_parallel_lcm(0)) {
        let nlm_cols = nlm.to_cols_array_2d();
        let lcm_cols = lcm.to_cols_array_2d();
        let p_count = pool.valid_parallel_count().min(3);
        for slot in 1..p_count {
            u.parallel_dirs[slot] = [nlm_cols[0][slot], nlm_cols[1][slot], nlm_cols[2][slot], 1.0];
            u.parallel_colors[slot] = [
                lcm_cols[slot][0] * CHARACTER_POOL_LINEAR_SCALE,
                lcm_cols[slot][1] * CHARACTER_POOL_LINEAR_SCALE,
                lcm_cols[slot][2] * CHARACTER_POOL_LINEAR_SCALE,
                0.0,
            ];
        }
    }
    // Apply top-3 per-character point lights (`UpdateExtras` `0x00127360`).
    u.point_positions = [[0.0; 4]; 3];
    u.point_colors = [[0.0; 4]; 3];
    let mut pt_out = 0usize;
    for ei in 0..pool.valid_extra_count() {
        if pt_out >= 3 {
            break;
        }
        if let Some(entry) = pool.nth_valid_extra(ei) {
            if entry.kind == CharacterLightType::Point {
                u.point_positions[pt_out] = [
                    entry.world_pos.x,
                    entry.world_pos.y,
                    entry.world_pos.z,
                    entry.falloff_near_mm,
                ];
                u.point_colors[pt_out] = [
                    entry.color.x * CHARACTER_POOL_LINEAR_SCALE,
                    entry.color.y * CHARACTER_POOL_LINEAR_SCALE,
                    entry.color.z * CHARACTER_POOL_LINEAR_SCALE,
                    entry.falloff_far_mm,
                ];
                pt_out += 1;
            }
        }
    }
    // Apply `UpdateExtras` night reflection dimming (`0.2` when no extra lights active).
    let refl = pool.reflection_color();
    u.reflection_color[0] = refl.x;
    u.reflection_color[1] = refl.y;
    u.reflection_color[2] = refl.z;
    u
}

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
        let Some((base_pool, is_night, is_cutscene)) = pool_snapshot else {
            self.skeletal_light_active_slots
                .store(0, std::sync::atomic::Ordering::Relaxed);
            return;
        };
        let base_uniforms = self
            .last_spotlight_uniforms
            .lock()
            .map(|g| *g)
            .unwrap_or_default();

        let count = skeletal_meshes.len().min(Self::MAX_SKELETAL_LIGHT_SLOTS);
        for (i, (_mesh, matrices, _)) in skeletal_meshes.iter().take(count).enumerate() {
            // Root bone skinning matrix translation in PS2 world mm (row-major `[row][col]`).
            let char_pos = matrices
                .first()
                .map(|m| glam::Vec3::new(m[0][3], m[1][3], m[2][3]))
                .unwrap_or(glam::Vec3::ZERO);

            let u = apply_character_light_pool_to_uniforms(
                base_uniforms,
                &base_pool,
                char_pos,
                is_night,
                is_cutscene,
            );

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
                ..
            } = *pool;
            if SkeletalTransparentSortPool::prepare_pass(
                main_indices,
                main_item_runs,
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
                ..
            } = *pool;
            if SkeletalTransparentSortPool::prepare_pass(
                reflection_indices,
                reflection_item_runs,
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
        // submeshes only; ALL transparent `tprim` hair/eyelash triangles (`alpha_u8 >= 1`) render
        // together in a single 4096-bucket back-to-front sorted post-depth-fog pass
        // (`TransparentSortedFogged`, `depth_write_enabled: true`) immediately after
        // `FogComputePipeline` and BEFORE `FogParticlePipeline` + `ScreenFogPipeline`
        // (`SLUS_202.28` `0x0012bd50` / `0x002a9580`, `sh2pc.exe` `0x00503800` / `0x005041c0` /
        // `0x00504310`, `SH2-192`, `SH2-206`).
        let stages: &[SkeletalPassStage] = if self.config.enable_fog {
            &[SkeletalPassStage::Opaque]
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
            &self.geometry_bind_group,
            false,
            true,
            stages,
        );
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
    /// (`alpha_u8 >= 1`, `depth_write_enabled: true`) into `fog_color_view` immediately after
    /// `FogComputePipeline` and BEFORE `FogParticlePipeline`, evaluating depth fog in-shader at
    /// each fragment's own `view_z` (`SH2-192`, `SH2-206`).
    pub(super) fn draw_skeletal_transparent_post_fog<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        skeletal_meshes: &'a [SkeletalDrawItem<'a>],
    ) {
        self.draw_skeletal_meshes_stages(
            rpass,
            skeletal_meshes,
            &self.geometry_bind_group,
            false,
            true,
            &[
                SkeletalPassStage::TransparentSortedFogged,
                SkeletalPassStage::TransparentSortedFoggedFringe,
            ],
        );
    }

    /// Draws skeletal meshes into a `Depth32Float` render pass using `common_bind_group` at
    /// bind group 0. When `invert_winding` is `true` (e.g. negative-determinant
    /// `mirrored_reflection_view_proj` in `water_pass.rs`), front/back culling is flipped
    /// (`CullFront` <-> `CullBack`) so reflected characters are not inside-out.
    pub(super) fn draw_skeletal_meshes_with_camera<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        skeletal_meshes: &'a [SkeletalDrawItem<'a>],
        common_bind_group: &'a wgpu::BindGroup,
        invert_winding: bool,
        use_per_char_light_slots: bool,
    ) {
        self.draw_skeletal_meshes_stages(
            rpass,
            skeletal_meshes,
            common_bind_group,
            invert_winding,
            use_per_char_light_slots,
            &[
                SkeletalPassStage::Opaque,
                SkeletalPassStage::TransparentSorted,
                SkeletalPassStage::TransparentSortedFringe,
            ],
        );
    }

    fn draw_skeletal_meshes_stages<'a>(
        &'a self,
        rpass: &mut wgpu::RenderPass<'a>,
        skeletal_meshes: &'a [SkeletalDrawItem<'a>],
        common_bind_group: &'a wgpu::BindGroup,
        invert_winding: bool,
        use_per_char_light_slots: bool,
        stages: &[SkeletalPassStage],
    ) {
        let mut sorted_runs: Vec<SortedTransparentRun> = Vec::new();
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

            for (i, (mesh, matrices, texture_groups)) in skeletal_meshes.iter().enumerate() {
                if i < active_light_slots {
                    rpass.set_bind_group(0, &self.skeletal_light_bind_groups[i], &[]);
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
                    let pooled_buf = if invert_winding {
                        &self.skeletal_reflection_transparent_index_buffer
                    } else {
                        &self.skeletal_transparent_index_buffer
                    };
                    let sorted_buf =
                        if self.copy_pooled_transparent_runs(i, invert_winding, &mut sorted_runs) {
                            Some(pooled_buf)
                        } else {
                            let sort_slot = if invert_winding {
                                TransparentSortSlot::Reflection
                            } else if is_reflected {
                                TransparentSortSlot::MirrorDuplicate
                            } else {
                                TransparentSortSlot::Primary
                            };
                            mesh.copy_sorted_transparent_runs(sort_slot, &mut sorted_runs);
                            mesh.sorted_transparent_index_buffer(sort_slot)
                        };
                    if let (Some(tbuf), false) = (sorted_buf, sorted_runs.is_empty()) {
                        rpass.set_index_buffer(tbuf.slice(..), wgpu::IndexFormat::Uint32);
                        for run in &sorted_runs {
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
                        rpass.draw_indexed(range, 0, 0..1);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn character_light_pool_skips_parallel_slot_0_and_clears_stale_slots() {
        // Seed stale auxiliary parallel slots 0..3 to verify they are cleared.
        let base = SpotlightUniforms {
            parallel_dirs: [
                [1.0, 0.0, 0.0, 1.0],
                [0.0, 1.0, 0.0, 1.0],
                [0.0, 0.0, 1.0, 1.0],
            ],
            parallel_colors: [[0.5; 4]; 3],
            ..Default::default()
        };

        // Pool with 2 parallel lights: slot 0 stays disabled (`w == 0.0`, already in `color_outer`),
        // slot 1 is populated (`w == 1.0`), and stale slot 2 is cleared (`w == 0.0`).
        let mut pool = CharacterLightPool::new();
        pool.set_parallel(0, glam::Vec3::Y, glam::Vec3::new(0.8, 0.8, 0.8));
        pool.set_parallel(1, glam::Vec3::X, glam::Vec3::new(0.4, 0.5, 0.6));
        let u2 =
            apply_character_light_pool_to_uniforms(base, &pool, glam::Vec3::ZERO, false, false);
        assert_eq!(u2.parallel_dirs[0][3], 0.0);
        assert_eq!(u2.parallel_colors[0], [0.0; 4]);
        assert_eq!(u2.parallel_dirs[1][3], 1.0);
        assert!((u2.parallel_colors[1][0] - 0.4 * CHARACTER_POOL_LINEAR_SCALE).abs() < 1e-6);
        assert_eq!(u2.parallel_dirs[2][3], 0.0);
        assert_eq!(u2.parallel_colors[2], [0.0; 4]);

        // When pool shrinks to 1 parallel light, auxiliary slot 1 is also cleared.
        let mut pool1 = CharacterLightPool::new();
        pool1.set_parallel(0, glam::Vec3::Y, glam::Vec3::ONE);
        let u1 = apply_character_light_pool_to_uniforms(u2, &pool1, glam::Vec3::ZERO, false, false);
        assert_eq!(u1.parallel_dirs[0][3], 0.0);
        assert_eq!(u1.parallel_dirs[1][3], 0.0);
        assert_eq!(u1.parallel_dirs[2][3], 0.0);
        assert_eq!(u1.parallel_colors, [[0.0; 4]; 3]);
    }

    #[test]
    fn reflected_skin_matrices_detects_negative_determinant_without_pointer_aliasing() {
        let identity = [glam::Mat4::IDENTITY.to_cols_array_2d()];
        assert!(
            !is_reflected_skin_matrices(&identity),
            "identity/standard enemy matrices must NOT flip backface culling"
        );

        let rotated_translated =
            [
                (glam::Mat4::from_translation(glam::Vec3::new(-47_725.0, 0.0, 1295.0))
                    * glam::Mat4::from_rotation_y(1.23))
                .to_cols_array_2d(),
            ];
        assert!(
            !is_reflected_skin_matrices(&rotated_translated),
            "standard rotated/translated Lying Figure must NOT flip backface culling"
        );

        let mirror_x = [glam::Mat4::from_scale(glam::Vec3::new(-1.0, 1.0, 1.0)).to_cols_array_2d()];
        assert!(
            is_reflected_skin_matrices(&mirror_x),
            "negative-determinant planar mirror reflection MUST flip backface culling"
        );
    }

    #[test]
    fn transparent_sort_pool_isolates_multiple_non_reflected_instances_of_same_mesh() {
        use sh2_assets::formats::mdls::{ModelFile, ModelPrimitive, ModelVertices};
        use std::collections::HashMap;

        let Some(ctx) = RenderContext::new_headless(crate::RendererConfig {
            width: 64,
            height: 64,
            ..Default::default()
        }) else {
            return;
        };

        // Synthetic 1-bone model with 1 transparent primitive (`is_transparent = true`, 2 triangles).
        let id_mat = glam::Mat4::IDENTITY.to_cols_array_2d();
        let model = ModelFile {
            bone_count: 1,
            parents: vec![255],
            initial_matrices: vec![id_mat],
            inv_initial_matrices: vec![id_mat],
            pairs: vec![],
            primitives: vec![ModelPrimitive {
                bone_indices: vec![0],
                pair_indices: vec![],
                texture_index: 0,
                start: 0,
                length: 4,
                pose_index: 0,
                material_type: 2,
                backface_culling: 0,
                diffuse: [1.0; 3],
                ambient: [1.0; 3],
                specular: [0.0; 3],
                specular_scale: 0.0,
                envmap_coeff: 0,
                is_transparent: true,
            }],
            strip_indices: vec![0, 1, 2, 3],
            vertices: ModelVertices {
                positions: vec![
                    [0.0, 0.0, 0.0],
                    [100.0, 0.0, 0.0],
                    [0.0, 100.0, 0.0],
                    [100.0, 100.0, 200.0],
                ],
                normals: vec![[0.0, 0.0, 1.0]; 4],
                uvs: vec![[0.5, 0.5]; 4],
                bone_indices: vec![[0, 0, 0, 0]; 4],
                weights: vec![[1.0, 0.0, 0.0, 0.0]; 4],
            },
            textures: HashMap::new(),
            clusters: vec![],
        };

        let gpu_mesh = GpuSkeletalMesh::from_model(
            &ctx.device,
            &ctx.skeletal_pipeline.bone_bind_group_layout,
            &ctx.skeletal_pipeline.material_bind_group_layout,
            &model,
        );

        let mat_a = [
            glam::Mat4::from_translation(glam::Vec3::new(-500.0, 0.0, 0.0))
                .transpose()
                .to_cols_array_2d(),
        ];
        let mat_b = [
            glam::Mat4::from_translation(glam::Vec3::new(500.0, 0.0, 0.0))
                .transpose()
                .to_cols_array_2d(),
        ];
        let draw_items: [SkeletalDrawItem<'_>; 2] =
            [(&gpu_mesh, &mat_a, None), (&gpu_mesh, &mat_b, None)];

        let view = glam::Mat4::look_at_lh(
            glam::Vec3::new(0.0, 0.0, -2000.0),
            glam::Vec3::ZERO,
            glam::Vec3::new(0.0, -1.0, 0.0),
        );
        let proj = glam::Mat4::perspective_lh(45.0_f32.to_radians(), 1.0, 10.0, 20_000.0);
        let vp = proj * view;

        ctx.prepare_skeletal_transparent_sort(&draw_items, &vp);

        let mut runs_0 = Vec::new();
        let mut runs_1 = Vec::new();
        assert!(ctx.copy_pooled_transparent_runs(0, false, &mut runs_0));
        assert!(ctx.copy_pooled_transparent_runs(1, false, &mut runs_1));
        assert_eq!(runs_0.len(), 1);
        assert_eq!(runs_1.len(), 1);
        assert_eq!(runs_0[0].first_index, 0);
        assert_eq!(runs_0[0].index_count, 6);
        assert_eq!(
            runs_1[0].first_index, 6,
            "second non-reflected instance must occupy a disjoint index range without clobbering instance 0"
        );
        assert_eq!(runs_1[0].index_count, 6);
    }
}
