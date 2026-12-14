//! Layered Virtual File System (VFS) and drag-and-drop mod package discovery (`SH2-29`).
//!
//! # Override Precedence (`Common/FileSystemHooks.cpp` extended for `mods/`)
//! 1. **Active Mods (`mods/<mod_name>/` or `mods/<mod_name>.zip`)**: Ordered by descending
//!    load-order priority (higher priority wins).
//! 2. **SH2:EE Enhancements (`sh2e/`)**: HD texture, audio, and FMV overrides.
//! 3. **Vanilla Game Data (`data/`)**: Retail base assets.
//!
//! All path lookups are case-insensitive across path components on Linux/macOS to match
//! retail `sh2pc.exe` Windows filesystem semantics.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::formats::texture::zip_archive::{
    build_stored_zip_central_directory_index, read_indexed_entry_bytes,
    read_mod_entry_bytes_from_stored_zip,
};

/// Optional `mod.json` metadata manifest placed at the root of a mod folder or `.zip` archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModMetadata {
    /// Human-readable mod title (defaults to folder or `.zip` stem if omitted).
    #[serde(default)]
    pub name: String,
    /// Mod creator or team name.
    #[serde(default = "default_unknown_author")]
    pub author: String,
    /// Semantic or release version string.
    #[serde(default = "default_mod_version")]
    pub version: String,
    /// Short description displayed in the Options -> MODS detail box.
    #[serde(default)]
    pub description: String,
    /// Default load-order priority (higher values override lower values).
    #[serde(default)]
    pub priority: i32,
    /// Optional relative path to a preview thumbnail inside the mod package.
    #[serde(default)]
    pub preview_thumbnail: Option<String>,
}

fn default_unknown_author() -> String {
    "Unknown".to_string()
}

fn default_mod_version() -> String {
    "1.0".to_string()
}

impl Default for ModMetadata {
    fn default() -> Self {
        Self {
            name: String::new(),
            author: default_unknown_author(),
            version: default_mod_version(),
            description: String::new(),
            priority: 0,
            preview_thumbnail: None,
        }
    }
}

/// Backing storage format for a discovered drag-and-drop mod package.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModSource {
    /// Uncompressed directory under `mods/<mod_id>/`.
    Directory(PathBuf),
    /// Zero-compression (`ZIP_STORED`) archive under `mods/<mod_id>.zip`.
    StoredZip(PathBuf),
}

impl ModSource {
    /// Returns `true` if the mod is packaged as a `.zip` archive.
    #[must_use]
    pub fn is_zip(&self) -> bool {
        matches!(self, Self::StoredZip(_))
    }

    /// Returns the filesystem path to the mod directory or `.zip` archive.
    #[must_use]
    pub fn path(&self) -> &Path {
        match self {
            Self::Directory(p) | Self::StoredZip(p) => p.as_path(),
        }
    }
}

/// Discovered mod package with resolved metadata, load order, and override file inventory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModPackage {
    /// Stable identifier (folder name or `.zip` stem).
    pub id: String,
    /// Parsed `mod.json` metadata (or synthesized defaults).
    pub metadata: ModMetadata,
    /// Backing directory or `.zip` archive.
    pub source: ModSource,
    /// Whether the mod is currently enabled in `config.json`.
    pub enabled: bool,
    /// Effective load-order priority (higher values take precedence).
    pub priority: i32,
    /// Normalized relative asset paths provided by this mod (e.g. `pic/title.png`).
    pub overrides: Vec<String>,
}

/// Layered Virtual File System routing asset reads through `mods/` -> `sh2e/` -> `data/`.
#[derive(Debug, Clone)]
pub struct ModVfs {
    active_mods: Vec<ModPackage>,
    sh2e_dir: Option<PathBuf>,
    sh2ee_enabled: bool,
    data_dir: PathBuf,
}

