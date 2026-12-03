use sh2_assets::formats::mdls::ModelFile;
use sh2_core::PlayerMeshVisibility;

use super::super::material::PoseVariantPreset;
use super::super::transparent_sort::{sort_transparent_triangles, SortedTransparentRun};
use super::{
    GpuSkeletalMesh, MeshTransparentSortState, SkeletalVertex, SkeletonBoneUniforms,
    TransparentSortSlot,
};

impl GpuSkeletalMesh {
    /// Updates foreground submesh visibility (`FullBody` vs `HideHeadOnly` in First-Person) (`SH2-93`).
    pub fn set_player_visibility(&mut self, visibility: PlayerMeshVisibility) {
        self.player_visibility = visibility;
    }

    /// Toggles visibility of all primitives matching `pose_index` (equipment bit in
    /// `sh2gfw_Set_JMSequip` `SLUS_202.28` `0x00128090`, e.g. `pose_index == 0x15` (`21`) for
    /// James's breast-pocket flashlight in `PlayerCheckModelParts` `0x00109958` and
    /// `DemoJamesCheckModelParts` `0x00104514`).
    pub fn set_pose_visible(&mut self, pose_index: u8, visible: bool) {
        for prim in &mut self.primitives {
            if prim.pose_index == pose_index {
                prim.is_active = visible;
            }
        }
    }

    /// Uploads newly evaluated skinning matrices to the GPU bone uniform buffer.
    pub fn update_bone_matrices(&self, queue: &wgpu::Queue, matrices: &[[[f32; 4]; 4]]) {
        let uniforms = SkeletonBoneUniforms::from_matrices(matrices);
        queue.write_buffer(&self.bone_buffer, 0, bytemuck::bytes_of(&uniforms));
    }

    /// Uploads planar-reflected skinning matrices to the secondary mirror GPU bone uniform buffer.
    pub fn update_mirror_bone_matrices(&self, queue: &wgpu::Queue, matrices: &[[[f32; 4]; 4]]) {
        let uniforms = SkeletonBoneUniforms::from_matrices(matrices);
        queue.write_buffer(&self.mirror_bone_buffer, 0, bytemuck::bytes_of(&uniforms));
    }

    /// Uploads morphed vertex positions (from `.cls` facial cluster weights via
    /// [`ModelFile::apply_cluster_weights_into`]) into the GPU skeletal vertex buffer
    /// using the caller-provided `scratch_vertices` buffer with zero heap allocations.
    pub fn update_morphed_positions(
        &self,
        queue: &wgpu::Queue,
        model: &ModelFile,
        morphed_positions: &[[f32; 3]],
        scratch_vertices: &mut Vec<SkeletalVertex>,
    ) {
        let v_count = model.vertices.positions.len().min(morphed_positions.len());
        scratch_vertices.clear();
        if scratch_vertices.capacity() < v_count {
            scratch_vertices.reserve(v_count - scratch_vertices.capacity());
        }

        for (i, &pos) in morphed_positions.iter().take(v_count).enumerate() {
            let bones = model.vertices.bone_indices[i];
            scratch_vertices.push(SkeletalVertex {
                position: pos,
                _pad0: 0.0,
                normal: model.vertices.normals[i],
                _pad1: 0.0,
                uv: model.vertices.uvs[i],
                bone_indices: [
                    bones[0] as u32,
                    bones[1] as u32,
                    bones[2] as u32,
                    bones[3] as u32,
                ],
                weights: model.vertices.weights[i],
            });
        }

        queue.write_buffer(
            &self.vertex_buffer,
            0,
            bytemuck::cast_slice(scratch_vertices.as_slice()),
        );
        if let Ok(mut sort_state) = self.transparent_sort.lock() {
            sort_state.data.update_morphed_positions(morphed_positions);
        }
    }

    /// Returns the dynamic sorted transparent GPU index buffer for `slot`.
    #[inline]
    pub fn sorted_transparent_index_buffer(
        &self,
        slot: TransparentSortSlot,
    ) -> Option<&wgpu::Buffer> {
        match slot {
            TransparentSortSlot::Primary => self.transparent_index_buffer.as_ref(),
            TransparentSortSlot::MirrorDuplicate => self.mirror_transparent_index_buffer.as_ref(),
            TransparentSortSlot::Reflection => self.reflection_transparent_index_buffer.as_ref(),
        }
    }

