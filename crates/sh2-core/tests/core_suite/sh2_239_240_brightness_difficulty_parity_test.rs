//! Deterministic golden-vector and retail-asset parity tests for `SH2-239` & `SH2-240`:
//! - `sh2gfw_Check_CharaDarkOrBright` (`SLUS_202.28` `0x0012f6d0`, `sh2pc.exe` `0x005081b0`)
//! - `ap22` (lit Wood Side 1F lobby) item pickup + map readability without flashlight vs `ap30`
//!   (dark Room 205) blocked without flashlight
//! - `EventItemConditionCheck` (`SLUS_202.28` `0x001ab1a0`, `sh2pc.exe` `0x0048c670`) Beginner vs
//!   Easy / Normal / Hard `Item_List` filtering
//! - `ap22` corkboard Apartment Map prop (`model_id 0x19`, `flag(25)`, `room_id 0x10`)
//! - Campaign gamepad flashlight toggle SFX trigger & dead-battery gating (`SimulationCore`)

use glam::Vec3;
use sh2_core::config::ActionDifficulty;
use sh2_core::events::horror_triggers::{
    ModelStateCommand, StageEventDispatcher, StageHookContext, StageId,
};
use sh2_core::events::stageparts::MapPartVisibilityFilter;
use sh2_core::events::triggers::{
    event_check, event_item_condition_check, EventEvalInput, EVENT_ITEM_INDEX_BASE,
};
use sh2_core::events::EventFlags;
use sh2_core::fog::room_id_from_stage_code;
use sh2_core::inventory::InventoryManager;
use sh2_core::lighting::{
    calc_distance_attenuation, draw_env_is_night_or_day, is_bg_spot_active_for_room,
    is_position_lit_by_room_lights, lookup_draw_env, max_room_chara_light_influence,
    resolve_room_night_or_day, sh2gfw_check_chara_dark_or_bright, update_light_intensity,
    CHARA_BRIGHT_THRESHOLD, CHARA_LIGHT_BOUNDING_RADIUS_MM,
};
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;
use sh2_core::types::ItemListEntry;
use sh2_core::GamepadSnapshot;

fn make_item(cond_diff: u8, extra_cond: u8, flag_id: u16, pos_xz: [f32; 2]) -> ItemListEntry {
    // Packed `Item_List` `flag` word (`SLUS_202.28` `ItemListElement` `0x001a9320`):
    // - bits 29..31: `item_kind` (1 = Health Drink)
    // - bits 26..28: `cond_diff`
    // - bits 20..24: `extra_cond`
    // - bits 0..13:  `flag_id`
    let flag = (1u32 << 29)
        | (u32::from(cond_diff & 0x7) << 26)
        | (u32::from(extra_cond & 0x1f) << 20)
        | u32::from(flag_id & 0x3fff);
    ItemListEntry {
        pos_x: pos_xz[0],
        pos_z: pos_xz[1],
        pos_y: 0, // 0.0 mm floor plane (`char_to_float2([0, 0]) == 0.0`)
        rot_y: 0,
        flag,
    }
}

#[test]
fn chara_bright_golden_vectors_match_slus_equations() {
    // `UpdateIntensity` (`SLUS_202.28` `0x00126120`, dot vec `0x002a9540` = `(0.3, 0.6, 0.1)`).
    let lum = update_light_intensity([1.4, 1.4, 1.4]);
    assert!((lum - 1.4).abs() < 1e-5, "uniform 1.4 RGB -> 1.4 luma");
    let weighted = update_light_intensity([1.0, 0.5, 2.0]);
    assert!((weighted - (0.3 + 0.3 + 0.2)).abs() < 1e-5);

    // `CalcInfluence` (`0x001269b0`) linear distance attenuation with `radius$946 = 800.0` mm.
    // `near = 1250.0, far = 2250.0`:
    // - at dist = 2050.0 -> dist - 800.0 = 1250.0 -> atten = 1.0
    assert!(
        (calc_distance_attenuation(2050.0, CHARA_LIGHT_BOUNDING_RADIUS_MM, 1250.0, 2250.0) - 1.0)
            .abs()
            < 1e-5
    );
    // - at dist = 2550.0 -> dist - 800.0 = 1750.0 -> atten = 0.5
    assert!(
        (calc_distance_attenuation(2550.0, CHARA_LIGHT_BOUNDING_RADIUS_MM, 1250.0, 2250.0) - 0.5)
            .abs()
            < 1e-5
    );
    // - at dist = 3050.0 -> dist - 800.0 = 2250.0 -> atten = 0.0
    assert!(
        calc_distance_attenuation(3050.0, CHARA_LIGHT_BOUNDING_RADIUS_MM, 1250.0, 2250.0).abs()
            < 1e-5
    );

    // `inf_hosei$1029` (`SLUS_202.28` `0x002a97f8` / `sh2pc.exe` `0x0089ff78`) = `0.1f`.
    assert!((CHARA_BRIGHT_THRESHOLD - 0.1).abs() < 1e-7);
}

