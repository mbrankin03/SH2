//! 4K AI Master texture pack overrides, quality-tier texture loading, and cutout alpha sanitization.

use super::container::decode_texture_bytes;
use super::zip_archive::{
    read_raw_texture_bytes_from_stored_zip, read_relative_texture_from_stored_zip,
    read_texture_from_stored_zip,
};
use super::{DecodedTexture, TextureLoader};
use crate::error::AssetError;
use crate::formats::dxt::{
    parse_dds_precompressed, parse_dds_precompressed_level0, PrecompressedDds,
};
use std::fs;
use std::path::Path;

pub(super) mod gutter_repair;
mod map_overrides;
impl TextureLoader {
    fn load_4k_override_dds_from_root(
        &self,
        root: &Path,
        sub: &str,
        tex_id: u32,
        zip_candidates: &[&str],
        level0_only: bool,
    ) -> Option<PrecompressedDds> {
        let parse_dds = |bytes: &[u8]| {
            if level0_only {
                parse_dds_precompressed_level0(bytes)
            } else {
                parse_dds_precompressed(bytes)
            }
        };
        let rel_key = format!("{sub}/{tex_id}");
        if root.is_dir() {
            let p = root.join(sub).join(format!("{tex_id}.dds"));
            if p.is_file() {
                if let Ok(bytes) = fs::read(&p) {
                    if let Ok(dds) = parse_dds(&bytes) {
                        return Some(dds);
                    }
                }
            }
            for zip_name in zip_candidates {
                let nested_zip = root.join(zip_name);
                if nested_zip.is_file() {
                    if let Some((entry_name, bytes)) =
                        read_raw_texture_bytes_from_stored_zip(&nested_zip, &rel_key)
                    {
                        if entry_name.ends_with(".dds") {
                            if let Ok(dds) = parse_dds(&bytes) {
                                return Some(dds);
                            }
                        }
                    }
                }
            }
        }
        if root.is_file() && root.extension().is_some_and(|e| e == "zip") {
            if let Some((entry_name, bytes)) =
                read_raw_texture_bytes_from_stored_zip(root, &rel_key)
            {
                if entry_name.ends_with(".dds") {
                    if let Ok(dds) = parse_dds(&bytes) {
                        return Some(dds);
                    }
                }
            }
        }
        None
    }

    fn load_4k_override_from_root(
        &self,
        root: &Path,
        sub: &str,
        tex_id: u32,
        zip_candidates: &[&str],
    ) -> Option<DecodedTexture> {
        // 1. If `root` is a directory, check extracted files `<root>/<sub>/<tex_id>.{dds,png}` first
        if root.is_dir() {
            for ext in ["dds", "png"] {
                let p = root.join(sub).join(format!("{tex_id}.{ext}"));
                if p.is_file() {
                    if let Ok(bytes) = fs::read(&p) {
                        if let Ok(decoded) = decode_texture_bytes(&bytes, &p) {
                            return Some(decoded);
                        }
                    }
                }
            }
            for zip_name in zip_candidates {
                let nested_zip = root.join(zip_name);
                if nested_zip.is_file() {
                    if let Some(dec) = read_texture_from_stored_zip(&nested_zip, sub, tex_id) {
                        return Some(dec);
                    }
                }
            }
        }

        // 2. If `root` itself is a `.zip` archive, read directly from it
        if root.is_file() && root.extension().is_some_and(|e| e == "zip") {
            if let Some(dec) = read_texture_from_stored_zip(root, sub, tex_id) {
                return Some(dec);
            }
        }

        None
    }

    fn load_4k_override_dds_from_sub(
        &self,
        sub: &str,
        tex_id: u32,
        level0_only: bool,
    ) -> Option<PrecompressedDds> {
        let root = self.ai_4k_dir.as_ref()?;
        let zip_candidates: &[&str] = if sub == "normal" {
            &["sh2_4k_normals_sobel.zip", "sh2_4k_normals.zip"]
        } else {
            &["sh2_4k_albedo.zip", "sh2_4k_textures.zip"]
        };
        self.load_4k_override_dds_from_root(root, sub, tex_id, zip_candidates, level0_only)
    }

