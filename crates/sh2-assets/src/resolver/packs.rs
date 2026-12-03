use std::path::{Path, PathBuf};

use super::AssetPathResolver;

impl AssetPathResolver {
    /// Resolves the active 4K AI VSR FMV directory (`SH2-90`), prioritizing `SH2_VSR_DIR`,
    /// then `mods/4k_vsr_fmvs/movie/`, `mods/4k_vsr_fmvs/`, `<game_root>/sh2e/movie_4k`, and workspace candidates.
    #[must_use]
    pub fn resolve_4k_vsr_fmv_dir(&self) -> Option<PathBuf> {
        if let Ok(env_dir) = std::env::var("SH2_VSR_DIR") {
            let p = PathBuf::from(env_dir);
            if p.is_dir() {
                return Some(p);
            }
        }
        let mods_dir = self.resolve_mods_dir();
        for cand in [
            mods_dir.join("4k_vsr_fmvs/movie"),
            mods_dir.join("4k_vsr_fmvs"),
            self.game_root.join("sh2e/movie_4k"),
            self.game_root.join("mods/4k_vsr_fmvs/movie"),
            self.game_root.join("mods/4k_vsr_fmvs"),
        ] {
            if cand.is_dir() && dir_has_4k_vsr_fmv(&cand) {
                return Some(cand);
            }
        }
        for cand in Self::DEFAULT_VSR_OUTPUT_PATHS {
            let p = PathBuf::from(cand);
            if p.is_dir() && dir_has_4k_vsr_fmv(&p) {
                return Some(p);
            }
        }
        None
    }

    /// Returns `true` when at least one `*_4k_master.mp4` or `manifest.json` is detected on disk (`SH2-90`).
    #[must_use]
    pub fn has_4k_vsr_fmv_pack(&self) -> bool {
        self.resolve_4k_vsr_fmv_dir().is_some()
    }

    /// Resolves the active 4K AI Super-Resolution Texture Pack directory or `.zip` archive (`SH2-92`),
    /// prioritizing `SH2_4K_TEX_DIR` / `SH2_4K_TEXTURE_DIR` environment variables, then checking
    /// `<game_root>/sh2e_4k`, `<game_root>/mods/sh2_4k_textures(.zip)`, and workspace candidates.
    pub fn resolve_4k_texture_pack_dir(&self) -> Option<PathBuf> {
        if let Ok(env_dir) =
            std::env::var("SH2_4K_TEX_DIR").or_else(|_| std::env::var("SH2_4K_TEXTURE_DIR"))
        {
            let p = PathBuf::from(env_dir);
            if p.is_dir() || (p.is_file() && p.extension().is_some_and(|e| e == "zip")) {
                return Some(p);
            }
        }
        let mods_dir = self.resolve_mods_dir();
        let mods_4k = mods_dir.join("sh2_4k_textures");
        if mods_4k.is_dir() {
            return Some(mods_4k);
        }
        for rel in [
            "mods/sh2_4k_textures",
            "sh2e_4k",
            "mods/sh2_4k_textures/sh2_4k_albedo.zip",
            "mods/sh2_4k_textures.zip",
            "mods/sh2_4k_textures/sh2_4k_textures.zip",
        ] {
            let cand = self.game_root.join(rel);
            if cand.is_dir() || (cand.is_file() && cand.extension().is_some_and(|e| e == "zip")) {
                return Some(cand);
            }
        }
        for zip_name in ["sh2_4k_albedo.zip", "sh2_4k_textures.zip"] {
            let mods_4k_zip = mods_dir.join(zip_name);
            if mods_4k_zip.is_file() {
                return Some(mods_4k_zip);
            }
        }
        for cand in Self::DEFAULT_4K_TEXTURE_PACK_PATHS {
            let p = PathBuf::from(cand);
            if p.is_dir() || (p.is_file() && p.extension().is_some_and(|e| e == "zip")) {
                return Some(p);
            }
        }
        None
    }

