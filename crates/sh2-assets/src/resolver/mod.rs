//! Centralized asset directory and retail path resolution for Silent Hill 2.

use std::path::{Path, PathBuf};

mod cam;
mod packs;
mod sh2ee;

pub use sh2ee::{MovieResolutionSource, Sh2eeD3d8IniPrefs, Sh2eeInstallStatus, SH2EE_PROJECT_URL};
/// Centralized resolver for finding retail asset directories, movies, and configuration files.
#[derive(Debug, Clone)]
pub struct AssetPathResolver {
    /// Resolved base directory for vanilla retail assets (containing `data/`).
    pub game_root: PathBuf,
    /// Resolved path to the `data/` subdirectory.
    pub data_dir: PathBuf,
    /// Resolved path to the `sh2e/` subdirectory (if present).
    pub sh2e_dir: Option<PathBuf>,
}

impl Default for AssetPathResolver {
    fn default() -> Self {
        Self::resolve()
    }
}

impl AssetPathResolver {
    /// Standard candidate relative paths for the game root directory.
    pub const DEFAULT_CANDIDATE_PATHS: [&'static str; 3] = [
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2",
        "../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2",
        "../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2",
    ];

    /// Candidate paths for the Enhanced Edition OG HQ FMVs folder.
    pub const DEFAULT_OG_HQ_FMV_PATHS: [&'static str; 2] = [
        "sh2_enhanced_edition_og_hq_fmvs-50-1-0-1770228966/movie",
        "../sh2_enhanced_edition_og_hq_fmvs-50-1-0-1770228966/movie",
    ];

    /// Candidate paths for the AI 4K VSR pipeline output directory (`SH2-90`).
    pub const DEFAULT_VSR_OUTPUT_PATHS: [&'static str; 7] = [
        "mods/4k_vsr_fmvs/movie",
        "mods/4k_vsr_fmvs",
        "../mods/4k_vsr_fmvs/movie",
        "sh2e/movie_4k",
        "../sh2e/movie_4k",
        "tools/vsr_pipeline/output",
        "../../Documents/SH2-Port/tools/vsr_pipeline/output",
    ];

    /// Candidate paths for the 4K AI Super-Resolution World & Character Texture Pack (`SH2-92`).
    ///
    /// Supports both extracted modular directories (`mods/sh2_4k_textures/`)
    /// and direct zero-compression `.zip` archives (`mods/sh2_4k_textures.zip` or `mods/sh2_4k_textures/sh2_4k_textures.zip`).
    pub const DEFAULT_4K_TEXTURE_PACK_PATHS: [&'static str; 13] = [
        "mods/sh2_4k_textures",
        "../mods/sh2_4k_textures",
        "../../Documents/SH2-Port/mods/sh2_4k_textures",
        "mods/sh2_4k_textures/sh2_4k_albedo.zip",
        "../mods/sh2_4k_textures/sh2_4k_albedo.zip",
        "../../Documents/SH2-Port/mods/sh2_4k_textures/sh2_4k_albedo.zip",
        "mods/sh2_4k_textures.zip",
        "../mods/sh2_4k_textures.zip",
        "mods/sh2_4k_textures/sh2_4k_textures.zip",
        "../mods/sh2_4k_textures/sh2_4k_textures.zip",
        "../../Documents/SH2-Port/mods/sh2_4k_textures/sh2_4k_textures.zip",
        "tools/texture_pipeline/output",
        "../../Documents/SH2-Port/tools/texture_pipeline/output",
    ];

    /// Candidate paths for the 4K Colab Neural PBR Normal & Roughness Pack (`mods/sh2_4k_pbr_colab/`).
    pub const DEFAULT_4K_NEURAL_PBR_PACK_PATHS: [&'static str; 9] = [
        "mods/sh2_4k_pbr_colab",
        "../mods/sh2_4k_pbr_colab",
        "../../Documents/SH2-Port/mods/sh2_4k_pbr_colab",
        "mods/sh2_4k_pbr_colab/sh2_4k_normals_neural_pbr.zip",
        "../mods/sh2_4k_pbr_colab/sh2_4k_normals_neural_pbr.zip",
        "../../Documents/SH2-Port/mods/sh2_4k_pbr_colab/sh2_4k_normals_neural_pbr.zip",
        "mods/sh2_4k_pbr_colab/sh2_4k_normals.zip",
        "../mods/sh2_4k_pbr_colab/sh2_4k_normals.zip",
        "../../Documents/SH2-Port/mods/sh2_4k_pbr_colab/sh2_4k_normals.zip",
    ];

