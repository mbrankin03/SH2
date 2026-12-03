//! Curated story checkpoint presets spanning all major chapters of *Letter from Silent Heaven*
//! (Stages `1..=52`) and *Born from a Wish* (Stages `53..=58`).
//!
//! Zero guessed coordinates (`AGENTS.md` §3): every preset references a verified retail `stage_id`
//! (`stage_room_descriptor`), verified `ITEM_CATALOG` item IDs, and resolves its spawn pose
//! dynamically via `sh2_core::campaign::resolve_canonical_stage_entry_pose` from retail
//! `Event_List` + `ev_pos` door tables.

use sh2_core::campaign::resolve_canonical_stage_entry_pose;
use sh2_core::room_loader::stage_room_descriptor;

/// Retail `ITEM_CATALOG` item IDs (`crates/sh2-core/src/inventory/catalog.rs`).
const ITEM_HEALTH_DRINK: u8 = 1;
const ITEM_FIRST_AID_KIT: u8 = 2;
const ITEM_HANDGUN: u8 = 4;
const ITEM_HANDGUN_BULLETS: u8 = 5;
const ITEM_SHOTGUN: u8 = 6;
const ITEM_SHOTGUN_SHELLS: u8 = 7;
const ITEM_HUNTING_RIFLE: u8 = 8;
const ITEM_RIFLE_SHELLS: u8 = 9;
const ITEM_REVOLVER: u8 = 10;
const ITEM_REVOLVER_BULLETS: u8 = 11;
const ITEM_WOODEN_PLANK: u8 = 13;
const ITEM_STEEL_PIPE: u8 = 14;
const ITEM_CHINESE_CLEAVER: u8 = 17;
const ITEM_FLASHLIGHT: u8 = 18;
const ITEM_RADIO: u8 = 19;
const ITEM_PHOTO_OF_MARY: u8 = 20;
const ITEM_LETTER_FROM_MARY: u8 = 21;

/// Verified `EventFlags` IDs (`crates/sh2-core/src/campaign/cutscene_handoff.rs`):
/// - Flag `32` (`0x20`): Stage 2 `first_toilet` intro completed.
/// - Flag `33` (`0x21`): Stage 3 `tenbou` intro completed.
/// - Flag `517` (`0x205`): `tenbou` BGM switch (`sh2pc.exe` `0x005a0936`).
/// - Flag `1504` (`0x5e0`): `tenbou` post-demo flag A (`sh2pc.exe` `0x005a08b9`).
/// - Flag `1553` (`0x611`): `tenbou` post-demo flag B (`sh2pc.exe` `0x005a08c2`).
const FLAG_INTRO_TOILET_DONE: usize = 0x0020;
const FLAG_INTRO_TENBOU_DONE: usize = 0x0021;
const FLAG_TENBOU_BGM_SWITCH: usize = 517;
const FLAG_TENBOU_POST_A: usize = 1504;
const FLAG_TENBOU_POST_B: usize = 1553;

/// A curated playtest checkpoint preset selectable from the Dev Console GUI, `--checkpoint`,
/// or generated into save slots via `savepack`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckpointPreset {
    /// Short CLI/command identifier (e.g. `"woodside-1f"`, `"hospital-1f"`, `"hotel-312"`).
    pub id: &'static str,
    /// Human-readable title displayed in the Dev Console GUI.
    pub label: &'static str,
    /// Act / scenario grouping label.
    pub chapter: &'static str,
    /// Retail stage ID (`1..=58`, `StgOverlayGetStageData` `0x00228670` / `0x00494ec0`).
    pub stage_id: u16,
    /// Optional explicit room override; `None` uses the stage's canonical entry room.
    pub room_override: Option<&'static str>,
    /// Verified `(item_id, quantity)` pairs granted when warping to this checkpoint.
    pub starter_items: &'static [(u8, u16)],
    /// Verified `EventFlags` indices set so prologue cutscenes don't re-trigger unexpectedly.
    pub preset_flags: &'static [usize],
}

impl CheckpointPreset {
    /// Resolves the binary-derived spawn pose `(pos_mm, yaw_rad)` for this checkpoint's stage.
    #[must_use]
    pub fn resolve_spawn_pose(&self) -> ([f32; 3], f32) {
        resolve_canonical_stage_entry_pose(self.stage_id)
    }

    /// Returns the canonical stage display name from `stage_room_descriptor`.
    #[must_use]
    pub fn stage_name(&self) -> &'static str {
        stage_room_descriptor(self.stage_id)
            .map(|d| d.stage_name)
            .unwrap_or("Unknown Stage")
    }
}

const GEAR_OPENING: &[(u8, u16)] = &[(ITEM_PHOTO_OF_MARY, 1), (ITEM_LETTER_FROM_MARY, 1)];

const GEAR_TOWN_EAST: &[(u8, u16)] = &[
    (ITEM_PHOTO_OF_MARY, 1),
    (ITEM_LETTER_FROM_MARY, 1),
    (ITEM_RADIO, 1),
    (ITEM_WOODEN_PLANK, 1),
    (ITEM_HEALTH_DRINK, 2),
];

