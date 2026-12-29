// Opt-in Depth-Aware Bilateral Soft Stencil Shadow Composite Shader (`EnhancedEditionSoft`, `SH2-442`).
//
// Strictly inactive in `ClassicPs2Stencil` (`Ps2Authentic`), which executes the exact 1:1 PS2
// 4-pass 256x256 GS ping-pong filter (`SLUS_202.28` `shdw_shadow_filter_main` `0x001767e0`).
//
// Samples the full-resolution extracted binary stencil mask (`mask_tex`) and Reverse-Z depth buffer
// (`depth_tex`) with a 13-tap resolution-scaled bilateral disk kernel so soft shadow penumbras
// smooth cleanly at 1440p/4K without bleeding dark halos across foreground character silhouettes
// or bright background wall edges.

struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
    clip_plane: vec4<f32>,
};

struct BlurUniforms {
    params: vec4<f32>,
    composite_flags: vec4<f32>,
};

@group(0) @binding(0) var mask_tex: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_2d<f32>;
@group(0) @binding(2) var<uniform> camera: CameraUniforms;
@group(0) @binding(3) var<uniform> u_blur: BlurUniforms;

struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct CompositeOut {
    @location(0) hdr: vec4<f32>,
    @location(1) screen_shadow: vec4<f32>,
};

@vertex
fn vs_fullscreen(@builtin(vertex_index) vid: u32) -> VsOut {
    let x = f32((vid << 1u) & 2u) * 2.0 - 1.0;
    let y = f32(vid & 2u) * 2.0 - 1.0;
    var out: VsOut;
    out.pos = vec4<f32>(x, y, 0.0, 1.0);
    out.uv = vec2<f32>(x * 0.5 + 0.5, 0.5 - y * 0.5);
    return out;
}

fn linear_view_z_mm(depth_ndc: f32) -> f32 {
    let p = camera.inv_proj * vec4<f32>(0.0, 0.0, depth_ndc, 1.0);
    let denom = select(1e-6, p.w, abs(p.w) > 1e-6);
    return abs(p.z / denom);
}

fn sample_bilateral_tap(
    center_px: vec2<i32>,
    offset_px: vec2<i32>,
    max_coord: vec2<i32>,
    z_center: f32,
    inv_sigma_z: f32,
    spatial_w: f32,
) -> vec2<f32> {
    let coord = clamp(center_px + offset_px, vec2<i32>(0), max_coord);
    let tap_depth = textureLoad(depth_tex, coord, 0).r;
    if (tap_depth <= 1e-6) {
        return vec2<f32>(0.0, 0.0);
    }
    let z_tap = linear_view_z_mm(tap_depth);
    let dz = (z_tap - z_center) * inv_sigma_z;
    let w = spatial_w * exp(-dz * dz);
    let m = textureLoad(mask_tex, coord, 0).r;
    return vec2<f32>(m * w, w);
}

@fragment
fn fs_composite_bilateral(in: VsOut) -> CompositeOut {
    let dims = textureDimensions(mask_tex);
    let max_coord = vec2<i32>(dims) - vec2<i32>(1);
    let center_px = clamp(vec2<i32>(in.pos.xy), vec2<i32>(0), max_coord);
    let center_depth = textureLoad(depth_tex, center_px, 0).r;

    var mask = 0.0;
    if (center_depth > 1e-6) {
        let z_center = linear_view_z_mm(center_depth);
        let rel_sigma = max(u_blur.composite_flags.z, 0.005);
        let min_sigma = max(u_blur.composite_flags.w, 10.0);
        let sigma_z = max(min_sigma, z_center * rel_sigma);
        let inv_sigma_z = 1.0 / sigma_z;

        // Resolution-scaled blur radius (~0.55% of viewport height, clamped to [2, 12] px)
        // keeps soft penumbra angular width consistent from 720p to 4K (`native-upgrade`).
        let radius = clamp(f32(dims.y) * 0.0055, 2.0, 12.0);
        let r_inner = max(1.0, radius * 0.5);
        let r_diag_in = i32(round(r_inner * 0.70710678));
        let r_axis = i32(round(radius));
        let r_diag = i32(round(radius * 0.70710678));

        var sum_m = textureLoad(mask_tex, center_px, 0).r;
        var sum_w = 1.0;

        // Inner ring (4 diagonal taps, spatial weight ~0.66)
        let w_in = 0.66;
        let t0 = sample_bilateral_tap(center_px, vec2<i32>( r_diag_in,  r_diag_in), max_coord, z_center, inv_sigma_z, w_in);
        let t1 = sample_bilateral_tap(center_px, vec2<i32>(-r_diag_in,  r_diag_in), max_coord, z_center, inv_sigma_z, w_in);
        let t2 = sample_bilateral_tap(center_px, vec2<i32>( r_diag_in, -r_diag_in), max_coord, z_center, inv_sigma_z, w_in);
        let t3 = sample_bilateral_tap(center_px, vec2<i32>(-r_diag_in, -r_diag_in), max_coord, z_center, inv_sigma_z, w_in);
        sum_m = sum_m + t0.x + t1.x + t2.x + t3.x;
        sum_w = sum_w + t0.y + t1.y + t2.y + t3.y;

        // Outer ring (8 cardinal + diagonal taps, spatial weight ~0.28)
        let w_out = 0.28;
        let o0 = sample_bilateral_tap(center_px, vec2<i32>( r_axis,       0), max_coord, z_center, inv_sigma_z, w_out);
        let o1 = sample_bilateral_tap(center_px, vec2<i32>(-r_axis,       0), max_coord, z_center, inv_sigma_z, w_out);
        let o2 = sample_bilateral_tap(center_px, vec2<i32>(      0,  r_axis), max_coord, z_center, inv_sigma_z, w_out);
        let o3 = sample_bilateral_tap(center_px, vec2<i32>(      0, -r_axis), max_coord, z_center, inv_sigma_z, w_out);
        let o4 = sample_bilateral_tap(center_px, vec2<i32>( r_diag,  r_diag), max_coord, z_center, inv_sigma_z, w_out);
        let o5 = sample_bilateral_tap(center_px, vec2<i32>(-r_diag,  r_diag), max_coord, z_center, inv_sigma_z, w_out);
        let o6 = sample_bilateral_tap(center_px, vec2<i32>( r_diag, -r_diag), max_coord, z_center, inv_sigma_z, w_out);
        let o7 = sample_bilateral_tap(center_px, vec2<i32>(-r_diag, -r_diag), max_coord, z_center, inv_sigma_z, w_out);
        sum_m = sum_m + o0.x + o1.x + o2.x + o3.x + o4.x + o5.x + o6.x + o7.x;
        sum_w = sum_w + o0.y + o1.y + o2.y + o3.y + o4.y + o5.y + o6.y + o7.y;

        mask = sum_m / max(sum_w, 1e-4);
    }

    let a = clamp(mask * u_blur.params.z, 0.0, 1.0);
    let is_sub = select(0.0, u_blur.composite_flags.x, a > 0.001);
    var out: CompositeOut;
    out.hdr = vec4<f32>(a, a, a, a);
    out.screen_shadow = vec4<f32>(a, is_sub, u_blur.composite_flags.y, 1.0);
    return out;
}