    /// Candidate paths for the 4K AI Super-Resolution Cutaway, Puzzle & Map Pack (`SH2-91`),
    /// prioritizing the unified `mods/sh2_4k_textures/` pack before legacy `mods/4k_cutaways/`.
    pub const DEFAULT_4K_CUTAWAY_PACK_PATHS: [&'static str; 8] = [
        "mods/sh2_4k_textures",
        "../mods/sh2_4k_textures",
        "../../Documents/SH2-Port/mods/sh2_4k_textures",
        "mods/4k_cutaways",
        "../mods/4k_cutaways",
        "../../Documents/SH2-Port/mods/4k_cutaways",
        "../../../Documents/SH2-Port/mods/4k_cutaways",
        "tools/cutaway_pipeline/output",
    ];

    /// Resolves the active asset directories, prioritizing `SH2_DATA_DIR` environment variable,
    /// then checking standard local workspace candidates.
    pub fn resolve() -> Self {
        // 1. Environment variable override
        if let Ok(env_path) = std::env::var("SH2_DATA_DIR") {
            let p = PathBuf::from(env_path);
            if p.exists() {
                let (game_root, data_dir) = if p.join("data").is_dir() {
                    (p.clone(), p.join("data"))
                } else {
                    let parent = p.parent().unwrap_or(&p).to_path_buf();
                    (parent, p.clone())
                };
                let sh2e = game_root.join("sh2e");
                let sh2e_dir = if sh2e.is_dir() { Some(sh2e) } else { None };
                return Self {
                    game_root,
                    data_dir,
                    sh2e_dir,
                };
            }
        }

        // 2. Search candidate locations
        for cand in Self::DEFAULT_CANDIDATE_PATHS {
            let p = Path::new(cand);
            if p.join("data").is_dir() {
                let sh2e = p.join("sh2e");
                let sh2e_dir = if sh2e.is_dir() { Some(sh2e) } else { None };
                return Self {
                    game_root: p.to_path_buf(),
                    data_dir: p.join("data"),
                    sh2e_dir,
                };
            }
        }

        // Fallback default
        let fallback = PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
        let sh2e = fallback.join("sh2e");
        let sh2e_dir = if sh2e.is_dir() { Some(sh2e) } else { None };
        Self {
            data_dir: fallback.join("data"),
            sh2e_dir,
            game_root: fallback,
        }
    }

    /// Resolves an asset file path relative to `data_dir` or `sh2e_dir`.
    pub fn resolve_file(&self, rel_path: impl AsRef<Path>) -> Option<PathBuf> {
        self.resolve_file_with_preference(rel_path, true)
    }

    /// Resolves an asset file path case-insensitively with strict Vanilla isolation (`SH2-302`):
    /// - When `prefer_sh2ee == true`, checks `sh2e/` first and falls back to `data/`.
    /// - When `prefer_sh2ee == false`, checks **only** `data/` and never touches `sh2e/`.
    #[must_use]
    pub fn resolve_file_with_preference(
        &self,
        rel_path: impl AsRef<Path>,
        prefer_sh2ee: bool,
    ) -> Option<PathBuf> {
        let clean = crate::vfs::normalize_rel_path(rel_path.as_ref());
        if prefer_sh2ee {
            if let Some(ref sh2e) = self.sh2e_dir {
                if let Some(cand) = crate::vfs::resolve_in_dir_case_insensitive(sh2e, &clean) {
                    return Some(cand);
                }
            }
        }
        crate::vfs::resolve_in_dir_case_insensitive(&self.data_dir, &clean)
    }

    /// Resolves `rel_path` with transparent drop-in format upgrade discovery (`.png`/`.dds` for
    /// `.tex`/`.tbn2`, `.glb` for `.mdl`, `.ogg`/`.wav` for `.adx`) (`SH2-302`).
    ///
    /// Returns `(resolved_path, from_sh2e)`. When `prefer_sh2ee == false`, checks **only** `data/`
    /// with the exact retail filename and ignores `sh2e/` completely.
    #[must_use]
    pub fn resolve_asset_with_upgrades(
        &self,
        rel_path: impl AsRef<Path>,
        prefer_sh2ee: bool,
    ) -> Option<(PathBuf, bool)> {
        let clean = crate::vfs::normalize_rel_path(rel_path.as_ref());
        if prefer_sh2ee {
            if let Some(ref sh2e) = self.sh2e_dir {
                for cand in crate::vfs::format_upgrade_candidates(&clean) {
                    if let Some(p) = crate::vfs::resolve_in_dir_case_insensitive(sh2e, &cand) {
                        return Some((p, true));
                    }
                }
            }
        }
        crate::vfs::resolve_in_dir_case_insensitive(&self.data_dir, &clean).map(|p| (p, false))
    }