impl ModVfs {
    /// Constructs a [`ModVfs`] from discovered [`ModPackage`] entries, retaining only enabled
    /// mods sorted by descending `priority` (then ascending `id` for determinism).
    #[must_use]
    pub fn from_packages(
        packages: &[ModPackage],
        sh2e_dir: Option<PathBuf>,
        data_dir: PathBuf,
    ) -> Self {
        let mut active_mods: Vec<ModPackage> =
            packages.iter().filter(|m| m.enabled).cloned().collect();
        active_mods.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
        let sh2ee_enabled = sh2e_dir.is_some();
        Self {
            active_mods,
            sh2e_dir,
            sh2ee_enabled,
            data_dir,
        }
    }

    /// Configures whether the `sh2e/` overlay layer is active (`SH2-302`).
    ///
    /// When `false` (strict 1:1 Vanilla PS2 mode), `sh2e/` is completely ignored.
    #[must_use]
    pub const fn with_sh2ee_enabled(mut self, enabled: bool) -> Self {
        self.sh2ee_enabled = enabled;
        self
    }

    /// Updates whether the `sh2e/` overlay layer is active at runtime (`SH2-302`).
    pub fn set_sh2ee_enabled(&mut self, enabled: bool) {
        self.sh2ee_enabled = enabled;
    }

    /// Returns `true` when both `sh2e_dir` is present and `sh2ee_enabled` is `true`.
    #[must_use]
    pub const fn is_sh2ee_enabled(&self) -> bool {
        self.sh2ee_enabled && self.sh2e_dir.is_some()
    }

    /// Returns the active enabled mods in descending priority order (highest precedence first).
    #[must_use]
    pub fn active_mods(&self) -> &[ModPackage] {
        &self.active_mods
    }

    /// Resolves a relative asset path to an on-disk file across directory-backed active `mods/`
    /// layers only (in descending priority order), checking `sh2e/` > `data/` > root.
    #[must_use]
    pub fn resolve_mod_file(&self, rel_path: impl AsRef<Path>) -> Option<PathBuf> {
        let rel = normalize_rel_path(rel_path.as_ref());
        for m in &self.active_mods {
            if let ModSource::Directory(ref root) = m.source {
                if let Some(p) = resolve_mod_dir_candidates(root, &rel) {
                    return Some(p);
                }
            }
        }
        None
    }

    /// Resolves a relative asset path to an on-disk file across directory-backed mods
    /// (`sh2e/` > `data/` > root), `sh2e/`, and `data/` (useful for streaming media).
    #[must_use]
    pub fn resolve_disk_path(&self, rel_path: impl AsRef<Path>) -> Option<PathBuf> {
        let rel = normalize_rel_path(rel_path.as_ref());
        for m in &self.active_mods {
            if let ModSource::Directory(ref root) = m.source {
                if let Some(p) = resolve_mod_dir_candidates(root, &rel) {
                    return Some(p);
                }
            }
        }
        if self.sh2ee_enabled {
            if let Some(ref sh2e) = self.sh2e_dir {
                if let Some(p) = resolve_in_dir_case_insensitive(sh2e, &rel) {
                    return Some(p);
                }
            }
        }
        resolve_in_dir_case_insensitive(&self.data_dir, &rel)
    }

