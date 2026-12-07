// Pre-Grain SMAA 1x — Pass 2: Morphological Blending Weight Calculation (`native-upgrade`, `SH2-86`).
//
// Searches along detected horizontal (`R`) and vertical (`G`) edges up to `max_search_steps`,
// classifies crossing edges (`L`, `Z`, `U` patterns), and computes analytical trapezoid coverage
// weights `(top, bottom, left, right)` in `weights_out`.

struct SmaaUniforms {
    // `[edge_threshold, max_search_steps, local_contrast_factor, corner_rounding_factor]`
    params: vec4<f32>,
};

@group(0) @binding(0) var<uniform> smaa: SmaaUniforms;
@group(0) @binding(1) var edges_in: texture_2d<f32>;
@group(0) @binding(2) var weights_out: texture_storage_2d<rgba8unorm, write>;

fn load_edges(p: vec2<i32>, max_c: vec2<i32>) -> vec2<f32> {
    if (p.x < 0 || p.y < 0 || p.x > max_c.x || p.y > max_c.y) {
        return vec2<f32>(0.0);
    }
    return textureLoad(edges_in, p, 0).rg;
}

// Computes exact analytical SMAA trapezoid coverage `(area_neg, area_pos)` for a pixel at offset
// `d_neg` from the negative end and `d_pos` from the positive end of an edge span of length
// `L = d_neg + d_pos + 1.0`, given crossing edge flags at each end:
// - `c1_neg` / `c1_pos`: crossing edge on the negative / positive side at the `d_neg` end
// - `c2_neg` / `c2_pos`: crossing edge on the negative / positive side at the `d_pos` end
fn smaa_trapezoid_area(
    d_neg: f32,
    d_pos: f32,
    c1_neg: bool,
    c1_pos: bool,
    c2_neg: bool,
    c2_pos: bool,
) -> vec2<f32> {
    let span = max(d_neg + d_pos + 1.0, 1.0);
    let t = (d_neg + 0.5) / span;
    var a_neg = 0.0;
    var a_pos = 0.0;

    // Z-shape (opposite crossings at the two ends): diagonal crosses midpoint at t = 0.5
    if (c1_neg && c2_pos && !c1_pos && !c2_neg) {
        if (t < 0.5) {
            a_neg = 0.5 * (1.0 - 2.0 * t);
        } else {
            a_pos = 0.5 * (2.0 * t - 1.0);
        }
        return vec2<f32>(a_neg, a_pos);
    }
    if (c1_pos && c2_neg && !c1_neg && !c2_pos) {
        if (t < 0.5) {
            a_pos = 0.5 * (1.0 - 2.0 * t);
        } else {
            a_neg = 0.5 * (2.0 * t - 1.0);
        }
        return vec2<f32>(a_neg, a_pos);
    }

    // L-shape or U-shape on the negative side
    if (c1_neg && !c2_neg) {
        a_neg = max(a_neg, 0.5 * (1.0 - t));
    } else if (c2_neg && !c1_neg) {
        a_neg = max(a_neg, 0.5 * t);
    } else if (c1_neg && c2_neg) {
        a_neg = max(a_neg, 0.5 * abs(2.0 * t - 1.0));
    }

    // L-shape or U-shape on the positive side
    if (c1_pos && !c2_pos) {
        a_pos = max(a_pos, 0.5 * (1.0 - t));
    } else if (c2_pos && !c1_pos) {
        a_pos = max(a_pos, 0.5 * t);
    } else if (c1_pos && c2_pos) {
        a_pos = max(a_pos, 0.5 * abs(2.0 * t - 1.0));
    }

    return vec2<f32>(clamp(a_neg, 0.0, 0.5), clamp(a_pos, 0.0, 0.5));
}