    /// Returns `true` when the SH2:EE lossless audio pack (`sh2e/sound/adx/` or `sh2e/sound/sddata.bin`) is present.
    pub fn has_sh2ee_sound_pack(&self) -> bool {
        self.sh2e_dir.as_ref().is_some_and(|sh2e| {
            let snd = sh2e.join("sound");
            snd.join("adx").is_dir() || snd.join("sddata.bin").is_file()
        })
    }

    /// Returns `true` when the original PS2/PC retail audio pack (`data/sound/adx/` or `data/sound/sddata.bin`) is present.
    pub fn has_ps2_sound_pack(&self) -> bool {
        let snd = self.data_dir.join("sound");
        snd.join("adx").is_dir() || snd.join("sddata.bin").is_file()
    }

    /// Returns `true` when both SH2:EE lossless (`sh2e/sound/`) and original PS2/PC (`data/sound/`) audio packs are present.
    pub fn has_dual_audio_packs(&self) -> bool {
        self.has_sh2ee_sound_pack() && self.has_ps2_sound_pack()
    }

    /// Returns `true` when the SH2:EE Image Enhancement Pack (`sh2e/pic/`) is present.
    pub fn has_sh2ee_pic_pack(&self) -> bool {
        self.sh2e_dir
            .as_ref()
            .is_some_and(|sh2e| sh2e.join("pic").is_dir())
    }

    /// Returns `true` when the original PS2/PC picture pack (`data/pic/`) is present.
    pub fn has_ps2_pic_pack(&self) -> bool {
        self.data_dir.join("pic").is_dir()
    }

    /// Resolves the user-accessible `mods/` directory (`SH2_MODS_DIR`, local `mods/`,
    /// `<game_root>/mods/`, or shared workspace `SH2-Port/mods/`).
    #[must_use]
    pub fn resolve_mods_dir(&self) -> PathBuf {
        if let Ok(env_dir) = std::env::var("SH2_MODS_DIR") {
            let p = PathBuf::from(env_dir);
            if p.is_dir() {
                return p;
            }
        }
        let mut candidates = vec![
            PathBuf::from("mods"),
            PathBuf::from("../mods"),
            self.game_root.join("mods"),
            PathBuf::from("../../Documents/SH2-Port/mods"),
            PathBuf::from("../../../Documents/SH2-Port/mods"),
        ];
        if let Ok(canon) = self.game_root.canonicalize() {
            if let Some(port_root) = canon.parent().and_then(|p| p.parent()) {
                candidates.push(port_root.join("mods"));
            }
        }
        for cand in candidates {
            if cand.is_dir() {
                return cand;
            }
        }
        PathBuf::from("mods")
    }

    /// Resolves a cutaway still or overlay sprite sheet (e.g. `"out_p_incar"`, `"apt_clock_close"`,
    /// or `"out/p_incar_map"`), honoring `prefer_sh2ee` with graceful fallback.
    pub fn resolve_cutaway_file(
        &self,
        pic_or_sheet_name: &str,
        prefer_sh2ee: bool,
    ) -> Option<PathBuf> {
        let rel =
            crate::formats::texture::TextureLoader::normalize_cutaway_rel_path(pic_or_sheet_name);
        crate::formats::texture::resolve_path_with_preference_in_dirs(
            &self.data_dir,
            self.sh2e_dir.as_deref(),
            &rel,
            prefer_sh2ee,
        )
        .map(|(p, _)| p)
    }

    /// Resolves a sound asset file (e.g. `sound/sddata.bin`, `sound/extra/g_start.wav`, `sound/adx/...`),
    /// prioritizing `sh2e/` when `prefer_sh2ee` is `true`, or `data/` when `prefer_sh2ee` is `false`
    /// (with graceful fallback to the other pack if a specific file only exists in one location).
    pub fn resolve_sound_file(
        &self,
        rel_path: impl AsRef<Path>,
        prefer_sh2ee: bool,
    ) -> Option<PathBuf> {
        let rel = rel_path.as_ref();
        if prefer_sh2ee {
            if let Some(ref sh2e) = self.sh2e_dir {
                let cand = sh2e.join(rel);
                if cand.exists() {
                    return Some(cand);
                }
            }
            let cand = self.data_dir.join(rel);
            if cand.exists() {
                return Some(cand);
            }
        } else {
            let cand = self.data_dir.join(rel);
            if cand.exists() {
                return Some(cand);
            }
            if let Some(ref sh2e) = self.sh2e_dir {
                let cand = sh2e.join(rel);
                if cand.exists() {
                    return Some(cand);
                }
            }
        }
        None
    }

