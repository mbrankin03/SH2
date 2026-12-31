//! Shared types and physical constants for the 3-tier `native-upgrade` PBR material resolver
//! (`SH2-511`, consumed by raster PBR and future `SH2-231` Native Path Tracing).
//!
//! No direct PS2/PC binary PBR counterpart exists; touchpoints with `.map` material fields are
//! verified 1:1 against `sh2pc.exe` `FUN_005b3e50` (`0x005b3e50`, `sh2pc_005b0000.c:1709`),
//! `FUN_005b2d40` (`0x005b2d40`), `FUN_00479da0` (`0x00479da0`), and `FUN_0047a420` (`0x0047a420`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::atlas::MapUvAtlasLayout;

/// Safe dielectric matte fallback roughness (`native-upgrade`,
/// `docs/12_NATIVE_PATH_TRACING_INVESTIGATION.md` §2.2, `SH2-511` Tier 3 specification; no PS2/PC
/// binary counterpart).
pub const DEFAULT_MATTE_ROUGHNESS: f32 = 0.85;

/// Safe dielectric matte fallback metallic factor (`native-upgrade`,
/// `docs/12_NATIVE_PATH_TRACING_INVESTIGATION.md` §2.2, `SH2-511` Tier 3 specification; no PS2/PC
/// binary counterpart).
pub const DEFAULT_MATTE_METALLIC: f32 = 0.0;

/// Safe dielectric specular reflectance at normal incidence `F0` (`native-upgrade`, 4% standard
/// dielectric, `docs/12_NATIVE_PATH_TRACING_INVESTIGATION.md` §2.2, `SH2-511` Tier 3
/// specification; no PS2/PC binary counterpart).
pub const DEFAULT_DIELECTRIC_F0: f32 = 0.04;

/// Minimum physically valid GGX perceptual roughness clamp (`native-upgrade`, avoids Dirac delta
/// division-by-zero in GGX NDF `(a^2)^2`).
pub const MIN_PBR_ROUGHNESS: f32 = 0.04;

/// Which resolution tier produced a [`ResolvedPbrMaterial`] (`SH2-511`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PbrMaterialTier {
    /// **Tier 1:** Explicit PBR sidecar manifest override (`mods/sh2_pbr_materials/`).
    SidecarOverride,
    /// **Tier 2:** Deterministic heuristic synthesis from retail `MapMaterial.{mode, specularity}`,
    /// emissive fixture rules, or bound 4K normal+roughness pack presence.
    HeuristicSynthesis,
    /// **Tier 3:** Safe matte dielectric fallback (`roughness = 0.85`, `metallic = 0.0`, `F0 = 0.04`).
    MatteFallback,
}

/// Optional sidecar texture paths loaded from `mods/sh2_pbr_materials/` (`SH2-511` Tier 1).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PbrSidecarTextures {
    /// Optional tangent-space normal map path.
    #[serde(default)]
    pub normal: Option<PathBuf>,
    /// Optional linear roughness map path.
    #[serde(default)]
    pub roughness: Option<PathBuf>,
    /// Optional metallic mask path.
    #[serde(default)]
    pub metallic: Option<PathBuf>,
    /// Optional emissive RGB mask path.
    #[serde(default)]
    pub emissive: Option<PathBuf>,
}

