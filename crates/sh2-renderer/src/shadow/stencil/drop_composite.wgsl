// Single-hit floor drop-shadow composite shader (`SH2-423`).
//
// Samples the max-blended full-resolution drop-shadow alpha mask written by `fs_drop_mask`
// and composites once onto the HDR scene target using `darken.color_opacity` (`ALPHA_BLENDING`),
// matching PS2 `sh2shd_exe_drop_shadow` (`0x001a4890`, GS `DATE=1, DATM=0`) and SH2:EE
// `IDirect3DDevice8.cpp:2031-2052` (no multi-layer `1 - (1 - a)^N` darkening to pitch black).

struct ShadowDarkenUniforms {
    color_opacity: vec4<f32>,
    flags: vec4<f32>,
};

@group(0) @binding(0) var drop_mask_tex: texture_2d<f32>;
@group(0) @binding(1) var drop_mask_sampler: sampler;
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

@fragment
fn fs_drop_composite(in: VsOut) -> CompositeOut {
    let mask = textureSample(drop_mask_tex, drop_mask_sampler, in.uv).r;
    let a = clamp(darken.color_opacity.a * mask, 0.0, 1.0);
    var out: CompositeOut;
    out.hdr = vec4<f32>(darken.color_opacity.rgb, a);
    out.screen_shadow = vec4<f32>(a, 0.0, darken.flags.x, 1.0);
    return out;
}
