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

struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
};

// `PostUniforms::flags` bitmasks (mirror `post/mod.rs`):
// - `1u`: ACES / PBR Neutral highlight shoulder (`native-upgrade`, bypassed in Vanilla PS2).
// - `2u`: PS2 128x128 LCG noise (`SLUS_202.28` `sh2gfw_test_MakeNoise` `0x00177c50`, `sh2gfw_SendDraw_Noise` `0x00177f30`).
// - `8u`: PC + SH2:EE 128px noise (`sh2pc.exe` `0x00477d30` / `0x0047c680` / `0x00478070`).
// - `16u`: PS2 pause-freeze retain (`SLUS_202.28` `sh2gfw_Filter_Retain` `0x00179b10`).
// - `32u`: virtual PS2 448p grain (`native-upgrade`, `SH2-86`).
// - `64u`: PS2 dark motion blur (`SLUS_202.28` `sh2gfw_Filter_Dark_Blur` `0x00177680`).
const POST_FLAG_ACES_TONEMAP: u32 = 1u;
const POST_FLAG_PS2_LCG_NOISE: u32 = 2u;
const POST_FLAG_SH2EE_NOISE: u32 = 8u;
const POST_FLAG_FILTER_RETAIN: u32 = 16u;
const POST_FLAG_VIRTUAL_PS2_GRAIN: u32 = 32u;
const POST_FLAG_DARK_BLUR: u32 = 64u;

// PS2 `sh2gfw_SendDraw_Noise` (`0x00177f30`) & `Noise_and_FontDraw` (`0x0019ff70`) GS constants:
// - `noise_clut` (`0x002ab5c0`): 16-entry PSMT4 CLUT with RGB = `0x00` or `0x18` (`24 / 255.0`).
// - `DAT_002adb55 = 0xe6` (`230`): vertex RGB modulation (`TFX = 0 MODULATE` -> `230.0 / 128.0`).
// - `DAT_002adb52 = 0x60` (`96`): `ALPHA_1 = (0x60 << 32) | 0x21` (`A=Cd, B=Cs, C=FIX(96), D=Cs`
//   => `Out = (Cd - Cs) * (96/128) + Cs = mix(Cd, Cs, 32/128)`).
const PS2_NOISE_CLUT_HIGH: f32 = 24.0 / 255.0;
const PS2_NOISE_VTX_MODULATE: f32 = 230.0 / 128.0;
const PS2_NOISE_BLEND_WEIGHT: f32 = (128.0 - 96.0) / 128.0;
// PS2 `512x448` framebuffer displays `4.0` horizontal x `448 / 128 = 3.5` vertical tiles of `128x128`
// noise (`sh2gfw_SendDraw_Noise` `0x00177f30`). Scaling X by `aspect` gives exact `4.0 x 3.5` at
// `512x448` and keeps grain texels square on 16:9 / 21:9 / 4K displays.
const PS2_NOISE_TILES_Y: f32 = 448.0 / 128.0;
// Retail PC `sh2pc.exe` (`FUN_00477d30` `0x00477d30`, `FUN_0047c680` `0x0047c680`, `FUN_00478070`
// `0x00478070`: `0x20x0x20` DXT1 = `128x128` tiled at native pixel resolution with RGB565 `0xde99`)
// + SH2:EE `PS2NoiseFilter.cpp` (`BrightnessControl = 7.4`, `FilterByteEDX = 0x1d7` =>
// `tfactor_rgb = (222 / 7.4) / 255 = 30 / 255`, `alpha_weight = ((0x1d7 - 0xc0) >> 2) / 255 = 69 / 255`,
// `D3DTOP_MODULATE2X` x `2.0`).
const SH2EE_NOISE_TILE_PX: f32 = 128.0;
const SH2EE_NOISE_CS_HIGH: vec3<f32> = vec3<f32>(
    (30.0 / 255.0) * 2.0 * (27.0 / 31.0),
    (30.0 / 255.0) * 2.0 * (52.0 / 63.0),
    (30.0 / 255.0) * 2.0 * (25.0 / 31.0),
);
// SH2:EE `PS2NoiseFilter.cpp` (`FilterByteEDX = 0x1d7` => `((0x1d7 - 0xc0) >> 2) / 255 = 69 / 255`).
const SH2EE_NOISE_BLEND_WEIGHT: f32 = 69.0 / 255.0;

