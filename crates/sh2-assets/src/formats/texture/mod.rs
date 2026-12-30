//! Texture and container asset loader supporting Silent Hill 2: Enhanced Edition (SH2:EE) packs.
//!
//! # Override Precedence & Architecture
//! Following the PC `d3d8.dll` file system hooks (`Common/FileSystemHooks.cpp`):
//! 1. **SH2:EE mod directory** (`sh2e/`): Files located here take precedence over vanilla assets.
//! 2. **Vanilla game data directory** (`data/`): Fallback location when no mod replacement exists.
//! 3. **Case-Insensitive Resolution**: Silent Hill 2 was authored for Windows; paths on Linux are
//!    dynamically searched across case variants to guarantee reliable cross-platform loading.
//!
//! Supported texture formats:
//! - DirectDraw Surface (`.dds`) via [`decode_dds_file`](crate::formats::dxt::decode_dds_file).
//! - Portable Network Graphics (`.png`) via standard chunk reader.
//! - PS2 / PC `.tex` texture containers (magic `0x19990901`).

use crate::error::AssetError;
use std::fs;
use std::path::{Path, PathBuf};

mod container;
mod cutaway;
mod map_model;
mod mipmap;
mod overrides_4k;
mod shared_area_cache;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cutout_sanitize;
#[cfg(test)]
mod tests_native_sh2ee;
pub(crate) mod zip_archive;

pub use container::{decode_texture_bytes, parse_texture_container, ContainerTexture};
pub use cutaway::{
    probe_tex_dimensions, probe_tex_dimensions_from_file, CutawayPackTier, CutawayTextureAsset,
    CutawayViewportTransform,
};
pub use mipmap::{
    compute_alpha_coverage_rgba, generate_mipmap_chain_rgba, mip_level_count_for_size,
    preserve_alpha_coverage_in_place, ALPHA_CUTOUT_MIP_REF_THRESHOLD,
};
pub use shared_area_cache::SharedAreaMapCache;

/// Magic identifier for PS2/PC single/multi-sprite `.tex` texture containers (`0x19990901`).
pub const TEX_MAGIC: u32 = 0x19990901;

/// Magic identifier bytes for PS2/PC single/multi-sprite `.tex` texture containers (`0x19990901`).
pub const TEX_MAGIC_BYTES: [u8; 4] = [0x01, 0x09, 0x99, 0x19];

/// World `.map` texture IDs excluded by default from 4K AI (`realesr-general-wdn-x4v3`) albedo
/// and normal-map overrides so smudgy AI-upscaled floorplans fall back to authentic retail/SH2:EE
/// sources (`SH2-455`, `SH2-203`, `SH2-225`).
///
/// Each ID was verified against retail `data/` and `sh2e/` `.map` files + `mods/sh2_4k_textures/`:
/// - `6239` (`bg/hp/hp01.map`) — Brookhaven Hospital lobby `Information` board & 1F/2F/3F/B1F wall floorplans (AI-upscaled, smudgy).
/// - `2003` (`bg/ap/ap22.map`) — Wood Side Apartments 1F/2F/3F wall floorplans (AI-upscaled, smudgy).
/// - `1929` (`bg/ap/ap108.map`) — Blue Creek Apartments 1F/2F/3F wall floorplans (AI-upscaled, smudgy).
///
/// Intentionally NOT in this default denylist:
/// - `3609` (`bg/hp/hp150.map`, `sh2e/bg/hp/hp.map`) — plastic sheeting/grime decals + red square
///   atlas, NOT a wall floorplan (confirmed visually in `data/` and `sh2e/`).
/// - `5063` (`ps19.map`), `5529` (`rr29.map`), `5897` (`ru29.map`), `5542` (`rr33.map`), `4341`
///   (`ma41.map`) — already carry crisp `2048x2048` `lanczos4_bounded_cas` upscales from `SH2-203`
///   in `mods/sh2_4k_textures/manifest.json`.
///
/// Note: `OriginalPs2` / Vanilla mode never invokes 4K override loaders, so this denylist has zero
/// effect on the strict Vanilla PS2/PC baseline.
pub const DEFAULT_EXCLUDED_WALL_MAP_TIDS: &[u32] = &[6239, 2003, 1929];