    /// Resolves `rel_path` across `mods/` -> `sh2e/` (if enabled) -> `data/`, transparently
    /// discovering drop-in format upgrades (e.g., `.png`/`.dds` replacing `.tex`/`.tbn2`,
    /// `.glb` replacing `.mdl`, `.ogg`/`.wav` replacing `.adx`) (`SH2-302`).
    #[must_use]
    pub fn resolve_disk_path_with_format_upgrades(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Option<PathBuf> {
        let rel = normalize_rel_path(rel_path.as_ref());
        let candidates = format_upgrade_candidates(&rel);
        for m in &self.active_mods {
            if let ModSource::Directory(ref root) = m.source {
                for cand in &candidates {
                    if let Some(p) = resolve_mod_dir_candidates(root, cand) {
                        return Some(p);
                    }
                }
            }
        }
        if self.sh2ee_enabled {
            if let Some(ref sh2e) = self.sh2e_dir {
                for cand in &candidates {
                    if let Some(p) = resolve_in_dir_case_insensitive(sh2e, cand) {
                        return Some(p);
                    }
                }
            }
        }
        resolve_in_dir_case_insensitive(&self.data_dir, &rel)
    }

    /// Reads raw bytes from active `mods/` layers only, returning `(mod_id, bytes)` for the
    /// highest-priority mod that contains `rel_path`.
    #[must_use]
    pub fn read_mod_bytes(&self, rel_path: impl AsRef<Path>) -> Option<(String, Vec<u8>)> {
        let rel = normalize_rel_path(rel_path.as_ref());
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        for m in &self.active_mods {
            match &m.source {
                ModSource::Directory(root) => {
                    if let Some(p) = resolve_mod_dir_candidates(root, &rel) {
                        if let Ok(bytes) = fs::read(&p) {
                            return Some((m.id.clone(), bytes));
                        }
                    }
                }
                ModSource::StoredZip(zip_path) => {
                    if let Some(bytes) = read_mod_zip_entry(zip_path, &rel_str) {
                        return Some((m.id.clone(), bytes));
                    }
                }
            }
        }
        None
    }

    /// Reads raw bytes for `rel_path` across the full VFS hierarchy:
    /// `mods/` (descending priority) -> `sh2e/` -> `data/`.
    #[must_use]
    pub fn read_bytes(&self, rel_path: impl AsRef<Path>) -> Option<Vec<u8>> {
        if let Some((_mod_id, bytes)) = self.read_mod_bytes(&rel_path) {
            return Some(bytes);
        }
        let rel = normalize_rel_path(rel_path.as_ref());
        if self.sh2ee_enabled {
            if let Some(ref sh2e) = self.sh2e_dir {
                if let Some(p) = resolve_in_dir_case_insensitive(sh2e, &rel) {
                    if let Ok(bytes) = fs::read(&p) {
                        return Some(bytes);
                    }
                }
            }
        }
        if let Some(p) = resolve_in_dir_case_insensitive(&self.data_dir, &rel) {
            return fs::read(&p).ok();
        }
        None
    }

    /// Reads raw bytes for `rel_path` with transparent drop-in format upgrade discovery
    /// (`.png`/`.dds` for `.tex`/`.tbn2`, `.glb` for `.mdl`, `.ogg`/`.wav` for `.adx`) (`SH2-302`).
    #[must_use]
    pub fn read_bytes_with_format_upgrades(
        &self,
        rel_path: impl AsRef<Path>,
    ) -> Option<(PathBuf, Vec<u8>)> {
        let rel = normalize_rel_path(rel_path.as_ref());
        let candidates = format_upgrade_candidates(&rel);
        for m in &self.active_mods {
            for cand in &candidates {
                match &m.source {
                    ModSource::Directory(root) => {
                        if let Some(p) = resolve_mod_dir_candidates(root, cand) {
                            if let Ok(bytes) = fs::read(&p) {
                                return Some((p, bytes));
                            }
                        }
                    }
                    ModSource::StoredZip(zip_path) => {
                        let cand_str = cand.to_string_lossy().replace('\\', "/");
                        if let Some(bytes) = read_mod_zip_entry(zip_path, &cand_str) {
                            return Some((cand.clone(), bytes));
                        }
                    }
                }
            }
        }
        if self.sh2ee_enabled {
            if let Some(ref sh2e) = self.sh2e_dir {
                for cand in &candidates {
                    if let Some(p) = resolve_in_dir_case_insensitive(sh2e, cand) {
                        if let Ok(bytes) = fs::read(&p) {
                            return Some((p, bytes));
                        }
                    }
                }
            }
        }
        let p = resolve_in_dir_case_insensitive(&self.data_dir, &rel)?;
        let bytes = fs::read(&p).ok()?;
        Some((p, bytes))
    }
}

/// Builds prioritized drop-in format upgrade candidates for `rel` (`SH2-302`).
///
/// For example, `pic/etc/foo.tex` yields `["pic/etc/foo.png", "pic/etc/foo.dds", "pic/etc/foo.tex"]`,
/// and `chr/jms/hhh_jms.mdl` yields `["chr/jms/hhh_jms.glb", "model/hhh_jms.glb", "chr/jms/hhh_jms.mdl"]`.
#[must_use]
pub fn format_upgrade_candidates(rel: &Path) -> Vec<PathBuf> {
    let ext = rel
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase);
    let mut out = Vec::new();
    match ext.as_deref() {
        Some("tex" | "tbn2") => {
            out.push(rel.with_extension("png"));
            out.push(rel.with_extension("dds"));
            out.push(rel.to_path_buf());
        }
        Some("mdl") => {
            out.push(rel.with_extension("glb"));
            if let Some(stem) = rel.file_stem().and_then(|s| s.to_str()) {
                out.push(PathBuf::from("model").join(format!("{stem}.glb")));
            }
            out.push(rel.to_path_buf());
        }
        Some("adx") => {
            out.push(rel.with_extension("ogg"));
            out.push(rel.with_extension("wav"));
            out.push(rel.to_path_buf());
        }
        Some("sfd" | "bik") => {
            out.push(rel.with_extension("mp4"));
            out.push(rel.with_extension("bik"));
            if ext.as_deref() == Some("sfd") {
                out.push(rel.to_path_buf());
            }
        }
        _ => out.push(rel.to_path_buf()),
    }
    out
}

