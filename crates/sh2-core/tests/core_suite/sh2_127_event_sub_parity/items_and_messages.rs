use super::*;

#[test]
fn event_exec_item_crouch_emits_pause_and_restart_signals() {
    let item = make_item_entry(1, 100); // Health drink on floor (y = 0)
    let mut state = EventStepState::new();
    let mut flags = EventFlags::new();
    let mut inv = InventoryManager::new();

    // Step 0 -> crouch animation 0x4e21, step 4
    let mut fx = EventEngineEffects::default();
    assert!(!event_exec_item(
        &item, 0.0, false, false, false, &mut state, &mut flags, &mut inv, &mut fx
    ));
    assert_eq!(fx.player_lock_change, Some(true));
    assert_eq!(fx.player_pickup_anim, Some(ANIM_ID_PICKUP_CROUCH));
    assert_eq!(fx.player_anim_signal, None);
    assert_eq!(state.ev_e_step, 4);

    // Step 4 -> anim_success_frame emits PlayerAnimSignal::Pause and enters step 1
    let mut fx = EventEngineEffects::default();
    assert!(!event_exec_item(
        &item, 0.0, true, false, false, &mut state, &mut flags, &mut inv, &mut fx
    ));
    assert_eq!(fx.player_anim_signal, Some(PlayerAnimSignal::Pause));
    assert_eq!(state.ev_e_step, 1);

    // Step 1 -> grants item and displays message, enters step 2
    let mut fx = EventEngineEffects::default();
    assert!(!event_exec_item(
        &item, 0.0, false, false, false, &mut state, &mut flags, &mut inv, &mut fx
    ));
    assert!(flags.get(101));
    assert!(fx.common_message.is_some());
    assert_eq!(state.ev_e_step, 2);

    // Step 2 -> message_dismissed emits PlayerAnimSignal::Restart and enters step 5
    let mut fx = EventEngineEffects::default();
    assert!(!event_exec_item(
        &item, 0.0, false, false, true, &mut state, &mut flags, &mut inv, &mut fx
    ));
    assert!(fx.clear_message);
    assert_eq!(fx.sound_effects, vec![SE_ID_ITEM_GET]);
    assert_eq!(fx.player_anim_signal, Some(PlayerAnimSignal::Restart));
    assert_eq!(state.ev_e_step, 5);

    // Step 5 -> anim_ended enters step 6
    let mut fx = EventEngineEffects::default();
    assert!(!event_exec_item(
        &item, 0.0, false, true, false, &mut state, &mut flags, &mut inv, &mut fx
    ));
    assert_eq!(state.ev_e_step, 6);

    // Step 6 -> unlocks player and finishes
    let mut fx = EventEngineEffects::default();
    assert!(event_exec_item(
        &item, 0.0, false, false, false, &mut state, &mut flags, &mut inv, &mut fx
    ));
    assert_eq!(fx.player_lock_change, Some(false));
}

#[test]
fn event_exec_item_standing_skips_pause_and_restart_signals() {
    // Player at y = 200mm, item at y = 0mm -> player_y - item_y == 200.0 >= 100.0 (standing)
    let item = make_item_entry(1, 200);
    let mut state = EventStepState::new();
    let mut flags = EventFlags::new();
    let mut inv = InventoryManager::new();

    let mut fx = EventEngineEffects::default();
    assert!(!event_exec_item(
        &item, 200.0, false, false, false, &mut state, &mut flags, &mut inv, &mut fx
    ));
    assert_eq!(fx.player_pickup_anim, Some(ANIM_ID_PICKUP_STAND));
    assert_eq!(state.ev_e_step, 1);

    let mut fx = EventEngineEffects::default();
    assert!(!event_exec_item(
        &item, 200.0, false, false, false, &mut state, &mut flags, &mut inv, &mut fx
    ));
    assert_eq!(state.ev_e_step, 2);

    let mut fx = EventEngineEffects::default();
    assert!(!event_exec_item(
        &item, 200.0, false, false, true, &mut state, &mut flags, &mut inv, &mut fx
    ));
    assert_eq!(fx.player_anim_signal, None);
    assert_eq!(state.ev_e_step, 6);
}

