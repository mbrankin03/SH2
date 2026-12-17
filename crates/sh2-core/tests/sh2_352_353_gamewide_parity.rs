//! Game-wide 1:1 parity verification tests for `SH2-352` (item-use double-consume softlocks)
//! and `SH2-353` (Wood Side <-> Blue Creek fire escape sequence & game-wide cutscene `.dds` <-> `.map`
//! spatial integrity).

use std::path::{Path, PathBuf};

use sh2_assets::{parse_demo_dds, DemoCameraOp, MapFile};
use sh2_core::config::RiddleDifficulty;
use sh2_core::cutaway::CutawayOverlayEngine;
use sh2_core::cutscene::{
    drama_demo_catalog_get, drama_demo_catalog_len, drama_demo_catalog_position_by_id,
};
use sh2_core::events::engine::EventEngine;
use sh2_core::events::stages_act1::{
    ACT1_ALL_STAGES, ACT1_COMBO_HAIR_AND_NEEDLE, ACT1_FLAG_ANGEL_COPPER_PLACED,
    ACT1_FLAG_CANNED_JUICE_DROPPED, ACT1_FLAG_LOUISE_KEY1_OPEN, ACT1_ITEM_CANNED_JUICE,
    ACT1_ITEM_CLOCK_KEY, ACT1_ITEM_COPPER_RING, ACT1_ITEM_ELEVATOR_KEY, ACT1_ITEM_PURPLE_BULL_KEY,
    ACT1_SE_TRASH_CHUTE_DROP,
};
use sh2_core::events::stages_act2::{
    FLAG_BAR_CAN_OPENED, FLAG_BAR_LANTERN_LIT, FLAG_DOG_KEY_DOOR_UNLOCKED,
    FLAG_EGG_RUST_PLACED_LEFT, FLAG_EGG_SCARLET_PLACED_RIGHT, FLAG_RUST_EGG_INSERTED,
    FLAG_SCARLET_EGG_INSERTED, ITEM_CAN_OPENER, ITEM_DOG_KEY, ITEM_FISH_KEY, ITEM_HOTEL_204_KEY,
    ITEM_LIGHTBULB, ITEM_RUST_COLORED_EGG, ITEM_SCARLET_EGG, ITEM_THINNER, ITEM_VIDEOTAPE,
};
use sh2_core::events::triggers::EventEvalInput;
use sh2_core::events::{EventFlags, ProgContext, PuzzleState, StageProgramRunner, PROG_KEY_A};
use sh2_core::inventory::InventoryManager;

struct ProgHarness {
    runner: StageProgramRunner,
    flags: EventFlags,
    puzzle: PuzzleState,
    inv: InventoryManager,
    overlay: CutawayOverlayEngine,
}

impl ProgHarness {
    fn new() -> Self {
        Self {
            runner: StageProgramRunner::new(),
            flags: EventFlags::new(),
            puzzle: PuzzleState::new(),
            inv: InventoryManager::new(),
            overlay: CutawayOverlayEngine::new(),
        }
    }

    /// Simulates `EventEngine::step` (`EventCheck` `SLUS_202.28` `0x001a8330` / `sh2pc.exe`
    /// `0x0048e2d8`): pre-consumes `item_id` before starting `StageProgramRunner`.
    fn start_pre_consumed(&mut self, stage: u8, prog_no: u8, completion_flag: u16, item_id: u8) {
        assert!(
            self.inv.has_item(item_id),
            "test setup must grant item {item_id} before EventCheck pre-consumes it"
        );
        self.inv.item_lose(item_id);
        assert!(
            !self.inv.has_item(item_id),
            "item {item_id} must be consumed before ev_prog starts"
        );
        self.runner
            .start_with_item(stage, prog_no, completion_flag, Some(item_id), true);
    }

    fn tick(&mut self, down: u32) -> bool {
        self.runner.tick(
            down,
            0,
            1.0 / 60.0,
            &mut self.flags,
            &mut self.puzzle,
            &mut self.inv,
            &mut self.overlay,
            RiddleDifficulty::Normal,
        )
    }
}

fn retail_data_dir() -> Option<PathBuf> {
    let candidates = [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2/data"),
    ];
    candidates.into_iter().find(|p| p.join("demo").is_dir())
}

