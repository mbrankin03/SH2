//! Deterministic Frame-1 trigger-reachability & retail-table parity tests for
//! [`STOPS_CUTAWAYS`] (`SH2-457`).

use std::str::FromStr;

use sh2_core::campaign::resolve_room_id_for_stage_pos;
use sh2_core::config::{ActionDifficulty, RiddleDifficulty};
use sh2_core::events::engine::EventEngine;
use sh2_core::events::stages_act1::act1_stage_descriptor;
use sh2_core::events::stages_act2::stage_table_act2;
use sh2_core::events::triggers::EventEvalInput;
use sh2_core::events::{
    init_new_game, init_new_game_wish, ClearData, EventFlags, PuzzleState, Sh2Rng,
};
use sh2_core::inventory::InventoryManager;
use sh2_core::lighting::resolve_room_night_or_day;
use sh2_core::types::{EventListEntry, ItemListEntry};

use super::{QaTourPlaylistKind, STOPS_CUTAWAYS};

struct StageTables {
    ev_list: &'static [EventListEntry],
    item_list: Vec<ItemListEntry>,
    ev_pos: &'static [u8],
}

fn load_stage_tables(stage_id: u16) -> StageTables {
    if stage_id <= 27 {
        if let Some(act1) = act1_stage_descriptor(stage_id as u8) {
            return StageTables {
                ev_list: act1.event_list,
                item_list: act1
                    .item_list
                    .iter()
                    .map(|e| e.to_item_list_entry())
                    .collect(),
                ev_pos: act1.ev_pos,
            };
        }
    }
    let act2 = stage_table_act2(stage_id)
        .unwrap_or_else(|| panic!("Missing stage tables for stage_id={stage_id}"));
    StageTables {
        ev_list: act2.event_list,
        item_list: act2
            .retail_items
            .iter()
            .map(|e| e.to_ps2_clamped())
            .collect(),
        ev_pos: act2.pos_list,
    }
}

/// Expected `(stop_id, expected_prog_no, used_item_id)` mapping verified against retail
/// `sh2pc.exe` `Event_List` and `ev_prog` tables (`SH2-457`).
const EXPECTED_TRIGGERS: &[(&str, u8, Option<u8>)] = &[
    ("cut-ob01-incar", 2, None),
    ("cut-ap42-clock", 5, None),
    ("cut-ap76-coindesk", 2, None),
    ("cut-ap64-safe", 7, None),
    ("cut-hp77-louise", 9, None),
    ("cut-hp113-keypad", 11, None),
    ("cut-hp25-elev-norm", 1, None),
    ("cut-hp210-quiz", 3, None),
    ("cut-hp158-elev-ow", 5, None),
    ("cut-ps39-roach", 4, None),
    ("cut-ps33-gallows", 4, None),
    ("cut-ps121-cube", 3, None),
    ("cut-ps113-hangman", 2, None),
    ("cut-rr25-musicbox", 5, None),
    ("cut-rr75-elev-norm", 4, None),
    ("cut-rr83-briefcase", 10, None),
    ("cut-rr91-vcr", 3, Some(23)),
    ("cut-ru13-elev-ow", 1, None),
    ("cut-ma57-tombstone", 6, None),
    ("cut-ap22-map", 2, None),
    ("cut-hp01-map", 1, None),
    ("cut-ps01-painting", 1, None),
    ("cut-ps19-map", 2, None),
    ("cut-rr29-map", 1, None),
];

#[test]
fn cutaways_playlist_cli_parsing_and_count() {
    assert_eq!(STOPS_CUTAWAYS.len(), 24);
    assert_eq!(EXPECTED_TRIGGERS.len(), STOPS_CUTAWAYS.len());
    assert_eq!(
        QaTourPlaylistKind::from_str("cutaways"),
        Ok(QaTourPlaylistKind::Cutaways)
    );
    assert_eq!(
        QaTourPlaylistKind::from_str("cutaway"),
        Ok(QaTourPlaylistKind::Cutaways)
    );
    assert_eq!(
        QaTourPlaylistKind::from_str("puzzles"),
        Ok(QaTourPlaylistKind::Cutaways)
    );
    assert!(QaTourPlaylistKind::format_playlist_list().contains("cutaways"));
    assert!(super::ALL_QA_TOUR_PLAYLISTS.contains(&QaTourPlaylistKind::Cutaways));
}

