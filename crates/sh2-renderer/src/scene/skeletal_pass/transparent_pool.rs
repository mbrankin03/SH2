//! Per-frame transparent skeletal Ordering Table pool and pre-Pass-0 reflection upload hoisting
//! (`SH2-206`, `SH2-228`, `SH2-294`, `SH2-505`).

use std::sync::atomic::Ordering;

use crate::skeletal::{SortedTransparentRun, TransparentSortScratch};
use crate::{RenderContext, SkeletalDrawItem};

use super::bone_upload::SkeletalBoneUploadCache;
use super::helpers::is_reflected_skin_matrices;

/// Per-frame CPU scratch, per-draw-item sorted run tables, and per-slot bone upload cache backing
/// `RenderContext`'s shared skeletal GPU buffers (`SH2-228`, `SH2-294`, `SH2-505`).
///
/// Owns the single shared [`TransparentSortScratch`] + `active_prims_scratch` reused across all
/// skeletal draw items so individual [`crate::skeletal::GpuSkeletalMesh`] instances allocate zero
/// bytes of sort scratch.
#[derive(Debug, Default)]
pub(crate) struct SkeletalTransparentSortPool {
    pub(crate) main_indices: Vec<u32>,
    pub(crate) main_item_runs: Vec<Vec<SortedTransparentRun>>,
    pub(crate) reflection_indices: Vec<u32>,
    pub(crate) reflection_item_runs: Vec<Vec<SortedTransparentRun>>,
    pub(super) sort_scratch: TransparentSortScratch,
    pub(super) active_prims_scratch: Vec<bool>,
    /// Per-slot partial bone-matrix upload cache (`SH2-505`).
    pub(super) bone_upload_cache: SkeletalBoneUploadCache,
    /// Bit-exact `view_proj` matrix for which `skeletal_reflection_transparent_index_buffer` was
    /// already sorted and uploaded before Pass 0 (`SH2-505`). Consumed by
    /// [`RenderContext::prepare_skeletal_reflection_transparent_sort`] so water/mirror passes
    /// perform zero mid-frame `queue.write_buffer` calls.
    pub(super) hoisted_reflection_vp: Option<[u32; 16]>,
}

impl SkeletalTransparentSortPool {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn prepare_pass(
        indices: &mut Vec<u32>,
        item_runs: &mut Vec<Vec<SortedTransparentRun>>,
        sort_scratch: &mut TransparentSortScratch,
        active_prims_scratch: &mut Vec<bool>,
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
                sort_scratch,
                active_prims_scratch,
                indices,
                &mut item_runs[i],
            ) && indices.len() > max_indices
            {
                // Exceeded shared pool capacity; truncate this item so draw falls through cleanly to `mesh.index_buffer`.
                indices.truncate(prev_len);
                item_runs[i].clear();
            }
        }
        !indices.is_empty()
    }

    /// Consumes a matching pre-Pass-0 hoisted reflection upload token (`SH2-505`), returning
    /// `true` when `refl_vp` was already sorted and uploaded before Pass 0.
    #[inline]
    pub(crate) fn consume_hoisted_reflection_vp(&mut self, refl_vp: &glam::Mat4) -> bool {
        let bits = mat4_to_bits(refl_vp);
        if self.hoisted_reflection_vp == Some(bits) {
            self.hoisted_reflection_vp = None;
            true
        } else {
            false
        }
    }
}

/// Converts a `glam::Mat4` to its 16 `u32` IEEE-754 bit patterns for exact cache comparison.
#[inline]
pub(crate) fn mat4_to_bits(m: &glam::Mat4) -> [u32; 16] {
    let arr = m.to_cols_array();
    let mut bits = [0u32; 16];
    for (dst, &src) in bits.iter_mut().zip(arr.iter()) {
        *dst = src.to_bits();
    }
    bits
}

