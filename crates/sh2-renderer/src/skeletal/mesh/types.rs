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
        let mut id = [[0.0; 4]; 4];
        id[0][0] = 1.0;
        id[1][1] = 1.0;
        id[2][2] = 1.0;
        id[3][3] = 1.0;

        Self {
            bone_matrices: [id; MAX_SKELETON_BONES],
        }
    }
}

impl SkeletonBoneUniforms {
    /// Builds a bone uniform structure from evaluated row-major CPU skinning matrices,
    /// transposing to column-major WGSL layout.
    pub fn from_matrices(matrices: &[[[f32; 4]; 4]]) -> Self {
        let mut s = Self::default();
        let count = matrices.len().min(MAX_SKELETON_BONES);
        for (i, m) in matrices.iter().take(count).enumerate() {
            #[allow(clippy::needless_range_loop)]
            for r in 0..4 {
                for c in 0..4 {
                    s.bone_matrices[i][c][r] = m[r][c];
                }
            }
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

/// Selects which per-mesh sorted transparent index buffer & scratch slot to populate or draw
/// (`SH2-206`), preventing single-encoder `queue.write_buffer` clobbering between main-camera,
/// mirror-duplicate, and planar mirror / water reflection passes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransparentSortSlot {
    /// Main-camera primary character draw.
    Primary,
    /// Main-camera planar mirror duplicate sharing the same [`super::GpuSkeletalMesh`].
    MirrorDuplicate,
    /// Stenciled planar mirror (`mirror_pass.rs`) or planar water reflection (`water_pass.rs`)
    /// sorted against `refl_vp` with `force_full_body = true`.
    Reflection,
}
