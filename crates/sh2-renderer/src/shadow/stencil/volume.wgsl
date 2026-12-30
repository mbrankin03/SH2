struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    clip_plane: vec4<f32>,
};

@group(0) @binding(0) var<uniform> camera: CameraUniforms;

struct VertexInput {
    @location(0) position: vec3<f32>,
};

struct DropVertexInput {
    @location(0) position: vec3<f32>,
    @location(1) alpha: f32,
};

struct DropVertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) alpha: f32,
};

@vertex
fn vs_volume(in: VertexInput) -> @builtin(position) vec4<f32> {
    return camera.view_proj * vec4<f32>(in.position, 1.0);
}

// Far-plane Reverse-Z clamp fallback used when `wgpu::Features::DEPTH_CLIP_CONTROL` is
// unavailable: projects beyond-far shadow volume back caps (`clip.w > 0.0`) onto `z = 0.0` (the
// cleared far depth plane) so `CompareFunction::GreaterEqual` keeps sky pixels (`0.0 >= 0.0`) and
// Z-fails geometry pixels (`0.0 >= z_buf > 0.0` -> `IncrementWrap`). Vertices behind the eye
// (`clip.w < 0.0`) still rely on near-plane clipping.
@vertex
fn vs_volume_far_clamped(in: VertexInput) -> @builtin(position) vec4<f32> {
    var clip = camera.view_proj * vec4<f32>(in.position, 1.0);
    clip.z = max(clip.z, 0.0);
    return clip;
}

@vertex
fn vs_drop(in: DropVertexInput) -> DropVertexOutput {
    var out: DropVertexOutput;
    out.clip_position = camera.view_proj * vec4<f32>(in.position, 1.0);
    out.alpha = in.alpha;
    return out;
}

@fragment
fn fs_drop_mask(in: DropVertexOutput) -> @location(0) vec4<f32> {
    let a = clamp(in.alpha, 0.0, 1.0);
    return vec4<f32>(a, a, a, a);
}
