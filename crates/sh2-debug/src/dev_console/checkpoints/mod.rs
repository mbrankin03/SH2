//! Curated story checkpoint presets spanning all major chapters of *Letter from Silent Heaven*
//! (Stages `1..=52`) and *Born from a Wish* (Stages `53..=58`).
//!
//! Zero guessed coordinates (`AGENTS.md` §3): every preset references a verified retail `stage_id`
//! (`stage_room_descriptor`), verified `ITEM_CATALOG` item IDs, and resolves its spawn pose
//! dynamically via `sh2_core::campaign::resolve_canonical_stage_entry_pose` (or an explicit
//! binary-verified `spawn_pos_override` such as Stage 14 `cc50` outside Brookhaven Hospital).

pub(crate) mod act_flags;
mod presets;

use sh2_core::campaign::resolve_canonical_stage_entry_pose;
use sh2_core::room_loader::stage_room_descriptor;

pub use presets::PLAYTEST_CHECKPOINTS;

/// Canonical Act-Start checkpoint IDs used for Act-by-Act golden-path testing and savepack
/// generation (`Act 1A`, `Act 1B`, `Act 2A`, `Act 2B`, and `Born from a Wish`).
pub const ACT_START_CHECKPOINT_IDS: &[&str] = &[
    "woodside-1f",
    "town-west",
    "hospital-1f",
    "society",
    "prison",
    "labyrinth",
    "hotel-1f",
    "bfaw-start",
];

/// A curated playtest checkpoint preset selectable from the Dev Console GUI, `--checkpoint`,
/// or generated into save slots via `savepack`.
#[derive(Debug, Clone, Copy, PartialEq)]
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
    /// Optional explicit binary-verified spawn `(pos_mm, yaw_rad)` override (e.g. Stage 14
    /// Town West Night `cc50` outside Brookhaven Hospital vs daytime Rosewater Park `cc11`).
    pub spawn_pos_override: Option<([f32; 3], f32)>,
    /// Verified `(item_id, quantity)` pairs granted when warping to this checkpoint.
    pub starter_items: &'static [(u8, u16)],
    /// Verified `EventFlags` indices set for authentic act progression.
    pub preset_flags: &'static [usize],
}

impl CheckpointPreset {
    /// Resolves the binary-derived spawn pose `(pos_mm, yaw_rad)` for this checkpoint's stage.
    #[must_use]
    pub fn resolve_spawn_pose(&self) -> ([f32; 3], f32) {
        self.spawn_pos_override
            .unwrap_or_else(|| resolve_canonical_stage_entry_pose(self.stage_id))
    }

    /// Returns the canonical stage display name from `stage_room_descriptor`.
    #[must_use]
    pub fn stage_name(&self) -> &'static str {
        stage_room_descriptor(self.stage_id)
            .map(|d| d.stage_name)
            .unwrap_or("Unknown Stage")
    }
}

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
    fn checkpoint_stage_ids_and_act_flags_match_retail_parity() {
        // Verified retail stage IDs (SH2-247 off-by-one fixes)
        assert_eq!(find_checkpoint("town-dark").map(|c| c.stage_id), Some(14));
        assert_eq!(
            find_checkpoint("town-dark").and_then(|c| c.room_override),
            Some("cc50")
        );
        assert_eq!(find_checkpoint("society").map(|c| c.stage_id), Some(28));
        assert_eq!(find_checkpoint("prison").map(|c| c.stage_id), Some(31));
        assert_eq!(find_checkpoint("hotel-1f").map(|c| c.stage_id), Some(40));
        assert_eq!(find_checkpoint("hotel-312").map(|c| c.stage_id), Some(42));
        assert_eq!(find_checkpoint("hotel-ow").map(|c| c.stage_id), Some(44));
        assert_eq!(find_checkpoint("final-boss").map(|c| c.stage_id), Some(48));
        assert_eq!(find_checkpoint("HOSPITAL-OW").map(|c| c.stage_id), Some(22));
        assert_eq!(find_checkpoint("1").map(|c| c.id), Some("restroom"));

        // Wood Side 1F must NOT carry Flashlight (18) or flag 625 so Room 205 pickup works!
        let ws = find_checkpoint("woodside-1f").expect("woodside-1f");
        assert!(!ws.starter_items.iter().any(|&(id, _)| id == 18));
        assert!(!ws.preset_flags.contains(&625));

        // All canonical Act-Start checkpoint IDs must resolve cleanly.
        for &id in ACT_START_CHECKPOINT_IDS {
            assert!(
                find_checkpoint(id).is_some(),
                "missing Act-Start checkpoint '{id}'"
            );
        }
    }
}