    fn load_4k_override_from_sub(&self, sub: &str, tex_id: u32) -> Option<DecodedTexture> {
        let root = self.ai_4k_dir.as_ref()?;
        let zip_candidates: &[&str] = if sub == "normal" {
            &["sh2_4k_normals_sobel.zip", "sh2_4k_normals.zip"]
        } else {
            &["sh2_4k_albedo.zip", "sh2_4k_textures.zip"]
        };
        self.load_4k_override_from_root(root, sub, tex_id, zip_candidates)
    }

    /// Resolves a pre-compressed 4K `.dds` world `.map` texture override (`map/<tex_id>.dds`)
    /// parsing only mip level 0 without decoding it to RGBA8 (`SH2-219`, `SH2-295`), honoring
    /// `exclude_map_tids` (`SH2-225`).
    pub fn load_4k_map_texture_dds(&self, tex_id: u32) -> Option<PrecompressedDds> {
        if self.exclude_map_tids.contains(&tex_id) {
            return None;
        }
        self.load_4k_override_dds_from_sub("map", tex_id, true)
    }

    fn load_4k_normal_dds_inner(
        &self,
        tex_id: u32,
        prefer_neural_pbr: bool,
    ) -> Option<PrecompressedDds> {
        if prefer_neural_pbr {
            if let Some(pbr_root) = self.ai_4k_neural_pbr_dir.as_ref() {
                if let Some(dds) = self.load_4k_override_dds_from_root(
                    pbr_root,
                    "normal",
                    tex_id,
                    &["sh2_4k_normals_neural_pbr.zip", "sh2_4k_normals.zip"],
                    false,
                ) {
                    return Some(dds);
                }
            }
        }
        self.load_4k_override_dds_from_sub("normal", tex_id, false)
    }

    /// Resolves a pre-compressed 4K `.dds` normal + roughness map (`normal/<tex_id>.dds`) for a
    /// world `.map` texture retaining all mip levels for Tier-1 zero-reencode BC upload (`SH2-219`),
    /// honoring `exclude_map_tids` (`SH2-225`, `SH2-455`).
    pub fn load_4k_normal_dds_for_mode(
        &self,
        tex_id: u32,
        prefer_neural_pbr: bool,
    ) -> Option<PrecompressedDds> {
        if self.exclude_map_tids.contains(&tex_id) {
            return None;
        }
        self.load_4k_normal_dds_inner(tex_id, prefer_neural_pbr)
    }

    /// Resolves a pre-compressed 4K `.dds` normal + roughness map (`normal/<tex_id>.dds`) for a
    /// character `.mdl` texture, bypassing `exclude_map_tids` so world `.map` exclusions can
    /// never suppress a character normal map (`SH2-455`).
    pub fn load_4k_chr_normal_dds_for_mode(
        &self,
        tex_id: u32,
        prefer_neural_pbr: bool,
    ) -> Option<PrecompressedDds> {
        self.load_4k_normal_dds_inner(tex_id, prefer_neural_pbr)
    }

    /// Resolves and decodes a 4K AI upscaled world `.map` texture override (`map/<tex_id>.dds` or `.png`),
    /// honoring `exclude_map_tids` (`SH2-225`).
    pub fn load_4k_map_texture_override(&self, tex_id: u32) -> Option<DecodedTexture> {
        if self.exclude_map_tids.contains(&tex_id) {
            return None;
        }
        self.load_4k_override_from_sub("map", tex_id)
    }

    /// Resolves and decodes a 4K AI upscaled character `.mdl` texture override (`chr/<tex_id>.dds` or `.png`), if available.
    pub fn load_4k_chr_texture_override(&self, tex_id: u32) -> Option<DecodedTexture> {
        self.load_4k_override_from_sub("chr", tex_id)
    }

    fn load_4k_normal_map_inner(&self, tex_id: u32) -> Option<DecodedTexture> {
        self.load_4k_override_from_sub("normal", tex_id)
    }

    fn load_4k_neural_pbr_normal_map_inner(&self, tex_id: u32) -> Option<DecodedTexture> {
        if let Some(pbr_root) = self.ai_4k_neural_pbr_dir.as_ref() {
            if let Some(dec) = self.load_4k_override_from_root(
                pbr_root,
                "normal",
                tex_id,
                &["sh2_4k_normals_neural_pbr.zip", "sh2_4k_normals.zip"],
            ) {
                return Some(dec);
            }
        }
        self.load_4k_normal_map_inner(tex_id)
    }

