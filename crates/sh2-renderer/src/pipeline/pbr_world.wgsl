// `native-upgrade` world PBR normal-perturbation & Toksvig-style specular roughness AA helpers
// (`SH2-470`). Strictly inactive in Vanilla PS2 / SH2:EE where `default_normal_view` binds
// `[128, 128, 255, 255]` and `has_pbr_normal == false`.
const PBR_WORLD_NORMAL_XY_SCALE: f32 = 1.5;
const PBR_WORLD_SPEC_STRENGTH: f32 = 0.65;
// Normal-variance Toksvig specular AA tuning (`native-upgrade`, Toksvig 2005 / Kaplanyan & Hill
// 2016; no PS2 counterpart). Inactive whenever `has_pbr_normal == false`.
const PBR_SPEC_AA_STRENGTH: f32 = 0.75;
const PBR_SPEC_AA_MAX_VARIANCE: f32 = 1.0;

struct SpecularAaResult {
    shininess: f32,
    weight_scale: f32,
};

// Screen-space cotangent frame (`dpdx`/`dpdy`) tangent-space normal perturbation for optional
// 4K PBR normal+roughness packs (`WorldTextureQuality::Ai4kMaster` / `Ai4kNeuralPbr`).
// Inactive in strict 1:1 Vanilla PS2 / SH2:EE (which bind the 1x1 neutral `[128,128,255,255]` map).
fn perturb_normal_cotangent(
    geom_norm: vec3<f32>,
    dp1: vec3<f32>,
    dp2: vec3<f32>,
    duv1: vec2<f32>,
    duv2: vec2<f32>,
    n_rgb: vec3<f32>,
) -> vec3<f32> {
    let dp2perp = cross(dp2, geom_norm);
    let dp1perp = cross(geom_norm, dp1);
    let t = dp2perp * duv1.x + dp1perp * duv2.x;
    let b = dp2perp * duv1.y + dp1perp * duv2.y;
    let invmax_sq = max(dot(t, t), dot(b, b));
    if (invmax_sq < 1e-10) {
        return geom_norm;
    }
    let invmax = inverseSqrt(invmax_sq);
    let tn = normalize(vec3<f32>(
        (n_rgb.x * 2.0 - 1.0) * PBR_WORLD_NORMAL_XY_SCALE,
        (n_rgb.y * 2.0 - 1.0) * PBR_WORLD_NORMAL_XY_SCALE,
        max(n_rgb.z * 2.0 - 1.0, 0.05),
    ));
    return normalize(t * (invmax * tn.x) + b * (invmax * tn.y) + geom_norm * tn.z);
}

// Toksvig-style normal-variance specular roughness anti-aliasing using screen-space derivatives
// (`dpdx(norm)` / `dpdy(norm)`) computed in uniform control flow before any fragment discard.
// Flat surfaces (`variance == 0`) keep exact `base_shininess` and `weight_scale = 1.0`; sub-pixel
// grates, blinds, and noisy 4K Sobel normals broaden the Blinn-Phong lobe and conserve peak energy
// via `(s' + 2) / (s + 2)` to suppress specular moire and temporal shimmer.
fn apply_toksvig_specular_aa(
    base_shininess: f32,
    norm_dx: vec3<f32>,
    norm_dy: vec3<f32>,
) -> SpecularAaResult {
    let variance = clamp(
        0.5 * (dot(norm_dx, norm_dx) + dot(norm_dy, norm_dy)),
        0.0,
        PBR_SPEC_AA_MAX_VARIANCE,
    );
    let aa_shininess = base_shininess / (1.0 + base_shininess * variance * PBR_SPEC_AA_STRENGTH);
    let weight_scale = (aa_shininess + 2.0) / (base_shininess + 2.0);
    return SpecularAaResult(aa_shininess, weight_scale);
}