    /// Runs the 1:1 PS2/PC 4096-bucket back-to-front Ordering Table sort (`SLUS_202.28`
    /// `0x0012a790` / `sh2pc.exe` `0x005041c0` + `0x00504310`) over all active transparent
    /// triangles and uploads the sorted GPU index buffer for `slot` (`SH2-206`).
    pub fn sort_and_upload_transparent_indices(
        &self,
        queue: &wgpu::Queue,
        skin_matrices: &[[[f32; 4]; 4]],
        view_proj: &glam::Mat4,
        slot: TransparentSortSlot,
        force_full_body: bool,
    ) {
        let Some(buf) = self.sorted_transparent_index_buffer(slot) else {
            return;
        };
        let Ok(mut state) = self.transparent_sort.lock() else {
            return;
        };
        if state.data.is_empty() {
            return;
        }
        let MeshTransparentSortState {
            ref data,
            ref mut primary_scratch,
            ref mut mirror_scratch,
            ref mut reflection_scratch,
            ref mut active_prims_scratch,
        } = *state;
        active_prims_scratch.clear();
        active_prims_scratch.extend(self.primitives.iter().map(|p| p.is_active));
        let scratch = match slot {
            TransparentSortSlot::Primary => primary_scratch,
            TransparentSortSlot::MirrorDuplicate => mirror_scratch,
            TransparentSortSlot::Reflection => reflection_scratch,
        };
        sort_transparent_triangles(
            data,
            skin_matrices,
            view_proj,
            active_prims_scratch,
            self.player_visibility,
            force_full_body,
            scratch,
        );
        if !scratch.sorted_indices.is_empty() {
            queue.write_buffer(buf, 0, bytemuck::cast_slice(&scratch.sorted_indices));
        }
    }

    /// Sorts all active transparent triangles of `self` against `view_proj`, appending GPU indices
    /// into `out_indices` and writing `base_offset`-shifted [`SortedTransparentRun`]s into `out_runs`.
    ///
    /// Returns `true` if `self` has transparent sort data and produced at least one sorted index.
    /// Used by `RenderContext`'s per-draw-item transparent sort pool (`SH2-228`) so multiple
    /// concurrent non-reflected instances sharing one `GpuSkeletalMesh` never clobber each other's
    /// back-to-front Ordering Table runs.
    pub fn sort_transparent_into(
        &self,
        skin_matrices: &[[[f32; 4]; 4]],
        view_proj: &glam::Mat4,
        force_full_body: bool,
        out_indices: &mut Vec<u32>,
        out_runs: &mut Vec<SortedTransparentRun>,
    ) -> bool {
        out_runs.clear();
        let Ok(mut state) = self.transparent_sort.lock() else {
            return false;
        };
        if state.data.is_empty() {
            return false;
        }
        let MeshTransparentSortState {
            ref data,
            ref mut primary_scratch,
            ref mut active_prims_scratch,
            ..
        } = *state;
        active_prims_scratch.clear();
        active_prims_scratch.extend(self.primitives.iter().map(|p| p.is_active));
        sort_transparent_triangles(
            data,
            skin_matrices,
            view_proj,
            active_prims_scratch,
            self.player_visibility,
            force_full_body,
            primary_scratch,
        );
        if primary_scratch.sorted_indices.is_empty() {
            return false;
        }
        let base_offset = out_indices.len() as u32;
        out_indices.extend_from_slice(&primary_scratch.sorted_indices);
        out_runs.extend(
            primary_scratch
                .sorted_runs
                .iter()
                .map(|run| SortedTransparentRun {
                    prim_idx: run.prim_idx,
                    first_index: base_offset + run.first_index,
                    index_count: run.index_count,
                }),
        );
        true
    }

    /// Copies the latest back-to-front sorted draw runs for `slot` into `out_runs` for zero-lock
    /// pass encoding.
    pub fn copy_sorted_transparent_runs(
        &self,
        slot: TransparentSortSlot,
        out_runs: &mut Vec<SortedTransparentRun>,
    ) {
        out_runs.clear();
        if let Ok(state) = self.transparent_sort.lock() {
            let scratch = match slot {
                TransparentSortSlot::Primary => &state.primary_scratch,
                TransparentSortSlot::MirrorDuplicate => &state.mirror_scratch,
                TransparentSortSlot::Reflection => &state.reflection_scratch,
            };
            out_runs.extend_from_slice(&scratch.sorted_runs);
        }
    }

    /// Applies a complete [`PoseVariantPreset`], enabling all primitives whose `pose_index`
    /// appears in `preset.active_poses` and deactivating all other pose variants.
    pub fn apply_pose_preset(&mut self, preset: &PoseVariantPreset) {
        for prim in &mut self.primitives {
            prim.is_active = preset.active_poses.contains(&prim.pose_index);
        }
    }

    /// Sets the active state for a given pose variation index.
    pub fn set_pose_active(&mut self, pose_index: u8, active: bool) {
        for prim in &mut self.primitives {
            if prim.pose_index == pose_index {
                prim.is_active = active;
            }
        }
    }

    /// Sets active right hand pose (`3..=13` in `hll_jms.mdl`) and deactivates other right hand variants.
    pub fn set_right_hand_pose(&mut self, pose_index: u8) {
        for prim in &mut self.primitives {
            if (3..=13).contains(&prim.pose_index) {
                prim.is_active = prim.pose_index == pose_index;
            }
        }
    }

    /// Sets active left hand pose (`14..=20` in `hll_jms.mdl`) and deactivates other left hand variants.
    pub fn set_left_hand_pose(&mut self, pose_index: u8) {
        for prim in &mut self.primitives {
            if (14..=20).contains(&prim.pose_index) {
                prim.is_active = prim.pose_index == pose_index;
            }
        }
    }
}