    /// Resolves the movie file path for FMVs, checking 4K VSR, OG HQ, or vanilla retail movies.
    pub fn resolve_movie_file(movie_name: &str) -> Option<PathBuf> {
        let resolver = Self::resolve();
        // 1. Check data/movie/
        let direct = resolver.data_dir.join("movie").join(movie_name);
        if direct.exists() {
            return Some(direct);
        }

        // 2. Check OG HQ FMVs
        for cand in Self::DEFAULT_OG_HQ_FMV_PATHS {
            let p = Path::new(cand).join(movie_name);
            if p.exists() {
                return Some(p);
            }
        }

        None
    }

    /// Resolves an optional SH2:EE 3D replacement model under `sh2e/model/<filename>`
    /// (e.g., `"ty3.glb"`, `"mon.glb"`, `"dmr.glb"`), returning `None` if `sh2e/` or the
    /// requested `.glb` file is absent on disk.
    pub fn resolve_sh2e_model(&self, filename: &str) -> Option<PathBuf> {
        let sh2e = self.sh2e_dir.as_deref()?;
        let model_dir = sh2e.join("model");
        let exact = model_dir.join(filename);
        if exact.is_file() {
            return Some(exact);
        }
        if let Ok(entries) = std::fs::read_dir(&model_dir) {
            let target_lower = filename.to_ascii_lowercase();
            for entry in entries.flatten() {
                let p = entry.path();
                if p.is_file()
                    && p.file_name()
                        .and_then(|n| n.to_str())
                        .is_some_and(|n| n.to_ascii_lowercase() == target_lower)
                {
                    return Some(p);
                }
            }
        }
        None
    }

    /// Returns `true` when an optional SH2:EE `.glb` replacement model exists in `sh2e/model/`.
    pub fn has_sh2e_model(&self, filename: &str) -> bool {
        self.resolve_sh2e_model(filename).is_some()
    }

    /// Dynamically resolves a drop-in SH2:EE `.glb` replacement model by stem (e.g., `"ty3"`,
    /// `"mon"`, `"er01"`, `"hhh_jms"`) across `sh2e/model/`, `sh2e/chr/`, and `sh2e/bg/`
    /// case-insensitively (`SH2-302`).
    #[must_use]
    pub fn resolve_sh2e_model_for_stem(&self, stem: &str) -> Option<PathBuf> {
        let normalized = stem
            .trim()
            .strip_suffix(".glb")
            .or_else(|| stem.trim().strip_suffix(".GLB"))
            .unwrap_or(stem.trim());
        let filename = format!("{normalized}.glb");
        if let Some(p) = self.resolve_sh2e_model(&filename) {
            return Some(p);
        }
        let sh2e = self.sh2e_dir.as_deref()?;
        let target_lower = filename.to_ascii_lowercase();
        for sub in ["chr", "chr2", "bg", "bg2"] {
            let root = sh2e.join(sub);
            if root.is_dir() {
                if let Some(found) = find_file_recursive_ci(&root, &target_lower, 3) {
                    return Some(found);
                }
            }
        }
        None
    }

    /// Dynamically discovers all `.glb` replacement models present under `sh2e/model/`
    /// (sorted by lowercase stem) so future SH2:EE model packs work with zero allowlists (`SH2-302`).
    #[must_use]
    pub fn discover_sh2e_models(&self) -> Vec<(String, PathBuf)> {
        let Some(sh2e) = self.sh2e_dir.as_deref() else {
            return Vec::new();
        };
        let model_dir = sh2e.join("model");
        let Ok(entries) = std::fs::read_dir(&model_dir) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| e.eq_ignore_ascii_case("glb"))
            {
                if let Some(stem) = p.file_stem().and_then(|s| s.to_str()) {
                    out.push((stem.to_ascii_lowercase(), p));
                }
            }
        }
        out.sort_by(|a, b| a.0.cmp(&b.0));
        out
    }
}

fn find_file_recursive_ci(dir: &Path, target_lower: &str, max_depth: usize) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_file() {
            if p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.to_ascii_lowercase() == target_lower)
            {
                return Some(p);
            }
        } else if p.is_dir() && max_depth > 0 {
            if let Some(found) = find_file_recursive_ci(&p, target_lower, max_depth - 1) {
                return Some(found);
            }
        }
    }
    None
}

#[cfg(test)]
mod tests;