#[test]
fn ev_sub_message_and_question_cancel_semantics() {
    let mut state = EventStepState::new();
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_message(42, false, &mut state, &mut fx));
    assert_eq!(fx.stage_message, Some(42));
    assert_eq!(state.ev_s_step, 1);

    // Cancelling EvSubMessage clears ev_prog_flag_set and advances to step 2
    state.cancel();
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_message(42, false, &mut state, &mut fx));
    assert!(!state.ev_prog_flag_set);
    assert!(fx.clear_message);
    assert_eq!(state.ev_s_step, 2);
    assert!(ev_sub_message(42, false, &mut state, &mut fx));

    // Retail PC EvSubMessage (0x004a22d0) does NOT clear ev_prog_flag_set on ev_cancel
    let mut pc_state = EventStepState::new();
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_message_retail_pc(42, false, &mut pc_state, &mut fx));
    pc_state.cancel();
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_message_retail_pc(42, false, &mut pc_state, &mut fx));
    assert!(pc_state.ev_prog_flag_set);
    assert!(fx.clear_message);
    assert_eq!(pc_state.ev_s_step, 2);
    assert!(ev_sub_message_retail_pc(42, false, &mut pc_state, &mut fx));

    // EvSubQuestion ignores ev_cancel
    let mut q_state = EventStepState::new();
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_question(7, false, &mut q_state, &mut fx));
    q_state.cancel();
    assert!(!ev_sub_question(7, false, &mut q_state, &mut fx));
    assert_eq!(q_state.ev_s_step, 1);
    assert!(q_state.ev_prog_flag_set);
    assert!(!ev_sub_question(7, true, &mut q_state, &mut fx));
    assert_eq!(q_state.ev_s_step, 2);
    assert!(ev_sub_question(7, true, &mut q_state, &mut fx));
}

#[test]
fn ev_sub_item_use0_and_se_timing_tablets() {
    // Prototype Prison Tablets (0x38..=0x3a) vs retail (0x3b..=0x3d)
    assert!(!item_use_se_timing(0x38, false, false));
    assert!(item_use_se_timing(0x38, true, false));
    assert!(!item_use_se_timing(0x3b, false, true));
    assert!(item_use_se_timing(0x3b, true, true));
    // Normal key plays immediately on step 0
    assert!(item_use_se_timing(35, false, true));
    assert!(!item_use_se_timing(35, true, true));

    let mut inv = InventoryManager::new();
    inv.item_get_now(0x3b);
    let mut state = EventStepState::new();
    let params = EvSubItemUseParams {
        item_id: 0x3b,
        msg_id: 12,
        se_id: 0x2b20,
        se_pos: Some([100.0, 0.0, 200.0]),
        lock_player: true,
        retail_ids: true,
    };

    // Step 0: locks player, consumes item, shows message, does NOT play SE yet
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_item_use0(
        &params, false, &mut state, &mut inv, &mut fx
    ));
    assert_eq!(fx.player_lock_change, Some(true));
    assert!(!inv.has_item(0x3b));
    assert_eq!(fx.stage_message, Some(12));
    assert!(fx.positional_sounds.is_empty());

    // Step 1: message dismissed -> plays 3D SE at volume 1.0
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_item_use0(
        &params, true, &mut state, &mut inv, &mut fx
    ));
    assert_eq!(fx.positional_sounds.len(), 1);
    assert_eq!(fx.positional_sounds[0].se_id, 0x2b20);
    assert!((fx.positional_sounds[0].volume - 1.0).abs() < 1e-6);

    // Step 2: unlocks player and finishes
    let mut fx = EventEngineEffects::default();
    assert!(ev_sub_item_use0(
        &params, true, &mut state, &mut inv, &mut fx
    ));
    assert_eq!(fx.player_lock_change, Some(false));

    // Retail PC 0x004a33b0: ev_cancel dismisses step 1 when lock_player is true, but not when false
    let mut cancel_state = EventStepState::new();
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_item_use0(
        &params,
        false,
        &mut cancel_state,
        &mut inv,
        &mut fx
    ));
    cancel_state.cancel();
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_item_use0(
        &params,
        false,
        &mut cancel_state,
        &mut inv,
        &mut fx
    ));
    assert_eq!(cancel_state.ev_s_step, 2);
    assert!(fx.clear_message);

    // Without lock_player, retail PC does NOT allow ev_cancel on step 1
    let mut unlocked = params;
    unlocked.lock_player = false;
    let mut unlocked_state = EventStepState::new();
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_item_use0(
        &unlocked,
        false,
        &mut unlocked_state,
        &mut inv,
        &mut fx
    ));
    unlocked_state.cancel();
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_item_use0(
        &unlocked,
        false,
        &mut unlocked_state,
        &mut inv,
        &mut fx
    ));
    assert_eq!(unlocked_state.ev_s_step, 1);
}