/// World `.map` texture IDs excluded by default from 4K AI (`realesr-general-wdn-x4v3`) albedo
/// and normal-map overrides due to severe AI-upscale corruption (`SH2-484`):
///
/// - `5787` (`bg/rr/rr91.map`, Lakeview Hotel 3F Room 312 balcony window panes, exclusive to
///   `rr91.map`): `mods/sh2_4k_textures/map/5787.dds` introduces white diamond/square holes at
///   mullion intersections, erases the top mullion bar, and degrades semi-transparent glass alpha
///   relative to retail `data/bg/rr/rr91.map` (`zero_A 2.2% -> 10.2%`, `semi_A 22.3% -> 14.5%`).
///   Falling back preserves the clean `sh2e/` / retail `512x512` `DXT3` texture.
///
/// Note: `OriginalPs2` / Vanilla mode never invokes 4K override loaders, so this denylist has zero
/// effect on the strict Vanilla PS2/PC baseline.
pub const DEFAULT_EXCLUDED_CORRUPT_4K_MAP_TIDS: &[u32] = &[5787];

/// Decoded RGBA8 image surface.
#[derive(Debug, Clone)]
pub struct DecodedTexture {
    /// Width in pixels.
    pub width: usize,
    /// Height in pixels.
    pub height: usize,
    /// Uncompressed RGBA8 pixel byte array (stride = `width * 4`).
    pub rgba: Vec<u8>,
}

/// Resolves a relative asset path across `sh2e_dir` and `data_dir` with case-insensitive
/// component matching, without constructing a full [`TextureLoader`] or scanning 4K pack dirs (`SH2-179`).
pub(crate) fn resolve_path_with_preference_in_dirs(
    data_dir: &Path,
    sh2e_dir: Option<&Path>,
    relative_path: &Path,
    prefer_sh2ee: bool,
) -> Option<(PathBuf, bool)> {
    let clean_rel = relative_path
        .strip_prefix("data")
        .or_else(|_| relative_path.strip_prefix("sh2e"))
        .unwrap_or(relative_path);

    let resolve_in_dir = |root: &Path| -> Option<PathBuf> {
        let direct = root.join(clean_rel);
        if direct.exists() {
            return Some(direct);
        }
        find_case_insensitive(root, clean_rel)
    };

    if prefer_sh2ee {
        if let Some(sh2e) = sh2e_dir {
            if let Some(p) = resolve_in_dir(sh2e) {
                return Some((p, true));
            }
        }
        if let Some(p) = resolve_in_dir(data_dir) {
            return Some((p, false));
        }
    } else {
        if let Some(p) = resolve_in_dir(data_dir) {
            return Some((p, false));
        }
        if let Some(sh2e) = sh2e_dir {
            if let Some(p) = resolve_in_dir(sh2e) {
                return Some((p, true));
            }
        }
    }
    None
}

/// Asset loader managing file resolution and decoding across active `mods/`, `sh2e/`, `data/`, and 4K AI Master directories.
#[derive(Debug, Clone)]
pub struct TextureLoader {
    data_dir: PathBuf,
    sh2e_dir: Option<PathBuf>,
    ai_4k_dir: Option<PathBuf>,
    ai_4k_neural_pbr_dir: Option<PathBuf>,
    mod_vfs: Option<std::sync::Arc<crate::vfs::ModVfs>>,
    /// Optional denylist of world `.map` `tex_id`s skipped during 4K AI override application (`SH2-225`).
    exclude_map_tids: std::collections::HashSet<u32>,
    /// Thread-safe 2-slot cache of parsed shared `<area>.map` texture banks (`SH2-295`).
    shared_area_cache: SharedAreaMapCache,
}

