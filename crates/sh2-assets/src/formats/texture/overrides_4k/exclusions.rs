//! Denylists and `exclude_map_tids.txt` parsing for 4K AI Master texture overrides (`SH2-225`,
//! `SH2-230`, `SH2-455`, `SH2-484`).

use std::collections::HashSet;
use std::fs;
use std::path::Path;

use super::super::TextureLoader;

impl TextureLoader {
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
}

/// Builds the initial excluded `.map` `tex_id` set by unioning
/// [`super::super::DEFAULT_EXCLUDED_WALL_MAP_TIDS`] (`SH2-455`),
/// [`super::super::DEFAULT_EXCLUDED_CORRUPT_4K_MAP_TIDS`] (`SH2-484`), and any optional user
/// `exclude_map_tids.txt` entries inside `ai_4k_dir` (`SH2-225`).
pub(in super::super) fn initial_excluded_map_tids(ai_4k_dir: Option<&Path>) -> HashSet<u32> {
    let mut out: HashSet<u32> = super::super::DEFAULT_EXCLUDED_WALL_MAP_TIDS
        .iter()
        .chain(super::super::DEFAULT_EXCLUDED_CORRUPT_4K_MAP_TIDS.iter())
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
pub(super) fn load_exclude_map_tids_from_dir(ai_4k_dir: Option<&Path>) -> HashSet<u32> {
    let mut out = HashSet::new();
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