    /// Resolves and decodes a 4K AI synthesized normal detail map (`normal/<tex_id>.dds` or `.png`)
    /// from the baseline Sobel 4K pack (`mods/sh2_4k_textures/`), honoring `exclude_map_tids`
    /// (`SH2-225`, `SH2-455`).
    pub fn load_4k_normal_map_override(&self, tex_id: u32) -> Option<DecodedTexture> {
        if self.exclude_map_tids.contains(&tex_id) {
            return None;
        }
        self.load_4k_normal_map_inner(tex_id)
    }

    /// Resolves and decodes a 4K Neural PBR normal + intrinsic roughness map (`normal/<tex_id>.dds`)
    /// from the Colab Marigold v1.1 pack (`mods/sh2_4k_pbr_colab/`), falling back to the baseline
    /// Sobel normal pack if the Neural PBR pack is not installed or lacks `tex_id`, honoring
    /// `exclude_map_tids` (`SH2-225`, `SH2-455`).
    pub fn load_4k_neural_pbr_normal_map_override(&self, tex_id: u32) -> Option<DecodedTexture> {
        if self.exclude_map_tids.contains(&tex_id) {
            return None;
        }
        self.load_4k_neural_pbr_normal_map_inner(tex_id)
    }

    /// Resolves and decodes the 4K normal + roughness map for a world `.map` `tex_id` matching the
    /// requested mode (`prefer_neural_pbr`), honoring `exclude_map_tids` (`SH2-225`, `SH2-455`).
    pub fn load_4k_normal_map_for_mode(
        &self,
        tex_id: u32,
        prefer_neural_pbr: bool,
    ) -> Option<DecodedTexture> {
        if prefer_neural_pbr {
            self.load_4k_neural_pbr_normal_map_override(tex_id)
        } else {
            self.load_4k_normal_map_override(tex_id)
        }
    }

    /// Resolves and decodes the 4K normal + roughness map for a character `.mdl` `tex_id` matching
    /// the requested mode (`prefer_neural_pbr`), bypassing `exclude_map_tids` (`SH2-455`).
    pub fn load_4k_chr_normal_map_for_mode(
        &self,
        tex_id: u32,
        prefer_neural_pbr: bool,
    ) -> Option<DecodedTexture> {
        if prefer_neural_pbr {
            self.load_4k_neural_pbr_normal_map_inner(tex_id)
        } else {
            self.load_4k_normal_map_inner(tex_id)
        }
    }

    /// Normalizes a relative game texture path (e.g. `"data/etc/effect/footmark.tbn2"`,
    /// `"pic/map/outmape.tex"`, `"menu/mc/savebg.tbn2"`) into its 4K pack key without extension
    /// (e.g. `"effect/footmark"`, `"pic/map/outmape"`, `"menu/mc/savebg"`).
    pub fn normalize_4k_relative_key(relative_path: impl AsRef<Path>) -> String {
        let s = relative_path
            .as_ref()
            .to_string_lossy()
            .replace('\\', "/")
            .to_ascii_lowercase();
        let trimmed = s
            .trim_start_matches("./")
            .trim_start_matches("data/")
            .trim_start_matches("sh2e/");
        let no_ext = match trimmed.rsplit_once('.') {
            Some((stem, "tex" | "tbn2" | "dds" | "png")) => stem,
            _ => trimmed,
        };
        if let Some(rest) = no_ext
            .strip_prefix("etc/effect/")
            .or_else(|| no_ext.strip_prefix("pic/effect/"))
            .or_else(|| no_ext.strip_prefix("effect/"))
        {
            format!("effect/{rest}")
        } else {
            no_ext.to_string()
        }
    }