const GEAR_APARTMENTS: &[(u8, u16)] = &[
    (ITEM_PHOTO_OF_MARY, 1),
    (ITEM_LETTER_FROM_MARY, 1),
    (ITEM_FLASHLIGHT, 1),
    (ITEM_RADIO, 1),
    (ITEM_WOODEN_PLANK, 1),
    (ITEM_HANDGUN, 1),
    (ITEM_HANDGUN_BULLETS, 40),
    (ITEM_HEALTH_DRINK, 3),
    (ITEM_FIRST_AID_KIT, 1),
];

const GEAR_HOSPITAL: &[(u8, u16)] = &[
    (ITEM_PHOTO_OF_MARY, 1),
    (ITEM_LETTER_FROM_MARY, 1),
    (ITEM_FLASHLIGHT, 1),
    (ITEM_RADIO, 1),
    (ITEM_STEEL_PIPE, 1),
    (ITEM_HANDGUN, 1),
    (ITEM_HANDGUN_BULLETS, 60),
    (ITEM_SHOTGUN, 1),
    (ITEM_SHOTGUN_SHELLS, 18),
    (ITEM_HEALTH_DRINK, 4),
    (ITEM_FIRST_AID_KIT, 2),
];

const GEAR_LATE_GAME: &[(u8, u16)] = &[
    (ITEM_PHOTO_OF_MARY, 1),
    (ITEM_LETTER_FROM_MARY, 1),
    (ITEM_FLASHLIGHT, 1),
    (ITEM_RADIO, 1),
    (ITEM_STEEL_PIPE, 1),
    (ITEM_HANDGUN, 1),
    (ITEM_HANDGUN_BULLETS, 80),
    (ITEM_SHOTGUN, 1),
    (ITEM_SHOTGUN_SHELLS, 24),
    (ITEM_HUNTING_RIFLE, 1),
    (ITEM_RIFLE_SHELLS, 12),
    (ITEM_HEALTH_DRINK, 5),
    (ITEM_FIRST_AID_KIT, 3),
];

const GEAR_MARIA_BFAW: &[(u8, u16)] = &[
    (ITEM_REVOLVER, 1),
    (ITEM_REVOLVER_BULLETS, 30),
    (ITEM_CHINESE_CLEAVER, 1),
    (ITEM_HEALTH_DRINK, 2),
    (ITEM_FIRST_AID_KIT, 1),
];

const FLAGS_POST_INTRO: &[usize] = &[
    FLAG_INTRO_TOILET_DONE,
    FLAG_INTRO_TENBOU_DONE,
    FLAG_TENBOU_BGM_SWITCH,
    FLAG_TENBOU_POST_A,
    FLAG_TENBOU_POST_B,
];

