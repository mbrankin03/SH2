//! Skeletal mesh representation, PS2/PC per-primitive material shading, two-pass hair transparency,
//! and GPU Linear Blend Skinning (LBS) pipeline (`SH2-37` / `SH2-93`).

mod body_region;
pub mod cutout;
pub mod material;
mod mesh;
mod pipeline;
mod shader;
pub mod socket;
pub mod specular;
pub mod transparent_sort;

pub use body_region::{
    classify_primitive_body_region, cranial_bone_mask, dominant_vertex_bone,
    find_cranial_root_bone, partition_first_person_triangles, SkeletalBodyRegion,
};
pub use cutout::{
    decode_model_textures_for_inspection, dilate_transparent_border_rgb,
    is_alpha_test_disabled_chara, is_opaque_cutout_primitive, refine_4k_chr_texture_from_sources,
    scaled_border_dilation_passes, DecodedModelTextureMap,
};
pub use material::{
    discover_pose_presets, is_default_active_pose, is_james_model_name,
    pack_aligned_material_buffer, pack_aligned_material_buffer_for_model,
    pack_aligned_material_buffer_for_model_named, GsAlphaTest, PoseVariantPreset,
    SkeletalMaterialUniforms, DEFAULT_SPECULAR_UV_SCALE, MAX_NORMALIZED_SPECULAR_COMPONENT,
    PC_D3DRS_ALPHAFUNC_GREATER, PC_D3DRS_ALPHAREF_ZERO, PS2_ALPHA_OPAQUE_THRESHOLD,
    PS2_ALPHA_TEST_THRESHOLD, PS2_GS_TEST_ALPHA_GREATER_ZERO, PS2_GS_TEST_OPAQUE_NO_ATEST,
    PS2_SPECULAR_COLOR_SCALE,
};
pub use mesh::{
    GpuSkeletalMesh, GpuSkeletalPrimitive, SkeletalVertex, SkeletonBoneUniforms, MAX_SKELETON_BONES,
};
pub use pipeline::{SkeletalPassStage, SkeletalPipeline};
pub use socket::{
    compute_attachment_skin_matrix, compute_weapon_skin_matrices_from_hand_pose_into,
    compute_weapon_skin_matrices_into, enemy_sockets_for, evaluate_socket_world,
    set_enemy_weapon_visible, EnemyModelKey, EnemyModelSpec, EvaluatedSocket, SkeletalSocketKind,
    WeaponSocketSpec, ENEMY_MODEL_SPECS,
};
pub use specular::{
    composite_gs_specular, compute_sphere_map_uv, environ_packet_alpha,
    generate_specular_sphere_map_rgba, ENVIRON_PACKET_RGB_U8, GS_ALPHA_1_SPECULAR_DAY,
    GS_ALPHA_1_SPECULAR_NIGHT, SPECULAR_SPHERE_MAP_ALPHA_U8, SPECULAR_SPHERE_MAP_DIM,
    SPECULAR_SPHERE_MAP_EXPONENT,
};
pub use transparent_sort::{
    quantize_ndc_z_to_ot_bucket, sort_transparent_triangles, SortedTransparentRun,
    TransparentSortData, TransparentSortScratch, TransparentSortTriangle, TransparentSortVertex,
    TRANSPARENT_OT_BUCKETS, TRANSPARENT_OT_MAX_BUCKET,
};