    /// Resolves the 4K Colab Neural PBR Normal & Roughness Pack directory or `.zip` archive
    /// (`mods/sh2_4k_pbr_colab/`), if installed on disk.
    pub fn resolve_4k_neural_pbr_pack_dir(&self) -> Option<PathBuf> {
        if let Ok(env_dir) = std::env::var("SH2_4K_NEURAL_PBR_DIR") {
            let p = PathBuf::from(env_dir);
            if p.is_dir() || (p.is_file() && p.extension().is_some_and(|e| e == "zip")) {
                return Some(p);
            }
        }
        let mods_dir = self.resolve_mods_dir();
        let mods_pbr = mods_dir.join("sh2_4k_pbr_colab");
        if mods_pbr.is_dir() {
            return Some(mods_pbr);
        }
        for rel in [
            "mods/sh2_4k_pbr_colab",
            "mods/sh2_4k_pbr_colab/sh2_4k_normals_neural_pbr.zip",
            "mods/sh2_4k_pbr_colab/sh2_4k_normals.zip",
        ] {
            let cand = self.game_root.join(rel);
            if cand.is_dir() || (cand.is_file() && cand.extension().is_some_and(|e| e == "zip")) {
                return Some(cand);
            }
        }
        for cand in Self::DEFAULT_4K_NEURAL_PBR_PACK_PATHS {
            let p = PathBuf::from(cand);
            if p.is_dir() || (p.is_file() && p.extension().is_some_and(|e| e == "zip")) {
                return Some(p);
            }
        }
        None
    }

    /// Returns `true` when the 4K AI Super-Resolution Texture Pack (`map/`, `chr/`, `effect/`, `pic/` folder, or `.zip` archive) is present on disk.
    pub fn has_4k_texture_pack(&self) -> bool {
        self.resolve_4k_texture_pack_dir().is_some_and(|dir| {
            (dir.is_file() && dir.extension().is_some_and(|e| e == "zip"))
                || dir.join("map").is_dir()
                || dir.join("chr").is_dir()
                || dir.join("effect").is_dir()
                || dir.join("pic").is_dir()
                || dir.join("sh2_4k_albedo.zip").is_file()
                || dir.join("sh2_4k_textures.zip").is_file()
        })
    }

    /// Resolves the active 4K AI Cutaway, Puzzle & Map Pack directory (`mods/sh2_4k_textures/` or `mods/4k_cutaways/`, `SH2-91`).
    pub fn resolve_4k_cutaway_pack_dir(&self) -> Option<PathBuf> {
        if let Ok(env_dir) = std::env::var("SH2_4K_CUTAWAY_DIR") {
            let p = PathBuf::from(env_dir);
            if p.join("pic").is_dir() {
                return Some(p);
            }
        }
        let mods_dir = self.resolve_mods_dir();
        for cand in [
            mods_dir.join("sh2_4k_textures"),
            mods_dir.join("4k_cutaways"),
            self.game_root.join("mods/sh2_4k_textures"),
            self.game_root.join("mods/4k_cutaways"),
        ] {
            if cand.join("pic").is_dir() {
                return Some(cand);
            }
        }
        for cand in Self::DEFAULT_4K_CUTAWAY_PACK_PATHS {
            let p = PathBuf::from(cand);
            if p.join("pic").is_dir() {
                return Some(p);
            }
        }
        None
    }

    /// Returns `true` when the 4K AI Cutaway Pack (`mods/4k_cutaways/pic/`) is present on disk.
    pub fn has_4k_cutaway_pack(&self) -> bool {
        self.resolve_4k_cutaway_pack_dir().is_some()
    }
}

fn dir_has_4k_vsr_fmv(dir: &Path) -> bool {
    if dir.join("manifest.json").is_file() {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|e| {
        e.file_name()
            .to_str()
            .is_some_and(|n| n.ends_with("_4k_master.mp4"))
    })
}