fn map_bounds(path: &Path) -> Option<([f32; 3], [f32; 3])> {
    let bytes = std::fs::read(path).ok()?;
    let map = MapFile::parse(&bytes).ok()?;
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    let mut count = 0usize;
    for batch in &map.batches {
        for i in 0..3 {
            min[i] = min[i].min(batch.bounds_min[i]);
            max[i] = max[i].max(batch.bounds_max[i]);
        }
        count += 1;
    }
    (count > 0).then_some((min, max))
}

fn dds_first_raw_camera_pos(path: &Path, offset_x: f32, offset_z: f32) -> Option<[f32; 3]> {
    let bytes = std::fs::read(path).ok()?;
    let dds = parse_demo_dds(&bytes).ok()?;
    for rec in &dds.records {
        for op in &rec.camera_ops {
            if let DemoCameraOp::Position {
                values,
                is_raw: true,
            } = *op
            {
                return Some([values[0] + offset_x, values[1], values[2] + offset_z]);
            }
        }
    }
    None
}

fn axis_distance_to_range(v: f32, lo: f32, hi: f32) -> f32 {
    if v < lo {
        lo - v
    } else if v > hi {
        v - hi
    } else {
        0.0
    }
}

fn xz_and_y_distance_to_aabb(pos: [f32; 3], min: [f32; 3], max: [f32; 3]) -> (f32, f32) {
    let dx = axis_distance_to_range(pos[0], min[0], max[0]);
    let dy = axis_distance_to_range(pos[1], min[1], max[1]);
    let dz = axis_distance_to_range(pos[2], min[2], max[2]);
    ((dx * dx + dz * dz).sqrt(), dy)
}

#[test]
fn sh2_352_event_engine_step_end_to_end_canned_juice_and_stackable_safety() {
    // 1. True end-to-end `EventEngine::step` -> `EventEngineEffects` -> `StageProgramRunner::start_with_item`
    //    on retail Stage 7 `ACT1_APART_E2F_EVENT_LIST[11]` (Canned Juice at 2F trash chute).
    let stage7 = &ACT1_ALL_STAGES[6];
    let entry = &stage7.event_list[11];
    assert!(entry.consume_item());
    assert_eq!(entry.required_item_id(), ACT1_ITEM_CANNED_JUICE);

    let mut engine = EventEngine::new();
    let mut h = ProgHarness::new();
    h.inv.give_raw(ACT1_ITEM_CANNED_JUICE, 1);

    // Exact playtest report coordinates from SH2-352: `ap50` chute `(-103175, -5, 9566)`, Yaw `-179deg`.
    let eval = EventEvalInput {
        player_pos: [-103_175.0, -5.0, 9_566.0],
        player_rot_y: -179.0_f32.to_radians(),
        action_pressed: false,
        used_item_id: Some(ACT1_ITEM_CANNED_JUICE),
        ..Default::default()
    };
    let ev_effects = engine.tick_standard(
        stage7.event_list,
        &[],
        stage7.ev_pos,
        7,
        &eval,
        false,
        false,
        false,
        false,
        &mut h.flags,
        &mut h.inv,
    );
    assert_eq!(ev_effects.active_prog_index, Some(11));
    assert_eq!(ev_effects.active_prog_completion_flag, 95);
    assert_eq!(
        ev_effects.active_prog_triggered_item,
        Some(ACT1_ITEM_CANNED_JUICE)
    );
    assert!(ev_effects.active_prog_item_consumed);
    assert!(
        !h.inv.has_item(ACT1_ITEM_CANNED_JUICE),
        "EventEngine::step must pre-consume item 49 before ev_prog[11] starts"
    );

    h.runner.start_with_item(
        7,
        ev_effects.active_prog_index.unwrap(),
        ev_effects.active_prog_completion_flag,
        ev_effects.active_prog_triggered_item,
        ev_effects.active_prog_item_consumed,
    );
    assert!(!h.tick(0));
    assert!(h.flags.get(ACT1_FLAG_CANNED_JUICE_DROPPED));
    assert_eq!(h.runner.take_requested_demo(), Some(15));
    assert!(h.runner.sound_effects().contains(&ACT1_SE_TRASH_CHUTE_DROP));
    assert!(!h.inv.has_item(ACT1_ITEM_CANNED_JUICE));

    // 2. Stackable item (`item 1` Health Drink, `count == 2`) must not be double-consumed.
    let mut inv = InventoryManager::new();
    inv.give_raw(1, 2);
    inv.item_lose(1); // simulates EventCheck pre-consume: 2 -> 1
    assert_eq!(inv.count(1), 1);
    let mut ctx = ProgContext::new_with_item(7, 1, 0, Some(1), true);
    ctx.with_pre_consumed_item(&mut inv, |i| {
        assert_eq!(i.count(1), 2);
        i.item_lose(1); // helper consumes 1 unit: 2 -> 1
    });
    assert_eq!(
        inv.count(1),
        1,
        "stackable item count must stay 1 (never double-consumed to 0)"
    );
}

