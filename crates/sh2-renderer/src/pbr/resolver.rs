//! 3-tier `PbrMaterialResolver` (`native-upgrade`, `SH2-511`):
//!
//! 1. **Tier 1 (Explicit Sidecars):** Optional `mods/sh2_pbr_materials/manifest.json` overrides and
//!    sidecar texture paths (`normal`, `roughness`, `metallic`, `emissive`), gracefully absent if
//!    the directory does not exist.
//! 2. **Tier 2 (Deterministic Heuristics):** Derived strictly from retail `MapMaterial.{mode,
//!    specularity}` (`sh2pc.exe` `FUN_005b3e50` `0x005b3e50`, `FUN_005b2d40` `0x005b2d40`,
//!    `FUN_005b6300`), optional `emissive_rules.json` practical fixture rules (lamps, fluorescents,
//!    TVs, exit signs, red save squares), `mode == 3` halogen fixtures, and eligible 4K normal maps.
//! 3. **Tier 3 (Safe Matte Fallback):** Dielectric matte (`roughness = 0.85`, `metallic = 0.0`,
//!    `F0 = 0.04`, per `docs/12_NATIVE_PATH_TRACING_INVESTIGATION.md` §2.2).

use std::path::{Path, PathBuf};

use sh2_assets::formats::map::MapMaterial;

use super::atlas::MapUvAtlasLayout;
use super::types::{
    blinn_phong_power_to_ggx_roughness, EmissiveFixtureRule, PbrMaterialOverride, PbrMaterialTier,
    PbrSidecarManifest, PbrSidecarTextures, ResolvedPbrMaterial, DEFAULT_DIELECTRIC_F0,
    DEFAULT_MATTE_METALLIC, DEFAULT_MATTE_ROUGHNESS, MIN_PBR_ROUGHNESS,
};

/// Default subdirectory under `mods/` searched for Tier 1 PBR sidecar packs (`SH2-511`).
pub const PBR_SIDECAR_DIR_NAME: &str = "sh2_pbr_materials";

/// Default manifest JSON filename inside `mods/sh2_pbr_materials/`.
pub const PBR_SIDECAR_MANIFEST_NAME: &str = "manifest.json";

/// Optional standalone emissive rules filename inside `mods/sh2_pbr_materials/`.
pub const PBR_EMISSIVE_RULES_NAME: &str = "emissive_rules.json";

/// `SH2-231` Native Path Tracing foundation API: 3-tier PBR material resolver consumable by raster
/// PBR and Native Path Tracing without re-implementing `.map` material heuristics.
#[derive(Debug, Clone, Default)]
pub struct PbrMaterialResolver {
    base_dir: Option<PathBuf>,
    manifest: PbrSidecarManifest,
}

impl PbrMaterialResolver {
    /// Creates an empty resolver with no Tier 1 sidecars (uses Tier 2 heuristics & Tier 3 fallback).
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Creates a resolver from an in-memory [`PbrSidecarManifest`] and optional asset root.
    #[must_use]
    pub fn from_manifest(manifest: PbrSidecarManifest, base_dir: Option<PathBuf>) -> Self {
        Self { base_dir, manifest }
    }

    /// Loads optional Tier 1 overrides from `<mods_dir>/sh2_pbr_materials/` (`manifest.json` and
    /// optional `emissive_rules.json`).
    ///
    /// Gracefully returns an empty Tier-2/3 resolver when the directory or files are absent or
    /// unreadable (zero panics, zero hard failures).
    #[must_use]
    pub fn from_mods_dir(mods_dir: &Path) -> Self {
        let sidecar_dir = mods_dir.join(PBR_SIDECAR_DIR_NAME);
        if !sidecar_dir.is_dir() {
            return Self::empty();
        }
        let manifest_path = sidecar_dir.join(PBR_SIDECAR_MANIFEST_NAME);
        let mut manifest = std::fs::read_to_string(&manifest_path)
            .ok()
            .and_then(
                |raw| match serde_json::from_str::<PbrSidecarManifest>(&raw) {
                    Ok(m) => Some(m),
                    Err(err) => {
                        tracing::warn!(
                            "[PBR] Failed to parse sidecar manifest {:?}: {err}",
                            manifest_path
                        );
                        None
                    }
                },
            )
            .unwrap_or_default();

        let emissive_path = sidecar_dir.join(PBR_EMISSIVE_RULES_NAME);
        if let Ok(raw) = std::fs::read_to_string(&emissive_path) {
            match serde_json::from_str::<Vec<EmissiveFixtureRule>>(&raw) {
                Ok(rules) => manifest.emissive_rules.extend(rules),
                Err(err) => {
                    tracing::warn!(
                        "[PBR] Failed to parse emissive rules {:?}: {err}",
                        emissive_path
                    );
                }
            }
        }

        Self {
            base_dir: Some(sidecar_dir),
            manifest,
        }
    }

