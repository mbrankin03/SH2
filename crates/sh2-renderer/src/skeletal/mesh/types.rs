use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use sh2_core::PlayerMeshVisibility;

/// Maximum number of bones supported in a single skeletal mesh uniform buffer.
/// Silent Hill 2 character models have up to 89 bones (e.g., Laura `lau.mdl` has 89 bones).
pub const MAX_SKELETON_BONES: usize = 128;

/// Per-vertex layout for skeletal character models undergoing GPU Linear Blend Skinning (LBS).
/// Total stride: 72 bytes (16-byte aligned attributes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SkeletalVertex {
    /// Model bind-space coordinate position $(X, Y, Z)$ in PS2 world millimeters.
    pub position: [f32; 3],
    /// Padding for 16-byte alignment.
    pub _pad0: f32,
    /// Outward surface normal vector $(N_x, N_y, N_z)$ in model bind space.
    pub normal: [f32; 3],
    /// Padding for 16-byte alignment.
    pub _pad1: f32,
    /// Normalized texture mapping coordinates $(U, V)$.
    pub uv: [f32; 2],
    /// 4 skeleton bone indices influencing this vertex.
    pub bone_indices: [u32; 4],
    /// 4 bone blend weights corresponding to `bone_indices` (normalized to sum to `1.0`).
    pub weights: [f32; 4],
}

impl SkeletalVertex {
    /// Vertex buffer layout descriptor used in the WGSL skeletal mesh render pipeline.
    pub const fn desc() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<SkeletalVertex>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute {
                    offset: 0,
                    shader_location: 0,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 16,
                    shader_location: 1,
                    format: wgpu::VertexFormat::Float32x3,
                },
                wgpu::VertexAttribute {
                    offset: 32,
                    shader_location: 2,
                    format: wgpu::VertexFormat::Float32x2,
                },
                wgpu::VertexAttribute {
                    offset: 40,
                    shader_location: 3,
                    format: wgpu::VertexFormat::Uint32x4,
                },
                wgpu::VertexAttribute {
                    offset: 56,
                    shader_location: 4,
                    format: wgpu::VertexFormat::Float32x4,
                },
            ],
        }
    }
}

/// Uniform structure storing current skinning transform matrices for all bones.
///
/// Each matrix transforms vertices from model bind pose to the current animated pose
/// ($M_{skin} = M_{world} \cdot M_{initial}^{-1}$).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SkeletonBoneUniforms {
    /// Column-major 4x4 bone skinning matrices uploaded to `@group(1) @binding(0)`.
    pub bone_matrices: [[[f32; 4]; 4]; MAX_SKELETON_BONES],
}

impl Default for SkeletonBoneUniforms {
    fn default() -> Self {
        Self {
            bone_matrices: [Self::IDENTITY_MATRIX; MAX_SKELETON_BONES],
        }
    }
}

impl SkeletonBoneUniforms {
    /// Byte size of a single 4x4 `f32` skinning matrix (math-derived: `4 * 4 * size_of::<f32>() = 64` bytes).
    pub const BONE_MATRIX_BYTES: usize = std::mem::size_of::<[[f32; 4]; 4]>();