#[test]
fn ev_sub_item_get_and_anim_crouch_and_cancel() {
    let mut inv = InventoryManager::new();
    let mut state = EventStepState::new();
    let base_in = EvSubItemGetAndAnimInput {
        item_id: 25,
        msg_id: 88,
        item_chara_id: 0x041f,
        player_y: 50.0,
        item_y: Some(0.0), // 50 - 0 < 100 -> crouch
        anim_success_frame: false,
        anim_ended: false,
        message_dismissed: false,
    };

    // Step 0 -> crouch 0x4e21, step 9
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_item_get_and_anim(
        &base_in, &mut state, &mut inv, &mut fx
    ));
    assert_eq!(state.ev_s_step, 9);
    assert_eq!(fx.player_pickup_anim, Some(ANIM_ID_PICKUP_CROUCH));

    // Step 9 -> Pause -> step 10
    let mut fx = EventEngineEffects::default();
    let mut step9_in = base_in;
    step9_in.anim_success_frame = true;
    assert!(!ev_sub_item_get_and_anim(
        &step9_in, &mut state, &mut inv, &mut fx
    ));
    assert_eq!(fx.player_anim_signal, Some(PlayerAnimSignal::Pause));
    assert_eq!(state.ev_s_step, 10);

    // Step 10 -> stage message + SE 0x2b21 -> step 3
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_item_get_and_anim(
        &base_in, &mut state, &mut inv, &mut fx
    ));
    assert_eq!(fx.stage_message, Some(88));
    assert_eq!(fx.sound_effects, vec![SE_ID_ITEM_GET]);
    assert_eq!(state.ev_s_step, 3);

    // Step 3 -> message dismissed -> ItemGet + Restart + model delete -> step 8
    let mut fx = EventEngineEffects::default();
    let mut step3_in = base_in;
    step3_in.message_dismissed = true;
    assert!(!ev_sub_item_get_and_anim(
        &step3_in, &mut state, &mut inv, &mut fx
    ));
    assert!(inv.has_item(25));
    assert_eq!(fx.player_anim_signal, Some(PlayerAnimSignal::Restart));
    assert_eq!(fx.deleted_item_model, Some((0x041f, 0)));
    assert_eq!(state.ev_s_step, 8);

    // Step 8 -> anim_ended -> step 11 -> unlocks and returns true
    let mut fx = EventEngineEffects::default();
    let mut step8_in = base_in;
    step8_in.anim_ended = true;
    assert!(!ev_sub_item_get_and_anim(
        &step8_in, &mut state, &mut inv, &mut fx
    ));
    assert_eq!(state.ev_s_step, 0xb);
    let mut fx = EventEngineEffects::default();
    assert!(ev_sub_item_get_and_anim(
        &base_in, &mut state, &mut inv, &mut fx
    ));
    assert_eq!(fx.player_lock_change, Some(false));

    // Also verify EvSubItemGet
    let mut state2 = EventStepState::new();
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_item_get(
        26,
        0x072c,
        9,
        false,
        &mut state2,
        &mut inv,
        &mut fx
    ));
    assert_eq!(fx.sound_effects, vec![SE_ID_ITEM_GET]);
    let mut fx = EventEngineEffects::default();
    assert!(!ev_sub_item_get(
        26,
        0x072c,
        9,
        true,
        &mut state2,
        &mut inv,
        &mut fx
    ));
    assert!(inv.has_item(26));
    assert_eq!(fx.deleted_item_model, Some((0x072c, 0)));
    assert!(ev_sub_item_get(
        26,
        0x072c,
        9,
        true,
        &mut state2,
        &mut inv,
        &mut fx
    ));
}

#[test]
fn ev_sub_file_load_and_fade_out_alignment_and_error() {
    let mut state = EventStepState::new();
    let mut fx = EventEngineEffects::default();
    assert_eq!(
        ev_sub_file_load_and_fade_out(None, 0, Some(2), false, false, &mut state, &mut fx),
        Err(InvalidFileLoadArgs)
    );

    let (done, plan) =
        ev_sub_file_load_and_fade_out(Some(10), 0x801, Some(11), false, false, &mut state, &mut fx)
            .expect("valid load");
    assert!(!done);
    assert_eq!(plan.unwrap().layer_offset_bytes, 0x1000);
    assert_eq!(fx.fade_command, Some(1));
    assert_eq!(state.ev_s_step, 3);

    let (done, plan) =
        ev_sub_file_load_and_fade_out(Some(10), 0x801, Some(11), true, true, &mut state, &mut fx)
            .expect("valid sync");
    assert!(done);
    assert!(plan.is_none());
}
