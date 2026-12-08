//! Integration tests for `EventEngine` (`EventMainStandard`), `EventExecFlag`, `EventExecDoor`,
//! `EventExecItem` (crouch vs stand pickup), `LightSpotOnOffCheck`, and `EventProgressCheck`.

use sh2_core::types::{float_to_char2, EventListEntry, ItemListEntry};
use sh2_core::{
    event_check, event_progress_check, item_check_look_point, light_spot_on_off_check,
    ActionDifficulty, EventEngine, EventEvalInput, EventExecMode, EventFlags, InventoryManager,
    EVENT_ITEM_INDEX_BASE,
};

fn push_f32(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&v.to_le_bytes());
}

fn push_f16(buf: &mut Vec<u8>, v: f32) {
    buf.extend_from_slice(&float_to_char2(v));
}

#[test]
fn event_engine_state_machine_executes_flag_message_door_move_item_and_save() {
    let mut ev_pos = Vec::new();
    // Offset 0: Point at (0, 0, 500) (10 bytes).
    push_f32(&mut ev_pos, 0.0);
    push_f16(&mut ev_pos, 0.0);
    push_f32(&mut ev_pos, 500.0);
    // Offset 10: Destination point at (2000, 0, 3000) (10 bytes).
    push_f32(&mut ev_pos, 2000.0);
    push_f16(&mut ev_pos, 0.0);
    push_f32(&mut ev_pos, 3000.0);

    let ev_list = [
        EventListEntry {
            // `bit 31 == 0` requires `!flag(100)` (`SLUS_202.28` `EventCheck` `0x001a7ed0`).
            flag: 100 << 16,
            cond: (1 << 28),
            rslt0: 1 << 28,
            rslt1: 100,
        },
        EventListEntry {
            // `bit 31 == 0` requires `!flag(648)` (`SLUS_202.28` `EventCheck` `0x001a7ed0`).
            flag: 648 << 16,
            cond: (2 << 28),
            rslt0: 7 << 28,
            rslt1: (1 << 22) | (0xff << 14) | 648,
        },
        EventListEntry {
            flag: 0x3fff,
            cond: 0,
            rslt0: 0,
            rslt1: 0,
        },
    ];

    let item_list = [ItemListEntry::SENTINEL];

    let mut engine = EventEngine::new();
    let mut flags = EventFlags::new();
    let mut inventory = InventoryManager::new();

    let input = EventEvalInput {
        player_pos: [0.0, 0.0, 200.0],
        player_rot_y: 0.0,
        ..Default::default()
    };
    let effects = engine.tick_standard(
        &ev_list,
        &item_list,
        &ev_pos,
        31,
        &input,
        false,
        false,
        false,
        false,
        &mut flags,
        &mut inventory,
    );
    assert!(flags.get(100));
    assert_eq!(engine.step_state.ev_m_step, EventExecMode::Idle);
    assert!(effects.common_message.is_none());

    let action_input = EventEvalInput {
        player_pos: [0.0, 0.0, 200.0],
        player_rot_y: 0.0,
        action_pressed: true,
        ..Default::default()
    };
    let door_effects = engine.tick_standard(
        &ev_list,
        &item_list,
        &ev_pos,
        31,
        &action_input,
        false,
        false,
        false,
        false,
        &mut flags,
        &mut inventory,
    );
    assert_eq!(engine.step_state.ev_m_step, EventExecMode::Door);
    assert_eq!(door_effects.player_lock_change, Some(true));
    assert_eq!(door_effects.common_message, Some(5));
    assert_eq!(door_effects.positional_sounds.len(), 1);
    assert_eq!(door_effects.positional_sounds[0].se_id, 19003); // retail sh2pc.exe door_se[1].lock
    assert!((door_effects.positional_sounds[0].pos[0] - 0.0).abs() < 1e-3);
    assert!((door_effects.positional_sounds[0].pos[1] - (-500.0)).abs() < 1e-3);
    assert!((door_effects.positional_sounds[0].pos[2] - 500.0).abs() < 1e-3);
    assert!(flags.get(648));

    let dismiss_effects = engine.tick_standard(
        &ev_list,
        &item_list,
        &ev_pos,
        31,
        &input,
        true,
        false,
        false,
        false,
        &mut flags,
        &mut inventory,
    );
    assert_eq!(engine.step_state.ev_m_step, EventExecMode::Idle);
    assert!(dismiss_effects.clear_message);
    assert_eq!(dismiss_effects.player_lock_change, Some(false));
}