/// Explicit per-material override record inside `mods/sh2_pbr_materials/manifest.json` (`SH2-511`).
///
/// Specificity order: `(room + material_index)` > `(room + texture_id)` > `(texture_id)` > `(material_index)`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PbrMaterialOverride {
    /// Optional room stem filter (case-insensitive, e.g. `"er01"` or `"ap92"`).
    #[serde(default)]
    pub room: Option<String>,
    /// Optional material table index filter inside `MapFile::materials`.
    #[serde(default)]
    pub material_index: Option<usize>,
    /// Optional retail `.map` texture ID (`MapMaterial::texture_id`).
    #[serde(default)]
    pub texture_id: Option<u32>,
    /// Optional scalar perceptual roughness override (`[0.04, 1.0]`).
    #[serde(default)]
    pub roughness: Option<f32>,
    /// Optional scalar metallic override (`[0.0, 1.0]`).
    #[serde(default)]
    pub metallic: Option<f32>,
    /// Optional dielectric/conductor base reflectance `F0` override (`[0.0, 1.0]`).
    #[serde(default)]
    pub f0: Option<f32>,
    /// Optional emissive RGB radiance override (linear `[0.0, 1.0+]`).
    #[serde(default)]
    pub emissive_rgb: Option<[f32; 3]>,
    /// Optional emissive radiance scale multiplier (`>= 0.0`).
    #[serde(default)]
    pub emissive_strength: Option<f32>,
    /// Optional sidecar texture paths relative to `mods/sh2_pbr_materials/`.
    #[serde(default)]
    pub textures: PbrSidecarTextures,
}

/// Rule tagging unlit/practical fixtures (lamps, fluorescents, TVs, exit signs, red save squares)
/// as emissive emitters for Tier 2 synthesis and `SH2-231` Native Path Tracing (`SH2-511`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct EmissiveFixtureRule {
    /// Optional human-readable fixture label (e.g. `"red_save_square"`, `"fluorescent_tube"`).
    #[serde(default)]
    pub label: String,
    /// Optional room stem or prefix match (case-insensitive, e.g. `"er01"` or `"hp"`).
    #[serde(default)]
    pub room: Option<String>,
    /// Optional exact `MapFile::materials` index match.
    #[serde(default)]
    pub material_index: Option<usize>,
    /// Optional exact `MapMaterial::texture_id` match.
    #[serde(default)]
    pub texture_id: Option<u32>,
    /// Optional low-byte shader mode match (`MapMaterial::mode & 0xff`, e.g. `0` or `3`).
    #[serde(default)]
    pub shader_mode: Option<u8>,
    /// Emissive linear RGB color.
    pub emissive_rgb: [f32; 3],
    /// Emissive intensity multiplier (`>= 0.0`).
    #[serde(default = "default_emissive_strength")]
    pub emissive_strength: f32,
}

const fn default_emissive_strength() -> f32 {
    1.0
}

/// Root JSON manifest schema stored at `mods/sh2_pbr_materials/manifest.json` (`SH2-511`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PbrSidecarManifest {
    /// Schema version (`1`).
    #[serde(default = "default_manifest_version")]
    pub version: u32,
    /// Tier 1 explicit material overrides.
    #[serde(default)]
    pub materials: Vec<PbrMaterialOverride>,
    /// Tier 2 emissive fixture rules (merged with optional `emissive_rules.json`).
    #[serde(default)]
    pub emissive_rules: Vec<EmissiveFixtureRule>,
}

const fn default_manifest_version() -> u32 {
    1
}

