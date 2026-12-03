//! Data-driven indoor room resolver mapping `(stage_id, [x, y, z])` to the exact retail
//! indoor room identifier (`er01`/`er05`/`er09`/`er13`, `ap01..ap108`, `hp01..hp180`,
//! `ps01..ps195`, `rr01..rr95`, `ru01..ru73`, `ma01..ma85`, etc.).
//!
//! Each indoor room's `.cld` file contains its exact world-space 3D floor triangles (`fldofs`,
//! `SLUS_202.28` `_CL_CLDHEADER`) and shares its canonical room ID with its `.map` and `.cam`
//! counterparts (`loadBgAll_SetLoadRequestIndoor2x2` `0x00271420`). Area footprints are parsed
//! once per process and cached by area directory.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};

use sh2_assets::formats::cld::{parse_cld, FloorTriangle};
use sh2_assets::AssetPathResolver;

use crate::room_loader::stage_room_descriptor;
use crate::world::outdoor_grid::OutdoorArea;

use super::room_name::stage_glb_crd;
use super::stage_loader::room_area_dir;

/// Maps an indoor `Stage_Data::glb_crd` (`+0x24`, `5..=16`) to its canonical `data/` area
/// directory matching `SLUS_202.28` `FilesBgStageList` (`0x003401e0`) and `Event/stg_name.c`
/// `RoomName` (`0x001af0f0`) / `BlockNumber` (`0x001b09f0`):
/// - `5` -> `FilesBgStage_ob` (`bg/ob`)
/// - `6` -> `FilesBgStage_er` (`bg/er`, `RoomNameExtra` `0x001af2b0`: `er01/er05/er09/er13`)
/// - `7..=14` -> `bw`, `th`, `ap`, `hp`, `ps`, `rr`, `ru`, `qp`
/// - `15` -> `FilesBgStage_qt` (`0x00340180`, `bg/qt`, `sh2pc.exe` `0x0064f2f0`)
/// - `16` -> `bg2/ma` (*Born from a Wish* Baldwin Mansion)
///
/// Returns `None` for outdoor areas (`1..=4`) or out-of-range values.
#[must_use]
pub const fn indoor_area_dir_from_glb_crd(glb_crd: i32) -> Option<&'static str> {
    match glb_crd {
        5 => Some("bg/ob"),
        6 => Some("bg/er"),
        7 => Some("bg/bw"),
        8 => Some("bg/th"),
        9 => Some("bg/ap"),
        10 => Some("bg/hp"),
        11 => Some("bg/ps"),
        12 => Some("bg/rr"),
        13 => Some("bg/ru"),
        14 => Some("bg/qp"),
        15 => Some("bg/qt"),
        16 => Some("bg2/ma"),
        _ => None,
    }
}

/// Cached 2D XZ bounding box and 3D floor triangles for one retail indoor room `.cld`.
struct IndoorRoomFootprint {
    room_id: String,
    min_x: f32,
    max_x: f32,
    min_z: f32,
    max_z: f32,
    floors: Vec<FloorTriangle>,
}

static INDOOR_AREA_CACHE: OnceLock<Mutex<HashMap<String, Vec<IndoorRoomFootprint>>>> =
    OnceLock::new();

fn load_area_footprints(area_dir: &str) -> Vec<IndoorRoomFootprint> {
    let resolver = AssetPathResolver::resolve();
    let dir_path = resolver.game_root.join("data").join(area_dir);
    let Ok(entries) = std::fs::read_dir(&dir_path) else {
        return Vec::new();
    };

    let mut footprints = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("cld") {
            continue;
        }
        let Some(stem) = path.file_stem().and_then(|s| s.to_str()) else {
            continue;
        };
        let room_id = stem.to_ascii_lowercase();
        // Ensure a matching `.map` exists (skips orphan `.cld` files like `hp26.cld`).
        if !dir_path.join(format!("{room_id}.map")).is_file() {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        let Ok(cld) = parse_cld(&bytes) else {
            continue;
        };
        if cld.floors.is_empty() {
            continue;
        }
        let mut min_x = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut min_z = f32::INFINITY;
        let mut max_z = f32::NEG_INFINITY;
        for tri in &cld.floors {
            for v in &tri.v {
                min_x = min_x.min(v[0]);
                max_x = max_x.max(v[0]);
                min_z = min_z.min(v[2]);
                max_z = max_z.max(v[2]);
            }
        }
        footprints.push(IndoorRoomFootprint {
            room_id,
            min_x,
            max_x,
            min_z,
            max_z,
            floors: cld.floors,
        });
    }
    // Deterministic ordering by room_id for reproducible tie-breaking.
    footprints.sort_by(|a, b| a.room_id.cmp(&b.room_id));
    footprints
}

/// Resolves the retail indoor room identifier (e.g. `"er05"`, `"ap34"`, `"hp101"`, `"rr49"`)
/// whose `.cld` floor triangles cover `pos = [x, y, z]` (PS2 world millimeters) for indoor
/// `stage_id` (`1..=58`).
///
/// Returns `None` for outdoor stages (`OutdoorArea::from_stage_id(stage_id).is_some()`),
/// stages without `.cld` floor files (e.g. Stage 52 `qp05` Dog Ending cutscene room), or when
/// retail assets are unavailable.
#[must_use]
pub fn resolve_indoor_room_id(stage_id: u16, pos: [f32; 3]) -> Option<String> {
    let glb_crd = stage_glb_crd(stage_id);
    if OutdoorArea::from_glb_crd(glb_crd).is_some() {
        return None;
    }
    let area_dir = if let Some(dir) = indoor_area_dir_from_glb_crd(glb_crd) {
        dir.to_string()
    } else {
        let desc = stage_room_descriptor(stage_id)?;
        room_area_dir(desc.default_room_id)
    };

    let cache = INDOOR_AREA_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache.lock().ok()?;
    let footprints = guard
        .entry(area_dir.clone())
        .or_insert_with(|| load_area_footprints(&area_dir));

    let [px, py, pz] = pos;
    let mut best_match: Option<(&str, f32)> = None;

    for fp in footprints.iter() {
        if px < fp.min_x || px > fp.max_x || pz < fp.min_z || pz > fp.max_z {
            continue;
        }
        for tri in &fp.floors {
            if let Some(floor_y) = tri.sample_height(px, pz) {
                let dy = (floor_y - py).abs();
                let is_better = match best_match {
                    None => true,
                    Some((_, best_dy)) => dy < best_dy,
                };
                if is_better {
                    best_match = Some((&fp.room_id, dy));
                }
            }
        }
    }

    best_match.map(|(id, _)| id.to_string())
}