#[test]
fn item_pickup_crouch_and_stand_and_progress_check() {
    let ev_pos = [];
    let ev_list = [EventListEntry {
        flag: 0x3fff,
        ..Default::default()
    }];
    let item_list = [
        ItemListEntry {
            pos_x: 0.0,
            pos_z: 300.0,
            pos_y: u16::from_le_bytes(float_to_char2(-50.0)),
            rot_y: 0,
            flag: (1 << 29) | 500,
        },
        ItemListEntry::SENTINEL,
    ];

    let mut flags = EventFlags::new();
    let mut inventory = InventoryManager::new();
    let input = EventEvalInput {
        player_pos: [0.0, 0.0, 0.0],
        player_rot_y: 0.0,
        action_pressed: true,
        action_difficulty: ActionDifficulty::Normal,
        ..Default::default()
    };

    assert!(item_check_look_point(
        &item_list[0],
        input.player_pos,
        input.player_rot_y
    ));

    let chosen = event_check(&ev_list, &item_list, &ev_pos, &flags, &inventory, &input);
    assert_eq!(chosen, Some(EVENT_ITEM_INDEX_BASE));

    let mut engine = EventEngine::new();

    let fx0 = engine.tick_standard(
        &ev_list,
        &item_list,
        &ev_pos,
        7,
        &input,
        false,
        false,
        false,
        false,
        &mut flags,
        &mut inventory,
    );
    assert_eq!(fx0.player_pickup_anim, Some(0x4e21));
    assert_eq!(engine.step_state.ev_e_step, 4);

    engine.tick_standard(
        &ev_list,
        &item_list,
        &ev_pos,
        7,
        &input,
        false,
        true,
        false,
        false,
        &mut flags,
        &mut inventory,
    );
    assert_eq!(engine.step_state.ev_e_step, 1);

    let fx1 = engine.tick_standard(
        &ev_list,
        &item_list,
        &ev_pos,
        7,
        &input,
        false,
        false,
        false,
        false,
        &mut flags,
        &mut inventory,
    );
    assert!(flags.get(501));
    assert!(inventory.has_item(5));
    assert_eq!(fx1.common_message, Some(9));
    assert_eq!(engine.step_state.ev_e_step, 2);

    let fx2 = engine.tick_standard(
        &ev_list,
        &item_list,
        &ev_pos,
        7,
        &input,
        true,
        false,
        false,
        false,
        &mut flags,
        &mut inventory,
    );
    assert_eq!(fx2.sound_effects, vec![0x2b21]);
    assert_eq!(fx2.deleted_item_model, Some((0x0703, 500)));
    assert_eq!(engine.step_state.ev_e_step, 5);

    engine.tick_standard(
        &ev_list,
        &item_list,
        &ev_pos,
        7,
        &input,
        false,
        false,
        true,
        false,
        &mut flags,
        &mut inventory,
    );
    assert_eq!(engine.step_state.ev_e_step, 6);

    let fx6 = engine.tick_standard(
        &ev_list,
        &item_list,
        &ev_pos,
        7,
        &input,
        false,
        false,
        false,
        false,
        &mut flags,
        &mut inventory,
    );
    assert_eq!(fx6.player_lock_change, Some(false));
    assert_eq!(engine.step_state.ev_m_step, EventExecMode::Idle);

    assert!(light_spot_on_off_check(true, true, &flags));
    flags.set(272, true);
    assert!(!light_spot_on_off_check(true, true, &flags));

    assert_eq!(event_progress_check(6, 0, [0.0, 0.0, 0.0], &flags), 1);
    flags.set(69, true);
    assert_eq!(event_progress_check(0, 0x17, [0.0, 0.0, 0.0], &flags), 4);
    flags.set(70, true);
    assert_eq!(event_progress_check(0, 0x18, [0.0, 0.0, 0.0], &flags), 5);
}

