//! Partial per-slot skeletal bone-matrix uploads and bit-exact dirty skipping (`SH2-505`).
//!
//! Each per-draw-item GPU buffer in [`RenderContext::skeletal_bone_buffers`] is allocated as a
//! zero-initialized 128-bone uniform buffer (`8,192 B`). To safely upload only
//! `count = matrices.len().clamp(1, MAX_SKELETON_BONES)` matrices (`count * 64 B`) without leaving
//! stale or zeroed matrices visible to any out-of-range vertex skinning index, this module enforces
//! an inductive **identity-tail invariant**:
//!
//! 1. On the **first** upload to a slot, the full 128-matrix buffer (`8,192 B`) is written with
//!    the transposed active matrices in `[0..count]` and [`SkeletonBoneUniforms::IDENTITY_MATRIX`]
//!    in `[count..128]`.
//! 2. On subsequent frames, if the incoming raw matrices are bit-identical (`f32::to_bits`) to
//!    the previous upload for that slot, the upload is skipped entirely (`0 B` written).
//! 3. If the matrices changed and `count >= prev_count`, only `[0..count]` (`count * 64 B`) is
//!    uploaded because `[count..128]` is already identity.
//! 4. If the matrices changed and `count < prev_count` (e.g., slot reassigned from an 80-bone
//!    character to a 1-bone pickup), `[0..count]` is transposed and `[count..prev_count]` is
//!    reset to [`SkeletonBoneUniforms::IDENTITY_MATRIX`] in one contiguous `prev_count * 64 B`
//!    upload, restoring the identity tail for `[count..128]`.

use crate::skeletal::{GpuSkeletalMesh, SkeletonBoneUniforms, MAX_SKELETON_BONES};
use crate::{RenderContext, SkeletalDrawItem};

use super::helpers::is_reflected_skin_matrices;

#[derive(Debug, Default)]
struct SkeletalBoneSlotCache {
    /// `true` once the slot's GPU buffer tail `[last_count..MAX_SKELETON_BONES]` has been
    /// initialized to [`SkeletonBoneUniforms::IDENTITY_MATRIX`].
    initialized_identity: bool,
    /// Number of active bone matrices (`1..=MAX_SKELETON_BONES`) written in the last upload.
    last_count: usize,
    /// Bit-exact copy of the last uploaded raw row-major CPU matrices (length `== last_count`).
    last_raw_matrices: Vec<[[f32; 4]; 4]>,
}

/// Per-slot CPU dirty-tracking cache and reusable column-major transpose scratch buffer for
/// [`RenderContext::upload_skeletal_bone_slots`] (`SH2-505`).
#[derive(Debug)]
pub(crate) struct SkeletalBoneUploadCache {
    slots: Vec<SkeletalBoneSlotCache>,
    transpose_scratch: Box<[[[f32; 4]; 4]; MAX_SKELETON_BONES]>,
}

impl Default for SkeletalBoneUploadCache {
    fn default() -> Self {
        Self {
            slots: Vec::new(),
            transpose_scratch: Box::new(
                [SkeletonBoneUniforms::IDENTITY_MATRIX; MAX_SKELETON_BONES],
            ),
        }
    }
}

impl SkeletalBoneUploadCache {
    /// Prepares a partial, bit-exact dirty-checked bone upload for `slot`.
    ///
    /// Returns `None` when `slot` is already initialized and `matrices` is bit-identical to the
    /// previous upload (`0 B` GPU traffic). Otherwise returns the exact column-major byte slice
    /// to pass to `queue.write_buffer(buf, 0, bytes)`.
    pub(crate) fn prepare_slot_upload(
        &mut self,
        slot: usize,
        matrices: &[[[f32; 4]; 4]],
    ) -> Option<&[u8]> {
        if self.slots.len() <= slot {
            self.slots
                .resize_with(slot + 1, SkeletalBoneSlotCache::default);
        }
        let state = &mut self.slots[slot];
        let upload_count = SkeletonBoneUniforms::partial_upload_bone_count(matrices.len());

        let effective_raw: &[[[f32; 4]; 4]] = if matrices.is_empty() {
            std::slice::from_ref(&SkeletonBoneUniforms::IDENTITY_MATRIX)
        } else {
            &matrices[..upload_count]
        };

        if state.initialized_identity
            && state.last_count == upload_count
            && matrices_bit_eq(&state.last_raw_matrices, effective_raw)
        {
            return None;
        }

        let transposed_count =
            SkeletonBoneUniforms::transpose_partial_into(matrices, &mut self.transpose_scratch);
        debug_assert_eq!(transposed_count, upload_count);

        let write_count = if !state.initialized_identity {
            self.transpose_scratch[upload_count..MAX_SKELETON_BONES]
                .fill(SkeletonBoneUniforms::IDENTITY_MATRIX);
            state.initialized_identity = true;
            MAX_SKELETON_BONES
        } else if upload_count < state.last_count {
            self.transpose_scratch[upload_count..state.last_count]
                .fill(SkeletonBoneUniforms::IDENTITY_MATRIX);
            state.last_count
        } else {
            upload_count
        };

        state.last_count = upload_count;
        state.last_raw_matrices.clear();
        state.last_raw_matrices.extend_from_slice(effective_raw);

        Some(bytemuck::cast_slice(&self.transpose_scratch[..write_count]))
    }
}

/// Bit-exact comparison of two matrix slices (`f32::to_bits` via `bytemuck::cast_slice`),
/// avoiding floating-point `-0.0 == +0.0` or `NaN != NaN` cache-thrashing edge cases.
#[inline]
fn matrices_bit_eq(a: &[[[f32; 4]; 4]], b: &[[[f32; 4]; 4]]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let a_bits: &[u32] = bytemuck::cast_slice(a);
    let b_bits: &[u32] = bytemuck::cast_slice(b);
    a_bits == b_bits
}

impl RenderContext {
    /// Uploads each skeletal draw item's skinning matrices into its dedicated per-slot bone
    /// uniform buffer (`SH2-228`, `SH2-505`) using partial bone-count writes and bit-exact
    /// dirty skipping so static props/pickups/paused frames emit zero GPU upload traffic.
    pub(in crate::scene) fn upload_skeletal_bone_slots(
        &self,
        skeletal_meshes: &[SkeletalDrawItem<'_>],
    ) {
        if let Ok(mut pool) = self.skeletal_transparent_sort_pool.lock() {
            for (i, (mesh, matrices, _)) in skeletal_meshes.iter().enumerate() {
                if let Some(buf) = self.skeletal_bone_buffers.get(i) {
                    if let Some(bytes) = pool.bone_upload_cache.prepare_slot_upload(i, matrices) {
                        self.queue.write_buffer(buf, 0, bytes);
                    }
                } else if is_reflected_skin_matrices(matrices) {
                    mesh.update_mirror_bone_matrices(&self.queue, matrices);
                } else {
                    mesh.update_bone_matrices(&self.queue, matrices);
                }
            }
            return;
        }

        // Poisoned-lock fallback: upload full uniforms unconditionally so rendering never stalls.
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
    pub(in crate::scene) fn skeletal_bone_bind_group<'a>(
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
}