#[test]
fn sh2_352_canned_juice_chute_succeeds_after_event_engine_pre_consume() {
    let entry = &ACT1_ALL_STAGES[6].event_list[11];
    assert!(entry.consume_item());
    assert_eq!(entry.required_item_id(), ACT1_ITEM_CANNED_JUICE);

    let mut h = ProgHarness::new();
    h.inv.give_raw(ACT1_ITEM_CANNED_JUICE, 1);
    h.start_pre_consumed(7, 11, 95, ACT1_ITEM_CANNED_JUICE);
    assert!(!h.tick(0));
    assert!(h.flags.get(ACT1_FLAG_CANNED_JUICE_DROPPED));
    assert_eq!(h.runner.take_requested_demo(), Some(15));
    assert!(h.runner.sound_effects().contains(&ACT1_SE_TRASH_CHUTE_DROP));
    assert!(!h.inv.has_item(ACT1_ITEM_CANNED_JUICE));
}

#[test]
fn sh2_352_clock_key_and_rosewater_wrench_succeed_after_pre_consume() {
    // Stage 7 #5 Clock Key (`item 28`, `consume_item == 1`)
    let mut h = ProgHarness::new();
    h.inv.give_raw(ACT1_ITEM_CLOCK_KEY, 1);
    h.start_pre_consumed(7, 5, 80, ACT1_ITEM_CLOCK_KEY);
    h.tick(0);
    assert!(h.flags.get(80), "Clock glass case flag(80) must be set");
    assert!(h.runner.sound_effects().contains(&0x3e82));
    assert!(h.runner.sound_effects().contains(&0x3e81));
    assert!(!h.inv.has_item(ACT1_ITEM_CLOCK_KEY));

    // Stage 14 #17 Rosewater Park Wrench (`item 58`, `consume_item == 1`)
    let mut h = ProgHarness::new();
    h.inv.give_raw(58, 1);
    h.start_pre_consumed(14, 17, 257, 58);
    assert!(h.tick(0));
    assert_eq!(h.runner.active_message_id(), Some(73));
    assert!(h.tick(PROG_KEY_A));
    assert!(h.inv.has_item(40), "Old bronze key (40) must be awarded");
    assert!(!h.inv.has_item(58), "Wrench (58) must stay consumed");
}