/// Golden-vector parity test for `EventCheck` (`SLUS_202.28` `0x001a7ed0`, `sh2pc.exe`
/// `0x0048e070`) and `EventExecSubFlagSet` (`SLUS_202.28` `0x001a9a90`) flag condition polarity.
#[test]
fn event_check_flag_condition_polarity_matches_ps2_and_pc_binaries() {
    use sh2_core::events::stages_act1::act1_stage_descriptor;
    use sh2_core::{check_event_flag_conditions, event_exec_sub_flag_set};

    // Retail `stg_ovservation.c` (`sh2pc.exe` `0x008e7948`):
    //   Entry [1] (`0x00180000` -> `ev_prog[2]` `0x005a09b0`): requires `!flag(24)` (map pickup).
    //   Entry [2] (`0x80180000` -> `ev_prog[3]` `0x005a0ca0`): requires `flag(24)` (empty car).
    let obs = act1_stage_descriptor(3).expect("Stage 3 Observation Deck descriptor");
    let car_map_pickup = obs.event_list[1];
    let car_empty = obs.event_list[2];
    assert_eq!(car_map_pickup.flag_0(), 24);
    assert!(!car_map_pickup.flag_0_expected_set());
    assert_eq!(car_empty.flag_0(), 24);
    assert!(car_empty.flag_0_expected_set());

    let mut flags = EventFlags::new();
    assert!(check_event_flag_conditions(&car_map_pickup, &flags));
    assert!(!check_event_flag_conditions(&car_empty, &flags));

    flags.set(24, true);
    assert!(!check_event_flag_conditions(&car_map_pickup, &flags));
    assert!(check_event_flag_conditions(&car_empty, &flags));

    // `EventExecSubFlagSet` (`0x001a9a90`): toggle_on_exec flips `flag_0` to `!expected_set`.
    let set_on_exec = EventListEntry {
        flag: (1 << 30) | (42 << 16), // bit31=0 (require clear), bit30=1 (toggle -> set)
        ..Default::default()
    };
    let clear_on_exec = EventListEntry {
        flag: (1 << 31) | (1 << 30) | (42 << 16), // bit31=1 (require set), bit30=1 (toggle -> clear)
        ..Default::default()
    };
    assert!(check_event_flag_conditions(&set_on_exec, &flags));
    event_exec_sub_flag_set(&set_on_exec, &mut flags);
    assert!(flags.get(42));
    assert!(check_event_flag_conditions(&clear_on_exec, &flags));
    event_exec_sub_flag_set(&clear_on_exec, &mut flags);
    assert!(!flags.get(42));
}