    /// Number of loaded Tier 1 material overrides.
    #[inline]
    #[must_use]
    pub fn override_count(&self) -> usize {
        self.manifest.materials.len()
    }

    /// Number of loaded emissive fixture rules.
    #[inline]
    #[must_use]
    pub fn emissive_rule_count(&self) -> usize {
        self.manifest.emissive_rules.len()
    }

    /// Resolves a retail [`MapMaterial`] through Tier 1 -> Tier 2 -> Tier 3 (`SH2-511`).
    ///
    /// Preserves raw `c26` (`MapMaterial::diffuse_rgba_f32()`) strictly for modes `{1, 2, 6}`
    /// (`sh2pc.exe` `FUN_005b2d40` `0x005b2d40`, `VS[5]`/`VS[7]`) separate from baked per-vertex
    /// radiance `v5` (`modes 3, 4, 5, 7`, `VS[2/4/6/8]`).
    #[must_use]
    pub fn resolve_map_material(
        &self,
        room_name: &str,
        material_index: usize,
        material: &MapMaterial,
        uv_layout: MapUvAtlasLayout,
        has_4k_normal_map: bool,
    ) -> ResolvedPbrMaterial {
        let texture_id = u32::from(material.texture_id);
        let shader_mode = (material.mode & 0xff) as u8;
        let uses_c26_tint = material.uses_diffuse_color_constant();
        let uses_baked_vertex_radiance = matches!(shader_mode, 3 | 4 | 5 | 7);
        let base_color_tint = if uses_c26_tint {
            material.diffuse_rgba_f32()
        } else {
            [1.0, 1.0, 1.0, 1.0]
        };
        let eligible_normal = has_4k_normal_map && !uv_layout.suppresses_whole_atlas_normal();

        let mut out = ResolvedPbrMaterial {
            tier: PbrMaterialTier::MatteFallback,
            texture_id,
            shader_mode,
            base_color_tint,
            uses_c26_tint,
            uses_baked_vertex_radiance,
            is_untextured: material.is_untextured(),
            specularity_raw: material.specularity,
            roughness: DEFAULT_MATTE_ROUGHNESS,
            metallic: DEFAULT_MATTE_METALLIC,
            f0: DEFAULT_DIELECTRIC_F0,
            emissive_rgb: [0.0, 0.0, 0.0],
            emissive_strength: 0.0,
            has_4k_normal_map: eligible_normal,
            roughness_from_normal_alpha: eligible_normal,
            uv_layout,
            sidecar_textures: PbrSidecarTextures::default(),
        };

        // Tier 1: Most specific explicit override wins.
        if let Some(ov) = self.find_best_override(room_name, material_index, texture_id) {
            out.tier = PbrMaterialTier::SidecarOverride;
            if let Some(r) = ov.roughness {
                out.roughness = r.clamp(MIN_PBR_ROUGHNESS, 1.0);
                out.roughness_from_normal_alpha = false;
            }
            if let Some(m) = ov.metallic {
                out.metallic = m.clamp(0.0, 1.0);
            }
            if let Some(f0) = ov.f0 {
                out.f0 = f0.clamp(0.0, 1.0);
            }
            if let Some(rgb) = ov.emissive_rgb {
                out.emissive_rgb = rgb;
                out.emissive_strength = ov.emissive_strength.unwrap_or(1.0).max(0.0);
            } else if let Some(s) = ov.emissive_strength {
                // Preserve Tier 2 emissive RGB (explicit rule or `mode == 3` halogen fixture) when
                // a Tier 1 override scales `emissive_strength` without replacing `emissive_rgb`.
                if let Some(rule) =
                    self.find_best_emissive_rule(room_name, material_index, texture_id, shader_mode)
                {
                    out.emissive_rgb = rule.emissive_rgb;
                } else if shader_mode == 3 {
                    out.emissive_rgb = [1.0, 1.0, 1.0];
                }
                out.emissive_strength = s.max(0.0);
            }
            out.sidecar_textures = self.resolve_sidecar_paths(&ov.textures);
            if out.sidecar_textures.roughness.is_some() {
                out.roughness_from_normal_alpha = false;
            }
            if out.sidecar_textures.normal.is_some() {
                out.has_4k_normal_map = true;
            }
            return out;
        }

        // Tier 2: Deterministic heuristics from retail `MapMaterial.{mode, specularity}` and
        // explicit emissive fixture rules.
        let mut hit_heuristic = false;

        // `sh2pc.exe` `FUN_005b3e50` (`0x005b3e50`): across all 376 retail `data/bg/**/*.map`
        // files (3,864 materials), `mode & 0xff == 2` is the sole mode with `specularity != 0.0`
        // (252 / 252). Convert Blinn-Phong exponent to GGX perceptual roughness analytically.
        if shader_mode == 2 && material.specularity.is_finite() && material.specularity > 0.0 {
            out.roughness = blinn_phong_power_to_ggx_roughness(material.specularity);
            out.roughness_from_normal_alpha = eligible_normal;
            hit_heuristic = true;
        }

        // Emissive fixture rules (lamps, fluorescents, TVs, exit signs, red save squares).
        if let Some(rule) =
            self.find_best_emissive_rule(room_name, material_index, texture_id, shader_mode)
        {
            out.emissive_rgb = rule.emissive_rgb;
            out.emissive_strength = rule.emissive_strength.max(0.0);
            hit_heuristic = true;
        } else if shader_mode == 3 {
            // `sh2pc.exe` `FUN_005b2d40` (`0x005b2d40`): `mode & 0xff == 3` (`VS[2]`/`VS[4]`)
            // covers the 12 unlit halogen/practical fixture materials across retail `data/bg/`.
            out.emissive_rgb = [1.0, 1.0, 1.0];
            out.emissive_strength = 1.0;
            hit_heuristic = true;
        }

        if eligible_normal {
            hit_heuristic = true;
        }

        if hit_heuristic {
            out.tier = PbrMaterialTier::HeuristicSynthesis;
        }

        out
    }

