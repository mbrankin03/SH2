//! GPU-resident skeletal mesh buffers, bone skinning uniforms, and sub-primitive draw batches (`SH2-37`).

mod runtime;
mod types;

pub use types::{
    GpuSkeletalPrimitive, SkeletalVertex, SkeletonBoneUniforms, TransparentSortSlot,
    MAX_SKELETON_BONES,
};

use std::collections::HashMap;
use std::num::NonZeroU64;
use std::sync::Mutex;

use sh2_assets::formats::mdls::ModelFile;
use sh2_core::PlayerMeshVisibility;
use wgpu::util::DeviceExt;

use super::body_region::{cranial_bone_mask, partition_first_person_triangles};
use super::cutout::{decode_model_textures_for_inspection, is_opaque_cutout_primitive};
use super::material::{
    is_default_active_pose, is_james_model_name, pack_aligned_material_buffer_for_model_named,
    SkeletalMaterialUniforms,
};
use super::transparent_sort::{TransparentSortData, TransparentSortScratch};

/// Per-mesh CPU state for 4096-bucket back-to-front transparent triangle sorting (`SH2-206`).
struct MeshTransparentSortState {
    data: TransparentSortData,
    primary_scratch: TransparentSortScratch,
    mirror_scratch: TransparentSortScratch,
    reflection_scratch: TransparentSortScratch,
    active_prims_scratch: Vec<bool>,
}

/// GPU-resident skeletal character mesh containing vertex, index, bone, and material uniform buffers.
pub struct GpuSkeletalMesh {
    pub vertex_buffer: std::sync::Arc<wgpu::Buffer>,
    pub index_buffer: std::sync::Arc<wgpu::Buffer>,
    /// Dynamic GPU index buffer holding per-frame 4096-bucket far-to-near sorted transparent
    /// triangle indices (`SLUS_202.28` `0x0012a790` / `sh2pc.exe` `0x005041c0`, `SH2-206`).
    pub transparent_index_buffer: Option<wgpu::Buffer>,
    /// Secondary dynamic sorted transparent index buffer for planar mirror duplicates sharing this
    /// mesh in the same frame.
    pub mirror_transparent_index_buffer: Option<wgpu::Buffer>,
    /// Dedicated dynamic sorted transparent index buffer for stenciled planar mirror
    /// (`mirror_pass.rs`) and planar water reflection (`water_pass.rs`) passes sorted against
    /// `refl_vp` (`SH2-206`).
    pub reflection_transparent_index_buffer: Option<wgpu::Buffer>,
    transparent_sort: Mutex<MeshTransparentSortState>,
    pub bone_buffer: wgpu::Buffer,
    pub bone_bind_group: wgpu::BindGroup,
    /// Secondary bone uniform buffer & bind group used when rendering a planar mirror reflection
    /// of this skeletal mesh in the same render pass (`er01.map` Opening Restroom mirror at `X = -20000.0`).
    pub mirror_bone_buffer: wgpu::Buffer,
    pub mirror_bone_bind_group: wgpu::BindGroup,
    /// Aligned dynamic uniform buffer holding [`SkeletalMaterialUniforms`] for every primitive.
    pub material_buffer: std::sync::Arc<wgpu::Buffer>,
    /// Dynamic-offset bind group (`@group(3)`) bound per primitive via `material_dynamic_offset`.
    pub material_bind_group: std::sync::Arc<wgpu::BindGroup>,
    pub primitives: Vec<GpuSkeletalPrimitive>,
    pub total_indices: u32,
    /// Foreground submesh visibility directive (`FullBody` vs `HideHeadOnly` in First-Person) (`SH2-93`).
    pub player_visibility: PlayerMeshVisibility,
    /// Source `.mdl` filename or character label used for per-model/per-material SH2:EE
    /// `SpecularFix` (`Patches/Specular.cpp`) and James-only lighting routing (`SH2-284`).
    pub model_name: String,
    /// `true` when [`Self::model_name`] identifies James Sunderland (`sh2gfw_Get_JmsGunLight`
    /// `0x0028e240` `+0.075` gun-light floor applies only to James).
    pub is_james: bool,
}

impl GpuSkeletalMesh {
    /// Compiles an ingested [`ModelFile`] into a GPU-resident skeletal mesh.
    ///
    /// Configures default equipment/pose visibility matching PS2 `SLUS_202.28` (`is_default_active_pose`),
    /// enabling James's breast-pocket flashlight (`pose_index == 21`) alongside base body (`0`) and
    /// default relaxed hands (`3`, `14`/`6`) while hiding inactive hand/weapon variants.
    pub fn from_model(
        device: &wgpu::Device,
        bone_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
        model: &ModelFile,
    ) -> Self {
        Self::from_model_named(device, bone_layout, material_layout, model, "")
    }