/// Regression test (`SH2-213`): `EventExecMessage` (`SLUS_202.28` `0x001a9cc0` / `sh2pc.exe`
/// `0x0048bb90`), `EventExecDoor` (`0x001a9f20` / `0x0048bd10`), and `EventExecChizuFail` /
/// `EventExecItemUseFail` (`0x001aae40` / `0x0048c420` / `0x0048c4a0`) must NEVER self-dismiss on
/// their initial trigger frame (`ev_e_step == 0`), even if a caller passes `message_dismissed = true`.
#[test]
fn sh2_213_event_exec_message_door_and_common_fail_do_not_self_dismiss_on_trigger_frame() {
    let mut ev_pos = Vec::new();
    ev_pos.extend_from_slice(&0.0f32.to_le_bytes());
    ev_pos.extend_from_slice(&0x0000u16.to_le_bytes()); // y = 0.0
    ev_pos.extend_from_slice(&200.0f32.to_le_bytes());

    let msg_entry = EventListEntry {
        flag: 0,
        cond: 2 << 28,          // Action + Point (shape 0) at offset 0
        rslt0: 6 << 28,         // EventResultKind::Message
        rslt1: (5 << 14) | 600, // stage msg 5, result flag 600
    };
    let door_entry = EventListEntry {
        flag: 0,
        cond: 2 << 28,             // Action + Point (shape 0) at offset 0
        rslt0: 7 << 28,            // EventResultKind::DoorLocked
        rslt1: (0xff << 14) | 601, // common msg 5 ("It's locked."), result flag 601
    };

    let trigger_input = EventEvalInput {
        player_pos: [0.0, 0.0, 0.0],
        player_rot_y: 0.0,
        action_pressed: true,
        ..EventEvalInput::default()
    };
    let idle_input = EventEvalInput {
        player_pos: [0.0, 0.0, 0.0],
        player_rot_y: 0.0,
        action_pressed: false,
        ..EventEvalInput::default()
    };

    // 1. EventExecMessage: trigger frame with `message_dismissed = true` must stay open & locked.
    let mut engine = EventEngine::new();
    let mut flags = EventFlags::new();
    let mut inv = InventoryManager::new();
    let fx0 = engine.tick_standard(
        &[msg_entry],
        &[],
        &ev_pos,
        5,
        &trigger_input,
        true,
        false,
        false,
        false,
        &mut flags,
        &mut inv,
    );
    assert_eq!(fx0.stage_message, Some(5));
    assert!(!fx0.clear_message);
    assert_eq!(fx0.player_lock_change, Some(true));
    assert_eq!(engine.step_state.ev_m_step, EventExecMode::Message);
    assert_eq!(engine.step_state.ev_e_step, 2);
    assert!(flags.get(600));

    // Subsequent frame with `message_dismissed = true` clears message & unlocks player.
    let fx1 = engine.tick_standard(
        &[msg_entry],
        &[],
        &ev_pos,
        5,
        &idle_input,
        true,
        false,
        false,
        false,
        &mut flags,
        &mut inv,
    );
    assert!(fx1.clear_message);
    assert_eq!(fx1.player_lock_change, Some(false));
    assert_eq!(engine.step_state.ev_m_step, EventExecMode::Idle);

    // 2. EventExecDoor: trigger frame with `message_dismissed = true` must stay open & locked.
    let mut door_engine = EventEngine::new();
    let dfx0 = door_engine.tick_standard(
        &[door_entry],
        &[],
        &ev_pos,
        5,
        &trigger_input,
        true,
        false,
        false,
        false,
        &mut flags,
        &mut inv,
    );
    assert_eq!(dfx0.common_message, Some(5));
    assert!(!dfx0.clear_message);
    assert_eq!(dfx0.player_lock_change, Some(true));
    assert_eq!(door_engine.step_state.ev_m_step, EventExecMode::Door);
    assert_eq!(door_engine.step_state.ev_e_step, 2);
    assert!(flags.get(601));

    let dfx1 = door_engine.tick_standard(
        &[door_entry],
        &[],
        &ev_pos,
        5,
        &idle_input,
        true,
        false,
        false,
        false,
        &mut flags,
        &mut inv,
    );
    assert!(dfx1.clear_message);
    assert_eq!(dfx1.player_lock_change, Some(false));
    assert_eq!(door_engine.step_state.ev_m_step, EventExecMode::Idle);

    // 3. EventExecChizuFail (`MapDisabledFail`, `event_exec_common_fail_message`): trigger frame
    // must stay open with `common_msg_e.mes[2]` ("It's too dark to read the map.").
    let mut map_fail_engine = EventEngine::new();
    map_fail_engine.step_state.ev_m_step = EventExecMode::MapDisabledFail;
    map_fail_engine.step_state.ev_active = 2;
    let ffx0 = map_fail_engine.tick_standard(
        &[],
        &[],
        &[],
        5,
        &idle_input,
        true,
        false,
        false,
        false,
        &mut flags,
        &mut inv,
    );
    assert_eq!(ffx0.common_message, Some(2));
    assert!(!ffx0.clear_message);
    assert_eq!(ffx0.player_lock_change, Some(true));
    assert_eq!(
        map_fail_engine.step_state.ev_m_step,
        EventExecMode::MapDisabledFail
    );
    assert_eq!(map_fail_engine.step_state.ev_e_step, 2);

    let ffx1 = map_fail_engine.tick_standard(
        &[],
        &[],
        &[],
        5,
        &idle_input,
        true,
        false,
        false,
        false,
        &mut flags,
        &mut inv,
    );
    assert!(ffx1.clear_message);
    assert_eq!(ffx1.player_lock_change, Some(false));
    assert_eq!(map_fail_engine.step_state.ev_m_step, EventExecMode::Idle);

    // 4. Unmatched `used_item_id` in `EventMainStandard` (`SLUS_202.28` `0x001a7b50`,
    // `Event/event.c:358-361`): must stay `Idle` and NEVER emit `common_msg_e.mes[1]` ("No.").
    let mut unmatched_item_engine = EventEngine::new();
    let use_item_input = EventEvalInput {
        used_item_id: Some(21), // Mary's Letter (`0x15`)
        ..EventEvalInput::default()
    };
    let ufx = unmatched_item_engine.tick_standard(
        &[],
        &[],
        &[],
        1,
        &use_item_input,
        false,
        false,
        false,
        false,
        &mut flags,
        &mut inv,
    );
    assert_eq!(ufx.common_message, None);
    assert_eq!(
        unmatched_item_engine.step_state.ev_m_step,
        EventExecMode::Idle
    );
}
