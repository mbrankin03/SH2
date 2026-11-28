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
};

struct CameraUniforms {
    view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    inv_view_proj: mat4x4<f32>,
};

const POST_FLAG_ACES_TONEMAP: u32 = 1u;
const POST_FLAG_PS2_LCG_NOISE: u32 = 2u;
const POST_FLAG_FIRE_HEAT_HAZE: u32 = 4u;
const POST_FLAG_SH2EE_NOISE: u32 = 8u;
const POST_FLAG_FILTER_RETAIN: u32 = 16u;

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

// Optional ACES filmic tonemapping approximation (native-upgrade, disabled in strict Vanilla PS2 mode)
fn aces_tonemap(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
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
    return abs(view_pos_h.z / max(1e-5, abs(view_pos_h.w)));
}

// Exact 9-pass ping-pong `7x7` impulse-response weights for `SLUS_202.28` `sh2gfw_Swap_Soft`
// (`0x001785e0` lines 889-935, `grid_n = 3`, `ALPHA_1 = (param_5 << 32) | 0x64`).
var<workgroup> swap_soft_near_w: array<f32, 49>;
var<workgroup> swap_soft_far_w: array<f32, 49>;

fn compute_swap_soft_9pass_7x7(fix_alpha: f32) -> array<f32, 49> {
    let a = clamp(fix_alpha, 0.0, 1.0);
    var buf_a: array<f32, 49>;
    var buf_b: array<f32, 49>;
    for (var i: u32 = 0u; i < 49u; i = i + 1u) {
        buf_a[i] = 0.0;
        buf_b[i] = 0.0;
    }
    buf_a[24] = 1.0;
    buf_b[24] = 1.0;
    var write_to_b = true;
    for (var iy: i32 = -1; iy <= 1; iy = iy + 1) {
        for (var ix: i32 = -1; ix <= 1; ix = ix + 1) {
            var next_buf: array<f32, 49>;
            for (var y: i32 = 0; y < 7; y = y + 1) {
                for (var x: i32 = 0; x < 7; x = x + 1) {
                    let sy = y - iy;
                    let sx = x - ix;
                    var shifted = 0.0;
                    if (sy >= 0 && sy < 7 && sx >= 0 && sx < 7) {
                        let s_idx = u32(sy * 7 + sx);
                        shifted = select(buf_b[s_idx], buf_a[s_idx], write_to_b);
                    }
                    let d_idx = u32(y * 7 + x);
                    let dst_val = select(buf_a[d_idx], buf_b[d_idx], write_to_b);
                    next_buf[d_idx] = (1.0 - a) * dst_val + a * shifted;
                }
            }
            if (write_to_b) {
                buf_b = next_buf;
            } else {
                buf_a = next_buf;
            }
            write_to_b = !write_to_b;
        }
    }
    return buf_b;
}

