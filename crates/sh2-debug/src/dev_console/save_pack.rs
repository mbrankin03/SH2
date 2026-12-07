//! Curated checkpoint save-slot pack generator (`SaveSlotRepository`).
//!
//! Pure domain logic in `sh2-debug` (no `wgpu`/`winit` dependencies, `AGENTS.md` §1) usable from
//! both the `savepack` Developer Console command and the `--generate-save-pack` CLI flag.

use std::path::Path;

use sh2_core::campaign::{
    resolve_room_id_for_stage_pos, CampaignSaveSnapshot, SaveSlotKind, SaveSlotRepository,
    SAVE_FORMAT_VERSION,
};
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::events::EventFlags;
use sh2_core::room_loader::stage_room_descriptor;
use sh2_core::scenario::ScenarioKind;
use sh2_core::ClearData;

use super::checkpoints::{
    find_checkpoint, CheckpointPreset, ACT_START_CHECKPOINT_IDS, PLAYTEST_CHECKPOINTS,
};

/// Builds a [`CampaignSaveSnapshot`] from a [`CheckpointPreset`] with authentic PS2/PC
/// `save_point_name_id` (`stage_id + 0x9D`, `m_card_x_msg_e.mes` Pause-menu Save Anywhere
/// convention, `SLUS_202.28` `SetSavePointName` `0x002479d0`).
#[must_use]
pub fn build_checkpoint_save_snapshot(
    cp: &CheckpointPreset,
    slot_index: usize,
) -> CampaignSaveSnapshot {
    let (pos, yaw) = cp.resolve_spawn_pose();
    let room_id = cp
        .room_override
        .map(str::to_string)
        .or_else(|| resolve_room_id_for_stage_pos(cp.stage_id, pos))
        .or_else(|| stage_room_descriptor(cp.stage_id).map(|d| d.default_room_id.to_string()))
        .unwrap_or_else(|| "er01".to_string());
    let mut flags = EventFlags::new();
    for &flag_id in cp.preset_flags {
        flags.set(flag_id, true);
    }
    CampaignSaveSnapshot {
        scenario: if cp.stage_id >= 53 {
            ScenarioKind::BornFromAWish
        } else {
            ScenarioKind::LetterFromSilentHeaven
        },
        stage_id: cp.stage_id,
        room_id,
        player_position: pos,
        player_yaw: yaw,
        action_difficulty: ActionDifficulty::Normal,
        riddle_difficulty: RiddleDifficulty::Normal,
        play_time_secs: (slot_index as f64) * 900.0,
        save_count: (slot_index + 1) as u32,
        save_version: SAVE_FORMAT_VERSION,
        save_point_name_id: cp.stage_id + 0x9D,
        secondary_timer_secs: 0.0,
        player_hp: 100.0,
        player_max_hp: 100.0,
        clear_data: ClearData::default(),
        previous_total_rank: 0,
        spray_pow: 0,
        event_flags_words: flags.to_words(),
        inventory_items: cp.starter_items.to_vec(),
        thumbnail_rgba: None,
        ending_tracker: sh2_core::endings::EndingPointTracker::default(),
        jms_damage_total: 0.0,
        mar_damage_by_enemy: 0.0,
        mar_damage_by_jms: 0.0,
    }
}

/// Writes all 24 curated [`PLAYTEST_CHECKPOINTS`] as `CampaignSaveSnapshot` files into `save_dir`
/// (cards `0..=1`, slots `0..=14`) so they appear immediately in the normal Load Game menu.
pub fn generate_checkpoint_save_pack(save_dir: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(save_dir)
        .map_err(|e| format!("Failed to create save dir {}: {e}", save_dir.display()))?;
    let repo = SaveSlotRepository::new(save_dir);
    let mut written = 0usize;

    for (idx, cp) in PLAYTEST_CHECKPOINTS.iter().enumerate() {
        let card = idx / 15;
        let slot = idx % 15;
        let snap = build_checkpoint_save_snapshot(cp, idx);

        repo.write_slot(card, slot, SaveSlotKind::Manual, &snap)
            .map_err(|e| format!("Failed writing slot card={card} slot={slot}: {e}"))?;
        written += 1;
    }

    Ok(written)
}

/// Writes the canonical Act-Start checkpoints ([`ACT_START_CHECKPOINT_IDS`]) into `save_dir`
/// (`card = 0`, slots `0..N`) for fast Act-by-Act playtesting and regression runs.
pub fn generate_act_start_save_pack(save_dir: &Path) -> Result<usize, String> {
    std::fs::create_dir_all(save_dir)
        .map_err(|e| format!("Failed to create save dir {}: {e}", save_dir.display()))?;
    let repo = SaveSlotRepository::new(save_dir);
    let mut written = 0usize;

    for (idx, &cp_id) in ACT_START_CHECKPOINT_IDS.iter().enumerate() {
        let cp = find_checkpoint(cp_id)
            .ok_or_else(|| format!("Unknown Act-Start checkpoint '{cp_id}'"))?;
        let snap = build_checkpoint_save_snapshot(cp, idx);
        repo.write_slot(0, idx, SaveSlotKind::Manual, &snap)
            .map_err(|e| format!("Failed writing Act-Start slot '{cp_id}': {e}"))?;
        written += 1;
    }

    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn generates_all_24_valid_checkpoint_save_slots() {
        let dir = std::env::temp_dir().join("sh2_debug_savepack_test");
        let _ = std::fs::remove_dir_all(&dir);
        let count = generate_checkpoint_save_pack(&dir).expect("write savepack");
        assert_eq!(count, PLAYTEST_CHECKPOINTS.len());

        let repo = SaveSlotRepository::new(&dir);
        let slots = repo.scan_slots(false, false);
        assert_eq!(slots.len(), PLAYTEST_CHECKPOINTS.len());
        assert!(slots.iter().all(|s| !s.is_corrupted));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