impl TextureLoader {
    /// Constructs a new loader with the base game data directory and optional SH2:EE folder.
    pub fn new(data_dir: impl AsRef<Path>, sh2e_dir: Option<impl AsRef<Path>>) -> Self {
        let resolver = crate::resolver::AssetPathResolver::resolve();
        let ai_4k_dir = resolver.resolve_4k_texture_pack_dir();
        let exclude_map_tids = overrides_4k::initial_excluded_map_tids(ai_4k_dir.as_deref());
        Self {
            data_dir: data_dir.as_ref().to_path_buf(),
            sh2e_dir: sh2e_dir.map(|p| p.as_ref().to_path_buf()),
            ai_4k_dir,
            ai_4k_neural_pbr_dir: resolver.resolve_4k_neural_pbr_pack_dir(),
            mod_vfs: None,
            exclude_map_tids,
            shared_area_cache: SharedAreaMapCache::new(),
        }
    }

    /// Constructs a new loader with an explicit 4K AI texture pack directory.
    pub fn with_4k_dir(
        data_dir: impl AsRef<Path>,
        sh2e_dir: Option<impl AsRef<Path>>,
        ai_4k_dir: Option<impl AsRef<Path>>,
    ) -> Self {
        let ai_4k_dir = ai_4k_dir.map(|p| p.as_ref().to_path_buf());
        let exclude_map_tids = overrides_4k::initial_excluded_map_tids(ai_4k_dir.as_deref());
        Self {
            data_dir: data_dir.as_ref().to_path_buf(),
            sh2e_dir: sh2e_dir.map(|p| p.as_ref().to_path_buf()),
            ai_4k_dir,
            ai_4k_neural_pbr_dir: None,
            mod_vfs: None,
            exclude_map_tids,
            shared_area_cache: SharedAreaMapCache::new(),
        }
    }

    /// Returns a reference to the loader's 2-slot shared `<area>.map` texture cache (`SH2-295`).
    #[must_use]
    pub fn shared_area_cache(&self) -> &SharedAreaMapCache {
        &self.shared_area_cache
    }

    /// Adds world `.map` texture IDs to skip during 4K AI override application (`SH2-225`).
    #[must_use]
    pub fn with_excluded_4k_map_tids(mut self, tids: impl IntoIterator<Item = u32>) -> Self {
        self.exclude_map_tids.extend(tids);
        self
    }

    /// Returns `true` if `tex_id` is excluded from 4K AI world `.map` overrides (`SH2-225`).
    #[must_use]
    pub fn is_4k_map_tid_excluded(&self, tex_id: u32) -> bool {
        self.exclude_map_tids.contains(&tex_id)
    }

    /// Attaches a layered [`ModVfs`](crate::vfs::ModVfs) overlay so active mods take highest priority.
    #[must_use]
    pub fn with_mod_vfs(mut self, vfs: std::sync::Arc<crate::vfs::ModVfs>) -> Self {
        self.mod_vfs = Some(vfs);
        self
    }

    /// Returns the resolved 4K AI texture pack root directory or `.zip` archive, if present.
    pub fn ai_4k_dir(&self) -> Option<&Path> {
        self.ai_4k_dir.as_deref()
    }

    /// Resolves an asset path, prioritizing `sh2e/` before falling back to `data/`.
    ///
    /// Performs case-insensitive matching across path components on case-sensitive filesystems.
    pub fn resolve_path(&self, relative_path: impl AsRef<Path>) -> Option<PathBuf> {
        let rel = relative_path.as_ref();

        // 0. Check active directory-backed mods first (`SH2-29`)
        if let Some(ref vfs) = self.mod_vfs {
            if let Some(mod_path) = vfs.resolve_mod_file(rel) {
                return Some(mod_path);
            }
        }

        // 1. Check SH2:EE directory next
        if let Some(ref sh2e) = self.sh2e_dir {
            let candidate = sh2e.join(rel);
            if candidate.exists() {
                return Some(candidate);
            }

            // Case-insensitive fallback in sh2e
            if let Some(ci_path) = find_case_insensitive(sh2e, rel) {
                return Some(ci_path);
            }
        }

        // 2. Check vanilla data directory
        let candidate = self.data_dir.join(rel);
        if candidate.exists() {
            return Some(candidate);
        }

        find_case_insensitive(&self.data_dir, rel)
    }