#[test]
fn sh2_352_hospital_and_hotel_item_puzzles_succeed_after_pre_consume() {
    // Stage 20 #8 Shower Drain Hair+Needle combo (`87` = Hair `53` + Bent Needle `54`)
    let mut h = ProgHarness::new();
    h.inv.give_raw(53, 1);
    h.inv.give_raw(54, 1);
    h.start_pre_consumed(20, 8, 172, ACT1_COMBO_HAIR_AND_NEEDLE);
    h.tick(0);
    assert!(h.inv.has_item(ACT1_ITEM_ELEVATOR_KEY));
    assert_eq!(h.runner.take_requested_demo(), Some(37));

    // Stage 20 #9 Louise Box Purple Bull Key (`35`)
    let mut h = ProgHarness::new();
    h.inv.give_raw(ACT1_ITEM_PURPLE_BULL_KEY, 1);
    h.start_pre_consumed(20, 9, 0, ACT1_ITEM_PURPLE_BULL_KEY);
    h.tick(0);
    assert!(h.flags.get(ACT1_FLAG_LOUISE_KEY1_OPEN));
    assert!(!h.inv.has_item(ACT1_ITEM_PURPLE_BULL_KEY));

    // Stage 25 #1 Hospital 3F Otherworld Angel Door Copper Ring (`56`)
    let mut h = ProgHarness::new();
    h.inv.give_raw(ACT1_ITEM_COPPER_RING, 1);
    h.start_pre_consumed(25, 1, 0, ACT1_ITEM_COPPER_RING);
    h.tick(0);
    assert!(h.flags.get(ACT1_FLAG_ANGEL_COPPER_PLACED));
    assert!(!h.inv.has_item(ACT1_ITEM_COPPER_RING));

    // Stage 39 #4 Bar Can Opener (`70`) -> Lightbulb (`71`) + Stage 39 #5 Lightbulb (`71`)
    let mut h = ProgHarness::new();
    h.inv.give_raw(ITEM_CAN_OPENER, 1);
    h.start_pre_consumed(39, 4, 385, ITEM_CAN_OPENER);
    h.tick(0);
    assert!(h.flags.get(FLAG_BAR_CAN_OPENED));
    assert!(h.inv.has_item(ITEM_LIGHTBULB));
    h.start_pre_consumed(39, 5, 386, ITEM_LIGHTBULB);
    h.tick(0);
    assert!(h.flags.get(FLAG_BAR_LANTERN_LIT));
    assert!(!h.inv.has_item(ITEM_LIGHTBULB));

    // Stage 41 #7 Fish Key (`47`) -> Room 204 Key (`44`) & Stage 41 #11 Thinner (`66`)
    let mut h = ProgHarness::new();
    h.inv.give_raw(ITEM_FISH_KEY, 1);
    h.start_pre_consumed(41, 7, 403, ITEM_FISH_KEY);
    h.tick(0);
    assert!(h.inv.has_item(ITEM_HOTEL_204_KEY));
    h.inv.give_raw(ITEM_THINNER, 1);
    h.start_pre_consumed(41, 11, 412, ITEM_THINNER);
    h.tick(0);
    assert!(h.flags.get(412));

    // Stage 42 #3 Room 312 VCR Videotape (`23`)
    let mut h = ProgHarness::new();
    h.inv.give_raw(ITEM_VIDEOTAPE, 1);
    h.start_pre_consumed(42, 3, 476, ITEM_VIDEOTAPE);
    h.tick(0);
    assert!(!h.tick(PROG_KEY_A));
    assert_eq!(h.runner.take_requested_demo(), Some(81));
    assert!(!h.inv.has_item(ITEM_VIDEOTAPE));

    // Stage 44 #5 Twin PH Rust (`72`) & Scarlet (`73`) Eggs + Stage 46 #1 Dog Key (`25`)
    let mut h = ProgHarness::new();
    h.inv.give_raw(ITEM_RUST_COLORED_EGG, 1);
    h.inv.give_raw(ITEM_SCARLET_EGG, 1);
    h.start_pre_consumed(44, 5, FLAG_RUST_EGG_INSERTED as u16, ITEM_RUST_COLORED_EGG);
    h.tick(0);
    assert!(h.flags.get(FLAG_EGG_RUST_PLACED_LEFT));
    h.start_pre_consumed(44, 5, FLAG_SCARLET_EGG_INSERTED as u16, ITEM_SCARLET_EGG);
    h.tick(0);
    assert!(h.flags.get(FLAG_EGG_SCARLET_PLACED_RIGHT));
    h.inv.give_raw(ITEM_DOG_KEY, 1);
    h.start_pre_consumed(46, 1, 516, ITEM_DOG_KEY);
    h.tick(0);
    assert!(h.flags.get(FLAG_DOG_KEY_DOOR_UNLOCKED));
}