/// Returns `true` if `ext` (case-insensitive, without leading dot) is a supported SH2 mod asset extension.
#[must_use]
pub fn is_supported_mod_asset_ext(ext: &str) -> bool {
    matches!(
        ext.to_ascii_lowercase().as_str(),
        "dds"
            | "png"
            | "tex"
            | "tbn2"
            | "sfd"
            | "mp4"
            | "mkv"
            | "bik"
            | "sdm"
            | "wav"
            | "ogg"
            | "adx"
            | "aix"
            | "afs"
            | "bin"
            | "map"
            | "anm"
            | "mdl"
            | "cls"
            | "cam"
            | "cld"
            | "glb"
            | "mes"
            | "fcl"
            | "kg1"
            | "kg2"
    )
}

/// Scans `mods_dir` for uncompressed mod folders and `.zip` archives, merging persisted
/// `(id, enabled, priority)` settings from `config.json`.
#[must_use]
pub fn discover_mods(mods_dir: &Path, saved_entries: &[(String, bool, i32)]) -> Vec<ModPackage> {
    if !mods_dir.is_dir() {
        return Vec::new();
    }

    let saved_map: HashMap<&str, (bool, i32)> = saved_entries
        .iter()
        .map(|(id, en, prio)| (id.as_str(), (*en, *prio)))
        .collect();

    let mut packages = Vec::new();
    let Ok(entries) = fs::read_dir(mods_dir) else {
        return packages;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let Some(id) = path.file_name().and_then(|n| n.to_str()).map(String::from) else {
                continue;
            };
            let mut metadata = read_dir_mod_metadata(&path).unwrap_or_default();
            if metadata.name.is_empty() {
                metadata.name = id.clone();
            }
            let overrides = collect_dir_overrides(&path);
            let (enabled, priority) = saved_map
                .get(id.as_str())
                .copied()
                .unwrap_or((true, metadata.priority));
            packages.push(ModPackage {
                id,
                metadata,
                source: ModSource::Directory(path),
                enabled,
                priority,
                overrides,
            });
        } else if path.is_file()
            && path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("zip"))
        {
            let Some(id) = path.file_stem().and_then(|n| n.to_str()).map(String::from) else {
                continue;
            };
            let index = build_stored_zip_central_directory_index(&path);
            let mut metadata = index
                .as_ref()
                .and_then(|idx| read_indexed_entry_bytes(&path, idx, "mod.json"))
                .and_then(|b: Vec<u8>| serde_json::from_slice::<ModMetadata>(&b).ok())
                .unwrap_or_default();
            if metadata.name.is_empty() {
                metadata.name = id.clone();
            }
            let mut overrides = Vec::new();
            if let Some(ref index) = index {
                for key in &index.original_names {
                    if key.eq_ignore_ascii_case("mod.json") || key.ends_with('/') {
                        continue;
                    }
                    if let Some(ext) = Path::new(key.as_ref()).extension().and_then(|e| e.to_str())
                    {
                        if is_supported_mod_asset_ext(ext) {
                            overrides.push(key.to_string());
                        }
                    }
                }
            }
            overrides.sort();
            let (enabled, priority) = saved_map
                .get(id.as_str())
                .copied()
                .unwrap_or((true, metadata.priority));
            packages.push(ModPackage {
                id,
                metadata,
                source: ModSource::StoredZip(path),
                enabled,
                priority,
                overrides,
            });
        }
    }

    packages.sort_by(|a, b| b.priority.cmp(&a.priority).then_with(|| a.id.cmp(&b.id)));
    packages
}

