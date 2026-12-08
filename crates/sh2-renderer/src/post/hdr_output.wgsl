// True 16-bit Linear scRGB HDR Output Compute Pass (`native-upgrade`, `SH2-97`).
//
// Maps HDR scene radiance into `Rgba16Float` scRGB linear (`1.0 = 80 nits`, `peak_nits / 80.0 = peak`),
// preserving true `0.000 nit` QD-OLED black levels and near-black shadow gradation while letting
// flashlight hotspots, muzzle flashes, save squares, and sparks reach calibrated high-nit peaks.

struct PostUniforms {
    time: f32,
    grain_intensity: f32,
    exposure: f32,
    frame_count: u32,
    dof_tap_offset_px: vec2<f32>,
    dof_strength: f32,
    motion_blur_strength: f32,
    flags: u32,
    glow_threshold: f32,
    glow_strength: f32,
    glow_step_px: f32,
    fade_rgba: vec4<f32>,
    dof_focus_params: vec4<f32>,
    photo_params: vec4<f32>,
    dof_kernel_near: array<vec4<f32>, 13>,
    dof_kernel_far: array<vec4<f32>, 13>,
};

struct HdrOutputUniforms {
    // `[peak_nits, paper_white_nits, shoulder_knee_ratio, hdr_contrast]`
    params: vec4<f32>,
};

const SCRGB_REFERENCE_WHITE_NITS: f32 = 80.0;
const POST_FLAG_PS2_LCG_NOISE: u32 = 2u;
const POST_FLAG_SH2EE_NOISE: u32 = 8u;
const POST_FLAG_VIRTUAL_PS2_GRAIN: u32 = 32u;

const PS2_NOISE_CLUT_HIGH: f32 = 24.0 / 255.0;
const PS2_NOISE_TILES_Y: f32 = 448.0 / 128.0;
const SH2EE_NOISE_TILE_PX: f32 = 128.0;
const PS2_NOISE_BLEND_WEIGHT: f32 = (128.0 - 96.0) / 128.0;
const SH2EE_NOISE_BLEND_WEIGHT: f32 = 69.0 / 255.0;

@group(0) @binding(0) var<uniform> post: PostUniforms;
@group(0) @binding(1) var<uniform> hdr_cfg: HdrOutputUniforms;
@group(0) @binding(2) var hdr_in: texture_2d<f32>;
@group(0) @binding(3) var hdr_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(4) var ps2_noise_tex: texture_2d<f32>;
@group(0) @binding(5) var ps2_noise_sampler: sampler;

// Pure Gamma 2.2 CRT/OLED EOTF on `[0, 1]` (RenoDX / Lilium OLED black-floor fix: avoids the
// piecewise sRGB `c / 12.92` linear toe that lifts 0–5% near-black shadows on OLED panels),
// modulated by user `hdr_contrast` (`0.80..1.25`) with C1 continuation above `1.0` for HDR peaks.
fn scene_to_linear_hdr_channel(c: f32, gamma: f32) -> f32 {
    if (c <= 0.0) {
        return 0.0;
    }
    if (c <= 1.0) {
        return pow(c, gamma);
    }
    // C1-continuous linear continuation above diffuse white (`1.0`) for specular headroom.
    return 1.0 + (c - 1.0) * gamma;
}

fn scene_to_linear_hdr(rgb: vec3<f32>, gamma: f32) -> vec3<f32> {
    return vec3<f32>(
        scene_to_linear_hdr_channel(rgb.r, gamma),
        scene_to_linear_hdr_channel(rgb.g, gamma),
        scene_to_linear_hdr_channel(rgb.b, gamma),
    );
}

