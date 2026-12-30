// Opt-in 2-Pass Separable (H+V) Depth-Aware Bilateral Gaussian Soft Shadow Blur
// (`EnhancedEditionSoft`, `SH2-442`, `SH2-445`).
//
// Strictly inactive in `ClassicPs2Stencil` (`Ps2Authentic`), which executes the exact 1:1 PS2
// 4-pass 256x256 GS ping-pong filter (`SLUS_202.28` `shdw_shadow_filter_main` `0x001767e0`).
//
// Radius is scaled proportionally to viewport height with NO 12 px cap:
//   radius_px = max(2.0, dims.y * 4.0 / 256.0)
// matching the 4-pass 256x256 half-texel bilinear support half-width of `0x001767e0`
// (`1.5625%` of viewport height: `33.75 px` at 4K `2160p`, `16.875 px` at `1080p`).
// Each pass evaluates 33 symmetric depth-aware Gaussian taps (`k = -16..=16`,
// `sigma = 0.4 * radius_px`) so soft shadow penumbras remain smooth at 1440p/4K without
// bleeding across foreground character silhouettes or sky pixels.

// Separable bilateral Gaussian blur parameters (mirror `shadow/blur/gs_math.rs`
// `ENHANCED_BILATERAL_*`): `4.0 / 256.0` is derived from the 4-pass `256x256` half-texel
// support of `SLUS_202.28` `shdw_shadow_filter_main` (`0x001767e0`); minimum radius, sigma
// ratio, and half-tap budget are `native-upgrade` / `math-derived` (`SH2-445`).
const BILATERAL_RADIUS_HEIGHT_RATIO: f32 = 4.0 / 256.0;
const BILATERAL_MIN_RADIUS_PX: f32 = 2.0;
const BILATERAL_SIGMA_RATIO: f32 = 0.4;
const BILATERAL_HALF_TAPS: i32 = 16;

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

struct ShadowDarkenUniforms {
    color_opacity: vec4<f32>,
    flags: vec4<f32>,
};

@group(0) @binding(0) var mask_tex: texture_2d<f32>;
@group(0) @binding(1) var depth_tex: texture_2d<f32>;
@group(0) @binding(2) var<uniform> camera: CameraUniforms;
@group(0) @binding(3) var<uniform> u_blur: BlurUniforms;
@group(1) @binding(0) var<uniform> darken: ShadowDarkenUniforms;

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

fn bilateral_blur_1d(center_px: vec2<i32>, axis: vec2<i32>, dims: vec2<u32>) -> f32 {
    let max_coord = vec2<i32>(dims) - vec2<i32>(1);
    let center_depth = textureLoad(depth_tex, center_px, 0).r;
    if (center_depth <= 1e-6) {
        return 0.0;
    }

    let z_center = linear_view_z_mm(center_depth);
    let rel_sigma = max(u_blur.composite_flags.z, 0.005);
    let min_sigma = max(u_blur.composite_flags.w, 10.0);
    let inv_sigma_z = 1.0 / max(min_sigma, z_center * rel_sigma);

    let radius_px = max(f32(dims.y) * BILATERAL_RADIUS_HEIGHT_RATIO, BILATERAL_MIN_RADIUS_PX);
    let sigma_px = max(radius_px * BILATERAL_SIGMA_RATIO, 1.0);
    let inv_two_sigma_sq = 0.5 / (sigma_px * sigma_px);
    let step_px = radius_px / f32(BILATERAL_HALF_TAPS);

    var sum_m = textureLoad(mask_tex, center_px, 0).r;
    var sum_w = 1.0;

    // `textureLoad` avoids linear filtering on `Depth32Float` (not guaranteed without optional
    // `float32-filterable`), keeping strict per-texel Reverse-Z edge-stopping at ~2.1 px 4K stride.
    for (var k: i32 = 1; k <= BILATERAL_HALF_TAPS; k = k + 1) {
        let offset_f = f32(k) * step_px;
        let offset_i = max(1, i32(round(offset_f)));
        let spatial_w = exp(-offset_f * offset_f * inv_two_sigma_sq);

        let coord_p = clamp(center_px + axis * offset_i, vec2<i32>(0), max_coord);
        let depth_p = textureLoad(depth_tex, coord_p, 0).r;
        if (depth_p > 1e-6) {
            let dz_p = (linear_view_z_mm(depth_p) - z_center) * inv_sigma_z;
            let w_p = spatial_w * exp(-dz_p * dz_p);
            sum_m = sum_m + textureLoad(mask_tex, coord_p, 0).r * w_p;
            sum_w = sum_w + w_p;
        }

        let coord_n = clamp(center_px - axis * offset_i, vec2<i32>(0), max_coord);
        let depth_n = textureLoad(depth_tex, coord_n, 0).r;
        if (depth_n > 1e-6) {
            let dz_n = (linear_view_z_mm(depth_n) - z_center) * inv_sigma_z;
            let w_n = spatial_w * exp(-dz_n * dz_n);
            sum_m = sum_m + textureLoad(mask_tex, coord_n, 0).r * w_n;
            sum_w = sum_w + w_n;
        }
    }

    return sum_m / max(sum_w, 1e-4);
}

