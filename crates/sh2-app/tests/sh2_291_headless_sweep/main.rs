//! Autonomous headless retail-asset sweep of all `.dds` cutscenes, `.bik` FMVs, and 6-language
//! `.mes` subtitles & UI localization tables (`SH2-291`).
//!
//! - Fast-path (default / `cargo nextest run --workspace`): parses & steps all 104 cataloged `.dds`
//!   cutscenes + all uncataloged `.dds` files, verifies all 21 `.bik` FMVs (header + frame 0 +
//!   tail-seek EOF drain + multi-track `BinkAudioStream` + 9×6 `RETAIL_FMV_SUBTITLES`), and sweeps
//!   all retail `.mes` files through `parse_mes`, `MesInterpreter`, and `AtlasFont`.
//! - Nightly full-decode path (`SH2_SWEEP_FULL_BIK=1`): decodes every frame of all 21 `.bik` files
//!   to exact EOF.
//! - Strict CI gate (`SH2_REQUIRE_RETAIL=1`): fails loudly instead of skipping when retail assets
//!   are absent.

#![cfg(feature = "dev-tools")]

mod cutscenes_dds;
mod fmv_bik;
mod localization_mes;

use std::path::{Path, PathBuf};

/// All 6 retail Silent Hill 2 localization suffixes (`_e`, `_f`, `_g`, `_i`, `_s`, `_j`).
pub const RETAIL_LANGUAGES: [char; 6] = ['e', 'f', 'g', 'i', 's', 'j'];

/// Returns `true` when `SH2_SWEEP_FULL_BIK=1` is set (nightly full-frame `.bik` decode).
pub fn is_full_bik_sweep() -> bool {
    std::env::var("SH2_SWEEP_FULL_BIK")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

/// Returns `true` when `SH2_REQUIRE_RETAIL=1` is set (fail loudly if retail rip is missing).
pub fn require_retail_env() -> bool {
    std::env::var("SH2_REQUIRE_RETAIL")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
}

fn is_valid_retail_root(dir: &Path) -> bool {
    dir.join("data/demo").is_dir()
        && dir.join("data/movie").is_dir()
        && dir.join("data/etc/message").is_dir()
}

/// Discovers the retail Silent Hill 2 root directory (parent of `data/` and optional `sh2e/`).
///
/// Checks `SH2_DATA`, `SH2_RETAIL_DATA_DIR`, and standard workspace-relative rip paths.
/// When absent: panics if `SH2_REQUIRE_RETAIL=1`, otherwise returns `None` so GitHub-hosted
/// runners without retail assets skip cleanly.
pub fn require_retail_root() -> Option<PathBuf> {
    let mut candidates = Vec::new();

    if let Ok(sh2_data) = std::env::var("SH2_DATA") {
        let p = PathBuf::from(&sh2_data);
        if p.file_name().and_then(|s| s.to_str()) == Some("data") {
            if let Some(parent) = p.parent() {
                candidates.push(parent.to_path_buf());
            }
        }
        candidates.push(p.clone());
        candidates.push(p.join("Silent Hill 2"));
    }

    if let Ok(retail_dir) = std::env::var("SH2_RETAIL_DATA_DIR") {
        let p = PathBuf::from(retail_dir);
        candidates.push(p.join("Silent Hill 2"));
        candidates.push(p);
    }

    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    candidates.push(PathBuf::from(
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2",
    ));
    candidates.push(
        manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    );
    candidates.push(PathBuf::from(
        "Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip",
    ));
    candidates.push(manifest_dir.join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip"));

    for cand in candidates {
        if is_valid_retail_root(&cand) {
            return Some(cand);
        }
    }

    assert!(
        !require_retail_env(),
        "SH2_REQUIRE_RETAIL=1 is set, but retail Silent Hill 2 data directory was not found"
    );
    None
}