    /// Normalized relative texture keys excluded from 4K AI (`realesr-general-wdn-x4v3`) overrides
    /// (`SH2-230`).
    ///
    /// These 8 paths are unused 512×512 retail `data/pic/` duplicate stills that have no SH2:EE
    /// 2048×2048 counterpart at the duplicate path (SH2:EE ships its hand-remastered HD versions
    /// at the canonical `sh2pc.exe` paths `pic/etc/p_letterm.tex`, `pic/etc/p_letterm_w.tex`,
    /// `pic/etc/p_laura_letter.tex`, `pic/etc/p_memo.tex`, `pic/out/p_lostmemory.tex`, and
    /// `pic/htl/p_redreling.tex`, per `sh2pc_00470000.c:1573-1616`). Excluding them here ensures
    /// even older `sh2_4k_textures.zip` archives never serve distorted 512→2048 AI handwriting.
    pub const EXCLUDED_4K_RELATIVE_KEYS: &'static [&'static str] = &[
        "pic/item/p_letterm",
        "pic/item/p_letterm_w",
        "pic/item/p_laura_letter",
        "pic/item/p_memo",
        "pic/item/p_lostmemory",
        "pic/item/p_redreling",
        "pic/etc/p_lostmemory",
        "pic/etc/p_redreling",
    ];

    /// Returns `true` when `relative_path` matches a low-res duplicate still excluded from 4K AI
    /// overrides (`SH2-230`), forcing clean fallback to SH2:EE / original retail textures.
    pub fn is_4k_relative_override_excluded(relative_path: impl AsRef<Path>) -> bool {
        let key = Self::normalize_4k_relative_key(relative_path);
        Self::EXCLUDED_4K_RELATIVE_KEYS.contains(&key.as_str())
    }

    /// Resolves and decodes a 4K AI upscaled non-`.map`/non-`.mdl` texture override
    /// (`effect/`, `pic/`, `menu/`, `ps2/`) from `mods/sh2_4k_textures/` or `sh2_4k_textures.zip`.
    pub fn load_4k_relative_texture_override(
        &self,
        relative_path: impl AsRef<Path>,
    ) -> Option<DecodedTexture> {
        let root = self.ai_4k_dir.as_ref()?;
        let rel_key = Self::normalize_4k_relative_key(relative_path);
        if rel_key.is_empty() || Self::EXCLUDED_4K_RELATIVE_KEYS.contains(&rel_key.as_str()) {
            return None;
        }

        if root.is_dir() {
            for ext in ["dds", "png"] {
                let p = root.join(format!("{rel_key}.{ext}"));
                if p.is_file() {
                    if let Ok(bytes) = fs::read(&p) {
                        if let Ok(decoded) = decode_texture_bytes(&bytes, &p) {
                            return Some(decoded);
                        }
                    }
                }
            }
            for zip_name in ["sh2_4k_albedo.zip", "sh2_4k_textures.zip"] {
                let nested_zip = root.join(zip_name);
                if nested_zip.is_file() {
                    if let Some(dec) = read_relative_texture_from_stored_zip(&nested_zip, &rel_key)
                    {
                        return Some(dec);
                    }
                }
            }
        }

        if root.is_file() && root.extension().is_some_and(|e| e == "zip") {
            if let Some(dec) = read_relative_texture_from_stored_zip(root, &rel_key) {
                return Some(dec);
            }
        }

        None
    }

    /// Resolves and decodes a named 4K AI texture override (`<sub>/<rel_stem>.dds` or `.png`, e.g.
    /// `("ps2", "etc/start00")` or `("pic", "etc/start00")`) by delegating to
    /// [`Self::load_4k_relative_texture_override`].
    pub fn load_4k_named_override(&self, sub: &str, rel_stem: &str) -> Option<DecodedTexture> {
        self.load_4k_relative_texture_override(Path::new(sub).join(rel_stem))
    }

    /// Loads and decodes a texture according to the active `WorldTextureQuality` tier (`SH2-142`):
    ///
    /// - `prefer_sh2ee == false`: Strict 1:1 Vanilla PS2/PC (`data/` only, no `sh2e/` or 4K).
    /// - `prefer_sh2ee == true && !apply_4k`: SH2:EE HD (`sh2e/` -> `data/`).
    /// - `prefer_sh2ee == true && apply_4k`: 4K AI Master (`mods/sh2_4k_textures/` -> `sh2e/` -> `data/`).
    pub fn load_texture_for_quality(
        &self,
        relative_path: impl AsRef<Path>,
        prefer_sh2ee: bool,
        apply_4k: bool,
    ) -> Result<DecodedTexture, AssetError> {
        let rel = relative_path.as_ref();
        let clean_rel = rel
            .strip_prefix("data")
            .or_else(|_| rel.strip_prefix("sh2e"))
            .unwrap_or(rel);

        if !prefer_sh2ee {
            let path = self.resolve_in_data(clean_rel).ok_or_else(|| {
                AssetError::Io(std::io::Error::new(
                    std::io::ErrorKind::NotFound,
                    format!(
                        "Vanilla texture not found in data/: {}",
                        clean_rel.display()
                    ),
                ))
            })?;
            let bytes = fs::read(&path)?;
            return decode_texture_bytes(&bytes, &path);
        }

        if apply_4k {
            if let Some(decoded) = self.load_4k_relative_texture_override(clean_rel) {
                return Ok(decoded);
            }
        }

        self.load_texture(clean_rel)
    }

    /// Relative candidate paths for the `Effect2` blood atlas (`data/pic/effect/bloodtex0.tbn2`,
    /// `data/etc/effect/bloodtex0.tbn2`, and `sh2e/effect/bloodtex0.tbn2` override).
    ///
    /// References:
    /// - `sh2pc.exe` `0x00690f28` (`data/pic/effect/bloodtex0.tbn2`)
    /// - `sh2pc.exe` `0x0069322c` (`data/etc/effect/bloodtex0.tbn2`)
    pub const BLOOD_TEXTURE_PATHS: [&'static str; 3] = [
        "effect/bloodtex0.tbn2",
        "pic/effect/bloodtex0.tbn2",
        "etc/effect/bloodtex0.tbn2",
    ];

    /// Loads and decodes `bloodtex0.tbn2` (`512x512` DXT5 blood pool, splatter, drop, and
    /// footprint atlas) honoring the active `WorldTextureQuality` tier and `sh2e` overrides.
    pub fn load_blood_texture(
        &self,
        prefer_sh2ee: bool,
        apply_4k: bool,
    ) -> Result<DecodedTexture, AssetError> {
        let candidates: &[&str] = if prefer_sh2ee {
            &Self::BLOOD_TEXTURE_PATHS
        } else {
            &Self::BLOOD_TEXTURE_PATHS[1..]
        };

        let mut last_err = None;
        for &rel in candidates {
            match self.load_texture_for_quality(rel, prefer_sh2ee, apply_4k) {
                Ok(tex) => return Ok(tex),
                Err(e) => last_err = Some(e),
            }
        }
        Err(last_err.unwrap_or_else(|| {
            AssetError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                "bloodtex0.tbn2 not found",
            ))
        }))
    }
}