// PS2 `sh2gfw_Swap_Soft` (`0x001785e0`) & `sh2gfw_Swap_GlowSoft` (`0x00178d60`) 12.4 sub-pixel
// half-texel bias (`-4` in 12.4 fixed-point = `-4.0 / 16.0 = -0.25` px) and PS2 NTSC vertical
// framebuffer height (`448.0` px) used to scale virtual tap offsets proportionally at 1080p/1440p/4K.
const PS2_SWAP_SUBPIXEL_BIAS_PX: f32 = -0.25;
const PS2_VIRTUAL_HEIGHT_PX: f32 = 448.0;

@group(0) @binding(0) var<uniform> post: PostUniforms;
@group(0) @binding(1) var hdr_in: texture_2d<f32>;
@group(0) @binding(2) var ldr_out: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(3) var ps2_noise_tex: texture_2d<f32>;
@group(0) @binding(4) var ps2_noise_sampler: sampler;
@group(0) @binding(5) var depth_tex: texture_depth_2d;
@group(0) @binding(6) var<uniform> camera: CameraUniforms;
@group(0) @binding(7) var prev_frame_in: texture_2d<f32>;

// Exact IEC 61966-2-1 sRGB EOTF (display sRGB -> linear) with C1 continuation above `1.0`
// so `Rgba16Float` HDR highlight headroom (`> 1.0`) passes cleanly into linear-light ACES.
fn srgb_to_linear_channel(c: f32) -> f32 {
    if (c <= 0.0) {
        return 0.0;
    }
    if (c <= 0.04045) {
        return c / 12.92;
    }
    if (c <= 1.0) {
        return pow((c + 0.055) / 1.055, 2.4);
    }
    return 1.0 + (c - 1.0) * (2.4 / 1.055);
}

// Exact IEC 61966-2-1 sRGB OETF (linear -> display sRGB) for writing `Rgba8Unorm` `ldr_out`.
fn linear_to_srgb_channel(c: f32) -> f32 {
    let clamped = clamp(c, 0.0, 1.0);
    if (clamped <= 0.0031308) {
        return clamped * 12.92;
    }
    return 1.055 * pow(clamped, 1.0 / 2.4) - 0.055;
}

// `native-upgrade` (`math-derived`) Khronos PBR Neutral linear-light highlight shoulder knee
// (`startCompression = 0.8 - 0.04 = 0.76`, Khronos Group 2024 glTF 2.0 specification; `~0.886`
// display sRGB = `226/255`). Below this knee, the transfer is exact 1:1 identity (`out = lin`)
// with zero filmic toe crush so PS2-authored dark horror rooms (`ps09`, `ps21`, `ru25`, `hp137`)
// and daytime fog (`ob01`, `cb03`) match Vanilla luminance 1:1 (`SH2-435`). Above this knee, a
// C1-continuous per-channel hyperbolic shoulder (same hyperbolic curve form as `hdr_output.wgsl`
// `SH2-97`, applied per-channel here vs BT.709 luminance in `hdr_output.wgsl`) smoothly rolls off
// `Rgba16Float` HDR specular/flashlight peaks (`> 1.0`) without `Inf/Inf` NaN.
const TONEMAP_SHOULDER_KNEE: f32 = 0.76;

fn compress_shoulder_channel(c: f32) -> f32 {
    if (c <= TONEMAP_SHOULDER_KNEE) {
        return c;
    }
    let headroom = 1.0 - TONEMAP_SHOULDER_KNEE;
    let excess = c - TONEMAP_SHOULDER_KNEE;
    return 1.0 - (headroom * headroom) / (excess + headroom);
}

// Optional linear-light highlight-preserving tonemapping (`native-upgrade`, disabled in strict
// Vanilla PS2 mode). Because `hdr_in` stores PS2 display-space (sRGB-encoded) RGB with `> 1.0`
// HDR specular/flashlight headroom, decode via IEC 61966-2-1 sRGB->linear, apply the C1-continuous
// hyperbolic shoulder above `TONEMAP_SHOULDER_KNEE` (zero toe crush, zero midtone shift; `SH2-435`),
// and re-encode via linear->sRGB. Clamp negative HDR inputs (from PS2 GS subtractive shadow/blood
// passes on `Rgba16Float`) to `0.0` (`SH2-268`).
fn aces_tonemap(x_in: vec3<f32>) -> vec3<f32> {
    let clamped = max(x_in, vec3<f32>(0.0));
    let lin = vec3<f32>(
        srgb_to_linear_channel(clamped.r),
        srgb_to_linear_channel(clamped.g),
        srgb_to_linear_channel(clamped.b),
    );
    let mapped = vec3<f32>(
        compress_shoulder_channel(lin.r),
        compress_shoulder_channel(lin.g),
        compress_shoulder_channel(lin.b),
    );
    return vec3<f32>(
        linear_to_srgb_channel(mapped.r),
        linear_to_srgb_channel(mapped.g),
        linear_to_srgb_channel(mapped.b),
    );
}

