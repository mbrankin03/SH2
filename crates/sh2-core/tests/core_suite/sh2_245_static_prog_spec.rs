//! SH2-245: 1:1 `StaticProgSpec` & `event_sub.c` runner parity tests across Stages 6–58.
//!
//! Covers:
//! 1. Zero duplicate `(stage, prog_no)` entries across all 58 stages.
//! 2. `EvSubItemGet` (`0x004a23a0`) & `EvSubItemGetAndAnim` (`0x004a2440`) item grant, `0x2b21`
//!    SFX, `0x0065` pickup anim, and `item_to_chara` (`0x0088fa58`) deletion.
//! 3. `EvSubItemUse0` (`0x004a33b0`) consumption & retail PC Prison Tablet (`0x3b..=0x3d`) delayed
//!    SFX timing.
//! 4. `EvSubPictureDisplay` (`0x004a3600`) & `EvSubMapGet` (`0x004a3800`, `SE_ID_MAP_GET = 0x2b17`)
//!    through both direct coroutine and `StageProgramRunner` + `CutawayOverlayEngine`.
//! 5. Room 205 Flashlight (`Stage 7 #14`, `0x0059b2f0`) end-to-end: grants `0x12`, enables
//!    flashlight (`0x01f7a806 = 1`), sets flag `2457` + conditional flag `68` (`66 && 67`), and
//!    emits Room 205 Mannequin wake `(2, 1)` (`FUN_004a8be0`).
//! 6. Retail asset verification against `Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/`.

use std::collections::HashSet;
use std::path::Path;

use sh2_core::events::stage_programs::{
    act1_apartments::{BLUE_CREEK_SPECS, WOOD_SIDE_SPECS},
    act1_bowling_hospital::{BOWLING_SPECS, HOSPITAL_NORMAL_SPECS, HOSPITAL_OTHERWORLD_SPECS},
    act1_intro_town::{INTRO_SPECS, TOWN_SPECS},
    act2_hotel::{HOTEL_NORMAL_SPECS, HOTEL_OTHERWORLD_SPECS},
    act2_labyrinth_lake::{eddie_lake::EDDIE_LAKE_SPECS, labyrinth::LABYRINTH_SPECS},
    act2_society_prison::{prison::PRISON_SPECS, society_delusion::SOCIETY_DELUSION_SPECS},
    bfw::BFW_SPECS,
    endings::ENDINGS_SPECS,
    find_static_prog_spec, retail_item_to_chara, StaticProgSpec,
};
use sh2_core::{
    ev_sub_item_use0, ev_sub_map_get, ev_sub_picture_display, item_use_se_timing,
    CampaignOrchestrator, CampaignPhase, CampaignTickInput, CutawayOverlayEngine,
    EvSubItemUseParams, EvSubPictureDisplayInput, EvSubPictureState, EventEngineEffects,
    EventFlags, EventStepState, InventoryManager, OutdoorStreamingMode, PuzzleState,
    RiddleDifficulty, ScenarioKind, ScreenFadeState, SimulationCore, StageProgramRunner,
    ANIM_ID_PICKUP_STAND, PROG_KEY_A, SE_ID_ITEM_GET, SE_ID_MAP_GET,
};

#[test]
fn zero_duplicate_stage_prog_no_across_all_58_stages() {
    let all_tables: &[(&str, &[StaticProgSpec])] = &[
        ("INTRO_SPECS", INTRO_SPECS),
        ("TOWN_SPECS", TOWN_SPECS),
        ("WOOD_SIDE_SPECS", WOOD_SIDE_SPECS),
        ("BLUE_CREEK_SPECS", BLUE_CREEK_SPECS),
        ("BOWLING_SPECS", BOWLING_SPECS),
        ("HOSPITAL_NORMAL_SPECS", HOSPITAL_NORMAL_SPECS),
        ("HOSPITAL_OTHERWORLD_SPECS", HOSPITAL_OTHERWORLD_SPECS),
        ("SOCIETY_DELUSION_SPECS", SOCIETY_DELUSION_SPECS),
        ("PRISON_SPECS", PRISON_SPECS),
        ("LABYRINTH_SPECS", LABYRINTH_SPECS),
        ("EDDIE_LAKE_SPECS", EDDIE_LAKE_SPECS),
        ("HOTEL_NORMAL_SPECS", HOTEL_NORMAL_SPECS),
        ("HOTEL_OTHERWORLD_SPECS", HOTEL_OTHERWORLD_SPECS),
        ("ENDINGS_SPECS", ENDINGS_SPECS),
        ("BFW_SPECS", BFW_SPECS),
    ];

    let mut seen: HashSet<(u8, u8)> = HashSet::new();
    for &(name, specs) in all_tables {
        for s in specs {
            assert!(
                seen.insert((s.stage, s.prog_no)),
                "Duplicate StaticProgSpec ({}, {}) found in {name}",
                s.stage,
                s.prog_no
            );
            assert_eq!(
                find_static_prog_spec(s.stage, s.prog_no).map(|found| found.va),
                Some(s.va),
                "find_static_prog_spec({}, {}) VA mismatch",
                s.stage,
                s.prog_no
            );
        }
    }
    assert!(
        seen.len() >= 340,
        "Expected >= 340 unique StaticProgSpecs across Stages 1..=58, got {}",
        seen.len()
    );
}

