use super::*;
use crate::campaign::state::{CutawayFadeState, SE_GAME_OVER};
use crate::campaign::{CampaignOrchestrator, CampaignPhase};
use crate::config::OutdoorStreamingMode;
use glam::Vec3;

#[test]
fn cutaway_entry_and_exit_fade_out_and_fade_in_like_slus_001aca00() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 3;
    let mut orch = CampaignOrchestrator::from_saved_stage(
        3,
        Some("ob01".to_string()),
        [15856.0, 0.0, -4050.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;

    // Start stage 3 prog #2 (`out_p_incar` car map pickup) directly.
    sim.scenario.prog_runner.start(3, 2, 24);
    let idle_input = CampaignTickInput::default();

    // Tick 1: prog_runner step 0 requests `out_p_incar`; gameplay wrapper intercepts it,
    // keeps overlay hidden during fade-out, locks player, and starts fading to black.
    let eff = orch.step(&mut sim, &idle_input, 1.0 / 60.0);
    assert!(sim.scenario.cutaway_overlay.active_picture().is_none());
    assert!(matches!(
        orch.cutaway_fade,
        CutawayFadeState::FadingOutToCutaway { .. }
    ));
    assert!(orch.player_locked);
    assert!(eff.fade_alpha <= 0.05);

    // Advance ~0.9s (> 1.0 / 1.2s): fade reaches black, reveals `out_p_incar`, starts fade-in.
    let mut saw_mid_fade_out = false;
    for _ in 0..60 {
        let e = orch.step(&mut sim, &idle_input, 1.0 / 60.0);
        if e.fade_alpha > 0.2 && e.fade_alpha < 0.8 {
            saw_mid_fade_out = true;
        }
        if sim.scenario.cutaway_overlay.active_picture() == Some("out_p_incar") {
            break;
        }
    }
    assert!(saw_mid_fade_out, "should smoothly fade out before cutaway");
    assert_eq!(
        sim.scenario.cutaway_overlay.active_picture(),
        Some("out_p_incar")
    );
    assert_eq!(orch.cutaway_fade, CutawayFadeState::Idle);
    assert!(
        orch.fade.black_alpha() >= 0.99,
        "newly revealed cutaway should start fading in from black"
    );

    // Input during fade-in must be gated (`EvSubPictureDisplay` step 7).
    let press_a = CampaignTickInput {
        action_pressed: true,
        ..CampaignTickInput::default()
    };
    let _ = orch.step(&mut sim, &press_a, 1.0 / 60.0);
    assert_eq!(sim.scenario.prog_runner.active_message_id(), None);

    // Finish fade-in (~0.9s) -> screen clear, cutaway interactive.
    for _ in 0..60 {
        let _ = orch.step(&mut sim, &idle_input, 1.0 / 60.0);
    }
    assert!(orch.fade.is_fully_clear());

    // Press A to get map message, press A again to dismiss, then run 1.0s map fade.
    let eff_msg = orch.step(&mut sim, &press_a, 1.0 / 60.0);
    assert_eq!(eff_msg.stage_message, Some(28));
    let _ = orch.step(&mut sim, &press_a, 1.0 / 60.0);
    for _ in 0..65 {
        let _ = orch.step(&mut sim, &idle_input, 1.0 / 60.0);
        if matches!(
            orch.cutaway_fade,
            CutawayFadeState::FadingOutToGameplay { .. }
        ) {
            break;
        }
    }
    assert!(
        matches!(
            orch.cutaway_fade,
            CutawayFadeState::FadingOutToGameplay { .. }
        ),
        "closing cutaway should fade out to black before returning to 3D gameplay"
    );
    assert_eq!(
        sim.scenario.cutaway_overlay.active_picture(),
        Some("out_p_incar"),
        "cutaway should remain visible while fading out to black"
    );

    // Advance ~0.9s -> reaches black, hides cutaway, unlocks player, starts gameplay fade-in.
    for _ in 0..60 {
        let _ = orch.step(&mut sim, &idle_input, 1.0 / 60.0);
        if sim.scenario.cutaway_overlay.active_picture().is_none() {
            break;
        }
    }
    assert!(sim.scenario.cutaway_overlay.active_picture().is_none());
    assert!(!orch.player_locked);
    assert_eq!(orch.cutaway_fade, CutawayFadeState::Idle);
    assert!(
        orch.fade.black_alpha() >= 0.99,
        "returning to 3D gameplay should start fading in from black"
    );
}

#[test]
fn sh2_166_overlay_inventory_item_use_transitions_to_gameplay_and_executes_event() {
    use crate::campaign::retail_events::evaluate_retail_stage_events;
    use crate::events::stages_act1::act1_stage_descriptor;
    use crate::events::stages_act2::{
        decode_retail_ev_pos_shape, normalize_retail_event_entry_for_input,
    };
    use crate::events::triggers::EvPosShape;
    use crate::types::EventTriggerKind;

    // Locate a real retail `UseItemLook` event in Act 1 (e.g. Wood Side / Blue Creek / Hospital)
    // whose flag conditions are satisfied at initial state so we test real retail dispatch.
    let mut found = None;
    for stage_id in 4u8..=27u8 {
        let Some(desc) = act1_stage_descriptor(stage_id) else {
            continue;
        };
        let dummy_input = EventEvalInput::default();
        let dummy_inv = crate::inventory::InventoryManager::new();
        let dummy_flags = crate::events::EventFlags::new();
        for &raw in desc.event_list {
            if raw.is_sentinel() {
                break;
            }
            let entry = normalize_retail_event_entry_for_input(raw, &dummy_input, &dummy_inv);
            if entry.trigger_kind() != Some(EventTriggerKind::UseItemLook) {
                continue;
            }
            if !crate::events::triggers::check_event_flag_conditions(&entry, &dummy_flags) {
                continue;
            }
            let item_id = entry.required_item_id();
            if item_id == 0 {
                continue;
            }
            let Some(shape) = entry
                .shape_kind()
                .and_then(|sk| decode_retail_ev_pos_shape(desc.ev_pos, entry.ev_pos_offset(), sk))
            else {
                continue;
            };
            let pos = match shape {
                EvPosShape::Point { x, y, z } => [x, y, z],
                EvPosShape::Polyline { y, vertices, len } => {
                    if len > 0 {
                        let [x, z] = vertices[0];
                        [x, y, z]
                    } else {
                        continue;
                    }
                }
                EvPosShape::Rectangle { x, y, z, w, d } => [x + w * 0.5, y, z + d * 0.5],
                EvPosShape::Triangle { y, vertices } => [
                    (vertices[0][0] + vertices[1][0] + vertices[2][0]) / 3.0,
                    y,
                    (vertices[0][1] + vertices[1][1] + vertices[2][1]) / 3.0,
                ],
                EvPosShape::Quad { y, vertices } => [
                    (vertices[0][0] + vertices[1][0] + vertices[2][0] + vertices[3][0]) * 0.25,
                    y,
                    (vertices[0][1] + vertices[1][1] + vertices[2][1] + vertices[3][1]) * 0.25,
                ],
            };
            // Confirm that evaluate_retail_stage_events actually fires for this entry at `pos`.
            let mut probe_flags = crate::events::EventFlags::new();
            let mut probe_inv = crate::inventory::InventoryManager::new();
            probe_inv.item_get_now(item_id);
            let probe_in = EventEvalInput {
                player_pos: pos,
                player_rot_y: 0.0,
                used_item_id: Some(item_id),
                ..EventEvalInput::default()
            };
            let probe_eff = evaluate_retail_stage_events(
                desc.event_list,
                desc.ev_pos,
                stage_id,
                &probe_in,
                &mut probe_flags,
                &mut probe_inv,
            );
            if probe_eff.common_message.is_some()
                || probe_eff.stage_message.is_some()
                || probe_eff.active_prog_index.is_some()
                || probe_eff.stage_transition.is_some()
                || probe_inv.count(item_id) == 0
            {
                found = Some((stage_id, item_id, pos));
                break;
            }
        }
        if found.is_some() {
            break;
        }
    }
    let (stage_id, item_id, pos) =
        found.expect("expected at least one reachable retail UseItemLook event in Act 1");

    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = u16::from(stage_id);
    sim.snap_player_transform(Vec3::from_array(pos), 0.0);
    sim.scenario.inventory_mgr.item_get_now(item_id);
    // Match `probe_in`'s lit condition (Wood Side Apartments stage 7 is a dark stage).
    sim.scenario
        .inventory_mgr
        .item_get_now(crate::lighting::darkness::ITEM_ID_FLASHLIGHT);
    sim.scenario.flashlight_on = true;

    let mut orch = CampaignOrchestrator::from_saved_stage(
        u16::from(stage_id),
        None,
        pos,
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory);
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;

    // `SH2-276`: `ItemEventCheck` (`0x001ae1f0`) MUST return `true` for the matched retail
    // trigger item and `false` for Mary's Letter (`0x15` = 21) at the same position.
    assert!(
        orch.can_use_item_here(&sim, item_id),
        "expected ItemEventCheck to match valid item {item_id} on stage {stage_id}"
    );
    assert!(
        !orch.can_use_item_here(&sim, 21),
        "Mary's Letter (21) must fail ItemEventCheck and stay in Inventory"
    );

    // Dispatch `item_use_id` while `CampaignOrchestrator` is in `OverlayMenu(Inventory)`:
    // must transition out of `OverlayMenu(Inventory)` and immediately execute the item event.
    let use_input = CampaignTickInput {
        item_use_id: item_id,
        ..CampaignTickInput::default()
    };
    let eff = orch.step(&mut sim, &use_input, 1.0 / 60.0);
    assert!(
        !matches!(
            orch.phase,
            CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)
        ),
        "item use from Inventory must exit OverlayMenu(Inventory), got {:?}",
        orch.phase
    );
    assert!(
        eff.common_message.is_some()
            || eff.stage_message.is_some()
            || sim.scenario.prog_runner.is_running()
            || sim.scenario.inventory_mgr.count(item_id) == 0
            || matches!(orch.phase, CampaignPhase::DoorTransition { .. }),
        "expected retail UseItemLook event for item {item_id} on stage {stage_id} to execute"
    );

    // Next idle tick must remain out of `OverlayMenu(Inventory)` (no re-open loop).
    let _ = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    assert!(!matches!(
        orch.phase,
        CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory)
    ));
}

