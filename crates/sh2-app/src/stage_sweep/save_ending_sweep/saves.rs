//! Save/load JSON + portable binary (`SH2S`) round-trip and `CheckSaveData` validation checks.

use sh2_core::campaign::save::{
    validate_save_data, CampaignSaveSnapshot, SaveValidationError, MAX_RETAIL_STAGE_ID,
    SAVE_FORMAT_VERSION,
};
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::endings::EndingPointTracker;
use sh2_core::events::ClearData;
use sh2_core::scenario::ScenarioKind;

use super::report::SaveEndingAuditEntry;

/// Representative checkpoints spanning Main Scenario (stages 2..52) and Born From a Wish (53..58).
const CHECKPOINT_CASES: &[(ScenarioKind, u16, &str, [f32; 3])] = &[
    (
        ScenarioKind::LetterFromSilentHeaven,
        2,
        "er01",
        [1500.0, 0.0, -3400.0],
    ),
    (
        ScenarioKind::LetterFromSilentHeaven,
        7,
        "ap01",
        [-12000.0, 0.0, 8400.0],
    ),
    (
        ScenarioKind::LetterFromSilentHeaven,
        16,
        "hp01",
        [4200.0, 0.0, -9100.0],
    ),
    (
        ScenarioKind::LetterFromSilentHeaven,
        31,
        "pr01",
        [0.0, 0.0, 1200.0],
    ),
    (
        ScenarioKind::LetterFromSilentHeaven,
        39,
        "ht01",
        [800.0, 0.0, 5600.0],
    ),
    (
        ScenarioKind::LetterFromSilentHeaven,
        52,
        "ed01",
        [0.0, 0.0, 0.0],
    ),
    (
        ScenarioKind::BornFromAWish,
        53,
        "hn01",
        [300.0, 0.0, -1400.0],
    ),
    (
        ScenarioKind::BornFromAWish,
        58,
        "ma85",
        [-2100.0, 0.0, 3200.0],
    ),
];

/// Audits save/load round-trips (JSON + binary) and `CheckSaveData` negative-case validation.
pub fn audit_save_load_roundtrips() -> Vec<SaveEndingAuditEntry> {
    vec![audit_checkpoint_roundtrips(), audit_validation_rejection()]
}

fn sample_snapshot(
    scenario: ScenarioKind,
    stage_id: u16,
    room_id: &str,
    pos: [f32; 3],
) -> CampaignSaveSnapshot {
    let mut tracker = EndingPointTracker::default();
    tracker.tick_low_hp(25.0, 100.0, 12.0);
    tracker.record_item_examined(sh2_core::endings::ITEM_LETTER_FROM_MARY);

    CampaignSaveSnapshot {
        scenario,
        stage_id,
        room_id: room_id.to_string(),
        player_position: pos,
        player_yaw: 1.25,
        action_difficulty: ActionDifficulty::Normal,
        riddle_difficulty: RiddleDifficulty::Hard,
        play_time_secs: 4521.5,
        save_count: 3,
        save_version: SAVE_FORMAT_VERSION,
        save_point_name_id: 12,
        secondary_timer_secs: 4521.5,
        player_hp: 82.5,
        player_max_hp: 100.0,
        clear_data: ClearData {
            endings_seen: 0x47,
            cleared_levels: 0x07,
            clear_count: 2,
        },
        previous_total_rank: 95,
        spray_pow: 2,
        event_flags_words: vec![0x0000_0005, 0xA5A5_1234],
        inventory_items: vec![(1, 1), (5, 32), (31, 1)],
        thumbnail_rgba: Some((2, 2, vec![128u8; 16])),
        ending_tracker: tracker,
        jms_damage_total: 140.0,
        mar_damage_by_enemy: 15.0,
        mar_damage_by_jms: 0.0,
    }
}