// Pass 1: Horizontal depth-aware bilateral Gaussian blur -> intermediate full-res texture.
@fragment
fn fs_bilateral_horiz(in: VsOut) -> @location(0) vec4<f32> {
    let dims = textureDimensions(mask_tex);
    let max_coord = vec2<i32>(dims) - vec2<i32>(1);
    let center_px = clamp(vec2<i32>(in.pos.xy), vec2<i32>(0), max_coord);
    let m = bilateral_blur_1d(center_px, vec2<i32>(1, 0), dims);
    return vec4<f32>(m, m, m, 1.0);
}

// Pass 2 (Stencil): Vertical depth-aware bilateral Gaussian blur + MRT composite.
@fragment
fn fs_composite_bilateral(in: VsOut) -> CompositeOut {
    let dims = textureDimensions(mask_tex);
    let max_coord = vec2<i32>(dims) - vec2<i32>(1);
    let center_px = clamp(vec2<i32>(in.pos.xy), vec2<i32>(0), max_coord);
    let mask = bilateral_blur_1d(center_px, vec2<i32>(0, 1), dims);

    let a = clamp(mask * u_blur.params.z, 0.0, 1.0);
    let is_sub = select(0.0, u_blur.composite_flags.x, a > 0.001);
    var out: CompositeOut;
    out.hdr = vec4<f32>(a, a, a, a);
    out.screen_shadow = vec4<f32>(a, is_sub, u_blur.composite_flags.y, 1.0);
    return out;
}

// Pass 2 (Drop Shadow when `blur_or_mode != 0` under `EnhancedEditionSoft`, `SH2-445`):
// Applies `darken.color_opacity` identically to `drop_composite.wgsl` (`ClassicPs2Stencil` /
// `blur_or_mode == 0`) rather than `u_blur.params.z` stencil opacity, so both modes stay aligned
// for any `darken.color_opacity.a` while `DropShadowEnv` per-vertex alpha stays baked in `mask`.
@fragment
fn fs_composite_bilateral_drop(in: VsOut) -> CompositeOut {
    let dims = textureDimensions(mask_tex);
    let max_coord = vec2<i32>(dims) - vec2<i32>(1);
    let center_px = clamp(vec2<i32>(in.pos.xy), vec2<i32>(0), max_coord);
    let mask = bilateral_blur_1d(center_px, vec2<i32>(0, 1), dims);

    let a = clamp(darken.color_opacity.a * mask, 0.0, 1.0);
    var out: CompositeOut;
    out.hdr = vec4<f32>(darken.color_opacity.rgb, a);
    out.screen_shadow = vec4<f32>(a, 0.0, darken.flags.x, 1.0);
    return out;
}
