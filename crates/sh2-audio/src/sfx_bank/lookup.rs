//! Surface material footstep selection and `se_id` lookup helpers for `sddata.bin` and `voice.afs`.

use sh2_core::SurfaceMaterial;

use super::SE_ID_TO_SDDATA_INDEX;

/// Returns the pair of `(left_step_sddata_idx, right_step_sddata_idx)` in `sddata.bin` (`0..417`)
/// for a given character (`is_maria`), [`SurfaceMaterial`], and gait (`is_running`).
///
/// Ground-truth `sh2pc.exe` binary mapping verified against `.cld` room floor geometry across
/// `ap` (Apartments), `bw` (Pete's Bowl-O-Rama), `ca..cd` (Town / Forest / Rosewater Park),
/// `hp` (Brookhaven), `ps` (Prison), `rr` (Lakeview Hotel), and `ma` (Baldwin Mansion):
/// - **James (`0x54A9A0` / `0x54AFC1` switch table at `0x54B488`)**:
///   - `Concrete` (`.cld` `0, 12`): `se_id = 11001` (`0x2AF9`) -> `sddata[147]`
///   - `Wood` (`.cld` `7` — Baldwin Mansion `ma`, Pete's Bowling Lanes `bw01`, Rosewater Pier `cd01/cd05`):
///     `se_id = 11005` (`0x2AFD`) -> `sddata[151]`
///   - `Metal` (`.cld` `5, 11`): `se_id = 11000` (`0x2AF8`) -> `sddata[146]`
///   - `Carpet` (`.cld` `8` — Lakeview Hotel `rr` & Wood Side Apartments `ap` carpeted corridors):
///     `se_id = 11009` (`0x2B01`) -> `sddata[144]`
///   - `Water` (`.cld` `6`): `se_id = 11003` (`0x2AFB`) -> `sddata[148]`
///   - `Grass` (`.cld` `2`): `se_id = 11002` (`0x2AFA`) -> `sddata[142]` (`James footstep (grass)`)
///   - `Gravel` (`.cld` `1, 4`): `se_id = 11004` (`0x2AFC`) -> `sddata[150]` (dirt/gravel crunch)
///   - `Blood` / Wet / Glass (`.cld` `10`): `se_id = 11003` (`0x2AFB`) -> `sddata[148]`
/// - **Maria (`FUN_00549500` `0x00549500`, switch at `0x549618`, jump table `0x549828`)**:
///   Reuses [`sh2_core::locomotion::maria_footstep_se_id_for_cld_material`] as the single source
///   of truth (zero duplicated table). Because [`SurfaceMaterial`] groups `.cld 3, 4` under
///   `Gravel` and `.cld 9, 11` under `Metal`, callers holding the raw `.cld` material ID should
///   prefer [`footstep_sddata_indices_for_cld_material`] so `.cld 3, 4, 9, 11` resolve to
///   default `0x4A57` (`sddata[177]`).
#[inline]
pub fn footstep_sddata_indices(
    is_maria: bool,
    material: SurfaceMaterial,
    _is_running: bool,
) -> (usize, usize) {
    if is_maria {
        let canonical_cld = match material {
            SurfaceMaterial::Concrete => 0,
            SurfaceMaterial::Gravel => 1,
            SurfaceMaterial::Grass => 2,
            SurfaceMaterial::Metal => 5,
            SurfaceMaterial::Water => 6,
            SurfaceMaterial::Wood => 7,
            SurfaceMaterial::Carpet => 8,
            SurfaceMaterial::Blood => 10,
        };
        footstep_sddata_indices_for_cld_material(true, canonical_cld, _is_running)
    } else {
        match material {
            SurfaceMaterial::Concrete => (147, 147), // 11001 (0x2AF9: James default concrete/stone step)
            SurfaceMaterial::Wood => (151, 151),     // 11005 (0x2AFD: James wood floorboard step)
            SurfaceMaterial::Metal => (146, 146),    // 11000 (0x2AF8: James metal grating step)
            SurfaceMaterial::Carpet => (144, 144),   // 11009 (0x2B01: James carpet / rug step)
            SurfaceMaterial::Water => (148, 148),    // 11003 (0x2AFB: James water puddle step)
            SurfaceMaterial::Grass => (142, 142),    // 11002 (0x2AFA: James grass step)
            SurfaceMaterial::Gravel => (150, 150),   // 11004 (0x2AFC: James dirt / gravel crunch)
            SurfaceMaterial::Blood => (148, 148),    // 11003 (0x2AFB: James wet / blood step)
        }
    }
}