fn audit_checkpoint_roundtrips() -> SaveEndingAuditEntry {
    let mut notes = Vec::new();
    let tmp_dir =
        std::env::temp_dir().join(format!("sh2_save_ending_sweep_tmp_{}", std::process::id()));
    let _ = std::fs::create_dir_all(&tmp_dir);

    for &(scenario, stage_id, room_id, pos) in CHECKPOINT_CASES {
        let snap = sample_snapshot(scenario, stage_id, room_id, pos);
        if let Err(err) = snap.validate() {
            notes.push(format!("stage {stage_id} failed validate(): {err}"));
            continue;
        }

        // 1. JSON file round-trip
        let json_path = tmp_dir.join(format!("stage_{stage_id}.json"));
        if let Err(err) = snap.save_to_file(&json_path) {
            notes.push(format!("stage {stage_id} save_to_file failed: {err}"));
            continue;
        }
        match CampaignSaveSnapshot::load_from_file(&json_path) {
            Ok(loaded) => {
                if loaded != snap {
                    notes.push(format!("stage {stage_id} JSON round-trip mismatch"));
                }
            }
            Err(err) => notes.push(format!("stage {stage_id} load_from_file failed: {err}")),
        }

        // 2. Portable binary SH2S round-trip
        match snap.to_binary_bytes() {
            Ok(bytes) => match CampaignSaveSnapshot::from_binary_bytes(&bytes) {
                Ok(loaded) => {
                    if loaded != snap {
                        notes.push(format!("stage {stage_id} binary SH2S round-trip mismatch"));
                    }
                }
                Err(err) => notes.push(format!("stage {stage_id} from_binary_bytes failed: {err}")),
            },
            Err(err) => notes.push(format!("stage {stage_id} to_binary_bytes failed: {err}")),
        }
    }

    let _ = std::fs::remove_dir_all(&tmp_dir);

    SaveEndingAuditEntry::new(
        "save_checkpoint_roundtrips",
        "JSON & Binary SH2S Save/Load Round-Trips (Main + BFaW)",
        notes.is_empty(),
        format!("{} checkpoints tested", CHECKPOINT_CASES.len()),
        notes,
    )
}

fn audit_validation_rejection() -> SaveEndingAuditEntry {
    let mut notes = Vec::new();
    let base = sample_snapshot(ScenarioKind::LetterFromSilentHeaven, 2, "er01", [0.0; 3]);

    let mut bad_ver = base.clone();
    bad_ver.save_version = 99;
    if !matches!(
        validate_save_data(&bad_ver),
        Err(SaveValidationError::UnsupportedVersion(99))
    ) {
        notes.push("CheckSaveData accepted unsupported version 99".to_string());
    }

    let mut bad_stage = base.clone();
    bad_stage.stage_id = MAX_RETAIL_STAGE_ID + 1;
    if !matches!(
        validate_save_data(&bad_stage),
        Err(SaveValidationError::InvalidStageId(_))
    ) {
        notes.push("CheckSaveData accepted out-of-range stage_id".to_string());
    }

    let mut bad_time = base.clone();
    bad_time.play_time_secs = -5.0;
    if !matches!(
        validate_save_data(&bad_time),
        Err(SaveValidationError::NegativePlayTime(_))
    ) {
        notes.push("CheckSaveData accepted negative play_time_secs".to_string());
    }

    let mut bad_hp = base.clone();
    bad_hp.player_hp = f32::NAN;
    if !matches!(
        validate_save_data(&bad_hp),
        Err(SaveValidationError::InvalidHealth)
    ) {
        notes.push("CheckSaveData accepted NaN player_hp".to_string());
    }

    if !matches!(
        CampaignSaveSnapshot::from_binary_bytes(b"NOPE"),
        Err(SaveValidationError::InvalidBinaryHeader)
    ) {
        notes.push("from_binary_bytes accepted invalid magic header".to_string());
    }

    SaveEndingAuditEntry::new(
        "save_validation_rejection",
        "CheckSaveData Corruption & Bounds Rejection",
        notes.is_empty(),
        "5 negative cases".to_string(),
        notes,
    )
}