@compute @workgroup_size(16, 16)
fn main(
    @builtin(global_invocation_id) global_id: vec3<u32>,
    @builtin(local_invocation_index) local_idx: u32,
) {
    if (post.dof_focus_params.x > 0.001) {
        if (local_idx == 0u) {
            swap_soft_near_w = compute_swap_soft_9pass_7x7(post.dof_focus_params.y);
        } else if (local_idx == 1u) {
            swap_soft_far_w = compute_swap_soft_9pass_7x7(post.dof_focus_params.z);
        }
        workgroupBarrier();
    }
    let dims = textureDimensions(hdr_in);
    if (global_id.x >= dims.x || global_id.y >= dims.y) {
        return;
    }
    let pixel_coords = vec2<i32>(global_id.xy);
    let max_coord = vec2<i32>(dims) - vec2<i32>(1, 1);
    let res_scale = max(f32(dims.y) / PS2_VIRTUAL_HEIGHT_PX, 1.0);
    var sample_coords = pixel_coords;
    if ((post.flags & POST_FLAG_FIRE_HEAT_HAZE) != 0u) {
        let uv_y = f32(pixel_coords.y) / max(f32(dims.y), 1.0);
        let uv_x = f32(pixel_coords.x) / max(f32(dims.x), 1.0);
        let wave_x = sin(uv_y * 42.0 + post.time * 7.5) * (1.8 * res_scale);
        let wave_y = cos(uv_x * 31.0 + post.time * 5.2) * (1.2 * res_scale);
        sample_coords = clamp(pixel_coords + vec2<i32>(round(vec2<f32>(wave_x, wave_y))), vec2<i32>(0), max_coord);
    }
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
                    let w = select(swap_soft_far_w[k_idx], swap_soft_near_w[k_idx], center_is_near);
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

    // 0c. PS2 `sh2gfw_Filter_Blur` (`0x00177440` / `enSetBlur` `0x00146c30` `param_2 = 0x60`):
    //     Temporal previous-frame feedback (`sh2gfw_GetNowDispFBP`) blended with GS `ALPHA_1 = 0x44`
    //     (`A=Cs, B=Cd, C=As, D=Cd` => `dst = mix(dst, prev_frame, As / 128.0)`).
    if (post.motion_blur_strength > 0.001 && post.frame_count > 0u) {
        let mb_alpha = clamp(post.motion_blur_strength, 0.0, 1.0);
        let prev_rgb = textureLoad(prev_frame_in, pixel_coords, 0).rgb;
        hdr_color = mix(hdr_color, prev_rgb, mb_alpha);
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
        var noise_texel: f32;
        if ((post.flags & POST_FLAG_PS2_LCG_NOISE) != 0u) {
            let fdims = max(vec2<f32>(dims), vec2<f32>(1.0, 1.0));
            let uv = (vec2<f32>(global_id.xy) + vec2<f32>(0.5, 0.5)) / fdims;
            let tiles = select(
                vec2<f32>(PS2_NOISE_TILES_Y * (fdims.x / fdims.y), PS2_NOISE_TILES_Y),
                max(fdims / SH2EE_NOISE_TILE_PX, vec2<f32>(PS2_NOISE_TILES_Y * (fdims.x / fdims.y), PS2_NOISE_TILES_Y)),
                use_sh2ee_noise,
            );
            noise_texel = textureSampleLevel(ps2_noise_tex, ps2_noise_sampler, uv * tiles, 0.0).r;
        } else {
            let frame_seed = u32(post.time * 30.0);
            let rand_f = random_val(global_id.xy, frame_seed);
            noise_texel = select(0.0, PS2_NOISE_CLUT_HIGH, rand_f >= 0.5);
        }

        let norm_noise = clamp(noise_texel / PS2_NOISE_CLUT_HIGH, 0.0, 1.0);
        let cs_srgb = select(
            vec3<f32>(noise_texel * PS2_NOISE_VTX_MODULATE),
            SH2EE_NOISE_CS_HIGH * norm_noise,
            use_sh2ee_noise,
        );
        let base_weight = select(PS2_NOISE_BLEND_WEIGHT, SH2EE_NOISE_BLEND_WEIGHT, use_sh2ee_noise);
        let grain_weight = base_weight * clamp(post.grain_intensity, 0.0, 1.0);
        // PS2 GS / D3D8 blends `Cd` (`ldr`, already in 8-bit display sRGB space) and `Cs` directly.
        ldr = clamp(mix(ldr, cs_srgb, grain_weight), vec3<f32>(0.0), vec3<f32>(1.0));
    }

    // 3. PS2 Black/White/Red screen fade (`sh2gfw_Fade2` 0x00179d60, `sh2gfw_Fade3` 0x0017a2e0)
    if (post.fade_rgba.a > 0.001) {
        ldr = mix(ldr, post.fade_rgba.rgb, clamp(post.fade_rgba.a, 0.0, 1.0));
    }

    textureStore(ldr_out, pixel_coords, vec4<f32>(ldr, 1.0));
}
