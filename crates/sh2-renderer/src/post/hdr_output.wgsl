// True 16-bit Linear scRGB HDR Output Compute Pass (`native-upgrade`, `SH2-97`, `SH2-469`).
//
// Maps HDR scene radiance into `Rgba16Float` scRGB linear (`1.0 = 80 nits`, `peak_nits / 80.0 = peak`),
// preserving true `0.000 nit` QD-OLED black levels and near-black shadow gradation while letting
// flashlight hotspots, muzzle flashes, save squares, and sparks reach calibrated high-nit peaks.
//
// Ports all 4 PS2 2D screen filters (`SLUS_202.28` `GFW/sh2gfw_2d_filters.c`) in their exact
// color spaces so HDR matches SDR (`post/shader.wgsl`) 1:1:
// - Pre-EOTF (display space with HDR headroom): `Swap_Soft` (`0x001785e0`) / `Toilet_Dof_Filter`
//   (`sh2pc.exe` `0x005a1f30`) and `Swap_GlowSoft` (`0x00178d60`).
// - Post-compression (scRGB linear): `Filter_Retain` (`0x00179b10`) and `Filter_Blur`
//   (`0x00177440`) / `Filter_Dark_Blur` (`0x00177680`, gated on pre-EOTF PS2 display-space luma).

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
    // `flags.x`: bit 0 = `HDR_FLAG_PREV_FRAME_VALID` (dispatch-time guard so HDR never reads
    // uninitialized `prev_frame_hdr_in` even when allocated after `update_post`, `SH2-469`).
    flags: vec4<u32>,
};

struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
};

// scRGB linear reference white (`1.0 == 80.0 nits`, IEC 61966-2-2 / `native-upgrade`, `SH2-97`)
// and `HdrOutputUniforms::flags.x` bit 0 (`native-upgrade` dispatch-time guard, `SH2-469`).
const SCRGB_REFERENCE_WHITE_NITS: f32 = 80.0;
const HDR_FLAG_PREV_FRAME_VALID: u32 = 1u;
// `PostUniforms::flags` bitmasks (mirror `post/mod.rs`):
// - `2u`: PS2 128x128 LCG noise (`SLUS_202.28` `sh2gfw_test_MakeNoise` `0x00177c50`, `sh2gfw_SendDraw_Noise` `0x00177f30`).
// - `8u`: PC + SH2:EE 128px noise (`sh2pc.exe` `0x00477d30` / `0x0047c680` / `0x00478070`).
// - `16u`: PS2 pause-freeze retain (`SLUS_202.28` `sh2gfw_Filter_Retain` `0x00179b10`).
// - `32u`: virtual PS2 448p grain (`native-upgrade`, `SH2-86`).
// - `64u`: PS2 dark motion blur (`SLUS_202.28` `sh2gfw_Filter_Dark_Blur` `0x00177680`).
const POST_FLAG_PS2_LCG_NOISE: u32 = 2u;
const POST_FLAG_SH2EE_NOISE: u32 = 8u;
const POST_FLAG_FILTER_RETAIN: u32 = 16u;
const POST_FLAG_VIRTUAL_PS2_GRAIN: u32 = 32u;
const POST_FLAG_DARK_BLUR: u32 = 64u;

// PS2 `sh2gfw_SendDraw_Noise` (`0x00177f30`) GS noise constants (`noise_clut` `0x002ab5c0`
// RGB `0x18` = `24/255`, `448/128 = 3.5` vertical tiles on `512x448`, `DAT_002adb52 = 0x60`
// -> `(128 - 96) / 128`) and retail PC `sh2pc.exe` (`0x00477d30` / `0x0047c680` / `0x00478070`)
// + SH2:EE `PS2NoiseFilter.cpp` (`128px` tile, `FilterByteEDX = 0x1d7` -> `69/255` alpha weight).
const PS2_NOISE_CLUT_HIGH: f32 = 24.0 / 255.0;
const PS2_NOISE_TILES_Y: f32 = 448.0 / 128.0;
const SH2EE_NOISE_TILE_PX: f32 = 128.0;
const PS2_NOISE_BLEND_WEIGHT: f32 = (128.0 - 96.0) / 128.0;
const SH2EE_NOISE_BLEND_WEIGHT: f32 = 69.0 / 255.0;