#[test]
fn ap22_lobby_is_bright_without_flashlight_and_allows_item_pickup() {
    let ap22 = lookup_draw_env("AP", 22).expect("AP_DrawEnvData[1] (ap22)");
    assert_eq!(ap22.point_light_count, 5, "ap22 has 5 lobby point lights");
    assert!(
        draw_env_is_night_or_day(ap22),
        "ap22 has night_or_day (+0x09) == 1"
    );

    let (resolved_env, is_dark) = resolve_room_night_or_day(12, "ap22", true);
    assert!(resolved_env.is_some());
    assert!(is_dark);

    // Stand near `ap22`'s first lobby point light (no flashlight owned/on).
    let light0_pos = Vec3::from_array(ap22.point_lights[0].position);
    let influence = max_room_chara_light_influence(light0_pos, ap22, false);
    assert!(
        influence > CHARA_BRIGHT_THRESHOLD,
        "ap22 lobby light influence {influence} must exceed 0.1"
    );
    assert!(sh2gfw_check_chara_dark_or_bright(light0_pos, ap22, false));
    assert!(is_position_lit_by_room_lights(
        "ap22", true, light0_pos, false
    ));

    // `EventCheck` (`0x001a7ed0:640-666`) allows picking up a lit `ap22` Health Drink without flashlight.
    let item = make_item(0, 0, 500, [light0_pos.x, light0_pos.z + 200.0]);
    let player_pos = [light0_pos.x, 0.0, light0_pos.z - 100.0];
    let flags = EventFlags::new();
    let inv = InventoryManager::new();
    let input = EventEvalInput {
        player_pos,
        player_rot_y: 0.0, // facing +Z toward item
        action_pressed: true,
        is_dark_room: true,
        flashlight_on: false,
        draw_env: Some(ap22),
        bg_spot_active: false,
        action_difficulty: ActionDifficulty::Normal,
        ..EventEvalInput::default()
    };
    assert_eq!(
        event_check(&[], &[item], &[], &flags, &inv, &input),
        Some(EVENT_ITEM_INDEX_BASE),
        "lit ap22 Health Drink must be collectable without flashlight"
    );
}

