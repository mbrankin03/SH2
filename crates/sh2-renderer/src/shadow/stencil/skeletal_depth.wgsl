struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
};

struct SkeletonBones {
    matrices: array<mat4x4<f32>, 128>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;
@group(1) @binding(0) var<uniform> skeleton: SkeletonBones;

struct SkeletalDepthInput {
    @location(0) position: vec3<f32>,
    @location(3) bone_indices: vec4<u32>,
    @location(4) weights: vec4<f32>,
};

@vertex
fn vs_skeletal_depth(in: SkeletalDepthInput) -> @builtin(position) vec4<f32> {
    let w = in.weights;
    let b = in.bone_indices;
    let skin = skeleton.matrices[b.x] * w.x
             + skeleton.matrices[b.y] * w.y
             + skeleton.matrices[b.z] * w.z
             + skeleton.matrices[b.w] * w.w;
    let skinned_pos = skin * vec4<f32>(in.position, 1.0);
    return camera.view_proj * vec4<f32>(skinned_pos.xyz, 1.0);
}