// RenoDX / AgX-inspired C1-continuous hue-preserving highlight roll-off in scRGB linear space:
// - Below `knee`: exact 1:1 linear pass-through (`0.0 -> 0.000 nit` true OLED black).
// - Above `knee`: compresses BT.709 luminance via smooth shoulder, applies a secondary RenoDX
//   `ExponentialRollOff` per-channel peak guard, and adds subtle incandescent desaturation
//   ("blowout", up to 18%) in the top 15% of peak headroom so bright bulbs/flashes look natural.
fn compress_scrgb_highlights(scrgb: vec3<f32>, peak_scrgb: f32, knee_scrgb: f32) -> vec3<f32> {
    let clamped = max(scrgb, vec3<f32>(0.0));
    let luma = dot(clamped, vec3<f32>(0.2126, 0.7152, 0.0722));
    var mapped = clamped;
    if (luma > knee_scrgb && luma > 1e-6) {
        let headroom = max(peak_scrgb - knee_scrgb, 0.01);
        let excess = luma - knee_scrgb;
        let compressed_luma = knee_scrgb + headroom * (excess / (excess + headroom));
        mapped = clamped * (compressed_luma / luma);
    }
    // RenoDX ExponentialRollOff peak guard + incandescent highlight desaturation on top 15%.
    let max_ch = max(mapped.r, max(mapped.g, mapped.b));
    let guard_knee = peak_scrgb * 0.85;
    if (max_ch > guard_knee && max_ch > 1e-6) {
        let ch_headroom = max(peak_scrgb - guard_knee, 0.01);
        let compressed_max = peak_scrgb - ch_headroom * exp(-(max_ch - guard_knee) / ch_headroom);
        mapped = mapped * (compressed_max / max_ch);
        let mapped_luma = dot(mapped, vec3<f32>(0.2126, 0.7152, 0.0722));
        let blowout = clamp((compressed_max - guard_knee) / ch_headroom, 0.0, 1.0) * 0.18;
        mapped = mix(mapped, vec3<f32>(mapped_luma), blowout);
    }
    return max(mapped, vec3<f32>(0.0));
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(hdr_in);
    if (global_id.x >= dims.x || global_id.y >= dims.y) {
        return;
    }
    let pixel_coords = vec2<i32>(global_id.xy);
    let peak_scrgb = max(hdr_cfg.params.x, 80.0) / SCRGB_REFERENCE_WHITE_NITS;
    let paper_white_scrgb = max(hdr_cfg.params.y, 80.0) / SCRGB_REFERENCE_WHITE_NITS;
    let knee_scrgb = paper_white_scrgb * clamp(hdr_cfg.params.z, 0.5, 1.0);
    let hdr_contrast = select(clamp(hdr_cfg.params.w, 0.80, 1.25), 1.0, hdr_cfg.params.w <= 0.0);
    let gamma = 2.2 * hdr_contrast;

    let scene_rgb = max(textureLoad(hdr_in, pixel_coords, 0).rgb * post.exposure, vec3<f32>(0.0));
    let linear_hdr = scene_to_linear_hdr(scene_rgb, gamma);
    // RenoDX-style highlight headroom expansion above diffuse mid-tone (`0.50` linear) so
    // raising `hdr_peak_nits` (`400..1600`) visibly boosts flashlight hotspots, fluorescent lamps,
    // foggy sky, and muzzle flashes into real HDR headroom while keeping `0.000 nit` shadows untouched.
    let raw_luma = dot(linear_hdr, vec3<f32>(0.2126, 0.7152, 0.0722));
    var expanded_hdr = linear_hdr;
    if (raw_luma > 0.50) {
        let peak_ratio = max(peak_scrgb / max(paper_white_scrgb, 1.0), 1.0);
        let hi_gain = 1.0 + (peak_ratio - 1.0) * 0.35;
        let hi_excess = raw_luma - 0.50;
        let expanded_luma = 0.50 + hi_excess * hi_gain;
        expanded_hdr = linear_hdr * (expanded_luma / raw_luma);
    }
    var out_scrgb = compress_scrgb_highlights(expanded_hdr * paper_white_scrgb, peak_scrgb, knee_scrgb);

    // Subtle 30 Hz film grain in linear scRGB space, smoothly attenuated near `0.000 nit` black
    // so Toluca Prison / Night Town darkness retains true OLED black without black-floor glow.
    if (post.grain_intensity > 0.001 && (post.flags & POST_FLAG_PS2_LCG_NOISE) != 0u) {
        let fdims = max(vec2<f32>(dims), vec2<f32>(1.0, 1.0));
        let uv = (vec2<f32>(global_id.xy) + vec2<f32>(0.5, 0.5)) / fdims;
        let use_sh2ee = (post.flags & POST_FLAG_SH2EE_NOISE) != 0u;
        let use_virtual = (post.flags & POST_FLAG_VIRTUAL_PS2_GRAIN) != 0u;
        let ps2_virtual_tiles = vec2<f32>(PS2_NOISE_TILES_Y * (fdims.x / fdims.y), PS2_NOISE_TILES_Y);
        let native_128_tiles = max(fdims / SH2EE_NOISE_TILE_PX, ps2_virtual_tiles);
        let tiles = select(ps2_virtual_tiles, native_128_tiles, use_sh2ee && !use_virtual);
        let noise_texel = textureSampleLevel(ps2_noise_tex, ps2_noise_sampler, uv * tiles, 0.0).r;
        let signed_noise = (clamp(noise_texel / PS2_NOISE_CLUT_HIGH, 0.0, 1.0) - 0.5) * 2.0;
        let base_w = select(PS2_NOISE_BLEND_WEIGHT, SH2EE_NOISE_BLEND_WEIGHT, use_sh2ee);
        let luma = dot(out_scrgb, vec3<f32>(0.2126, 0.7152, 0.0722));
        // Zero grain lift at true black (`luma == 0`), full analog texture on lit surfaces.
        let black_guard = smoothstep(0.0, 0.04 * paper_white_scrgb, luma);
        let grain_delta = signed_noise * base_w * clamp(post.grain_intensity, 0.0, 1.0) * 0.08 * paper_white_scrgb * black_guard;
        out_scrgb = max(out_scrgb + vec3<f32>(grain_delta), vec3<f32>(0.0));
    }

    // Optional Photo Mode radial vignette (`SH2-89`, native-upgrade): strict no-op when `0.0`.
    if (post.photo_params.x > 0.001) {
        let v_strength = clamp(post.photo_params.x, 0.0, 1.0);
        let fdims = max(vec2<f32>(dims), vec2<f32>(1.0, 1.0));
        let ndc = ((vec2<f32>(global_id.xy) + vec2<f32>(0.5, 0.5)) / fdims) * 2.0 - vec2<f32>(1.0, 1.0);
        let r_sq = clamp(dot(ndc, ndc) * 0.5, 0.0, 1.0);
        out_scrgb = out_scrgb * (1.0 - v_strength * r_sq);
    }

    // PS2 Black/White/Red screen fade (`sh2gfw_Fade2` 0x00179d60, `sh2gfw_Fade3` 0x0017a2e0)
    if (post.fade_rgba.a > 0.001) {
        let fade_target_scrgb = scene_to_linear_hdr(post.fade_rgba.rgb, 2.2) * paper_white_scrgb;
        out_scrgb = mix(out_scrgb, fade_target_scrgb, clamp(post.fade_rgba.a, 0.0, 1.0));
    }

    textureStore(hdr_out, pixel_coords, vec4<f32>(out_scrgb, 1.0));
}