    /// Named variant of [`Self::from_model`] that embeds `model_name` for per-model/per-material
    /// SH2:EE `SpecularFix` (`Patches/Specular.cpp`) and James-only `sh2gfw_Get_JmsGunLight`
    /// (`0x0028e240`) routing (`SH2-284`).
    pub fn from_model_named(
        device: &wgpu::Device,
        bone_layout: &wgpu::BindGroupLayout,
        material_layout: &wgpu::BindGroupLayout,
        model: &ModelFile,
        model_name: &str,
    ) -> Self {
        let v_count = model.vertices.positions.len();
        let mut skeletal_vertices = Vec::with_capacity(v_count);

        for i in 0..v_count {
            let bones = model.vertices.bone_indices[i];
            skeletal_vertices.push(SkeletalVertex {
                position: model.vertices.positions[i],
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

        let min_align = device.limits().min_uniform_buffer_offset_alignment;
        let (material_bytes, material_offsets) =
            pack_aligned_material_buffer_for_model_named(model, model_name, min_align);
        let decoded_textures = decode_model_textures_for_inspection(model);

        let mut indices: Vec<u32> = Vec::new();
        let mut prim_batches = Vec::with_capacity(model.primitives.len());
        let cranial_mask = cranial_bone_mask(model);
        let mut transparent_sort_data = TransparentSortData::default();
        let mut gpu_to_sort_map: HashMap<u32, u16> = HashMap::new();

        for (k, pr) in model.primitives.iter().enumerate() {
            let tris = model.primitive_triangles(k);
            let (body_tris, cranial_tris) =
                partition_first_person_triangles(model, &tris, &cranial_mask);
            let first_index = indices.len() as u32;
            indices.extend(body_tris.iter().flatten().map(|&i| i as u32));
            let body_index_count = (indices.len() as u32) - first_index;
            indices.extend(cranial_tris.iter().flatten().map(|&i| i as u32));
            let index_count = (indices.len() as u32) - first_index;

            let is_active = is_default_active_pose(model, pr.pose_index);
            let uses_transparent_ot =
                pr.is_transparent || is_opaque_cutout_primitive(model, k, &decoded_textures);

            if uses_transparent_ot {
                if let Ok(prim_u16) = u16::try_from(k) {
                    transparent_sort_data.push_primitive_triangles(
                        prim_u16,
                        &body_tris,
                        false,
                        &model.vertices.positions,
                        &model.vertices.bone_indices,
                        &model.vertices.weights,
                        &mut gpu_to_sort_map,
                    );
                    transparent_sort_data.push_primitive_triangles(
                        prim_u16,
                        &cranial_tris,
                        true,
                        &model.vertices.positions,
                        &model.vertices.bone_indices,
                        &model.vertices.weights,
                        &mut gpu_to_sort_map,
                    );
                }
            }

            prim_batches.push(GpuSkeletalPrimitive {
                first_index,
                index_count,
                body_index_count,
                texture_index: pr.texture_index,
                is_transparent: uses_transparent_ot,
                backface_culling: pr.backface_culling != 0,
                material_type: pr.material_type,
                pose_index: pr.pose_index,
                is_active,
                material_dynamic_offset: material_offsets.get(k).copied().unwrap_or(0),
            });
        }

        let (
            transparent_index_buffer,
            mirror_transparent_index_buffer,
            reflection_transparent_index_buffer,
        ) = if !transparent_sort_data.is_empty() {
            let byte_size =
                (transparent_sort_data.max_index_count() * std::mem::size_of::<u32>()) as u64;
            let primary_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Skeletal Transparent Sorted Index Buffer"),
                size: byte_size,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let mirror_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Skeletal Mirror Transparent Sorted Index Buffer"),
                size: byte_size,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            let reflection_buf = device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Skeletal Reflection Transparent Sorted Index Buffer"),
                size: byte_size,
                usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            (Some(primary_buf), Some(mirror_buf), Some(reflection_buf))
        } else {
            (None, None, None)
        };

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Skeletal Mesh Vertex Buffer"),
            contents: bytemuck::cast_slice(&skeletal_vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });

        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Skeletal Mesh Index Buffer"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });

        let bone_uniforms = SkeletonBoneUniforms::default();
        let bone_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Skeletal Mesh Bone Uniform Buffer"),
            contents: bytemuck::bytes_of(&bone_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let bone_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Skeletal Mesh Bone Bind Group"),
            layout: bone_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: bone_buffer.as_entire_binding(),
            }],
        });