    /// 4x4 identity matrix used for unused skeleton bone slots and empty-slice fallbacks (math-derived).
    pub const IDENTITY_MATRIX: [[f32; 4]; 4] = [
        [1.0, 0.0, 0.0, 0.0],
        [0.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0, 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ];

    /// Returns the number of bone matrices uploaded for a slice of length `raw_bone_count`
    /// (`SH2-505`): clamps to `1..=MAX_SKELETON_BONES` so empty slices still upload 1 identity
    /// matrix (`64 B`) while animated characters upload only their active bone count.
    #[must_use]
    pub const fn partial_upload_bone_count(raw_bone_count: usize) -> usize {
        if raw_bone_count == 0 {
            1
        } else if raw_bone_count > MAX_SKELETON_BONES {
            MAX_SKELETON_BONES
        } else {
            raw_bone_count
        }
    }

    /// Returns the exact byte size of a partial bone upload for `raw_bone_count` matrices
    /// (`partial_upload_bone_count(raw_bone_count) * 64` bytes; `SH2-505`).
    #[must_use]
    pub const fn partial_upload_byte_len(raw_bone_count: usize) -> usize {
        Self::partial_upload_bone_count(raw_bone_count) * Self::BONE_MATRIX_BYTES
    }

    /// Transposes `matrices` (row-major CPU skinning layout) into column-major WGSL layout in
    /// `out[..count]`, returning `count = partial_upload_bone_count(matrices.len())` (`SH2-505`).
    ///
    /// When `matrices` is empty, writes a single [`Self::IDENTITY_MATRIX`] to `out[0]` and returns
    /// `1`. Does **not** touch `out[count..]`; callers relying on partial uploads must maintain
    /// the identity-tail invariant on the target GPU buffer.
    pub fn transpose_partial_into(
        matrices: &[[[f32; 4]; 4]],
        out: &mut [[[f32; 4]; 4]; MAX_SKELETON_BONES],
    ) -> usize {
        if matrices.is_empty() {
            out[0] = Self::IDENTITY_MATRIX;
            return 1;
        }
        let count = matrices.len().min(MAX_SKELETON_BONES);
        for (dst, src) in out[..count].iter_mut().zip(matrices[..count].iter()) {
            #[allow(clippy::needless_range_loop)]
            for r in 0..4 {
                for c in 0..4 {
                    dst[c][r] = src[r][c];
                }
            }
        }
        count
    }

    /// Builds a bone uniform structure from evaluated row-major CPU skinning matrices,
    /// transposing to column-major WGSL layout.
    pub fn from_matrices(matrices: &[[[f32; 4]; 4]]) -> Self {
        let mut s = Self::default();
        if !matrices.is_empty() {
            let _ = Self::transpose_partial_into(matrices, &mut s.bone_matrices);
        }
        s
    }
}

/// GPU-resident sub-primitive draw batch for a skeletal character model.
///
/// Indices are laid out `[below-neck triangles | cranial triangles]` so First-Person rendering can
/// draw the leading `body_index_count` indices and skip only the head/face/hair (`SH2-93`).
#[derive(Debug, Clone)]
pub struct GpuSkeletalPrimitive {
    /// Starting index in [`super::GpuSkeletalMesh::index_buffer`].
    pub first_index: u32,
    /// Total triangle index count (`body_index_count + cranial_index_count`).
    pub index_count: u32,
    /// Leading index count (`<= index_count`) of below-the-neck triangles kept in `HideHeadOnly`.
    pub body_index_count: u32,
    /// Dense slot index into the character's diffuse texture bind-group slice (or raw texture ID before remapping).
    pub texture_index: u16,
    /// Whether this submesh belongs to the transparent hair/eyelash stream (`tprim`).
    pub is_transparent: bool,
    /// Whether single-sided backface culling is enabled (`ModelPrimitive::backface_culling != 0`).
    pub backface_culling: bool,
    /// PS2/PC material shader code (`1` = unlit, `2`/`3` = Lambertian, `4` = specular + gloss mask).
    pub material_type: u8,
    /// Equipment / hand-pose variant identifier (`ModelPrimitive::pose_index`).
    pub pose_index: u8,
    /// Whether this primitive is currently active and should be drawn.
    pub is_active: bool,
    /// Dynamic byte offset into [`super::GpuSkeletalMesh::material_buffer`] for `@group(3) @binding(0)`.
    pub material_dynamic_offset: u32,
}

impl GpuSkeletalPrimitive {
    /// Returns the index range to draw for `visibility`, or `None` if nothing should be drawn.
    ///
    /// Planar mirror duplicates (`is_mirror_duplicate`, `er01.map`) always draw the full primitive
    /// including head and hair; the foreground `HideHeadOnly` player drops only cranial triangles (`SH2-93`).
    #[inline]
    pub fn draw_range(
        &self,
        visibility: PlayerMeshVisibility,
        is_mirror_duplicate: bool,
    ) -> Option<Range<u32>> {
        if !self.is_active {
            return None;
        }
        let count = match (visibility, is_mirror_duplicate) {
            (PlayerMeshVisibility::FullBody, _) | (_, true) => self.index_count,
            (PlayerMeshVisibility::HideHeadOnly, false) => self.body_index_count,
        };
        (count > 0).then(|| self.first_index..self.first_index + count)
    }
}