// Resolution-independent PCG hash fallback when PS2 tiled noise flag is off
fn hash_u32(x: u32) -> u32 {
    var state = x * 747796405u + 2891336453u;
    let word = ((state >> ((state >> 28u) + 4u)) ^ state) * 277803737u;
    return (word >> 22u) ^ word;
}

fn random_val(pixel: vec2<u32>, frame: u32) -> f32 {
    let seed = (pixel.x * 1597334677u) ^ (pixel.y * 3812015801u) ^ (frame * 104729u);
    return f32(hash_u32(seed)) / 4294967295.0;
}

// Reconstruct positive view-space Z (PS2 world mm) from hardware depth buffer + inverse projection.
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
    let sample_coords = pixel_coords;
    // 0. PS2 `sh2gfw_Filter_Retain` (`0x00179b10`, `ALPHA_1 = 0x8000000062`):
    //    Pause-freeze retain outputs the previous displayed framebuffer directly.
    if ((post.flags & POST_FLAG_FILTER_RETAIN) != 0u && post.frame_count > 0u) {
        var retained = textureLoad(prev_frame_in, pixel_coords, 0).rgb;
        if (post.fade_rgba.a > 0.001) {
            retained = mix(retained, post.fade_rgba.rgb, clamp(post.fade_rgba.a, 0.0, 1.0));
        }
        textureStore(ldr_out, pixel_coords, vec4<f32>(retained, 1.0));
        return;
    }

    var hdr_color = textureLoad(hdr_in, sample_coords, 0).rgb * post.exposure;

    // 0a. PS2 `sh2gfw_Swap_Soft` (`0x001785e0`) Depth-of-Field:
    //     - Dual-plane `EffectMode = 8` (`sh2pc.exe` `0x005a1f30` `Toilet_Dof_Filter`, `0x005a1b50`
    //       Z-plane alpha mask, `SLUS_202.28` `Make_Filter_Packet` `case 8` `0x0017b280`):
    //       reconstructs view-space Z (`view_z`) from `depth_tex` + `camera.inv_proj`, splits
    //       foreground (`< focus_mm`) vs background (`>= focus_mm`) at `dof_focus_params.x`
    //       (`450.0` mm from `z_ndc = 0x3f49cd3e` with `er01` `z_near = 100.0`, `z_far = 7500.0`),
    //       and convolves (`sample_coords - delta`) with the exact 9-pass ping-pong `7x7` lattice
    //       (`grid_n = 3`, `step_param = 8 -> 2.0` PS2 px, `0x001785e0:889-935`) under `TEST_1`
    //       `ATST` same-plane isolation (`Near` `GREATER` / `Far` `LEQUAL`, `0x001785e0:822-833`)
    //       to prevent foreground/background halo bleeding.
    //     - Single-plane `EffectMode = 5` (closet bars / tunnel): 2x2 box at `dof_tap_offset_px`.
    if (post.dof_focus_params.x > 0.001) {
        let view_z = reconstruct_view_z(sample_coords, dims);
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
                    let tap_coords = clamp(sample_coords - delta, vec2<i32>(0), max_coord);
                    let tap_is_near = reconstruct_view_z(tap_coords, dims) < focus_mm;
                    if (tap_is_near == center_is_near) {
                        let tap = textureLoad(hdr_in, tap_coords, 0).rgb * post.exposure;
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
                let tap = textureLoad(hdr_in, clamp(pixel_coords + delta, vec2<i32>(0), max_coord), 0).rgb * post.exposure;
                tap_sum = tap_sum + tap;
            }
        }
        hdr_color = mix(hdr_color, tap_sum * 0.25, dof_alpha);
    }

    // 0b. PS2 `sh2gfw_Swap_GlowSoft` (`0x00178d60`) 2x2 additive bloom:
    //     Tap offsets (`compute_swap_tap_offsets_12_4(2, step_param)`): `[-1.5 * step_px - 0.25, +0.5 * step_px - 0.25]` px.
    //     GS `TEST_1 = (aref << 4) | 0x3800b` (`ATST = 5 GEQUAL`) and `ALPHA_1 = (FIX << 32) | 0x68`
    //     (`A=Cs, B=0, C=FIX, D=Cd` => `dst = dst + tap * (FIX / 128.0)`).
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
                let tap = tap_rgba.rgb * post.exposure;
                // PS2 GS `TEST_1` `AREF` (`ATST = 5 GEQUAL`): compare framebuffer alpha when populated
                // (`< 0.999`), or PS2 luminance (`0.3*R + 0.6*G + 0.1*B`, `SLUS_202.28` `0x002a9540`)
                // on opaque HDR surfaces.
                let luma = dot(tap, vec3<f32>(0.3, 0.6, 0.1));
                let aref_metric = select(luma, tap_rgba.a, tap_rgba.a < 0.999);
                if (aref_metric >= post.glow_threshold) {
                    acc = acc + tap * (glow_alpha * 0.25);
                }
            }
        }
        hdr_color = acc;
    }

    // 0c. PS2 `sh2gfw_Filter_Blur` (`0x00177440` / `enSetBlur` `0x00146c30` `param_2 = 0x60`)
    //     and `sh2gfw_Filter_Dark_Blur` (`0x00177680`, `TEST_1 = (aref << 4) | 0x38007`, `ATST = 3 LEQUAL`):
    //     Temporal previous-frame feedback (`sh2gfw_GetNowDispFBP`) blended with GS `ALPHA_1 = 0x44` / `0x64`
    //     (`dst = mix(dst, prev_frame, alpha)`). When `POST_FLAG_DARK_BLUR` is set, only pixels with
    //     PS2 luminance (`0.3*R + 0.6*G + 0.1*B`) `<= photo_params.y` (`aref / 255.0`) retain trails.
    if (post.motion_blur_strength > 0.001 && post.frame_count > 0u) {
        let mb_alpha = clamp(post.motion_blur_strength, 0.0, 1.0);
        var apply_blur = true;
        if ((post.flags & POST_FLAG_DARK_BLUR) != 0u) {
            let luma = dot(hdr_color, vec3<f32>(0.3, 0.6, 0.1));
            apply_blur = luma <= post.photo_params.y;
        }
        if (apply_blur) {
            let prev_rgb = textureLoad(prev_frame_in, pixel_coords, 0).rgb;
            hdr_color = mix(hdr_color, prev_rgb, mb_alpha);
        }
    }

    // 1. Optional ACES tonemapping (`native-upgrade`) vs strict 1:1 Vanilla PS2 linear clamp
    var ldr: vec3<f32>;
    if ((post.flags & POST_FLAG_ACES_TONEMAP) != 0u) {
        ldr = aces_tonemap(hdr_color);
    } else {
        ldr = clamp(hdr_color, vec3<f32>(0.0), vec3<f32>(1.0));
    }

    // 2. PS2 `sh2gfw_test_MakeNoise` (`0x00177c50`) + `sh2gfw_SendDraw_Noise` (`0x00177f30`):
    //    Samples the 128x128 PSMT4 `noise_clut` (`0x002ab5c0`: `0x00` / `0x18`) texture tiled
    //    `4.0 x 3.5` on PS2 `512x448` (aspect-scaled for square grain texels at 16:9 / 4K),
    //    modulates by `DAT_002adb55 = 0xe6` (`230 / 128.0`), and blends with `ALPHA_1 = (0x60 << 32) | 0x21`
    //    (`DAT_002adb52 = 0x60 = 96` => `mix(Cd, Cs, 32 / 128.0)` scaled by user `grain_intensity`).
    if (post.grain_intensity > 0.001) {
        let use_sh2ee_noise = (post.flags & POST_FLAG_SH2EE_NOISE) != 0u;
        let use_virtual_ps2_grain = (post.flags & POST_FLAG_VIRTUAL_PS2_GRAIN) != 0u;
        var noise_texel: f32;
        if ((post.flags & POST_FLAG_PS2_LCG_NOISE) != 0u) {
            let fdims = max(vec2<f32>(dims), vec2<f32>(1.0, 1.0));
            let uv = (vec2<f32>(global_id.xy) + vec2<f32>(0.5, 0.5)) / fdims;
            let ps2_virtual_tiles = vec2<f32>(PS2_NOISE_TILES_Y * (fdims.x / fdims.y), PS2_NOISE_TILES_Y);
            let native_128_tiles = max(fdims / SH2EE_NOISE_TILE_PX, ps2_virtual_tiles);
            let tiles = select(
                ps2_virtual_tiles,
                native_128_tiles,
                use_sh2ee_noise && !use_virtual_ps2_grain,
            );
            let tile_uv = uv * tiles;
            if (use_sh2ee_noise && use_virtual_ps2_grain) {
                // Soft 5-tap bilinear/Gaussian kernel in virtual PS2 `128x128` texel space (`SH2-86`):
                // eliminates harsh blocky edges at 4K while preserving `448p` analog clump proportions.
                let texel_step = 0.5 / SH2EE_NOISE_TILE_PX;
                let n_c = textureSampleLevel(ps2_noise_tex, ps2_noise_sampler, tile_uv, 0.0).r;
                let n_l = textureSampleLevel(ps2_noise_tex, ps2_noise_sampler, tile_uv + vec2<f32>(-texel_step, 0.0), 0.0).r;
                let n_r = textureSampleLevel(ps2_noise_tex, ps2_noise_sampler, tile_uv + vec2<f32>(texel_step, 0.0), 0.0).r;
                let n_u = textureSampleLevel(ps2_noise_tex, ps2_noise_sampler, tile_uv + vec2<f32>(0.0, -texel_step), 0.0).r;
                let n_d = textureSampleLevel(ps2_noise_tex, ps2_noise_sampler, tile_uv + vec2<f32>(0.0, texel_step), 0.0).r;
                noise_texel = n_c * 0.5 + (n_l + n_r + n_u + n_d) * 0.125;
            } else {
                noise_texel = textureSampleLevel(ps2_noise_tex, ps2_noise_sampler, tile_uv, 0.0).r;
            }
        } else {
            let frame_seed = u32(post.time * 30.0);
            let rand_f = random_val(global_id.xy, frame_seed);
            noise_texel = select(0.0, PS2_NOISE_CLUT_HIGH, rand_f >= 0.5);
        }

        let norm_noise = clamp(noise_texel / PS2_NOISE_CLUT_HIGH, 0.0, 1.0);
        // Scale noise source by `post.exposure` (`DAT_002adb60 / 128`) so `mix(Cd * exp, Cs * exp, w)`
        // equals `mix(Cd, Cs, w) * exp`, matching PS2 `Noise_and_FontDraw` (`0x0019ff70`) ->
        // `sh2gfw_Filter_JustCopy2` (`0x00176f90`) and `sh2pc.exe` `FUN_00477d30` -> `SetGammaRamp`
        // (`FUN_0047c5a0` `0x0047c5a0`) order of operations (`SH2-431`).
        let base_cs_srgb = select(
            vec3<f32>(noise_texel * PS2_NOISE_VTX_MODULATE),
            SH2EE_NOISE_CS_HIGH * norm_noise,
            use_sh2ee_noise,
        );
        let cs_srgb = base_cs_srgb * post.exposure;
        let base_weight = select(PS2_NOISE_BLEND_WEIGHT, SH2EE_NOISE_BLEND_WEIGHT, use_sh2ee_noise);
        let grain_weight = base_weight * clamp(post.grain_intensity, 0.0, 1.0);
        // PS2 GS / D3D8 blends `Cd` (`ldr`, already in 8-bit display sRGB space) and `Cs` directly.
        ldr = clamp(mix(ldr, cs_srgb, grain_weight), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    // 2b. Optional Photo Mode radial vignette (`SH2-89`, native-upgrade):
    //     Strictly gated behind `post.photo_params.x > 0.001` (`0.0` in Vanilla PS2 mode = no-op).
    if (post.photo_params.x > 0.001) {
        let v_strength = clamp(post.photo_params.x, 0.0, 1.0);
        let fdims = max(vec2<f32>(dims), vec2<f32>(1.0, 1.0));
        let ndc = ((vec2<f32>(global_id.xy) + vec2<f32>(0.5, 0.5)) / fdims) * 2.0 - vec2<f32>(1.0, 1.0);
        let r_sq = clamp(dot(ndc, ndc) * 0.5, 0.0, 1.0);
        ldr = ldr * (1.0 - v_strength * r_sq);
    }

    // 3. PS2 Black/White/Red screen fade (`sh2gfw_Fade2` 0x00179d60, `sh2gfw_Fade3` 0x0017a2e0)
    if (post.fade_rgba.a > 0.001) {
        ldr = mix(ldr, post.fade_rgba.rgb, clamp(post.fade_rgba.a, 0.0, 1.0));
    }

    textureStore(ldr_out, pixel_coords, vec4<f32>(ldr, 1.0));
}
