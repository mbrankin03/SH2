//! 58-stage retail-asset audit tests for `SH2-246`:
//! 1. All 58 stages resolve to valid `.map`, `.cam`, and `.cld` files on retail disk (allowing
//!    `.cld`-exempt cutscene-only Stage 52 `qp05`).
//! 2. 100% of `Model_List` entries across Stages `1..=58` (including all 193 Act 2/BFaW entries)
//!    resolve via `stage_prop_mdl_rel_path()` AND exist on retail disk.
//! 3. Indoor `RoomName` filtering (`ConnectCharaWorkAdminIn` `0x001cb8c0:422`) isolates props to
//!    the active indoor room.
//! 4. 100% of `Enemy_List` `(kind, status)` pairs across Stages `1..=58` map cleanly via
//!    `EnemySpawnVariant::from_kind_and_status`.

use sh2_assets::AssetPathResolver;
use sh2_core::ai::spawn::EnemySpawnVariant;
use sh2_core::campaign::room_name::room_name_for_stage_pos;
use sh2_core::campaign::{
    evaluate_stage_model_props_for_room_into, stage_model_list, stage_prop_mdl_rel_path,
};
use sh2_core::events::stages_act1::{act1_stage_descriptor, decode_act1_enemy_spawn};
use sh2_core::events::stages_act2::{act2_stage_model_list, stage_table_act2};
use sh2_core::events::EventFlags;
use sh2_core::room_loader::stage_room_descriptor;

#[test]
fn sh2_246_all_58_stages_model_list_entries_resolve_and_exist_on_retail_disk() {
    let resolver = AssetPathResolver::resolve();
    let has_retail_disk = resolver.data_dir.exists();
    let game_root = resolver.data_dir.parent();

    let mut act2_total = 0usize;
    let mut all_total = 0usize;

    for stage_id in 1..=58u16 {
        let entries = stage_model_list(stage_id);
        if stage_id >= 28 {
            assert_eq!(entries.len(), act2_stage_model_list(stage_id).len());
            act2_total += entries.len();
        }
        for entry in entries {
            let kind = entry.kind as u16;
            if kind == 0 {
                continue;
            }
            all_total += 1;
            let rel_path = stage_prop_mdl_rel_path(kind).unwrap_or_else(|| {
                panic!(
                    "Stage {stage_id} Model_List kind {kind:#06x} missing from stage_prop_mdl_rel_path"
                )
            });
            if has_retail_disk {
                let root = game_root.expect("data_dir has parent game root");
                let full_path = root.join(rel_path);
                assert!(
                    full_path.exists(),
                    "Stage {stage_id} Model_List kind {kind:#06x} -> {rel_path} missing on retail disk ({})",
                    full_path.display()
                );
            }
        }
    }

    // Verified against `sh2pc.exe` `0x00495048` jump table: 24 non-empty Act 2/BFaW stages, 193 entries.
    assert_eq!(
        act2_total, 193,
        "Expected exact 193 Act 2/BFaW Model_List entries across Stages 28..=58"
    );
    assert!(all_total > 193);
}

#[test]
fn sh2_246_indoor_model_list_room_name_filtering_matches_connect_chara_work_admin_in() {
    // Stage 55 (Baldwin Mansion 1F, indoor `glb_crd = 16`, 26 Model_List entries across multiple rooms).
    let flags = EventFlags::new();
    let mut unfiltered = Vec::new();
    evaluate_stage_model_props_for_room_into(55, &flags, None, &mut unfiltered);
    assert!(
        !unfiltered.is_empty(),
        "Stage 55 must yield visible Model_List props"
    );

    let first_room = room_name_for_stage_pos(55, unfiltered[0].position_mm);
    assert_ne!(first_room, 0);

    let mut filtered = Vec::new();
    evaluate_stage_model_props_for_room_into(55, &flags, Some(first_room), &mut filtered);
    assert!(!filtered.is_empty());
    assert!(
        filtered.len() < unfiltered.len(),
        "Indoor RoomName filter must exclude props in other rooms of Baldwin Mansion 1F"
    );
    for prop in &filtered {
        assert_eq!(room_name_for_stage_pos(55, prop.position_mm), first_room);
    }
}

#[test]
fn sh2_246_all_58_stages_enemy_list_kind_and_status_pairs_map_100_percent() {
    let mut total_enemies = 0usize;

    for stage_id in 1..=58u16 {
        if stage_id <= 27 {
            let desc = act1_stage_descriptor(stage_id as u8).unwrap();
            for entry in desc.enemy_list {
                let decoded = decode_act1_enemy_spawn(entry);
                if decoded.kind == 0 {
                    continue;
                }
                total_enemies += 1;
                assert!(
                    EnemySpawnVariant::from_kind_and_status(decoded.kind, decoded.status).is_some(),
                    "Stage {stage_id} Act 1 Enemy_List unmapped (kind={:#06x}, status={})",
                    decoded.kind,
                    decoded.status
                );
            }
        } else {
            let table = stage_table_act2(stage_id).unwrap();
            for entry in table.retail_enemies {
                if entry.kind == 0 {
                    continue;
                }
                total_enemies += 1;
                assert!(
                    EnemySpawnVariant::from_kind_and_status(entry.kind, entry.cond_type as i16)
                        .is_some(),
                    "Stage {stage_id} Act 2 Enemy_List unmapped (kind={:#06x}, status={})",
                    entry.kind,
                    entry.cond_type
                );
            }
        }
    }

    assert_eq!(
        total_enemies, 399,
        "Expected all 399 retail Enemy_List entries across Stages 1..=58 to map cleanly"
    );
}

#[test]
fn sh2_246_all_58_stage_descriptors_cover_full_retail_range_and_qp05_cld_exemption() {
    let resolver = AssetPathResolver::resolve();
    let has_retail_disk = resolver.data_dir.exists();

    for stage_id in 1..=58u16 {
        let desc = stage_room_descriptor(stage_id)
            .unwrap_or_else(|| panic!("Stage {stage_id} missing StageRoomDescriptor"));
        assert_eq!(desc.stage_id, stage_id);
        if has_retail_disk {
            let map_rel = desc.default_cam_rel_path.replace(".cam", ".map");
            let cld_rel = desc.default_cam_rel_path.replace(".cam", ".cld");
            assert!(
                resolver.data_dir.join(&map_rel).exists(),
                "Missing {map_rel}"
            );
            assert!(
                resolver.data_dir.join(desc.default_cam_rel_path).exists(),
                "Missing {}",
                desc.default_cam_rel_path
            );
            if stage_id == 52 {
                assert_eq!(desc.default_room_id, "qp05");
            } else {
                assert!(
                    resolver.data_dir.join(&cld_rel).exists(),
                    "Missing {cld_rel}"
                );
            }
        }
    }
}