#[test]
fn ap30_room205_is_dark_without_flashlight_and_blocks_unlit_item_pickup() {
    let ap30 = lookup_draw_env("AP", 30).expect("AP_DrawEnvData[3] (ap30)");
    assert_eq!(ap30.point_light_count, 0, "ap30 has 0 point lights");
    assert!(draw_env_is_night_or_day(ap30));
    assert!(is_bg_spot_active_for_room("ap30", false));
    assert!(!is_bg_spot_active_for_room("ap30", true));

    // Behind/outside the Room 205 mannequin BG spotlight (`[-20000, -720, 20000]` dir `+Z`):
    let behind_spot = Vec3::new(-20_000.0, -720.0, 18_500.0);
    assert!(
        !sh2gfw_check_chara_dark_or_bright(behind_spot, ap30, true),
        "outside ap30 mannequin spotlight cone must be DARK"
    );
    assert!(!is_position_lit_by_room_lights(
        "ap30",
        true,
        behind_spot,
        false
    ));

    // After flashlight pickup (BG spot disabled), even in front of mannequin is DARK when flashlight is OFF.
    let in_front_of_mannequin = Vec3::new(-20_000.0, -720.0, 21_500.0);
    assert!(
        !sh2gfw_check_chara_dark_or_bright(in_front_of_mannequin, ap30, false),
        "post-pickup ap30 with flashlight OFF must be DARK"
    );

    let item = make_item(0, 0, 502, [behind_spot.x, behind_spot.z]);
    let player_pos = [behind_spot.x, 0.0, behind_spot.z - 300.0];
    let flags = EventFlags::new();
    let inv = InventoryManager::new();
    let input_dark = EventEvalInput {
        player_pos,
        player_rot_y: 0.0,
        action_pressed: true,
        is_dark_room: true,
        flashlight_on: false,
        draw_env: Some(ap30),
        bg_spot_active: true,
        action_difficulty: ActionDifficulty::Normal,
        ..EventEvalInput::default()
    };
    assert_eq!(
        event_check(&[], &[item], &[], &flags, &inv, &input_dark),
        None,
        "unlit ap30 item must be blocked without flashlight"
    );

    let input_lit = EventEvalInput {
        flashlight_on: true,
        ..input_dark
    };
    assert_eq!(
        event_check(&[], &[item], &[], &flags, &inv, &input_lit),
        Some(EVENT_ITEM_INDEX_BASE),
        "ap30 item becomes collectable once flashlight is ON"
    );
}

#[test]
fn event_item_condition_check_matches_slus_and_sh2pc_for_all_difficulties() {
    let flags = EventFlags::new();
    for cond_diff in 0u8..=7 {
        let item = make_item(cond_diff, 0, 100, [0.0; 2]);
        // Beginner (`0`): rejects ZERO `cond_diff` values (`SLUS` `0x001ab1a0`, `sh2pc` `0x0048c670`).
        assert!(
            event_item_condition_check(&item, ActionDifficulty::Beginner, &flags),
            "Beginner must allow cond_diff={cond_diff}"
        );
        // Easy (`1`): rejects `{2, 3, 6}`.
        assert_eq!(
            event_item_condition_check(&item, ActionDifficulty::Easy, &flags),
            !matches!(cond_diff, 2 | 3 | 6),
            "Easy mismatch for cond_diff={cond_diff}"
        );
        // Normal (`2`): rejects `{1, 3, 5}`.
        assert_eq!(
            event_item_condition_check(&item, ActionDifficulty::Normal, &flags),
            !matches!(cond_diff, 1 | 3 | 5),
            "Normal mismatch for cond_diff={cond_diff}"
        );
        // Hard (`3`): rejects `{1, 2, 4}`.
        assert_eq!(
            event_item_condition_check(&item, ActionDifficulty::Hard, &flags),
            !matches!(cond_diff, 1 | 2 | 4),
            "Hard mismatch for cond_diff={cond_diff}"
        );
    }

    // Extra story-flag conditions (`1 -> 219`, `2 -> 108`, `3 -> 208`) still apply on Beginner.
    let mut story_flags = EventFlags::new();
    for (extra, flag_bit) in [(1u8, 219usize), (2, 108), (3, 208)] {
        let item = make_item(2, extra, 100, [0.0; 2]);
        assert!(!event_item_condition_check(
            &item,
            ActionDifficulty::Beginner,
            &story_flags
        ));
        story_flags.set(flag_bit, true);
        assert!(event_item_condition_check(
            &item,
            ActionDifficulty::Beginner,
            &story_flags
        ));
    }
}