/// Canonical resolved PBR material properties ready for raster PBR and `SH2-231` Native Path
/// Tracing without duplicating `.map` heuristics (`SH2-511`).
///
/// Separates retail `MapMaterial::diffuse_rgba_f32()` (`c26`, used strictly by modes `{1, 2, 6}`)
/// from baked per-vertex radiance `v5` (used by modes `{3, 4, 5, 7}`) matching `sh2pc.exe`
/// `FUN_005b2d40` (`0x005b2d40`) and `VS[1..8]` (`0x008ef230..0x008efb68`).
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedPbrMaterial {
    /// Resolution tier that produced the final properties.
    pub tier: PbrMaterialTier,
    /// Source retail `.map` texture identifier (`0` = untextured, `FUN_005b3e50` `0x005b3e50`).
    pub texture_id: u32,
    /// Low byte of `MapMaterial::mode` (`mode & 0xff`, `FUN_005b2d40` `0x005b2d40`).
    pub shader_mode: u8,
    /// Unbaked `c26` diffuse tint (`MapMaterial::diffuse_rgba_f32()`) for modes `{1, 2, 6}`, or
    /// `[1.0, 1.0, 1.0, 1.0]` for modes `{0, 3, 4, 5, 7}` which ignore `c26` (`VS[1..4, 6, 8]`).
    pub base_color_tint: [f32; 4],
    /// `true` when `shader_mode` is in `{1, 2, 6}` (`VS[5]`/`VS[7]` multiplies by `c26`).
    pub uses_c26_tint: bool,
    /// `true` when `shader_mode` is in `{3, 4, 5, 7}` (`VS[2/4/6/8]` reads per-vertex `v5`).
    pub uses_baked_vertex_radiance: bool,
    /// `true` when `texture_id == 0` (`SetTexture(0, NULL)` in `FUN_005b4940` `0x005b4940`).
    pub is_untextured: bool,
    /// Raw retail `MapMaterial::specularity` exponent (`FUN_005b3e50` `0x005b3e50`, `FUN_005b6300`).
    pub specularity_raw: f32,
    /// Resolved GGX perceptual roughness in `[MIN_PBR_ROUGHNESS, 1.0]`.
    pub roughness: f32,
    /// Resolved metallic factor in `[0.0, 1.0]`.
    pub metallic: f32,
    /// Resolved Fresnel reflectance at normal incidence `F0` in `[0.0, 1.0]`.
    pub f0: f32,
    /// Emissive linear RGB color (`[0.0; 3]` for non-emissive surfaces).
    pub emissive_rgb: [f32; 3],
    /// Emissive radiance multiplier (`0.0` for non-emissive surfaces).
    pub emissive_strength: f32,
    /// `true` when a 4K PBR normal+roughness texture is eligible and bound for this material.
    pub has_4k_normal_map: bool,
    /// `true` when the bound 4K normal+roughness map's alpha channel carries per-texel roughness.
    pub roughness_from_normal_alpha: bool,
    /// UV island classification controlling whole-atlas normal map eligibility (`SH2-361`, `SH2-511`).
    pub uv_layout: MapUvAtlasLayout,
    /// Optional Tier 1 sidecar texture paths (all `None` for Tier 2/3).
    pub sidecar_textures: PbrSidecarTextures,
}

/// Decoupled `c26` diffuse tint vs. baked per-vertex `v5` radiance returned by
/// [`super::decouple_map_vertex_lighting`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MapVertexLightingTerms {
    /// Material `c26` diffuse tint applied to modes `{1, 2, 6}` (`[1.0; 3]` for modes `{0, 3, 4, 5, 7}`).
    pub c26_tint_rgb: [f32; 3],
    /// Per-vertex baked radiance `v5` (zeroed on modes `{4, 5, 7}` when decoupled mode is enabled).
    pub baked_vertex_radiance_rgb: [f32; 3],
}

/// Converts a Blinn-Phong specular power exponent (`MapMaterial::specularity`, `sh2pc.exe`
/// `FUN_005b3e50` `0x005b3e50` / `FUN_005b6300` `0x005b6300`, `sh2pc_005b0000.c:3250`) into GGX
/// perceptual roughness via the standard Walter et al. (2007) / Trowbridge-Reitz lobe equivalence:
/// `alpha = sqrt(2.0 / (s + 2.0))`, `roughness = sqrt(alpha) = (2.0 / (s + 2.0))^0.25`.
///
/// Clamps non-zero exponents to `[1.0, 300.0]` matching `FUN_005b6300` (`< 1.0 -> DAT_01f5f170`,
/// `>= 300.0 -> DAT_01f5f1ec`).
#[must_use]
#[inline]
pub fn blinn_phong_power_to_ggx_roughness(specularity: f32) -> f32 {
    if !specularity.is_finite() || specularity <= 0.0 {
        return DEFAULT_MATTE_ROUGHNESS;
    }
    let clamped_s = specularity.clamp(1.0, 300.0);
    let alpha_sq = 2.0 / (clamped_s + 2.0);
    alpha_sq.sqrt().sqrt().clamp(MIN_PBR_ROUGHNESS, 1.0)
}