@compute @workgroup_size(16, 16)
fn main(@builtin(global_invocation_id) global_id: vec3<u32>) {
    let dims = textureDimensions(edges_in);
    if (global_id.x >= dims.x || global_id.y >= dims.y) {
        return;
    }

    let p = vec2<i32>(global_id.xy);
    let max_c = vec2<i32>(dims) - vec2<i32>(1, 1);
    let max_steps = i32(clamp(smaa.params.y, 1.0, 32.0));
    let corner_round = clamp(smaa.params.w, 0.0, 1.0);
    let e = load_edges(p, max_c);

    var weights = vec4<f32>(0.0);

    // 1. Horizontal edge (between `(x, y - 1)` and `(x, y)`): search left & right
    if (e.r > 0.5) {
        var d_left: i32 = 0;
        for (var i: i32 = 1; i <= max_steps; i = i + 1) {
            if (load_edges(p + vec2<i32>(-i, 0), max_c).r > 0.5) {
                d_left = i;
            } else {
                break;
            }
        }
        var d_right: i32 = 0;
        for (var i: i32 = 1; i <= max_steps; i = i + 1) {
            if (load_edges(p + vec2<i32>(i, 0), max_c).r > 0.5) {
                d_right = i;
            } else {
                break;
            }
        }

        let x_l = p.x - d_left;
        let x_r = p.x + d_right + 1;
        let c1_top = load_edges(vec2<i32>(x_l, p.y - 1), max_c).g > 0.5;
        let c1_bot = load_edges(vec2<i32>(x_l, p.y), max_c).g > 0.5;
        let c2_top = load_edges(vec2<i32>(x_r, p.y - 1), max_c).g > 0.5;
        let c2_bot = load_edges(vec2<i32>(x_r, p.y), max_c).g > 0.5;

        var area = smaa_trapezoid_area(
            f32(d_left),
            f32(d_right),
            c1_top,
            c1_bot,
            c2_top,
            c2_bot,
        );

        // Preserve sharp 90-degree corners (suppress over-rounding on single-pixel corners)
        if (d_left == 0 && (c1_top && c1_bot)) {
            area = area * (1.0 - corner_round);
        }
        if (d_right == 0 && (c2_top && c2_bot)) {
            area = area * (1.0 - corner_round);
        }
        // Crossing into the top side (`area.x`) means pixel `(x, y - 1)` receives bottom color (`weights.g`);
        // crossing into the bottom side (`area.y`) means pixel `(x, y)` receives top color (`weights.r`).
        weights.r = area.y; // blend `(x, y)` toward `(x, y - 1)`
        weights.g = area.x; // blend `(x, y - 1)` toward `(x, y)`
    }

    // 2. Vertical edge (between `(x - 1, y)` and `(x, y)`): search up & down
    if (e.g > 0.5) {
        var d_up: i32 = 0;
        for (var i: i32 = 1; i <= max_steps; i = i + 1) {
            if (load_edges(p + vec2<i32>(0, -i), max_c).g > 0.5) {
                d_up = i;
            } else {
                break;
            }
        }
        var d_down: i32 = 0;
        for (var i: i32 = 1; i <= max_steps; i = i + 1) {
            if (load_edges(p + vec2<i32>(0, i), max_c).g > 0.5) {
                d_down = i;
            } else {
                break;
            }
        }

        let y_u = p.y - d_up;
        let y_d = p.y + d_down + 1;
        let c1_left = load_edges(vec2<i32>(p.x - 1, y_u), max_c).r > 0.5;
        let c1_right = load_edges(vec2<i32>(p.x, y_u), max_c).r > 0.5;
        let c2_left = load_edges(vec2<i32>(p.x - 1, y_d), max_c).r > 0.5;
        let c2_right = load_edges(vec2<i32>(p.x, y_d), max_c).r > 0.5;

        var area = smaa_trapezoid_area(
            f32(d_up),
            f32(d_down),
            c1_left,
            c1_right,
            c2_left,
            c2_right,
        );

        if (d_up == 0 && (c1_left && c1_right)) {
            area = area * (1.0 - corner_round);
        }
        if (d_down == 0 && (c2_left && c2_right)) {
            area = area * (1.0 - corner_round);
        }
        // Crossing into the left side (`area.x`) means pixel `(x - 1, y)` receives right color (`weights.a`);
        // crossing into the right side (`area.y`) means pixel `(x, y)` receives left color (`weights.b`).
        weights.b = area.y; // blend `(x, y)` toward `(x - 1, y)`
        weights.a = area.x; // blend `(x - 1, y)` toward `(x, y)`
    }

    textureStore(weights_out, p, weights);
}