#[test]
fn ap22_corkboard_map_prop_visibility_and_room_id_parity() {
    assert_eq!(room_id_from_stage_code("ap22"), 0x10);
    assert_eq!(room_id_from_stage_code("ap30"), 0x17);

    let mut flags = EventFlags::new();
    let mut rng = sh2_core::Sh2Rng::new(1);
    let mut dispatcher = StageEventDispatcher::new();
    let ctx = StageHookContext {
        stage: StageId::ApartStair,
        room_id: 0x10,
        dt: 1.0 / 60.0,
        player_pos: [-100_000.0, 0.0, -23_500.0],
        player_rot_y: 0.0,
        active_sounds: [0; 4],
    };

    let before = dispatcher.on_all_time(&ctx, &mut flags, &mut rng);
    assert!(
        before.model_states.contains(&ModelStateCommand {
            model_id: 0x19,
            state: 0,
        }),
        "ap22 corkboard map (model_id 0x19) must be visible (state 0) before flag(25)"
    );

    let mut vis = MapPartVisibilityFilter::default();
    for cmd in &before.model_states {
        let mask = if cmd.state >= 0 {
            1u16 << (cmd.state as u16)
        } else {
            0
        };
        vis.set_room_mask(u16::from(cmd.model_id), mask);
    }
    assert!(vis.is_batch_visible(22, 3, 1));

    flags.set(25, true);
    let after = dispatcher.on_all_time(&ctx, &mut flags, &mut rng);
    assert!(
        after.model_states.contains(&ModelStateCommand {
            model_id: 0x19,
            state: -1,
        }),
        "ap22 corkboard map (model_id 0x19) must hide (state -1) after flag(25)"
    );
    for cmd in &after.model_states {
        let mask = if cmd.state >= 0 {
            1u16 << (cmd.state as u16)
        } else {
            0
        };
        vis.set_room_mask(u16::from(cmd.model_id), mask);
    }
    assert!(!vis.is_batch_visible(22, 3, 1));

    // Retail asset check: verify `ap22.map` contains `geo_id = 0x0301`
    // (`part_group = 3`, `variant_index = 1` -> `target_room = 22 + 3 = 0x19`) when present.
    let resolver = sh2_assets::AssetPathResolver::resolve();
    let ap22_path = resolver.data_dir.join("bg/ap/ap22.map");
    if ap22_path.exists() {
        let bytes = std::fs::read(&ap22_path).expect("read ap22.map");
        let parsed = sh2_assets::formats::map::parse_map(&bytes, "ap22").expect("parse ap22.map");
        assert!(
            parsed.batches.iter().any(|b| b.geo_id == 0x0301),
            "retail ap22.map must contain corkboard map prop (geo_id=0x0301 -> room 0x19)"
        );
    }
}

#[test]
fn campaign_gamepad_flashlight_toggle_emits_sfx_signal_and_respects_battery() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);

    // Without flashlight: gamepad toggle does nothing and emits no SFX.
    sim.input.set_host_gamepad_state(GamepadSnapshot {
        light_toggle_pressed: true,
        ..GamepadSnapshot::default()
    });
    sim.tick();
    assert!(!sim.scenario.flashlight_on);
    assert_eq!(sim.flashlight_toggled_since_last_poll, None);

    // Acquire flashlight (starts ON): gamepad toggle switches OFF and records `Some(false)`.
    sim.scenario.acquire_flashlight(true);
    sim.input.set_host_gamepad_state(GamepadSnapshot {
        light_toggle_pressed: true,
        ..GamepadSnapshot::default()
    });
    sim.tick();
    assert!(!sim.scenario.flashlight_on);
    assert_eq!(sim.flashlight_toggled_since_last_poll.take(), Some(false));

    // Toggle back ON -> `Some(true)`.
    sim.input.set_host_gamepad_state(GamepadSnapshot {
        light_toggle_pressed: true,
        ..GamepadSnapshot::default()
    });
    sim.tick();
    assert!(sim.scenario.flashlight_on);
    assert_eq!(sim.flashlight_toggled_since_last_poll.take(), Some(true));

    // Dead battery (flag 272): suppresses toggle and emits no click SFX.
    sim.scenario.set_flag(272);
    sim.input.set_host_gamepad_state(GamepadSnapshot {
        light_toggle_pressed: true,
        ..GamepadSnapshot::default()
    });
    sim.tick();
    assert_eq!(sim.flashlight_toggled_since_last_poll.take(), None);
}