impl RenderContext {
    /// Computes the active reflection camera `view_proj` for pre-Pass-0 transparent skeletal
    /// reflection index hoisting (`SH2-505`), matching the exact enable checks in `water_pass.rs`
    /// and `mirror_pass.rs`.
    fn active_reflection_view_proj(&self, main_view_proj: &glam::Mat4) -> Option<glam::Mat4> {
        let draw_lake = self.lake_water_enabled.load(Ordering::Relaxed);
        let draw_forest = self.forest_water_enabled.load(Ordering::Relaxed);
        let draw_toluca = self.toluca_water_enabled.load(Ordering::Relaxed);
        if (draw_lake || draw_forest || draw_toluca)
            && self.water_reflection_pass_enabled.load(Ordering::Relaxed)
        {
            let plane_y = if draw_lake && !draw_forest && !draw_toluca {
                self.water_pipeline.plane_height_mm()
            } else {
                f32::from_bits(self.water_plane_height_mm.load(Ordering::Relaxed))
            };
            return Some(crate::water::mirrored_reflection_view_proj(
                *main_view_proj,
                plane_y,
            ));
        }

        let mirror_spec = self.planar_mirror.lock().ok().and_then(|g| *g)?;
        let main_cam = self.last_camera_uniforms.lock().map(|g| *g).ok()?;
        let refl_cam = crate::mirror::reflected_camera_uniforms(&main_cam, &mirror_spec);
        Some(glam::Mat4::from_cols_array_2d(&refl_cam.view_proj))
    }

    /// Runs the 1:1 PS2/PC 4096-bucket back-to-front Ordering Table sort (`SLUS_202.28`
    /// `Model3DrawVu0Parts` `0x0012bd50` / `SortTriangleNormal` `0x0012a790`; `sh2pc.exe`
    /// `FUN_005041c0` `0x005041c0` + `FUN_00504310` `0x00504310`) for every skeletal draw item's
    /// transparent hair/eyelash triangles against `view_proj` into the per-draw-item GPU index
    /// pool (`SH2-206`, `SH2-228`).
    ///
    /// Also hoists the active planar water or mirror reflection transparent index sort + GPU
    /// upload into this pre-Pass-0 step (`SH2-505`) so reflection passes avoid mid-frame
    /// `queue.write_buffer` calls.
    pub(in crate::scene) fn prepare_skeletal_transparent_sort(
        &self,
        skeletal_meshes: &[SkeletalDrawItem<'_>],
        view_proj: &glam::Mat4,
    ) {
        let hoisted_refl_vp = if skeletal_meshes.is_empty() {
            None
        } else {
            self.active_reflection_view_proj(view_proj)
        };

        if let Ok(mut pool) = self.skeletal_transparent_sort_pool.lock() {
            let SkeletalTransparentSortPool {
                ref mut main_indices,
                ref mut main_item_runs,
                ref mut reflection_indices,
                ref mut reflection_item_runs,
                ref mut sort_scratch,
                ref mut active_prims_scratch,
                ref mut hoisted_reflection_vp,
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

            if let Some(refl_vp) = hoisted_refl_vp {
                if SkeletalTransparentSortPool::prepare_pass(
                    reflection_indices,
                    reflection_item_runs,
                    sort_scratch,
                    active_prims_scratch,
                    skeletal_meshes,
                    &refl_vp,
                    true,
                    Self::MAX_SKELETAL_TRANSPARENT_INDICES,
                ) {
                    self.queue.write_buffer(
                        &self.skeletal_reflection_transparent_index_buffer,
                        0,
                        bytemuck::cast_slice(reflection_indices),
                    );
                }
                *hoisted_reflection_vp = Some(mat4_to_bits(&refl_vp));
            } else {
                *hoisted_reflection_vp = None;
            }
        }
    }

    /// Runs the 1:1 4096-bucket back-to-front Ordering Table sort against a planar mirror or water
    /// reflection camera `refl_vp` (`force_full_body = true`), uploading into the per-draw-item
    /// reflection GPU index pool so neither main-camera nor sibling-instance sorted ranges are
    /// clobbered within the same `CommandEncoder` (`SH2-206`, `SH2-228`).
    ///
    /// When [`Self::prepare_skeletal_transparent_sort`] already hoisted and uploaded the matching
    /// `refl_vp` before Pass 0 (`SH2-505`), this call consumes the hoisted token and returns
    /// immediately with zero CPU re-sorting and zero mid-frame GPU buffer writes.
    pub(in crate::scene) fn prepare_skeletal_reflection_transparent_sort(
        &self,
        skeletal_meshes: &[SkeletalDrawItem<'_>],
        refl_vp: &glam::Mat4,
    ) {
        if let Ok(mut pool) = self.skeletal_transparent_sort_pool.lock() {
            if pool.consume_hoisted_reflection_vp(refl_vp) {
                return;
            }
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
}