        let mirror_bone_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Skeletal Mesh Mirror Bone Uniform Buffer"),
            contents: bytemuck::bytes_of(&bone_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });

        let mirror_bone_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Skeletal Mesh Mirror Bone Bind Group"),
            layout: bone_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: mirror_bone_buffer.as_entire_binding(),
            }],
        });

        let material_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Skeletal Mesh Material Dynamic Uniform Buffer"),
            contents: &material_bytes,
            usage: wgpu::BufferUsages::UNIFORM,
        });

        let mat_binding_size =
            NonZeroU64::new(std::mem::size_of::<SkeletalMaterialUniforms>() as u64);
        let material_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Skeletal Mesh Material Dynamic Bind Group"),
            layout: material_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &material_buffer,
                    offset: 0,
                    size: mat_binding_size,
                }),
            }],
        });

        let total_indices = indices.len() as u32;

        Self {
            vertex_buffer: std::sync::Arc::new(vertex_buffer),
            index_buffer: std::sync::Arc::new(index_buffer),
            transparent_index_buffer,
            mirror_transparent_index_buffer,
            reflection_transparent_index_buffer,
            transparent_sort: Mutex::new(MeshTransparentSortState {
                data: transparent_sort_data,
                primary_scratch: TransparentSortScratch::default(),
                mirror_scratch: TransparentSortScratch::default(),
                reflection_scratch: TransparentSortScratch::default(),
                active_prims_scratch: Vec::new(),
            }),
            bone_buffer,
            bone_bind_group,
            mirror_bone_buffer,
            mirror_bone_bind_group,
            material_buffer: std::sync::Arc::new(material_buffer),
            material_bind_group: std::sync::Arc::new(material_bind_group),
            primitives: prim_batches,
            total_indices,
            player_visibility: PlayerMeshVisibility::FullBody,
            model_name: model_name.to_string(),
            is_james: is_james_model_name(model_name),
        }
    }

    /// Creates a lightweight per-instance [`GpuSkeletalMesh`] handle sharing this mesh's static
    /// vertex, index, and material GPU buffers (`wgpu` `Arc`-backed handles) while allocating
    /// independent per-instance bone-matrix uniform buffers (`SH2-225`).
    ///
    /// Because each returned instance has a distinct memory address and its own `bone_buffer`,
    /// multiple instances of the same `.mdl` (e.g., parked cars in Town East) render at
    /// independent transforms without duplicating mesh/texture VRAM or triggering `skeletal_pass`'s
    /// `std::ptr::eq` planar-mirror duplicate detection.
    #[must_use]
    pub fn clone_instance(
        &self,
        device: &wgpu::Device,
        bone_layout: &wgpu::BindGroupLayout,
    ) -> Self {
        let bone_uniforms = SkeletonBoneUniforms::default();
        let bone_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Skeletal Mesh Instance Bone Uniform Buffer"),
            contents: bytemuck::bytes_of(&bone_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let bone_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Skeletal Mesh Instance Bone Bind Group"),
            layout: bone_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: bone_buffer.as_entire_binding(),
            }],
        });

        let mirror_bone_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Skeletal Mesh Instance Mirror Bone Uniform Buffer"),
            contents: bytemuck::bytes_of(&bone_uniforms),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let mirror_bone_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Skeletal Mesh Instance Mirror Bone Bind Group"),
            layout: bone_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: mirror_bone_buffer.as_entire_binding(),
            }],
        });

        let (
            transparent_index_buffer,
            mirror_transparent_index_buffer,
            reflection_transparent_index_buffer,
            transparent_sort_data,
        ) = {
            let sort_data = self
                .transparent_sort
                .lock()
                .map(|g| g.data.clone())
                .unwrap_or_default();
            let (t_buf, m_buf, r_buf) = if let Some(ref existing) = self.transparent_index_buffer {
                let byte_size = existing.size();
                let primary_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Skeletal Instance Transparent Sorted Index Buffer"),
                    size: byte_size,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let mirror_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Skeletal Instance Mirror Transparent Sorted Index Buffer"),
                    size: byte_size,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let reflection_buf = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Skeletal Instance Reflection Transparent Sorted Index Buffer"),
                    size: byte_size,
                    usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                (Some(primary_buf), Some(mirror_buf), Some(reflection_buf))
            } else {
                (None, None, None)
            };
            (t_buf, m_buf, r_buf, sort_data)
        };

        Self {
            vertex_buffer: std::sync::Arc::clone(&self.vertex_buffer),
            index_buffer: std::sync::Arc::clone(&self.index_buffer),
            transparent_index_buffer,
            mirror_transparent_index_buffer,
            reflection_transparent_index_buffer,
            transparent_sort: Mutex::new(MeshTransparentSortState {
                data: transparent_sort_data,
                primary_scratch: TransparentSortScratch::default(),
                mirror_scratch: TransparentSortScratch::default(),
                reflection_scratch: TransparentSortScratch::default(),
                active_prims_scratch: Vec::new(),
            }),
            bone_buffer,
            bone_bind_group,
            mirror_bone_buffer,
            mirror_bone_bind_group,
            material_buffer: std::sync::Arc::clone(&self.material_buffer),
            material_bind_group: std::sync::Arc::clone(&self.material_bind_group),
            primitives: self.primitives.clone(),
            total_indices: self.total_indices,
            player_visibility: self.player_visibility,
            model_name: self.model_name.clone(),
            is_james: self.is_james,
        }
    }
}