fn read_mod_zip_entry(zip_path: &Path, rel_str: &str) -> Option<Vec<u8>> {
    read_mod_entry_bytes_from_stored_zip(zip_path, rel_str)
}

fn resolve_mod_dir_candidates(root: &Path, rel: &Path) -> Option<PathBuf> {
    for cand in [
        PathBuf::from("sh2e").join(rel),
        PathBuf::from("data").join(rel),
        rel.to_path_buf(),
    ] {
        if let Some(p) = resolve_in_dir_case_insensitive(root, &cand) {
            return Some(p);
        }
    }
    None
}

fn read_dir_mod_metadata(mod_root: &Path) -> Option<ModMetadata> {
    let meta_path = resolve_in_dir_case_insensitive(mod_root, Path::new("mod.json"))?;
    let bytes = fs::read(meta_path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn collect_dir_overrides(mod_root: &Path) -> Vec<String> {
    let mut out = Vec::new();
    collect_dir_overrides_rec(mod_root, mod_root, &mut out);
    out.sort();
    out
}

fn collect_dir_overrides_rec(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_dir_overrides_rec(root, &p, out);
        } else if p.is_file() {
            if let Ok(rel) = p.strip_prefix(root) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                if rel_str.eq_ignore_ascii_case("mod.json") {
                    continue;
                }
                if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
                    if is_supported_mod_asset_ext(ext) {
                        out.push(rel_str);
                    }
                }
            }
        }
    }
}

pub(crate) fn normalize_rel_path(rel: &Path) -> PathBuf {
    let s = rel.to_string_lossy().replace('\\', "/");
    let trimmed = s.trim_start_matches('/');
    let stripped = trimmed
        .strip_prefix("data/")
        .or_else(|| trimmed.strip_prefix("sh2e/"))
        .unwrap_or(trimmed);
    PathBuf::from(stripped)
}

pub(crate) fn resolve_in_dir_case_insensitive(base: &Path, rel: &Path) -> Option<PathBuf> {
    let direct = base.join(rel);
    if direct.exists() {
        return Some(direct);
    }
    let mut current = base.to_path_buf();
    for component in rel.components() {
        let target = component.as_os_str().to_string_lossy();
        let exact = current.join(target.as_ref());
        if exact.exists() {
            current = exact;
            continue;
        }
        let entries = fs::read_dir(&current).ok()?;
        let mut matched = None;
        for entry in entries.flatten() {
            if let Some(name) = entry.file_name().to_str() {
                if name.eq_ignore_ascii_case(target.as_ref()) {
                    matched = Some(entry.path());
                    break;
                }
            }
        }
        current = matched?;
    }
    if current.exists() {
        Some(current)
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
