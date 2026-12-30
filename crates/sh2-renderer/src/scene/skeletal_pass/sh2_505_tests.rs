//! Unit tests for `SH2-505`: partial bone-matrix uploads, bit-exact dirty skipping,
//! bind-group 3 dynamic-offset deduplication, and pre-Pass-0 reflection index hoisting.

use super::bone_upload::SkeletalBoneUploadCache;
use super::should_rebind_material_offset;
use super::transparent_pool::{mat4_to_bits, SkeletalTransparentSortPool};
use crate::skeletal::{SkeletonBoneUniforms, MAX_SKELETON_BONES};

/// Builds a deterministic non-symmetric row-major 4x4 test matrix for bone index `i` and `seed`.
fn make_row_major_bone(i: usize, seed: f32) -> [[f32; 4]; 4] {
    let base = i as f32 + seed;
    [
        [1.0, 0.01 * base, -0.02 * base, 100.0 + base],
        [-0.03 * base, 1.0, 0.04 * base, -200.0 - base],
        [0.05 * base, -0.06 * base, 1.0, 300.0 + 2.0 * base],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Applies a partial upload byte slice at offset 0 into a simulated 128-bone GPU buffer.
fn apply_gpu_write(gpu_buf: &mut [[[f32; 4]; 4]; MAX_SKELETON_BONES], bytes: &[u8]) {
    let dst_bytes: &mut [u8] = bytemuck::cast_slice_mut(gpu_buf);
    assert!(bytes.len() <= dst_bytes.len());
    dst_bytes[..bytes.len()].copy_from_slice(bytes);
}

#[test]
fn sh2_505_partial_upload_byte_slice_sizing() {
    assert_eq!(SkeletonBoneUniforms::BONE_MATRIX_BYTES, 64);

    // 0 bones -> 1 identity matrix (64 B)
    assert_eq!(SkeletonBoneUniforms::partial_upload_bone_count(0), 1);
    assert_eq!(SkeletonBoneUniforms::partial_upload_byte_len(0), 64);

    // 1 bone -> 1 matrix (64 B)
    assert_eq!(SkeletonBoneUniforms::partial_upload_bone_count(1), 1);
    assert_eq!(SkeletonBoneUniforms::partial_upload_byte_len(1), 64);

    // 28 bones (typical enemy) -> 28 * 64 = 1,792 B
    assert_eq!(SkeletonBoneUniforms::partial_upload_bone_count(28), 28);
    assert_eq!(SkeletonBoneUniforms::partial_upload_byte_len(28), 28 * 64);

    // 128 bones (max capacity) -> 128 * 64 = 8,192 B
    assert_eq!(
        SkeletonBoneUniforms::partial_upload_bone_count(MAX_SKELETON_BONES),
        MAX_SKELETON_BONES
    );
    assert_eq!(
        SkeletonBoneUniforms::partial_upload_byte_len(MAX_SKELETON_BONES),
        MAX_SKELETON_BONES * 64
    );

    // > 128 bones -> clamped to 128 * 64 = 8,192 B
    assert_eq!(
        SkeletonBoneUniforms::partial_upload_bone_count(MAX_SKELETON_BONES + 37),
        MAX_SKELETON_BONES
    );
    assert_eq!(
        SkeletonBoneUniforms::partial_upload_byte_len(MAX_SKELETON_BONES + 37),
        MAX_SKELETON_BONES * 64
    );
}

#[test]
fn sh2_505_transpose_partial_into_matches_from_matrices() {
    let mut out = [[[0.0f32; 4]; 4]; MAX_SKELETON_BONES];

    // Empty slice writes 1 identity matrix.
    assert_eq!(
        SkeletonBoneUniforms::transpose_partial_into(&[], &mut out),
        1
    );
    assert_eq!(out[0], SkeletonBoneUniforms::IDENTITY_MATRIX);

    // 28 bones match full `from_matrices` column-major layout identically.
    let bones_28: Vec<[[f32; 4]; 4]> = (0..28).map(|i| make_row_major_bone(i, 1.5)).collect();
    let expected = SkeletonBoneUniforms::from_matrices(&bones_28);
    let count = SkeletonBoneUniforms::transpose_partial_into(&bones_28, &mut out);
    assert_eq!(count, 28);
    assert_eq!(&out[..28], &expected.bone_matrices[..28]);

    // > 128 bones clamp cleanly to MAX_SKELETON_BONES.
    let bones_150: Vec<[[f32; 4]; 4]> = (0..150).map(|i| make_row_major_bone(i, 3.0)).collect();
    let expected_150 = SkeletonBoneUniforms::from_matrices(&bones_150);
    let count_150 = SkeletonBoneUniforms::transpose_partial_into(&bones_150, &mut out);
    assert_eq!(count_150, MAX_SKELETON_BONES);
    assert_eq!(out, expected_150.bone_matrices);
}

#[test]
fn sh2_505_bone_upload_cache_dirty_skip_and_identity_tail_invariant() {
    let mut cache = SkeletalBoneUploadCache::default();
    // Simulate a zero-initialized GPU buffer (matches `device.create_buffer` in `bind_groups.rs`).
    let mut gpu_buf = [[[0.0f32; 4]; 4]; MAX_SKELETON_BONES];

    // Frame 1: First upload to slot 0 (28 bones) initializes the full 128-bone buffer so tail
    // `[28..128]` is identity rather than zeros.
    let pose_a: Vec<_> = (0..28).map(|i| make_row_major_bone(i, 1.0)).collect();
    let bytes = cache
        .prepare_slot_upload(0, &pose_a)
        .expect("first upload must write");
    assert_eq!(bytes.len(), MAX_SKELETON_BONES * 64);
    apply_gpu_write(&mut gpu_buf, bytes);
    assert_eq!(
        gpu_buf,
        SkeletonBoneUniforms::from_matrices(&pose_a).bone_matrices
    );

    // Frame 2: Bit-identical upload skips completely (0 bytes).
    assert!(
        cache.prepare_slot_upload(0, &pose_a).is_none(),
        "identical pose must be skipped"
    );

    // Frame 3: Animated 28-bone update uploads ONLY 28 * 64 = 1,792 bytes, and tail stays identity.
    let mut pose_b = pose_a.clone();
    pose_b[5][0][3] += 12.5;
    let bytes = cache
        .prepare_slot_upload(0, &pose_b)
        .expect("mutated bone must upload");
    assert_eq!(bytes.len(), 28 * 64);
    apply_gpu_write(&mut gpu_buf, bytes);
    assert_eq!(
        gpu_buf,
        SkeletonBoneUniforms::from_matrices(&pose_b).bone_matrices
    );

    // Frame 4: Slot grows to 65 bones -> uploads 65 * 64 = 4,160 bytes; tail `[65..128]` stays identity.
    let pose_65: Vec<_> = (0..65).map(|i| make_row_major_bone(i, 2.0)).collect();
    let bytes = cache
        .prepare_slot_upload(0, &pose_65)
        .expect("grown bone count must upload");
    assert_eq!(bytes.len(), 65 * 64);
    apply_gpu_write(&mut gpu_buf, bytes);
    assert_eq!(
        gpu_buf,
        SkeletonBoneUniforms::from_matrices(&pose_65).bone_matrices
    );

    // Frame 5: Slot shrinks/reassigned from 65 bones to a 1-bone pickup -> resets `[1..65]` to
    // identity in one contiguous 65 * 64 upload so out-of-range bone indices still read identity.
    let pickup_a = [make_row_major_bone(0, 7.0)];
    let bytes = cache
        .prepare_slot_upload(0, &pickup_a)
        .expect("shrunk slot must clear stale tail");
    assert_eq!(bytes.len(), 65 * 64);
    apply_gpu_write(&mut gpu_buf, bytes);
    assert_eq!(
        gpu_buf,
        SkeletonBoneUniforms::from_matrices(&pickup_a).bone_matrices
    );

    // Frame 6: Static 1-bone pickup on next frame skips completely (0 bytes).
    assert!(cache.prepare_slot_upload(0, &pickup_a).is_none());

    // Frame 7: Moving 1-bone pickup uploads ONLY 64 bytes!
    let pickup_b = [make_row_major_bone(0, 8.0)];
    let bytes = cache
        .prepare_slot_upload(0, &pickup_b)
        .expect("moved pickup must upload");
    assert_eq!(bytes.len(), 64);
    apply_gpu_write(&mut gpu_buf, bytes);
    assert_eq!(
        gpu_buf,
        SkeletonBoneUniforms::from_matrices(&pickup_b).bone_matrices
    );

    // Frame 8: Empty slice `&[]` uploads 1 identity matrix (64 bytes), and repeats skip.
    let bytes = cache
        .prepare_slot_upload(0, &[])
        .expect("empty slice differs from pickup_b");
    assert_eq!(bytes.len(), 64);
    apply_gpu_write(&mut gpu_buf, bytes);
    assert_eq!(gpu_buf, SkeletonBoneUniforms::default().bone_matrices);
    assert!(cache.prepare_slot_upload(0, &[]).is_none());

    // Frame 9: > 128 bones clamps to 128 * 64 = 8,192 bytes, and repeats skip.
    let pose_140: Vec<_> = (0..140).map(|i| make_row_major_bone(i, 9.0)).collect();
    let bytes = cache
        .prepare_slot_upload(0, &pose_140)
        .expect("over-128 pose must upload");
    assert_eq!(bytes.len(), MAX_SKELETON_BONES * 64);
    apply_gpu_write(&mut gpu_buf, bytes);
    assert_eq!(
        gpu_buf,
        SkeletonBoneUniforms::from_matrices(&pose_140).bone_matrices
    );
    assert!(cache.prepare_slot_upload(0, &pose_140).is_none());
}

#[test]
fn sh2_505_bind_group_3_deduplication() {
    let mut last_offset: Option<u32> = None;

    // First primitive always binds.
    assert!(should_rebind_material_offset(&mut last_offset, 0));
    assert_eq!(last_offset, Some(0));

    // Consecutive primitives sharing the same dynamic offset skip rebinding.
    assert!(!should_rebind_material_offset(&mut last_offset, 0));
    assert!(!should_rebind_material_offset(&mut last_offset, 0));

    // Changing dynamic offset rebinds once, then skips repeats.
    assert!(should_rebind_material_offset(&mut last_offset, 256));
    assert_eq!(last_offset, Some(256));
    assert!(!should_rebind_material_offset(&mut last_offset, 256));

    // Switching back to 0 rebinds.
    assert!(should_rebind_material_offset(&mut last_offset, 0));
    assert_eq!(last_offset, Some(0));

    // New mesh resets tracker to `None`, forcing bind of the new mesh's `material_bind_group`.
    let mut next_mesh_offset: Option<u32> = None;
    assert!(should_rebind_material_offset(&mut next_mesh_offset, 0));
}

#[test]
fn sh2_505_reflection_hoist_token_consume_and_mismatch() {
    let mut pool = SkeletalTransparentSortPool::default();
    let vp_a = glam::Mat4::from_translation(glam::Vec3::new(10.0, -20.0, 30.0));
    let vp_b = glam::Mat4::from_translation(glam::Vec3::new(10.0, -20.0, 31.0));

    // Unprimed pool returns false.
    assert!(!pool.consume_hoisted_reflection_vp(&vp_a));

    // Primed with `vp_a`: mismatched `vp_b` does not consume, matching `vp_a` consumes once.
    pool.hoisted_reflection_vp = Some(mat4_to_bits(&vp_a));
    assert!(!pool.consume_hoisted_reflection_vp(&vp_b));
    assert!(pool.consume_hoisted_reflection_vp(&vp_a));
    assert!(
        !pool.consume_hoisted_reflection_vp(&vp_a),
        "consumed hoisted token must not match a second call without a new pre-Pass-0 hoist"
    );
}