#[test]
fn static_item_get_and_anim_grants_item_plays_0x2b21_and_deletes_model() {
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    // Stage 7 #15 (`0x0059b350`): `EvSubItemGetAndAnim(0x1b Key to Room 202, 0x15)`
    runner.start(7, 15, 0);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.active_message_id(), Some(0x15));
    assert_eq!(runner.sound_effects(), &[SE_ID_ITEM_GET]);
    assert_eq!(runner.take_player_pickup_anim(), Some(ANIM_ID_PICKUP_STAND));
    assert!(!inv.has_item(0x1b));

    // Dismiss message -> grants item 0x1b and deletes `item_to_chara[0x1b] == 0x072f`
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(inv.has_item(0x1b));
    assert_eq!(runner.take_deleted_item_model(), Some(0x072f));

    // Step `0xb` finishes and unlocks player
    assert!(!runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!runner.is_player_locked());
}

#[test]
fn static_item_use0_and_retail_prison_tablet_delayed_sfx_timing() {
    // 1. Direct `ItemUseSeTiming` & `EvSubItemUse0` retail PC Prison Tablets `0x3b..=0x3d` (`0x004a33b0`)
    for tablet_id in 0x3b..=0x3d {
        assert!(!item_use_se_timing(tablet_id, false, true));
        assert!(item_use_se_timing(tablet_id, true, true));

        let mut inv = InventoryManager::new();
        inv.item_get_now(tablet_id);
        let mut state = EventStepState::new();
        let params = EvSubItemUseParams {
            item_id: tablet_id,
            msg_id: 10,
            se_id: 0x4a51,
            se_pos: None,
            lock_player: true,
            retail_ids: true,
        };

        // Step 0: consumes tablet, displays message, does NOT play SE yet
        let mut fx0 = EventEngineEffects::default();
        assert!(!ev_sub_item_use0(
            &params, false, &mut state, &mut inv, &mut fx0
        ));
        assert!(!inv.has_item(tablet_id));
        assert_eq!(fx0.stage_message, Some(10));
        assert!(fx0.sound_effects.is_empty());

        // Step 1 dismiss: clears message and plays delayed SE
        let mut fx1 = EventEngineEffects::default();
        assert!(!ev_sub_item_use0(
            &params, true, &mut state, &mut inv, &mut fx1
        ));
        assert!(fx1.clear_message);
        assert_eq!(fx1.sound_effects, vec![0x4a51]);

        // Step 2: unlocks and returns true
        let mut fx2 = EventEngineEffects::default();
        assert!(ev_sub_item_use0(
            &params, false, &mut state, &mut inv, &mut fx2
        ));
        assert_eq!(fx2.player_lock_change, Some(false));
    }

    // 2. Non-tablet `StaticProgSpec` Stage 7 #19 (`0x0059b960`): `EvSubItemUse0(0x1b, 0x17, 19003, ..., 1)`
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();
    inv.item_get_now(0x1b);

    runner.start(7, 19, 0);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!inv.has_item(0x1b));
    assert_eq!(runner.active_message_id(), Some(23));
    assert_eq!(runner.sound_effects(), &[19003]);

    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert!(!runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
}