#[test]
fn sh2_183_outdoor_tile_crossing_emits_plan_without_destructive_load_room() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4;
    sim.scenario.current_room = "ca11".to_string();
    // Start in `ca11` (cell (0, -1): X in [0, 20000), Z in [-20000, 0)).
    sim.snap_player_transform(Vec3::new(10_000.0, 0.0, -10_000.0), 0.0);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca11".to_string()),
        [10_000.0, 0.0, -10_000.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;

    let idle = CampaignTickInput::default();
    let eff1 = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert!(
        eff1.outdoor_plan.is_some(),
        "first outdoor gameplay tick must emit an outdoor streaming plan"
    );
    assert!(
        eff1.load_room.is_none(),
        "staying in ca11 must not trigger load_room"
    );

    // Cross the 20,000 mm tile boundary south into `ca12` (cell (0, -2): Z = -20,500 mm).
    sim.scenario.player_position = Vec3::new(10_000.0, 0.0, -20_500.0);
    let eff2 = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(
        sim.scenario.current_room, "ca12",
        "crossing into cell (0, -2) must seamlessly update current_room to ca12"
    );
    assert!(
        eff2.load_room.is_none(),
        "crossing an outdoor tile seam must NOT emit destructive effects.load_room"
    );
    let plan2 = eff2
        .outdoor_plan
        .expect("crossing into ca12 must emit an updated outdoor_plan");
    assert!(plan2.desired_blocks.contains(&12));
}