/// Curated playtest checkpoints covering the entire Silent Hill 2 campaign + Born From a Wish.
pub const PLAYTEST_CHECKPOINTS: &[CheckpointPreset] = &[
    CheckpointPreset {
        id: "restroom",
        label: "01. Opening Restroom (er01)",
        chapter: "Act 1",
        stage_id: 2,
        room_override: None,
        starter_items: GEAR_OPENING,
        preset_flags: &[FLAG_INTRO_TOILET_DONE],
    },
    CheckpointPreset {
        id: "observation",
        label: "02. Observation Deck (ob01)",
        chapter: "Act 1",
        stage_id: 3,
        room_override: None,
        starter_items: GEAR_OPENING,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "forest",
        label: "03. Forest Trail & Graveyard (ca11)",
        chapter: "Act 1",
        stage_id: 4,
        room_override: None,
        starter_items: GEAR_OPENING,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "town-east",
        label: "04. Silent Hill Town East (cb54)",
        chapter: "Act 1",
        stage_id: 5,
        room_override: None,
        starter_items: GEAR_TOWN_EAST,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "woodside-1f",
        label: "05. Wood Side Apartments 1F (ap01)",
        chapter: "Act 1",
        stage_id: 6,
        room_override: None,
        starter_items: GEAR_APARTMENTS,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "woodside-2f",
        label: "06. Wood Side Apartments 2F (ap34)",
        chapter: "Act 1",
        stage_id: 7,
        room_override: None,
        starter_items: GEAR_APARTMENTS,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "bluecreek-1f",
        label: "07. Blue Creek Apartments 1F (ap84)",
        chapter: "Act 1",
        stage_id: 10,
        room_override: None,
        starter_items: GEAR_APARTMENTS,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "ph-stairwell",
        label: "08. Blue Creek Stairwell - PH Boss (ap108)",
        chapter: "Act 1",
        stage_id: 12,
        room_override: None,
        starter_items: GEAR_APARTMENTS,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "town-west",
        label: "09. Town West & Rosewater Park (cc11)",
        chapter: "Act 1",
        stage_id: 14,
        room_override: None,
        starter_items: GEAR_APARTMENTS,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "bowling",
        label: "10. Pete's Bowl-O-Rama (bw01)",
        chapter: "Act 1",
        stage_id: 15,
        room_override: None,
        starter_items: GEAR_APARTMENTS,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "hospital-1f",
        label: "11. Brookhaven Hospital 1F (hp01)",
        chapter: "Act 1",
        stage_id: 18,
        room_override: None,
        starter_items: GEAR_HOSPITAL,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "hospital-ow",
        label: "12. Brookhaven Otherworld 1F (hp101)",
        chapter: "Act 1",
        stage_id: 22,
        room_override: None,
        starter_items: GEAR_HOSPITAL,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "town-dark",
        label: "13. Silent Hill Town Dark (cd01)",
        chapter: "Act 2",
        stage_id: 29,
        room_override: None,
        starter_items: GEAR_HOSPITAL,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "society",
        label: "14. Historical Society (ps01)",
        chapter: "Act 2",
        stage_id: 30,
        room_override: None,
        starter_items: GEAR_HOSPITAL,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "prison",
        label: "15. Toluca Prison North (ps45)",
        chapter: "Act 2",
        stage_id: 32,
        room_override: None,
        starter_items: GEAR_LATE_GAME,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "labyrinth",
        label: "16. Labyrinth West (ps101)",
        chapter: "Act 2",
        stage_id: 34,
        room_override: None,
        starter_items: GEAR_LATE_GAME,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "eddie-boss",
        label: "17. Meat Locker - Eddie Boss (ps189)",
        chapter: "Act 2",
        stage_id: 37,
        room_override: None,
        starter_items: GEAR_LATE_GAME,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "toluca-lake",
        label: "18. Toluca Lake Rowboat (cd01)",
        chapter: "Act 2",
        stage_id: 38,
        room_override: None,
        starter_items: GEAR_LATE_GAME,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "hotel-1f",
        label: "19. Lakeview Hotel 1F (rr25)",
        chapter: "Act 2",
        stage_id: 40,
        room_override: None,
        starter_items: GEAR_LATE_GAME,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "hotel-312",
        label: "20. Lakeview Hotel 3F - Room 312 (rr91)",
        chapter: "Act 2",
        stage_id: 42,
        room_override: None,
        starter_items: GEAR_LATE_GAME,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "hotel-ow",
        label: "21. Lakeview Hotel Otherworld 1F (ru01)",
        chapter: "Act 2",
        stage_id: 44,
        room_override: None,
        starter_items: GEAR_LATE_GAME,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "final-boss",
        label: "22. Lakeview Hotel Final Boss (ru73)",
        chapter: "Act 2",
        stage_id: 47,
        room_override: None,
        starter_items: GEAR_LATE_GAME,
        preset_flags: FLAGS_POST_INTRO,
    },
    CheckpointPreset {
        id: "bfaw-start",
        label: "23. Born From a Wish - Heaven's Night (th09)",
        chapter: "BfAW",
        stage_id: 53,
        room_override: None,
        starter_items: GEAR_MARIA_BFAW,
        preset_flags: &[],
    },
    CheckpointPreset {
        id: "bfaw-mansion",
        label: "24. Born From a Wish - Baldwin Mansion 1F (ma01)",
        chapter: "BfAW",
        stage_id: 55,
        room_override: None,
        starter_items: GEAR_MARIA_BFAW,
        preset_flags: &[],
    },
];

/// Looks up a [`CheckpointPreset`] by case-insensitive ID, prefix, or 1-based index.
#[must_use]
pub fn find_checkpoint(query: &str) -> Option<&'static CheckpointPreset> {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(one_based) = trimmed.parse::<usize>() {
        if one_based >= 1 && one_based <= PLAYTEST_CHECKPOINTS.len() {
            return Some(&PLAYTEST_CHECKPOINTS[one_based - 1]);
        }
    }
    let lower = trimmed.to_ascii_lowercase();
    PLAYTEST_CHECKPOINTS
        .iter()
        .find(|cp| cp.id == lower)
        .or_else(|| {
            PLAYTEST_CHECKPOINTS.iter().find(|cp| {
                cp.id.starts_with(&lower) || cp.label.to_ascii_lowercase().contains(&lower)
            })
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_checkpoints_have_valid_stages_and_finite_binary_poses() {
        for cp in PLAYTEST_CHECKPOINTS {
            assert!(
                (1..=58).contains(&cp.stage_id),
                "Checkpoint '{}' has out-of-range stage {}",
                cp.id,
                cp.stage_id
            );
            assert!(
                stage_room_descriptor(cp.stage_id).is_some(),
                "Checkpoint '{}' missing stage descriptor",
                cp.id
            );
            let (pos, yaw) = cp.resolve_spawn_pose();
            assert!(pos.iter().all(|v| v.is_finite()) && yaw.is_finite());
        }
    }

    #[test]
    fn checkpoint_lookup_matches_id_prefix_and_index() {
        assert_eq!(find_checkpoint("hotel-312").map(|c| c.stage_id), Some(42));
        assert_eq!(find_checkpoint("HOSPITAL-OW").map(|c| c.stage_id), Some(22));
        assert_eq!(find_checkpoint("1").map(|c| c.id), Some("restroom"));
        assert_eq!(find_checkpoint("prison").map(|c| c.stage_id), Some(32));
    }
}