#[test]
fn cutaways_frame1_action_resolves_expected_ev_prog() {
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let has_retail_data = resolver.data_dir.exists();

    for (stop, &(expected_id, expected_prog, used_item_id)) in
        STOPS_CUTAWAYS.iter().zip(EXPECTED_TRIGGERS.iter())
    {
        assert_eq!(stop.id, expected_id);
        let tables = load_stage_tables(stop.stage_id);
        let mut flags = EventFlags::new();
        let mut puzzle = PuzzleState::new();
        if stop.stage_id >= 53 {
            init_new_game_wish(&mut flags, &mut puzzle);
        } else {
            let mut rng = Sh2Rng::new(0x1999_0901);
            init_new_game(
                &mut flags,
                &mut puzzle,
                &mut rng,
                RiddleDifficulty::Normal,
                ActionDifficulty::Normal,
                ClearData::default(),
            );
        }
        for &f in stop.pre_set_flags {
            flags.set(f, true);
        }
        let mut inv = InventoryManager::new();
        for &(id, qty) in stop.pre_grant_items {
            inv.give_raw(id, i32::from(qty));
        }

        let (pos, yaw) = stop.resolve_spawn_pose();
        let room_id = stop.room_id.expect("every cutaway stop specifies room_id");
        let is_stage_dark = !matches!(stop.stage_id, 0..=6);
        let (draw_env, is_dark_room) =
            resolve_room_night_or_day(stop.stage_id, room_id, is_stage_dark);
        let flashlight_on =
            inv.has_item(18) && stop.flashlight_on.unwrap_or(false) && !flags.get(272);
        let input = EventEvalInput {
            player_pos: pos,
            player_rot_y: yaw,
            action_pressed: used_item_id.is_none(),
            used_item_id,
            is_dark_room,
            flashlight_on,
            draw_env,
            bg_spot_active: false,
            action_difficulty: ActionDifficulty::Normal,
            player_can_search: true,
            dev_skeleton_key: false,
        };

        // Run `EventEngine::tick_standard` identically to active gameplay (`EventMainStandard`).
        let mut engine = EventEngine::new();
        let effects = engine.tick_standard(
            tables.ev_list,
            &tables.item_list,
            tables.ev_pos,
            stop.stage_id as u8,
            &input,
            false,
            false,
            false,
            false,
            &mut flags,
            &mut inv,
        );
        assert_eq!(
            effects.active_prog_index,
            Some(expected_prog),
            "Stop '{}' (stg {} room '{}', pos={pos:?}, yaw={yaw}, used_item={used_item_id:?}) expected ev_prog={expected_prog}, got {:?}",
            stop.id,
            stop.stage_id,
            room_id,
            effects.active_prog_index
        );

        if has_retail_data {
            assert_eq!(
                resolve_room_id_for_stage_pos(stop.stage_id, pos).as_deref(),
                Some(room_id),
                "Stop '{}' pose {pos:?} did not resolve to room '{room_id}'",
                stop.id
            );

            // Check walkable floor exists in `bg/` or `bg2/` (Born From a Wish rooms live in `bg2/`).
            let prefix = &room_id[..2];
            let cld_bg = resolver.data_dir.join(format!("bg/{prefix}/{room_id}.cld"));
            let cld_bg2 = resolver
                .data_dir
                .join(format!("bg2/{prefix}/{room_id}.cld"));
            let cld_path = if cld_bg.exists() {
                Some(cld_bg)
            } else if cld_bg2.exists() {
                Some(cld_bg2)
            } else {
                None
            };
            let path = cld_path.unwrap_or_else(|| {
                panic!(
                    "Stop '{}' missing retail .cld under bg/ or bg2/ for room '{room_id}'",
                    stop.id
                )
            });
            let bytes = std::fs::read(&path).expect("read room .cld");
            let cld = sh2_assets::formats::cld::parse_cld(&bytes).expect("parse room .cld");
            let world = sh2_core::collision::CollisionWorld::from_cld(&cld);
            let floor_y = world.sample_floor_height(pos[0], pos[2], pos[1], 500.0, 500.0);
            assert!(
                floor_y.is_some(),
                "Stop '{}' pose {pos:?} has no walkable floor in {}",
                stop.id,
                path.display()
            );
        }
    }
}
