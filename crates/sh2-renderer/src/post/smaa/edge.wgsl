// Pre-Grain SMAA 1x — Pass 1: Color/Perceptual Edge Detection (`native-upgrade`, `SH2-86`).
//
// Detects horizontal (top boundary, `R`) and vertical (left boundary, `G`) morphological
// discontinuities with local contrast adaptation before the 30 Hz film-grain overlay runs.

struct SmaaUniforms {
    // `[edge_threshold, max_search_steps, local_contrast_factor, corner_rounding_factor]`
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> smaa: SmaaUniforms;
@group(0) @binding(1) var src_color: texture_2d<f32>;
@group(0) @binding(2) var edges_out: texture_storage_2d<rgba8unorm, write>;

fn perceptual_rgb(coords: vec2<i32>, max_c: vec2<i32>) -> vec3<f32> {
    let c = clamp(coords, vec2<i32>(0), max_c);
    let hdr = textureLoad(src_color, c, 0).rgb;
    // Compress HDR into perceptual `[0, 1]` range so dark Silent Hill corridors and bright
    // flashlight highlights share a consistent edge-detection threshold.
    let mapped = hdr / (vec3<f32>(1.0) + max(hdr, vec3<f32>(0.0)));
    return sqrt(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)));
}

fn max_channel_delta(a: vec3<f32>, b: vec3<f32>) -> f32 {
    let d = abs(a - b);
    return max(max(d.r, d.g), d.b);
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(src_color);
    if (global_id.x >= dims.x || global_id.y >= dims.y) {
        return;
    }

    let p = vec2<i32>(global_id.xy);
    let max_c = vec2<i32>(dims) - vec2<i32>(1, 1);
    let threshold = smaa.params.x;
    let contrast_factor = max(smaa.params.z, 1.0);

    let c = perceptual_rgb(p, max_c);
    let c_left = perceptual_rgb(p + vec2<i32>(-1, 0), max_c);
    let c_top = perceptual_rgb(p + vec2<i32>(0, -1), max_c);

    let delta_l = max_channel_delta(c, c_left);
    let delta_t = max_channel_delta(c, c_top);

    var edge_h = select(0.0, 1.0, delta_t >= threshold);
    var edge_v = select(0.0, 1.0, delta_l >= threshold);

    if (edge_h > 0.0 || edge_v > 0.0) {
        let c_right = perceptual_rgb(p + vec2<i32>(1, 0), max_c);
        let c_bottom = perceptual_rgb(p + vec2<i32>(0, 1), max_c);
        let c_left2 = perceptual_rgb(p + vec2<i32>(-2, 0), max_c);
        let c_top2 = perceptual_rgb(p + vec2<i32>(0, -2), max_c);

        let delta_r = max_channel_delta(c, c_right);
        let delta_b = max_channel_delta(c, c_bottom);
        let delta_l2 = max_channel_delta(c_left, c_left2);
        let delta_t2 = max_channel_delta(c_top, c_top2);

        let max_delta = max(
            max(max(delta_l, delta_t), max(delta_r, delta_b)),
            max(delta_l2, delta_t2),
        );
        let local_thresh = max_delta / contrast_factor;
        if (delta_t < local_thresh) {
            edge_h = 0.0;
        }
        if (delta_l < local_thresh) {
            edge_v = 0.0;
        }
    }

    textureStore(edges_out, p, vec4<f32>(edge_h, edge_v, 0.0, 1.0));
}