#[test]
fn sh2_501_maria_fatal_clip_locks_player_until_completion_then_enters_game_over() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 14;
    sim.scenario.flags.set(15, true);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        14,
        None,
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;

    // While Maria's fatal `mar_sub_damage` clip is in progress (`DAT_011b6e36 != 0`,
    // `DAT_003c8410 != 2`): stay in `ActiveGameplay`, lock player input, keep 3D sim stepping,
    // and do not play `SE_GAME_OVER` yet (`EventMain` `0x001a7810`).
    let during_clip = CampaignTickInput {
        maria_dead: true,
        player_death_anim_in_progress: true,
        ..CampaignTickInput::default()
    };
    let eff_during = orch.step(&mut sim, &during_clip, 1.0 / 60.0);
    assert!(matches!(orch.phase, CampaignPhase::ActiveGameplay));
    assert!(orch.player_locked);
    assert!(eff_during.allow_gameplay_sim);
    assert!(!eff_during.sound_effects.contains(&SE_GAME_OVER));

    // Once Maria's fatal clip finishes (`DAT_003c8410 == 2` -> `player_death_anim_in_progress = false`):
    // enter `GameOverFadeOut` and emit `SE_GAME_OVER` (`0x3f4`) + `clear_message`.
    let clip_done = CampaignTickInput {
        maria_dead: true,
        player_death_anim_in_progress: false,
        ..CampaignTickInput::default()
    };
    let eff_done = orch.step(&mut sim, &clip_done, 1.0 / 60.0);
    assert!(matches!(orch.phase, CampaignPhase::GameOverFadeOut));
    assert!(eff_done.sound_effects.contains(&SE_GAME_OVER));
    assert!(eff_done.clear_message);
}