    /// Loads and decodes the texture at `relative_path` (supporting DDS, PNG, and .tex containers),
    /// routing through active [`ModVfs`](crate::vfs::ModVfs) layers first and gracefully falling
    /// back to `sh2e/` -> `data/` if a modded file fails validation or decode.
    ///
    /// # Errors
    /// Returns [`AssetError::Io`] if not found, or [`AssetError::UnsupportedFormat`] if invalid.
    pub fn load_texture(
        &self,
        relative_path: impl AsRef<Path>,
    ) -> Result<DecodedTexture, AssetError> {
        let rel = relative_path.as_ref();
        if let Some(ref vfs) = self.mod_vfs {
            if let Some((mod_id, bytes)) = vfs.read_mod_bytes(rel) {
                match decode_texture_bytes(&bytes, rel) {
                    Ok(tex) => return Ok(tex),
                    Err(err) => {
                        tracing::warn!(
                            "[ModVfs] Mod '{}' override '{}' failed to decode ({}); falling back to vanilla",
                            mod_id,
                            rel.display(),
                            err
                        );
                    }
                }
            }
        }

        let path = self.resolve_path(rel).ok_or_else(|| {
            AssetError::Io(std::io::Error::new(
                std::io::ErrorKind::NotFound,
                format!("Texture not found: {}", rel.display()),
            ))
        })?;

        let bytes = fs::read(&path)?;
        decode_texture_bytes(&bytes, &path)
    }

    pub(super) fn resolve_in_sh2e(&self, rel: &Path) -> Option<PathBuf> {
        self.sh2e_dir.as_ref().and_then(|sh2e| {
            let cand = sh2e.join(rel);
            if cand.exists() {
                Some(cand)
            } else {
                find_case_insensitive(sh2e, rel)
            }
        })
    }

    pub(super) fn resolve_in_data(&self, rel: &Path) -> Option<PathBuf> {
        let cand = self.data_dir.join(rel);
        if cand.exists() {
            Some(cand)
        } else {
            find_case_insensitive(&self.data_dir, rel)
        }
    }

    /// Resolves a Bink FMV movie path (`movie/<name>.bik`), allowing selection between SH2:EE HD
    /// (`sh2e/movie/<name>.bik`) and Vanilla PC (`data/movie/<name>.bik`).
    pub fn resolve_movie_path(&self, movie_filename: &str, prefer_hd: bool) -> Option<PathBuf> {
        let rel = Path::new("movie").join(movie_filename);
        if prefer_hd {
            if let Some(ref sh2e) = self.sh2e_dir {
                let cand = sh2e.join(&rel);
                if cand.exists() {
                    return Some(cand);
                }
                if let Some(ci) = find_case_insensitive(sh2e, &rel) {
                    return Some(ci);
                }
            }
        }

        let van_cand = self.data_dir.join(&rel);
        if van_cand.exists() {
            return Some(van_cand);
        }
        if let Some(ci) = find_case_insensitive(&self.data_dir, &rel) {
            return Some(ci);
        }

        if !prefer_hd {
            if let Some(ref sh2e) = self.sh2e_dir {
                let cand = sh2e.join(&rel);
                if cand.exists() {
                    return Some(cand);
                }
                if let Some(ci) = find_case_insensitive(sh2e, &rel) {
                    return Some(ci);
                }
            }
        }

        None
    }
}

/// Recursively performs case-insensitive path component lookup.
fn find_case_insensitive(root: &Path, rel: &Path) -> Option<PathBuf> {
    let mut current = root.to_path_buf();
    for component in rel.components() {
        let comp_str = component.as_os_str().to_str()?;
        let mut found = false;
        if let Ok(entries) = fs::read_dir(&current) {
            for entry in entries.flatten() {
                if let Ok(name) = entry.file_name().into_string() {
                    if name.eq_ignore_ascii_case(comp_str) {
                        current.push(name);
                        found = true;
                        break;
                    }
                }
            }
        }
        if !found {
            return None;
        }
    }
    Some(current)
}