// PS2 `sh2gfw_Swap_Soft` (`0x001785e0`) & `sh2gfw_Swap_GlowSoft` (`0x00178d60`) 12.4 sub-pixel
// half-texel bias (`-4` in 12.4 fixed-point = `-4.0 / 16.0 = -0.25` px) and PS2 NTSC vertical
// framebuffer height (`448.0` px) used to scale virtual tap offsets proportionally at 1080p/1440p/4K.
const PS2_SWAP_SUBPIXEL_BIAS_PX: f32 = -0.25;
const PS2_VIRTUAL_HEIGHT_PX: f32 = 448.0;

@group(0) @binding(0) var<uniform> post: PostUniforms;
@group(0) @binding(1) var<uniform> hdr_cfg: HdrOutputUniforms;
@group(0) @binding(2) var hdr_in: texture_2d<f32>;
@group(0) @binding(3) var hdr_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(4) var ps2_noise_tex: texture_2d<f32>;
@group(0) @binding(5) var ps2_noise_sampler: sampler;
@group(0) @binding(6) var depth_tex: texture_depth_2d;
@group(0) @binding(7) var<uniform> camera: CameraUniforms;
@group(0) @binding(8) var prev_frame_hdr_in: texture_2d<f32>;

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

// Reconstruct positive view-space Z (PS2 world mm) from hardware depth buffer + inverse projection.
// Matches `post/shader.wgsl` 1:1 for `Toilet_Dof_Filter` (`sh2pc.exe` `0x005a1f30`, `0x005a1b50`).
fn reconstruct_view_z(coords: vec2<i32>, dims: vec2<u32>) -> f32 {
    let depth_val = textureLoad(depth_tex, coords, 0);
    let uv_px = (vec2<f32>(coords) + vec2<f32>(0.5, 0.5)) / max(vec2<f32>(dims), vec2<f32>(1.0, 1.0));
    let clip_pos = vec4<f32>(uv_px.x * 2.0 - 1.0, (1.0 - uv_px.y) * 2.0 - 1.0, depth_val, 1.0);
    let view_pos_h = camera.inv_proj * clip_pos;
    return abs(view_pos_h.z / max(1e-7, abs(view_pos_h.w)));
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(hdr_in);
    if (global_id.x >= dims.x || global_id.y >= dims.y) {
        return;
    }
    let pixel_coords = vec2<i32>(global_id.xy);
    let max_coord = vec2<i32>(dims) - vec2<i32>(1, 1);
    let res_scale = max(f32(dims.y) / PS2_VIRTUAL_HEIGHT_PX, 1.0);
    let peak_scrgb = max(hdr_cfg.params.x, 80.0) / SCRGB_REFERENCE_WHITE_NITS;
    let paper_white_scrgb = max(hdr_cfg.params.y, 80.0) / SCRGB_REFERENCE_WHITE_NITS;
    let knee_scrgb = paper_white_scrgb * clamp(hdr_cfg.params.z, 0.5, 1.0);
    let hdr_contrast = select(clamp(hdr_cfg.params.w, 0.80, 1.25), 1.0, hdr_cfg.params.w <= 0.0);
    let gamma = 2.2 * hdr_contrast;

    let hdr_prev_valid = (hdr_cfg.flags.x & HDR_FLAG_PREV_FRAME_VALID) != 0u;

    // 0. PS2 `sh2gfw_Filter_Retain` (`0x00179b10`, `ALPHA_1 = 0x8000000062`):
    //    Pause-freeze retain outputs the previous `Rgba16Float` scRGB frame directly (no double
    //    EOTF, grain, or vignette), applying any active screen fade in linear scRGB space.
    if ((post.flags & POST_FLAG_FILTER_RETAIN) != 0u && post.frame_count > 0u && hdr_prev_valid) {
        var retained = max(textureLoad(prev_frame_hdr_in, pixel_coords, 0).rgb, vec3<f32>(0.0));
        if (post.fade_rgba.a > 0.001) {
            let fade_target_scrgb = scene_to_linear_hdr(post.fade_rgba.rgb, 2.2) * paper_white_scrgb;
            retained = mix(retained, fade_target_scrgb, clamp(post.fade_rgba.a, 0.0, 1.0));
        }
        textureStore(hdr_out, pixel_coords, vec4<f32>(retained, 1.0));
        return;
    }

    var hdr_color = max(textureLoad(hdr_in, pixel_coords, 0).rgb * post.exposure, vec3<f32>(0.0));

    // 0a. PS2 `sh2gfw_Swap_Soft` (`0x001785e0`) Depth-of-Field (pre-EOTF, matching `post/shader.wgsl` 1:1):
    //     - Dual-plane `EffectMode = 8` (`sh2pc.exe` `0x005a1f30` `Toilet_Dof_Filter`, `0x005a1b50`
    //       Z-plane alpha mask, `SLUS_202.28` `Make_Filter_Packet` `case 8` `0x0017b280`):
    //       splits foreground (`< focus_mm`) vs background (`>= focus_mm`) at `dof_focus_params.x`
    //       and convolves (`pixel_coords - delta`) with the exact 9-pass ping-pong `7x7` lattice.
    //     - Single-plane `EffectMode = 5`: 2x2 box at `dof_tap_offset_px` with `-0.25` px 12.4 bias.
    if (post.dof_focus_params.x > 0.001) {
        let view_z = reconstruct_view_z(pixel_coords, dims);
        let focus_mm = post.dof_focus_params.x;
        let center_is_near = view_z < focus_mm;
        let local_blur = clamp(
            select(post.dof_focus_params.z, post.dof_focus_params.y, center_is_near),
            0.0,
            1.0,
        );
        if (local_blur > 0.001) {
            let step_px = max(post.dof_focus_params.w, 0.25) * res_scale;
            var tap_sum = vec3<f32>(0.0);
            var tap_weight = 0.0;
            for (var iy: i32 = -3; iy <= 3; iy = iy + 1) {
                for (var ix: i32 = -3; ix <= 3; ix = ix + 1) {
                    let k_idx = u32((iy + 3) * 7 + (ix + 3));
                    let w_vec = select(
                        post.dof_kernel_far[k_idx >> 2u],
                        post.dof_kernel_near[k_idx >> 2u],
                        center_is_near,
                    );
                    let w = w_vec[k_idx & 3u];
                    if (w <= 0.0001) {
                        continue;
                    }
                    let delta = vec2<i32>(round(vec2<f32>(f32(ix), f32(iy)) * step_px));
                    let tap_coords = clamp(pixel_coords - delta, vec2<i32>(0), max_coord);
                    let tap_is_near = reconstruct_view_z(tap_coords, dims) < focus_mm;
                    if (tap_is_near == center_is_near) {
                        let tap = max(
                            textureLoad(hdr_in, tap_coords, 0).rgb * post.exposure,
                            vec3<f32>(0.0),
                        );
                        tap_sum = tap_sum + tap * w;
                        tap_weight = tap_weight + w;
                    }
                }
            }
            if (tap_weight > 0.0) {
                hdr_color = tap_sum / tap_weight;
            }
        }
    } else if (post.dof_strength > 0.001) {
        let dof_alpha = clamp(post.dof_strength, 0.0, 1.0);
        let ox0 = -0.5 * post.dof_tap_offset_px.x + PS2_SWAP_SUBPIXEL_BIAS_PX;
        let ox1 = 0.5 * post.dof_tap_offset_px.x + PS2_SWAP_SUBPIXEL_BIAS_PX;
        let oy0 = -0.5 * post.dof_tap_offset_px.y + PS2_SWAP_SUBPIXEL_BIAS_PX;
        let oy1 = 0.5 * post.dof_tap_offset_px.y + PS2_SWAP_SUBPIXEL_BIAS_PX;
        var tap_sum = vec3<f32>(0.0);
        for (var iy: i32 = 0; iy < 2; iy = iy + 1) {
            let dy = select(oy0, oy1, iy == 1);
            for (var ix: i32 = 0; ix < 2; ix = ix + 1) {
                let dx = select(ox0, ox1, ix == 1);
                let delta = vec2<i32>(round(vec2<f32>(dx, dy) * res_scale));
                let tap = max(
                    textureLoad(hdr_in, clamp(pixel_coords + delta, vec2<i32>(0), max_coord), 0).rgb
                        * post.exposure,
                    vec3<f32>(0.0),
                );
                tap_sum = tap_sum + tap;
            }
        }
        hdr_color = mix(hdr_color, tap_sum * 0.25, dof_alpha);
    }

    // 0b. PS2 `sh2gfw_Swap_GlowSoft` (`0x00178d60`) 2x2 additive bloom (pre-EOTF):
    //     Keeps `AREF` threshold identical to PS2 display space while additive peaks `> 1.0`
    //     naturally expand into true HDR scRGB headroom after Step 1 EOTF.
    if (post.glow_strength > 0.001) {
        let glow_alpha = clamp(post.glow_strength, 0.0, 1.0);
        let go0 = -1.5 * post.glow_step_px + PS2_SWAP_SUBPIXEL_BIAS_PX;
        let go1 = 0.5 * post.glow_step_px + PS2_SWAP_SUBPIXEL_BIAS_PX;
        var acc = hdr_color;
        for (var iy: i32 = 0; iy < 2; iy = iy + 1) {
            let dy = select(go0, go1, iy == 1);
            for (var ix: i32 = 0; ix < 2; ix = ix + 1) {
                let dx = select(go0, go1, ix == 1);
                let delta = vec2<i32>(round(vec2<f32>(dx, dy) * res_scale));
                let tap_rgba = textureLoad(hdr_in, clamp(pixel_coords + delta, vec2<i32>(0), max_coord), 0);
                let tap = max(tap_rgba.rgb * post.exposure, vec3<f32>(0.0));
                // PS2 luminance weights (`0.3*R + 0.6*G + 0.1*B`, `SLUS_202.28` `0x002a9540`).
                let luma = dot(tap, vec3<f32>(0.3, 0.6, 0.1));
                let aref_metric = select(luma, tap_rgba.a, tap_rgba.a < 0.999);
                if (aref_metric >= post.glow_threshold) {
                    acc = acc + tap * (glow_alpha * 0.25);
                }
            }
        }
        hdr_color = acc;
    }

    // 1. EOTF + highlight headroom expansion + scRGB shoulder compression.
    //    Retain pre-EOTF PS2 display-space luminance (`SLUS_202.28` `0x002a9540`) for Step 1b
    //    `POST_FLAG_DARK_BLUR` gating so the `aref / 255.0` threshold matches SDR 1:1.
    let scene_rgb = max(hdr_color, vec3<f32>(0.0));
    let ps2_luma = dot(scene_rgb, vec3<f32>(0.3, 0.6, 0.1));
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

    // 1b. PS2 `sh2gfw_Filter_Blur` (`0x00177440` / `enSetBlur` `0x00146c30` `param_2 = 0x60`)
    //     and `sh2gfw_Filter_Dark_Blur` (`0x00177680`, `TEST_1 = (aref << 4) | 0x38007`, `ATST = 3 LEQUAL`):
    //     Blends `prev_frame_hdr_in` in linear scRGB space (post-compression, preserving `> 1.0`
    //     HDR highlight trails and exact `0.000 nit` OLED blacks) while gating `DARK_BLUR` on
    //     pre-EOTF PS2 display-space luminance `<= post.photo_params.y`.
    if (post.motion_blur_strength > 0.001 && post.frame_count > 0u && hdr_prev_valid) {
        let mb_alpha = clamp(post.motion_blur_strength, 0.0, 1.0);
        var apply_blur = true;
        if ((post.flags & POST_FLAG_DARK_BLUR) != 0u) {
            apply_blur = ps2_luma <= post.photo_params.y;
        }
        if (apply_blur) {
            let prev_scrgb = max(textureLoad(prev_frame_hdr_in, pixel_coords, 0).rgb, vec3<f32>(0.0));
            out_scrgb = mix(out_scrgb, prev_scrgb, mb_alpha);
        }
    }

    // 2. Subtle 30 Hz film grain in linear scRGB space, smoothly attenuated near `0.000 nit` black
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

    // 3. Optional Photo Mode radial vignette (`SH2-89`, native-upgrade): strict no-op when `0.0`.
    if (post.photo_params.x > 0.001) {
        let v_strength = clamp(post.photo_params.x, 0.0, 1.0);
        let fdims = max(vec2<f32>(dims), vec2<f32>(1.0, 1.0));
        let ndc = ((vec2<f32>(global_id.xy) + vec2<f32>(0.5, 0.5)) / fdims) * 2.0 - vec2<f32>(1.0, 1.0);
        let r_sq = clamp(dot(ndc, ndc) * 0.5, 0.0, 1.0);
        out_scrgb = out_scrgb * (1.0 - v_strength * r_sq);
    }

    // 4. PS2 Black/White/Red screen fade (`sh2gfw_Fade2` 0x00179d60, `sh2gfw_Fade3` 0x0017a2e0)
    if (post.fade_rgba.a > 0.001) {
        let fade_target_scrgb = scene_to_linear_hdr(post.fade_rgba.rgb, 2.2) * paper_white_scrgb;
        out_scrgb = mix(out_scrgb, fade_target_scrgb, clamp(post.fade_rgba.a, 0.0, 1.0));
    }

    textureStore(hdr_out, pixel_coords, vec4<f32>(out_scrgb, 1.0));
}
