//! 3-tier `native-upgrade` PBR material resolution, `.map` UV-island atlas classification, and
//! baked vertex-lighting decoupling helpers (`SH2-511`, foundation for `SH2-231` Native Path
//! Tracing).
//!
//! Strictly lives outside `sh2-assets` so binary parsers remain pure. Strict `Ps2Authentic` and
//! `Sh2ee` baselines never bind resolved PBR normal maps or enable vertex-lighting decoupling.

mod atlas;
mod resolver;
mod types;

#[cfg(test)]
mod tests;

pub use atlas::{
    clamp_uv_to_subrect_inset, classify_map_texture_uv_layout, MapTextureUvAnalysis,
    MapUvAtlasLayout, UvSubRect, UV_CONNECTIVITY_QUANT,
};
pub use resolver::{
    PbrMaterialResolver, PBR_EMISSIVE_RULES_NAME, PBR_SIDECAR_DIR_NAME, PBR_SIDECAR_MANIFEST_NAME,
};
pub use types::{
    blinn_phong_power_to_ggx_roughness, EmissiveFixtureRule, MapVertexLightingTerms,
    PbrMaterialOverride, PbrMaterialTier, PbrSidecarManifest, PbrSidecarTextures,
    ResolvedPbrMaterial, DEFAULT_DIELECTRIC_F0, DEFAULT_MATTE_METALLIC, DEFAULT_MATTE_ROUGHNESS,
    MIN_PBR_ROUGHNESS,
};

/// Separates retail `.map` material diffuse constant `c26` from baked per-vertex radiance `v5`
/// (`sh2pc.exe` `FUN_005b2d40` `0x005b2d40`, `FUN_00479da0` `0x00479da0`, `VS[1..8]`
/// `0x008ef230..0x008efb68`) without changing the 52-byte `MapVertex` layout (`SH2-511`).
///
/// `SH2-231` Native Path Tracing foundation API; matches `geometry.wgsl`'s `decouple_baked_v5`
/// path (`spotlight.char_light_flags.w > 0.5`, leaving `.z` free for `SH2-513`):
/// - Modes `{1, 2, 6}` (`VS[5]`/`VS[7]`): preserve exact `material_c26_rgb` (`c26`). Across all 376
///   retail `data/bg/**/*.map` files, `v5` is `[255, 255, 255]` on 100% of mode `{1, 2, 6}`
///   vertices (`0 / 37,722,825` non-white), so `MapVertex.color` carries pure `c26`.
/// - Modes `{4, 5, 7}` (`VS[6]`/`VS[8]`): ignore `c26` (`[1.0; 3]`); bypass baked per-vertex
///   radiance `v5` (`[0.0; 3]`) when `decouple_baked_v5` is `true`, otherwise preserve `vertex_rgb`.
/// - Mode `0` (`VS[1]`/`VS[3]`): unlit fullbright (`[1.0; 3]`, `[1.0; 3]`).
/// - Mode `3` (`VS[2]`/`VS[4]`): unlit vertex color (`[1.0; 3]`, `vertex_rgb`).
#[must_use]
pub const fn decouple_map_vertex_lighting(
    shader_mode: u32,
    vertex_rgb: [f32; 3],
    material_c26_rgb: [f32; 3],
    decouple_baked_v5: bool,
) -> MapVertexLightingTerms {
    let base_mode = shader_mode & 0xff;
    match base_mode {
        0 => MapVertexLightingTerms {
            c26_tint_rgb: [1.0, 1.0, 1.0],
            baked_vertex_radiance_rgb: [1.0, 1.0, 1.0],
        },
        3 => MapVertexLightingTerms {
            c26_tint_rgb: [1.0, 1.0, 1.0],
            baked_vertex_radiance_rgb: vertex_rgb,
        },
        1 | 2 | 6 => MapVertexLightingTerms {
            c26_tint_rgb: material_c26_rgb,
            baked_vertex_radiance_rgb: [1.0, 1.0, 1.0],
        },
        _ => MapVertexLightingTerms {
            c26_tint_rgb: [1.0, 1.0, 1.0],
            baked_vertex_radiance_rgb: if decouple_baked_v5 {
                [0.0, 0.0, 0.0]
            } else {
                vertex_rgb
            },
        },
    }
}
