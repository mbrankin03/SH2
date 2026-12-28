use sh2_assets::formats::mdls::ModelFile;
use sh2_core::PlayerMeshVisibility;

use super::super::material::PoseVariantPreset;
use super::super::transparent_sort::{
    sort_transparent_triangles, SortedTransparentRun, TransparentSortScratch,
};
use super::{GpuSkeletalMesh, SkeletalVertex, SkeletonBoneUniforms};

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
            let normal = self
                .welded_normals
                .get(i)
                .copied()
                .unwrap_or(model.vertices.normals[i]);
            scratch_vertices.push(SkeletalVertex {
                position: pos,
                _pad0: 0.0,
                normal,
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
        if let Ok(mut sort_data) = self.transparent_sort.lock() {
            sort_data.update_morphed_positions(morphed_positions);
        }
    }

    /// Sorts all active transparent triangles of `self` against `view_proj`, appending GPU indices
    /// into `out_indices` and writing `base_offset`-shifted [`SortedTransparentRun`]s into `out_runs`,
    /// reusing the caller-owned `scratch` and `active_prims_scratch` buffers (`SH2-228`, `SH2-294`).
    ///
    /// Returns `true` if `self` has transparent sort data and produced at least one sorted index.
    #[allow(clippy::too_many_arguments)]
    pub fn sort_transparent_into(
        &self,
        skin_matrices: &[[[f32; 4]; 4]],
        view_proj: &glam::Mat4,
        force_full_body: bool,
        scratch: &mut TransparentSortScratch,
        active_prims_scratch: &mut Vec<bool>,
        out_indices: &mut Vec<u32>,
        out_runs: &mut Vec<SortedTransparentRun>,
    ) -> bool {
        out_runs.clear();
        let Ok(data) = self.transparent_sort.lock() else {
            return false;
        };
        if data.is_empty() {
            return false;
        }
        active_prims_scratch.clear();
        active_prims_scratch.extend(self.primitives.iter().map(|p| p.is_active));
        sort_transparent_triangles(
            &data,
            skin_matrices,
            view_proj,
            active_prims_scratch,
            self.player_visibility,
            force_full_body,
            scratch,
        );
        if scratch.sorted_indices.is_empty() {
            return false;
        }
        let base_offset = out_indices.len() as u32;
        out_indices.extend_from_slice(&scratch.sorted_indices);
        out_runs.extend(scratch.sorted_runs.iter().map(|run| SortedTransparentRun {
            prim_idx: run.prim_idx,
            first_index: base_offset + run.first_index,
            index_count: run.index_count,
        }));
        true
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
