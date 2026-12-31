// Minimal doorway portal opening mask & depth-prime shader (`SH2-515`).

struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    clip_plane: vec4<f32>,
};

@group(0) @binding(0)
var<uniform> camera: CameraUniforms;

struct QuadVertexIn {
    @location(0) position: vec3<f32>,
};

@vertex
fn vs_quad(in: QuadVertexIn) -> @builtin(position) vec4<f32> {
    return camera.view_proj * vec4<f32>(in.position, 1.0);
}

@fragment
fn fs_mask() -> @location(0) vec4<f32> {
    return vec4<f32>(0.0, 0.0, 0.0, 0.0);
}
