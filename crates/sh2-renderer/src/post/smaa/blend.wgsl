// Pre-Grain SMAA 1x — Pass 3: Neighborhood Blending (`native-upgrade`, `SH2-86`).
//
// Blends each HDR scene pixel with its 4-connected neighbors along the dominant morphological
// edge axis, preserving full `Rgba16Float` dynamic range for downstream DoF, bloom, and film grain.

@group(0) @binding(0) var src_color: texture_2d<f32>;
@group(0) @binding(1) var weights_in: texture_2d<f32>;
@group(0) @binding(2) var dst_color: texture_storage_2d<rgba16float, write>;

fn load_weights(p: vec2<i32>, max_c: vec2<i32>) -> vec4<f32> {
    let c = clamp(p, vec2<i32>(0), max_c);
    return textureLoad(weights_in, c, 0);
}

fn load_color(p: vec2<i32>, max_c: vec2<i32>) -> vec4<f32> {
    let c = clamp(p, vec2<i32>(0), max_c);
    return textureLoad(src_color, c, 0);
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(src_color);
    if (global_id.x >= dims.x || global_id.y >= dims.y) {
        return;
    }

    let p = vec2<i32>(global_id.xy);
    let max_c = vec2<i32>(dims) - vec2<i32>(1, 1);

    let center = load_color(p, max_c);
    let w_curr = load_weights(p, max_c);
    let w_down = load_weights(p + vec2<i32>(0, 1), max_c);
    let w_right = load_weights(p + vec2<i32>(1, 0), max_c);

    // Collect the 4 directional neighbor blend weights for pixel `p`:
    let w_top = w_curr.r;    // blend toward `(x, y - 1)`
    let w_bot = w_down.g;    // blend toward `(x, y + 1)`
    let w_left = w_curr.b;   // blend toward `(x - 1, y)`
    let w_right_dir = w_right.a; // blend toward `(x + 1, y)`

    let max_vert = max(w_top, w_bot);
    let max_horiz = max(w_left, w_right_dir);

    if (max(max_vert, max_horiz) < 1e-4) {
        textureStore(dst_color, p, center);
        return;
    }

    var blended = center;
    if (max_vert >= max_horiz) {
        if (w_top >= w_bot) {
            let nbr = load_color(p + vec2<i32>(0, -1), max_c);
            blended = mix(center, nbr, w_top);
        } else {
            let nbr = load_color(p + vec2<i32>(0, 1), max_c);
            blended = mix(center, nbr, w_bot);
        }
    } else if (w_left >= w_right_dir) {
        let nbr = load_color(p + vec2<i32>(-1, 0), max_c);
        blended = mix(center, nbr, w_left);
    } else {
        let nbr = load_color(p + vec2<i32>(1, 0), max_c);
        blended = mix(center, nbr, w_right_dir);
    }

    // Preserve center alpha so downstream `Swap_GlowSoft` `AREF` alpha checks stay intact.
    textureStore(dst_color, p, vec4<f32>(blended.rgb, center.a));
}