/// Builds the initial excluded `.map` `tex_id` set by unioning
/// [`super::DEFAULT_EXCLUDED_WALL_MAP_TIDS`] (`SH2-455`),
/// [`super::DEFAULT_EXCLUDED_CORRUPT_4K_MAP_TIDS`] (`SH2-484`), and any optional user
/// `exclude_map_tids.txt` entries inside `ai_4k_dir` (`SH2-225`).
pub(super) fn initial_excluded_map_tids(
    ai_4k_dir: Option<&Path>,
) -> std::collections::HashSet<u32> {
    let mut out: std::collections::HashSet<u32> = super::DEFAULT_EXCLUDED_WALL_MAP_TIDS
        .iter()
        .chain(super::DEFAULT_EXCLUDED_CORRUPT_4K_MAP_TIDS.iter())
        .copied()
        .collect();
    out.extend(load_exclude_map_tids_from_dir(ai_4k_dir));
    out
}

/// Parses an optional newline-separated `exclude_map_tids.txt` denylist inside the 4K pack
/// directory (`#` comments and blank lines ignored), returning the set of `.map` `tex_id`s that
/// should skip 4K AI overrides (both albedo and paired 4K normal maps) and keep their
/// original/SH2:EE surface (`SH2-225`).
///
/// Note: `tools/texture_pipeline/text_textures_manifest.json` lists textures that have already
/// been cleanly re-upscaled with non-AI `Lanczos4 + Bounded CAS` and packaged inside the 4K ZIPs.
/// `exclude_map_tids.txt` is an independent, optional runtime escape hatch for quickly bypassing
/// newly spotted 4K overrides during playtesting without repackaging the ZIPs.
pub(super) fn load_exclude_map_tids_from_dir(
    ai_4k_dir: Option<&Path>,
) -> std::collections::HashSet<u32> {
    let mut out = std::collections::HashSet::new();
    let Some(root) = ai_4k_dir else {
        return out;
    };
    let dir = if root.is_file() {
        root.parent().unwrap_or(root)
    } else {
        root
    };
    let path = dir.join("exclude_map_tids.txt");
    let Ok(contents) = fs::read_to_string(&path) else {
        return out;
    };
    for line in contents.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if let Ok(tid) = trimmed.parse::<u32>() {
            out.insert(tid);
        }
    }
    out
}

#[cfg(test)]
mod exclude_tid_tests;
#[cfg(test)]
mod opaque_alpha_tests;