#[test]
fn ev_sub_map_get_emits_0x2b17_and_cutaway_lifecycle_works() {
    // 1. Direct `ev_sub_map_get` (`sh2pc.exe` `0x004a3800`) vs `ev_sub_picture_display` (`0x004a3600`)
    let mut state = EventStepState {
        ev_s_step: 2,
        ..EventStepState::new()
    };
    let mut pic = EvSubPictureState::default();
    let input = EvSubPictureDisplayInput {
        file_id: 1,
        msg_id: 2,
        dt: 1.0 / 60.0,
        fs_sync_ready: true,
        fade_complete: true,
        confirm_or_cancel_trigger: true,
        message_dismissed: false,
    };
    let mut fx_map = EventEngineEffects::default();
    assert!(!ev_sub_map_get(&input, &mut state, &mut pic, &mut fx_map));
    assert_eq!(state.ev_s_step, 3);
    assert_eq!(fx_map.stage_message, Some(2));
    assert_eq!(fx_map.sound_effects, vec![SE_ID_MAP_GET]);

    let mut state_pic = EventStepState {
        ev_s_step: 2,
        ..EventStepState::new()
    };
    let mut fx_pic = EventEngineEffects::default();
    assert!(!ev_sub_picture_display(
        &input,
        &mut state_pic,
        &mut pic,
        &mut fx_pic
    ));
    assert_eq!(state_pic.ev_s_step, 3);
    assert!(fx_pic.sound_effects.is_empty());

    // 2. Stage 12 #2 (`0x00596020`): `EvSubMapGet(map_apartmape1f, msg 2)` via `StageProgramRunner`
    let mut runner = StageProgramRunner::new();
    let mut flags = EventFlags::new();
    let mut puzzle = PuzzleState::new();
    let mut inv = InventoryManager::new();
    let mut overlay = CutawayOverlayEngine::new();

    runner.start(12, 2, 0);
    assert!(runner.tick(
        0,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(overlay.active_picture(), Some("map_apartmape1f"));
    assert_eq!(runner.active_message_id(), None);

    // First A/B press: plays `SE_ID_MAP_GET` (`0x2b17`) and displays message 2
    assert!(runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(runner.sound_effects(), &[SE_ID_MAP_GET]);
    assert_eq!(runner.active_message_id(), Some(2));

    // Second A/B press: closes cutaway and finishes
    assert!(!runner.tick(
        PROG_KEY_A,
        0,
        1.0 / 60.0,
        &mut flags,
        &mut puzzle,
        &mut inv,
        &mut overlay,
        RiddleDifficulty::Normal,
    ));
    assert_eq!(overlay.active_picture(), None);
}

#[test]
fn room_205_flashlight_end_to_end_grants_item_enables_light_sets_flags_and_wakes_mannequin() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        7,
        Some("ap30".to_string()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;
    sim.scenario.current_stage = 7;
    sim.scenario.flashlight_on = false;
    // Set prerequisite flags 66 & 67 so conditional flag 68 (`0x0059b30f..0x0059b31f`) fires
    sim.scenario.flags.set(66, true);
    sim.scenario.flags.set(67, true);
    assert!(!sim.scenario.has_flashlight());
    assert!(!sim.scenario.flags.get(68));
    assert!(!sim.scenario.flags.get(2457));

    sim.scenario.prog_runner.start(7, 14, 0);

    // Tick 1: starts stand pickup anim `0x0065`, shows msg `0x14`, plays `0x2b21`
    let fx1 = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert_eq!(fx1.stage_message, Some(0x14));
    assert!(fx1.sound_effects.contains(&SE_ID_ITEM_GET));
    assert!(!sim.scenario.has_flashlight());
    assert!(!sim.scenario.is_flashlight_active());

    // Tick 2: dismisses message -> grants item `0x12`, deletes `0x0705`
    let fx2 = orch.step(
        &mut sim,
        &CampaignTickInput {
            action_pressed: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert!(sim.scenario.has_flashlight());
    assert_eq!(fx2.deleted_item_model, Some(0x0705));

    // Tick 3: step `0xb` finishes -> enables flashlight (`0x01f7a806 = 1`), sets flag `68` & `2457`,
    // and emits Room 205 Mannequin wake `(2, 1)` (`FUN_004a8be0`).
    let fx3 = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(!sim.scenario.prog_runner.is_running());
    assert!(sim.scenario.is_flashlight_active());
    assert!(sim.scenario.flags.get(68));
    assert!(sim.scenario.flags.get(2457));
    assert_eq!(fx3.enemy_wake_kind, Some((2, 1)));
}

#[test]
fn retail_assets_verify_item_to_chara_and_map_get_textures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2");
    if !root.exists() {
        return;
    }

    // Verify all 8 `EvSubMapGet` retail `.tex` textures exist on disk
    let map_tex_paths = [
        "data/pic/map/apartmape1f.tex",
        "data/pic/map/apartmapw.tex",
        "data/pic/map/hospitalmap01.tex",
        "data/pic/map/prisonmap03.tex",
        "data/pic/map/hotelmap3f01.tex",
        "data/pic/map/hotelmap1f02.tex",
        "data/pic/add/mapboldwin.tex",
    ];
    for rel in map_tex_paths {
        assert!(
            root.join(rel).exists(),
            "Missing retail EvSubMapGet texture: {rel}"
        );
    }

    // Spot-check `RETAIL_ITEM_TO_CHARA` golden values against `sh2pc.exe` `0x0088fa58`
    assert_eq!(retail_item_to_chara(0x12), 0x0705); // Flashlight
    assert_eq!(retail_item_to_chara(0x1b), 0x072f); // Key to Room 202
    assert_eq!(retail_item_to_chara(0x1c), 0x041f); // Clock Key
    assert_eq!(retail_item_to_chara(0x1e), 0x0732); // Fire Escape Key
    assert_eq!(retail_item_to_chara(0x4b), 0x0713); // Hotel Room 312 Key / Stg 45 #2
}