#[test]
fn sh2_353_fire_escape_sequence_matches_sh2pc_0x595bc0_and_0x595d80() {
    let mut h = ProgHarness::new();

    // First crossing (`!flag(97)`): `tobira_a` -> `EvSubMessage(4)` -> `tobira_b` + `flag(97)`.
    h.runner.start(13, 4, 97);
    assert!(h.tick(0));
    assert_eq!(h.runner.take_requested_demo(), Some(16));
    assert_eq!(h.runner.take_requested_demo_id(), Some("tobira_a"));
    assert_eq!(h.runner.active_message_id(), None);

    assert!(h.tick(0));
    assert_eq!(h.runner.active_message_id(), Some(4));

    assert!(!h.tick(PROG_KEY_A));
    assert_eq!(h.runner.take_requested_demo(), Some(16));
    assert_eq!(h.runner.take_requested_demo_id(), Some("tobira_b"));
    assert!(h.flags.get(97));

    // Repeat crossing (`flag(97) == true`): skips `tobira_a` and `msg 4`, plays `tobira_b` directly.
    h.runner.start(13, 4, 97);
    assert!(!h.tick(0));
    assert_eq!(h.runner.take_requested_demo(), Some(16));
    assert_eq!(h.runner.take_requested_demo_id(), Some("tobira_b"));

    // Return crossing `(13, 5)` (Blue Creek -> Wood Side): plays `tobira_c`.
    h.runner.start(13, 5, 0);
    assert!(!h.tick(0));
    assert_eq!(h.runner.take_requested_demo(), Some(16));
    assert_eq!(h.runner.take_requested_demo_id(), Some("tobira_c"));

    for (id, dds, stream_no, stream_start) in [
        ("tobira_a", "data/demo/tobira/tobira_a.dds", 60122, 0),
        ("tobira_b", "data/demo/tobira/tobira_b.dds", 60123, 0),
        ("tobira_c", "data/demo/tobira_c/tobira_c.dds", 60124, 18),
    ] {
        let idx = drama_demo_catalog_position_by_id(id).expect("tobira entry in catalog");
        let info = drama_demo_catalog_get(idx).expect("valid catalog idx");
        assert_eq!(info.demo_no, 16);
        assert_eq!(info.dds_path, dds);
        assert_eq!(info.stage_map_path, "bg/cb/cb68.map");
        assert_eq!(info.stream_no, stream_no);
        assert_eq!(info.stream_start, stream_start);
    }
}

#[test]
fn sh2_353_all_catalog_cutscenes_have_valid_dds_and_matching_map_geometry() {
    let Some(data_dir) = retail_data_dir() else {
        eprintln!("Skipping retail cutscene catalog spatial audit: retail data dir not present");
        return;
    };

    // Documented retail exceptions where `.dds` camera sits outside the static room tile AABB:
    // - `kubitsuri` (`demo_no = 69`): authored around local origin `(0, 0, 0)` and positioned at
    //   runtime via dynamic `offset_x`/`offset_z` onto the chosen noose in `bg/ps/ps105.map`.
    // - `boat2` (`demo_no = 77`) & `fukatsu_d` (`demo_no = 97`): open Toluca Lake water surface
    //   outside the shoreline/dock tile `bg/cd/cd01.map`.
    const SPATIAL_EXCEPTIONS: &[&str] = &["kubitsuri", "boat2", "fukatsu_d"];

    let mut failures = Vec::new();
    let total = drama_demo_catalog_len();
    for idx in 0..total {
        let info = drama_demo_catalog_get(idx).expect("valid index");
        let dds_rel = info.dds_path.strip_prefix("data/").unwrap_or(info.dds_path);
        let dds_path = data_dir.join(dds_rel);
        let map_path = data_dir.join(info.stage_map_path);

        if !dds_path.is_file() {
            failures.push(format!(
                "demo_no={} ({}) missing DDS: {}",
                info.demo_no, info.id, info.dds_path
            ));
            continue;
        }
        if !map_path.is_file() {
            failures.push(format!(
                "demo_no={} ({}) missing MAP: {}",
                info.demo_no, info.id, info.stage_map_path
            ));
            continue;
        }
        if SPATIAL_EXCEPTIONS.contains(&info.id) {
            continue;
        }
        let Some(pos) = dds_first_raw_camera_pos(&dds_path, info.offset_x, info.offset_z) else {
            continue;
        };
        let Some((min, max)) = map_bounds(&map_path) else {
            failures.push(format!(
                "demo_no={} ({}) failed to parse MAP: {}",
                info.demo_no, info.id, info.stage_map_path
            ));
            continue;
        };
        let (xz_dist, y_dist) = xz_and_y_distance_to_aabb(pos, min, max);
        if xz_dist > 15_000.0 || y_dist > 5_000.0 {
            failures.push(format!(
                "demo_no={} ({}) MAP MISMATCH: {} xz_dist={:.0}mm y_dist={:.0}mm | cam=[{:.0},{:.0},{:.0}]",
                info.demo_no, info.id, info.stage_map_path, xz_dist, y_dist, pos[0], pos[1], pos[2]
            ));
        }
    }

    assert!(
        failures.is_empty(),
        "Cutscene catalog spatial/asset mismatches ({} of {}):\n{}",
        failures.len(),
        total,
        failures.join("\n")
    );
}
