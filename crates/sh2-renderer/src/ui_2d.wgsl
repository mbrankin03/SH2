// 2D UI primitive shader matching `blit.wgsl` SDR sRGB->linear + HDR paper-white / OLED Care scaling.

struct Ui2dUniforms {
    // (ui_rgb_scale, ui_rgb_scale, ui_rgb_scale, ui_alpha)
    ui_tint: vec4<f32>,
};

@group(0) @binding(0) var src_texture: texture_2d<f32>;
@group(0) @binding(1) var src_sampler: sampler;
@group(0) @binding(2) var<uniform> uniforms: Ui2dUniforms;

struct VertexInput {
    @location(0) pos_ndc: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
};

// Exact IEC 61966-2-1 sRGB EOTF matching `blit.wgsl` (`srgb_to_linear_channel`).
fn srgb_to_linear_channel(c: f32) -> f32 {
    if c <= 0.04045 {
        return c / 12.92;
    }
    return pow((c + 0.055) / 1.055, 2.4);
}

@vertex
fn vs_main(in: VertexInput) -> VertexOutput {
    var out: VertexOutput;
    out.position = vec4<f32>(in.pos_ndc, 0.0, 1.0);
    out.uv = in.uv;
    out.color = in.color;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let tex_color = textureSample(src_texture, src_sampler, in.uv);
    let lin_rgb = vec3<f32>(
        srgb_to_linear_channel(in.color.r),
        srgb_to_linear_channel(in.color.g),
        srgb_to_linear_channel(in.color.b),
    );
    return vec4<f32>(
        tex_color.rgb * lin_rgb * uniforms.ui_tint.rgb,
        tex_color.a * in.color.a * uniforms.ui_tint.a,
    );
}
