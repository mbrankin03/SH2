//! Lazy-loaded cache of static room & outdoor `.kg2` shadow models (`SLUS_202.28`
//! `loadBgKG2_Replace` `0x00272630`, `sh2shd_add_map` `0x001a2990`, `SH2-397`).

use std::collections::HashMap;
#[cfg(test)]
use std::path::Path;
use std::path::PathBuf;

use sh2_assets::formats::kg::{parse_kg2, KgFile};
use sh2_renderer::shadow::MAX_BG_KG2_MAPS;

use super::super::super::super::room_code::StackRoomCode;

/// Maximum cached `.kg2` entries (present or missing probes) before evicting stale rooms
/// (`math-derived` `native-upgrade` host CPU cache budget: `8 * MAX_BG_KG2_MAPS` = 32 entries,
/// derived from `MAX_BG_KG2_MAPS = 4` in `SLUS_202.28` `sh2shd_add_map` `0x001a2990`).
const MAX_CACHED_KG2_ENTRIES: usize = MAX_BG_KG2_MAPS * 8;

/// Maps a canonical room or outdoor tile code (e.g. `"ap06"`, `"rr01"`, `"cb54"`) to its retail
/// relative `.kg2` path (`"data/bg/ap/ap06.kg2"`).
#[must_use]
pub(super) fn resolve_kg2_rel_path(room_code: &str) -> Option<String> {
    let trimmed = room_code.trim();
    if trimmed.len() < 3 {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    let area = &lower[..2];
    if !area.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    Some(format!("data/bg/{area}/{lower}.kg2"))
}

/// Loads and parses a `.kg2` file for `room_code` from `base_roots` (`data/bg/<area>/<code>.kg2`).
#[must_use]
pub(super) fn load_kg2_from_roots(room_code: &str, base_roots: &[PathBuf]) -> Option<KgFile> {
    let rel = resolve_kg2_rel_path(room_code)?;
    for base in base_roots {
        let full = base.join(&rel);
        if let Ok(bytes) = std::fs::read(&full) {
            if let Ok(kg) = parse_kg2(&bytes) {
                if !kg.parts.is_empty() {
                    tracing::debug!(
                        "[Shadow KG2] Loaded {} ({} parts) from {:?}",
                        room_code,
                        kg.parts.len(),
                        full
                    );
                    return Some(kg);
                }
            }
        }
    }
    None
}

/// Per-session cache of parsed static room & outdoor `.kg2` shadow models (`SH2-397`).
///
/// Caches both present files (`Some(KgFile)`) and missing probes (`None`) so rooms without a
/// `.kg2` file (e.g. `er01`, `ob01`) never touch the filesystem more than once.
pub(crate) struct Kg2RoomCache {
    base_roots: Vec<PathBuf>,
    entries: HashMap<String, Option<KgFile>>,
}

impl Default for Kg2RoomCache {
    fn default() -> Self {
        let resolver = sh2_assets::AssetPathResolver::resolve();
        let base_roots = vec![
            resolver.game_root,
            PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        ];
        Self {
            base_roots,
            entries: HashMap::new(),
        }
    }
}

impl Kg2RoomCache {
    #[cfg(test)]
    pub(super) fn with_roots(base_roots: Vec<PathBuf>) -> Self {
        Self {
            base_roots,
            entries: HashMap::new(),
        }
    }

    /// Ensures every room/tile code in `codes` (up to [`MAX_BG_KG2_MAPS`] = 4) is probed/loaded
    /// in the cache, evicting stale entries if the cache exceeds [`MAX_CACHED_KG2_ENTRIES`].
    pub(super) fn ensure_loaded<S: AsRef<str>>(&mut self, codes: &[S]) {
        if self.entries.len() > MAX_CACHED_KG2_ENTRIES {
            self.entries
                .retain(|k, _| codes.iter().any(|c| c.as_ref().eq_ignore_ascii_case(k)));
        }
        for code in codes.iter().take(MAX_BG_KG2_MAPS) {
            let key = StackRoomCode::from_str_ascii_lowercase(code.as_ref());
            if !self.entries.contains_key(key.as_str()) {
                let parsed = load_kg2_from_roots(key.as_str(), &self.base_roots);
                self.entries.insert(key.as_str().to_owned(), parsed);
            }
        }
    }

    /// Returns the cached [`KgFile`] for `code` if present and non-empty.
    #[must_use]
    pub(super) fn get(&self, code: &str) -> Option<&KgFile> {
        let key = StackRoomCode::from_str_ascii_lowercase(code);
        self.entries.get(key.as_str()).and_then(|opt| opt.as_ref())
    }

    #[cfg(test)]
    pub(super) fn has_root(&self, path: &Path) -> bool {
        self.base_roots.iter().any(|r| r == path)
    }
}