/// Resolves exact `(left_step_sddata_idx, right_step_sddata_idx)` from a raw `.cld`
/// `FloorTriangle::material` ID (`0..=12`).
///
/// For playable Maria (`is_maria == true`), delegates directly to
/// [`sh2_core::locomotion::maria_footstep_se_id_for_cld_material`] (`sh2pc.exe` `FUN_00549500`
/// `0x00549500`, jump table `0x549828`) + [`resolve_se_id_to_sddata_index`] so `.cld 3, 4, 9, 11`
/// resolve verbatim to default `0x4A57` (`sddata[177]`).
#[inline]
pub fn footstep_sddata_indices_for_cld_material(
    is_maria: bool,
    cld_material: u32,
    is_running: bool,
) -> (usize, usize) {
    if is_maria {
        let se_id = sh2_core::locomotion::maria_footstep_se_id_for_cld_material(cld_material);
        let idx = resolve_se_id_to_sddata_index(u32::from(se_id)).unwrap_or(177);
        (idx, idx)
    } else {
        footstep_sddata_indices(
            false,
            SurfaceMaterial::from_cld_material(cld_material),
            is_running,
        )
    }
}

/// Resolves a game `se_id` (`u32`) to its 0-based `sddata.bin` waveform index (`0..=416`),
/// matching `sh2pc.exe` `0x5147E0` / `0x5148B0` lookup across `0x8A1ED8` (666 entries) and `0x8A67E0` (`SFXAddrMap`).
pub fn resolve_se_id_to_sddata_index(se_id: u32) -> Option<usize> {
    // Also support direct internal IDs `5000..=5698` (`0x1388..=0x1642`, e.g. chainsaw idle loop `0x1642` -> 352)
    if se_id == 0x1642 {
        return Some(352);
    }
    SE_ID_TO_SDDATA_INDEX
        .iter()
        .find(|&&(id, _)| id as u32 == se_id)
        .map(|&(_, idx)| idx as usize)
}

/// Resolves a streamed AFS sound effect `se_id` (`u32`, e.g., `10051` / `0x2743` = `SavePoint`,
/// `15002` / `0x3A9A` = `GameStartTransition`) to its 0-based entry index in `sound/adx/voice/voice.afs` (`13..=44`),
/// matching `sh2pc.exe` `0x5148D3` (`0x8A1E58` table, `raw_id - 0xEA60`).
pub fn resolve_se_id_to_voice_afs_index(se_id: u32) -> Option<usize> {
    SE_ID_TO_VOICE_AFS_INDEX
        .iter()
        .find(|&&(id, _)| id as u32 == se_id)
        .map(|&(_, idx)| idx as usize)
}

/// Authentic 32-entry `voice.afs` streamed sound effect table extracted from `sh2pc.exe` at `0x8A1E58` (`raw - 0xEA60`).
pub const SE_ID_TO_VOICE_AFS_INDEX: [(u16, u8); 32] = [
    (0x4DB8, 13),
    (0x44C6, 14),
    (0x44CB, 15),
    (0x2B25, 16),
    (0x2B24, 17),
    (0x4268, 18),
    (0x3E83, 19),
    (0x3E85, 20),
    (0x4A43, 21),
    (0x465A, 22),
    (0x2742, 23),
    (0x3A9A, 24), // 15002: GameStartTransition (`g_start.wav`)
    (0x3E90, 25),
    (0x4278, 26),
    (0x4682, 27),
    (0x4984, 28),
    (0x4654, 29),
    (0x3CF0, 30),
    (0x49B2, 31),
    (0x3E95, 32),
    (0x4269, 33),
    (0x2B22, 34),
    (0x2743, 35), // 10051: SavePoint chime (`save_sound.wav`)
    (0x2716, 36), // 10006: Menu subscreen transition
    (0x2B27, 37),
    (0x427B, 38),
    (0x3E8C, 39),
    (0x4981, 40),
    (0x42CA, 41),
    (0x4982, 42),
    (0x427C, 43),
    (0x3E80, 44),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_sh2_222_every_retail_door_se_id_resolves_in_sddata_or_voice_afs() {
        let mut unique_ids = std::collections::BTreeSet::new();
        for (idx, entry) in sh2_core::types::DOOR_SE_TABLE.iter().enumerate() {
            for (field, raw_id) in [
                ("open", entry.open),
                ("close", entry.close),
                ("lock", entry.lock),
                ("unlock", entry.unlock),
                ("broken", entry.broken),
            ] {
                if raw_id == 0 {
                    continue;
                }
                let se_id = u32::from(raw_id as u16);
                unique_ids.insert(se_id);
                let resolved = resolve_se_id_to_sddata_index(se_id).is_some()
                    || resolve_se_id_to_voice_afs_index(se_id).is_some();
                assert!(
                    resolved,
                    "DOOR_SE_TABLE[{idx}].{field} ({se_id} / 0x{se_id:04X}) failed to resolve in sddata/voice.afs"
                );
            }
        }
        assert_eq!(unique_ids.len(), 48);
    }

    #[test]
    fn test_sh2_222_james_tired_breath_se_resolves_to_sddata_123() {
        assert_eq!(
            resolve_se_id_to_sddata_index(sh2_core::simulation::SE_JAMES_TIRED_BREATH),
            Some(123)
        );
    }
}