    fn find_best_override(
        &self,
        room_name: &str,
        material_index: usize,
        texture_id: u32,
    ) -> Option<&PbrMaterialOverride> {
        let mut best: Option<(u8, &PbrMaterialOverride)> = None;
        for ov in &self.manifest.materials {
            if let Some(ref r) = ov.room {
                if !room_matches(room_name, r) {
                    continue;
                }
            }
            if let Some(mi) = ov.material_index {
                if mi != material_index {
                    continue;
                }
            }
            if let Some(tid) = ov.texture_id {
                if tid != texture_id {
                    continue;
                }
            }
            // Reject empty wildcard rules that match nothing specifically.
            if ov.room.is_none() && ov.material_index.is_none() && ov.texture_id.is_none() {
                continue;
            }
            let score = (u8::from(ov.room.is_some()) << 2)
                | (u8::from(ov.material_index.is_some()) << 1)
                | u8::from(ov.texture_id.is_some());
            if best.is_none_or(|(best_score, _)| score > best_score) {
                best = Some((score, ov));
            }
        }
        best.map(|(_, ov)| ov)
    }

    fn find_best_emissive_rule(
        &self,
        room_name: &str,
        material_index: usize,
        texture_id: u32,
        shader_mode: u8,
    ) -> Option<&EmissiveFixtureRule> {
        let mut best: Option<(u8, &EmissiveFixtureRule)> = None;
        for rule in &self.manifest.emissive_rules {
            if let Some(ref r) = rule.room {
                if !room_matches(room_name, r) {
                    continue;
                }
            }
            if let Some(mi) = rule.material_index {
                if mi != material_index {
                    continue;
                }
            }
            if let Some(tid) = rule.texture_id {
                if tid != texture_id {
                    continue;
                }
            }
            if let Some(m) = rule.shader_mode {
                if m != shader_mode {
                    continue;
                }
            }
            if rule.room.is_none()
                && rule.material_index.is_none()
                && rule.texture_id.is_none()
                && rule.shader_mode.is_none()
            {
                continue;
            }
            let score = (u8::from(rule.room.is_some()) << 3)
                | (u8::from(rule.material_index.is_some()) << 2)
                | (u8::from(rule.texture_id.is_some()) << 1)
                | u8::from(rule.shader_mode.is_some());
            if best.is_none_or(|(best_score, _)| score > best_score) {
                best = Some((score, rule));
            }
        }
        best.map(|(_, rule)| rule)
    }

    fn resolve_sidecar_paths(&self, tex: &PbrSidecarTextures) -> PbrSidecarTextures {
        let resolve = |p: &Option<PathBuf>| -> Option<PathBuf> {
            let path = p.as_ref()?;
            if path.is_absolute() {
                Some(path.clone())
            } else if let Some(ref base) = self.base_dir {
                Some(base.join(path))
            } else {
                Some(path.clone())
            }
        };
        PbrSidecarTextures {
            normal: resolve(&tex.normal),
            roughness: resolve(&tex.roughness),
            metallic: resolve(&tex.metallic),
            emissive: resolve(&tex.emissive),
        }
    }
}

/// Case-insensitive room match accepting either an exact room stem (`"er01"`) or an area prefix
/// (`"er"` matching `"er01"`).
fn room_matches(room_name: &str, pattern: &str) -> bool {
    let file_name = room_name.rsplit(['/', '\\']).next().unwrap_or(room_name);
    let stem = file_name
        .strip_suffix(".map")
        .or_else(|| file_name.strip_suffix(".MAP"))
        .unwrap_or(file_name);
    let pat = pattern.trim();
    if pat.is_empty() {
        return false;
    }
    stem.eq_ignore_ascii_case(pat)
        || (pat.chars().all(|c| c.is_ascii_alphabetic())
            && stem.len() > pat.len()
            && stem
                .get(..pat.len())
                .is_some_and(|prefix| prefix.eq_ignore_ascii_case(pat)))
}
