//! Deterministic golden-vector and retail-asset parity tests for `SH2-235`:
//! - Part 1: Creeper (`chr/tyu`, kind `0x202`) walk/scuttle animation advancement across active
//!   states (`Straight`, `Chase`, `Gathering`, `Escape`, `OnWall`, `OnCeiling`, `Attack`, falling
//!   `Down`) and pause in grounded `Down` and `Dead` (`SLUS_202.28` `Enemy/en_tyu.c`
//!   `enTYUInitData` `0x00165000`, `enTYUCtrlAutomatic` `0x00165220`, `enTYUAnimeExec` `0x00167bc0`,
//!   `enTYUCtrlDown` `0x00166330`, `enTYUCtrlDead` `0x00166870`).
//! - Part 2: James item pickup animation (`EventExecItem` `0x001aa260` & `EvSubItemGetAndAnim`
//!   `0x001ac470`, `PlayerEventAnimeSet` `0x00283950`, `PlayerEventAnimeSuccessFrame` `0x002838c0`):
//!   crouch (`0x4e21`, frames `0..=19` @ `15.0 fps`, retail PC `b11 = 9`, proto `b11 = 10`) pause ->
//!   message -> dismiss -> restart -> end -> unlock, plus stand (`0x0065`) flow.

use glam::Vec3;
use sh2_assets::formats::anm::parse_anm;
use sh2_assets::formats::mdls::parse_mdl;
use sh2_assets::AssetPathResolver;
use sh2_core::ai::creatures::anim::CreeperAnimClips;
use sh2_core::ai::creatures::creeper::{CreeperController, TyuState};
use sh2_core::ai::sensory::{DifficultyLevel, PerceivableTarget};
use sh2_core::animation::{AnimationStateKind, JamesStageClips, PlayerEventAnimState};
use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::events::stages_act1::act1_stage_descriptor;
use sh2_core::events::triggers::event_item_condition_check;
use sh2_core::SimulationCore;

#[test]
fn test_sh2_235_retail_anm_assets_have_required_frames() {
    let resolver = AssetPathResolver::resolve();
    let tyu_mdl_path = resolver.game_root.join("data/chr/tyu/tyu.mdl");
    let tyu_anm_path = resolver.game_root.join("data/chr/tyu/tyu.anm");
    if !tyu_mdl_path.exists() || !tyu_anm_path.exists() {
        // Retail assets not present in minimal CI environment.
        return;
    }
    let tyu_mdl =
        parse_mdl(&std::fs::read(&tyu_mdl_path).expect("read tyu.mdl")).expect("parse tyu.mdl");
    let tyu_bytes = std::fs::read(&tyu_anm_path).expect("read tyu.anm");
    let tyu_anm =
        parse_anm(&tyu_bytes, tyu_mdl.bone_count, &tyu_mdl.parents).expect("parse tyu.anm");
    assert!(
        tyu_anm.frames.len() >= 8,
        "tyu.anm must have >= 8 frames for CreeperAnimClips::SCUTTLE (0..=7), got {}",
        tyu_anm.frames.len()
    );

    let jms_mdl_path = resolver.game_root.join("data/chr/jms/lll_jms.mdl");
    let stage_anm_path = resolver
        .game_root
        .join(JamesStageClips::STAGE_COMMON_ANM_REL_PATH);
    let jms_mdl = parse_mdl(&std::fs::read(&jms_mdl_path).expect("read lll_jms.mdl"))
        .expect("parse lll_jms.mdl");
    let stage_bytes = std::fs::read(&stage_anm_path).expect("read jms_stg_town_east.anm");
    let stage_anm = parse_anm(&stage_bytes, jms_mdl.bone_count, &jms_mdl.parents)
        .expect("parse jms_stg_town_east.anm");
    assert!(
        stage_anm.frames.len() >= 20,
        "jms_stg_town_east.anm must have >= 20 frames for JamesStageClips::ITEM_PICKUP_CROUCH (0..=19), got {}",
        stage_anm.frames.len()
    );
}

#[test]
fn test_sh2_235_creeper_anim_advances_in_active_states_and_pauses_in_down_and_dead() {
    const {
        assert!(CreeperAnimClips::IDLE.start_frame == 0);
        assert!(CreeperAnimClips::IDLE.end_frame == 0);
        assert!(!CreeperAnimClips::IDLE.looping);
        assert!(CreeperAnimClips::SCUTTLE.start_frame == 0);
        assert!(CreeperAnimClips::SCUTTLE.end_frame == 7);
        assert!(CreeperAnimClips::SCUTTLE.looping);
    }
    assert!((CreeperAnimClips::IDLE.fps - 30.0).abs() < 1e-4);
    assert!((CreeperAnimClips::SCUTTLE.fps - 30.0).abs() < 1e-4);

    let dt = 1.0 / 60.0;
    let far_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 5000.0), 0.0, false, false);

    // 1. Straight state advances SCUTTLE animation across frames 0..=7 and loops.
    let mut tyu =
        CreeperController::new_with_difficulty(1, Vec3::ZERO, 0.0, DifficultyLevel::Normal);
    assert_eq!(tyu.state, TyuState::Straight);
    assert_eq!(tyu.anim.clip_time(), 0.0);

    let mut seen_frames = [false; 8];
    for _ in 0..20 {
        tyu.update(&far_target, dt);
        let (f0, _, _) = tyu.anim.evaluate_sample_cursor();
        seen_frames[f0 as usize] = true;
    }
    assert!(
        seen_frames.iter().all(|&seen| seen),
        "Creeper Straight state must advance through all 8 SCUTTLE frames (0..=7), got {seen_frames:?}"
    );

    // 2. Chase and Attack states keep advancing SCUTTLE animation (`enTYUCtrlAttack` does not
    //    switch to a non-looping clip).
    let chase_target = PerceivableTarget::new(Vec3::new(0.0, 0.0, 400.0), 0.0, false, false);
    tyu.position = Vec3::ZERO;
    tyu.yaw = 0.0;
    tyu.state = TyuState::Chase;
    let t_before_chase = tyu.anim.clip_time();
    tyu.update(&chase_target, dt);
    assert_ne!(tyu.anim.clip_time(), t_before_chase);

    tyu.state = TyuState::Attack;
    tyu.sub_state = 0;
    let t_before_attack = tyu.anim.clip_time();
    tyu.update(&chase_target, dt);
    assert_ne!(tyu.anim.clip_time(), t_before_attack);

    // 3. Grounded Down (`sub_state >= 0`) pauses animation (`enAnimePause` at `0x00166330` L875),
    //    then resumes on recovery (`enAnimeRestart` at L845).
    tyu.receive_damage(100.0, 50.0, false);
    assert_eq!(tyu.state, TyuState::Down);
    assert_eq!(tyu.sub_state, 1);
    let frozen_time = tyu.anim.clip_time();
    for _ in 0..10 {
        tyu.update(&chase_target, dt);
        assert_eq!(
            tyu.anim.clip_time(),
            frozen_time,
            "Creeper grounded Down must keep animation paused"
        );
    }
    // Step past 30-tick stop timer to recover into Chase -> animation resumes.
    for _ in 0..25 {
        tyu.update(&chase_target, dt);
    }
    assert_eq!(tyu.state, TyuState::Chase);
    assert_ne!(
        tyu.anim.clip_time(),
        frozen_time,
        "Creeper recovery from Down must resume animation"
    );

    // 4. Falling Down from wall/ceiling (`sub_state < 0`) continues advancing animation until landing.
    let mut wall_tyu = CreeperController::new_with_subtype(
        2,
        Vec3::new(0.0, -500.0, 0.0),
        0.0,
        DifficultyLevel::Normal,
        1,
    );
    assert_eq!(wall_tyu.state, TyuState::OnWall);
    wall_tyu.receive_damage(50.0, 50.0, false);
    assert_eq!(wall_tyu.state, TyuState::Down);
    assert_eq!(wall_tyu.sub_state, -2);
    let t_fall_start = wall_tyu.anim.clip_time();
    wall_tyu.update(&far_target, dt);
    assert_eq!(wall_tyu.sub_state, -2);
    assert!(
        wall_tyu.anim.clip_time() > t_fall_start,
        "Creeper falling from wall (sub_state < 0) must keep animating until landing"
    );

    // 5. Dead-spawned subtype 5 stays paused on frame 0 without advancing (`enTYUInitData` L82-85).
    let mut dead_tyu =
        CreeperController::new_with_subtype(3, Vec3::ZERO, 0.0, DifficultyLevel::Normal, 5);
    assert_eq!(dead_tyu.state, TyuState::Dead);
    for _ in 0..20 {
        dead_tyu.update(&far_target, dt);
    }
    assert_eq!(dead_tyu.anim.clip_time(), 0.0);
    assert_eq!(dead_tyu.anim.evaluate_sample_cursor(), (0, 0, 0.0));
    assert_eq!(
        dead_tyu.anim.evaluate_sample_cursor_at_alpha(0.5),
        (0, 0, 0.0)
    );
}

#[test]
fn test_sh2_235_james_crouch_and_stand_item_pickup_animation_flows() {
    const {
        assert!(JamesStageClips::ITEM_PICKUP_CROUCH.start_frame == 0);
        assert!(JamesStageClips::ITEM_PICKUP_CROUCH.end_frame == 19);
        assert!(!JamesStageClips::ITEM_PICKUP_CROUCH.looping);
        assert!(JamesStageClips::ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PC == 9);
        assert!(JamesStageClips::ITEM_PICKUP_CROUCH_SUCCESS_FRAME_PROTO == 10);
    }
    assert!((JamesStageClips::ITEM_PICKUP_CROUCH.fps - 15.0).abs() < 1e-4);

    let act1 = act1_stage_descriptor(5).expect("Stage 5 (town_east) descriptor");
    let mut sim = SimulationCore::default();
    // Pick two Stage 5 pickups that pass `EventItemConditionCheck` on Normal difficulty.
    let available_items: Vec<_> = act1
        .item_list
        .iter()
        .map(|e| e.to_item_list_entry())
        .filter(|e| {
            event_item_condition_check(e, sim.scenario.action_difficulty, &sim.scenario.flags)
        })
        .collect();
    assert!(
        available_items.len() >= 2,
        "Stage 5 must have at least 2 available Normal-difficulty pickups"
    );
    let crouch_item = available_items[0];
    let stand_item = available_items[1];

    // --- Flow A: Crouch pickup (`0x4e21`, `(player_y - item_y) < 100.0`) ---
    let spawn_pos = [
        crouch_item.pos_x,
        crouch_item.pos_y_mm(),
        crouch_item.pos_z - 120.0,
    ];
    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        Some("ca11".to_string()),
        spawn_pos,
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    let dt = 1.0 / 60.0;
    // Complete initial RoomLoading phase into ActiveGameplay.
    for _ in 0..32 {
        let fx = orch.step(&mut sim, &CampaignTickInput::default(), dt);
        if fx.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if orch.phase == CampaignPhase::ActiveGameplay {
            break;
        }
    }
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    sim.snap_player_transform(Vec3::from_array(spawn_pos), 0.0);

    // Press Action facing floor item -> starts crouch pickup `0x4e21` and locks player.
    let press_action = CampaignTickInput {
        action_pressed: true,
        ..CampaignTickInput::default()
    };
    let eff0 = orch.step(&mut sim, &press_action, dt);
    assert!(!eff0.allow_gameplay_sim, "player must lock during pickup");
    assert_eq!(
        sim.event_anim,
        PlayerEventAnimState::Playing {
            anim_id: JamesStageClips::ITEM_PICKUP_CROUCH_ANIM_ID,
            paused: false,
        }
    );
    assert_eq!(
        sim.active_event_anim_overlay_path(),
        Some(JamesStageClips::STAGE_COMMON_ANM_REL_PATH)
    );
    assert_eq!(sim.animation.state(), AnimationStateKind::EventAction);
    assert!(
        eff0.common_message.is_none(),
        "item message must NOT appear before James reaches success_frame 9"
    );

    // Step until James reaches frame 9 and pauses (`shCharacterAnimePause`).
    let idle_input = CampaignTickInput::default();
    let mut reached_pause_ticks = 0u32;
    for tick in 1..=60 {
        let eff = orch.step(&mut sim, &idle_input, dt);
        assert!(!eff.allow_gameplay_sim);
        if matches!(
            sim.event_anim,
            PlayerEventAnimState::Playing {
                anim_id: 0x4e21,
                paused: true
            }
        ) {
            reached_pause_ticks = tick;
            break;
        }
        assert!(
            eff.common_message.is_none(),
            "message must wait until crouch reaches frame 9"
        );
    }
    assert!(
        (35..=37).contains(&reached_pause_ticks),
        "expected pause at ~36 ticks (9/15 s at 60 Hz), got {reached_pause_ticks}"
    );
    let paused_frame = sim.animation.evaluate_sample_cursor().0;
    assert_eq!(paused_frame, 9);
    let paused_clip_time = sim.animation.clip_time();

    // Next tick emits the item-acquired message while James stays frozen crouched at frame 9.
    let msg_eff = orch.step(&mut sim, &idle_input, dt);
    assert!(msg_eff.common_message.is_some());
    assert!(sim.scenario.flags.get(crouch_item.flag_id() as usize + 1));

    // Hold message open for 20 ticks: James must stay rock-solid frozen at frame 9.
    for _ in 0..20 {
        let eff = orch.step(&mut sim, &idle_input, dt);
        assert!(!eff.allow_gameplay_sim);
        assert_eq!(sim.animation.clip_time(), paused_clip_time);
        assert_eq!(sim.animation.evaluate_sample_cursor_at_alpha(0.5).0, 9);
    }

    // Dismiss message -> clears message, plays SE 0x2b21, restarts crouch animation (`9..=19`).
    let dismiss_input = CampaignTickInput {
        message_dismissed: true,
        ..CampaignTickInput::default()
    };
    let dismiss_eff = orch.step(&mut sim, &dismiss_input, dt);
    assert!(dismiss_eff.clear_message);
    assert!(dismiss_eff.sound_effects.contains(&0x2b21));
    assert_eq!(
        sim.event_anim,
        PlayerEventAnimState::Playing {
            anim_id: 0x4e21,
            paused: false,
        }
    );

    // Step through stand-up (`9..=19`) until `shCharacterAnimeIsEnd` unlocks James.
    let mut unlocked = false;
    let mut max_frame_seen = 9u32;
    for _ in 0..60 {
        let eff = orch.step(&mut sim, &idle_input, dt);
        if sim.event_anim != PlayerEventAnimState::None {
            max_frame_seen = max_frame_seen.max(sim.animation.evaluate_sample_cursor().0);
        }
        if eff.allow_gameplay_sim {
            unlocked = true;
            break;
        }
    }
    assert!(
        unlocked,
        "James must unlock after crouch pickup reaches frame 19"
    );
    assert_eq!(max_frame_seen, 19);
    assert_eq!(sim.event_anim, PlayerEventAnimState::None);
    assert_eq!(sim.active_event_anim_overlay_path(), None);
    assert!(!sim.animation_locked);
    assert_eq!(sim.animation.state(), AnimationStateKind::Idle);

    // --- Flow B: Stand pickup (`0x0065`, `(player_y - item_y) >= 100.0`) ---
    let stand_pos = [
        stand_item.pos_x,
        stand_item.pos_y_mm() + 300.0,
        stand_item.pos_z - 120.0,
    ];
    sim.snap_player_transform(Vec3::from_array(stand_pos), 0.0);
    let stand_eff0 = orch.step(&mut sim, &press_action, dt);
    assert!(!stand_eff0.allow_gameplay_sim);
    assert_eq!(
        sim.event_anim,
        PlayerEventAnimState::Playing {
            anim_id: JamesStageClips::ITEM_PICKUP_STAND_ANIM_ID,
            paused: false,
        }
    );
    assert_eq!(sim.active_event_anim_overlay_path(), None);
    assert_eq!(sim.animation.state(), AnimationStateKind::Idle);

    // Next tick immediately emits message (stand pickup skips step 4 crouch wait).
    let stand_msg_eff = orch.step(&mut sim, &idle_input, dt);
    assert!(stand_msg_eff.common_message.is_some());
    assert!(sim.scenario.flags.get(stand_item.flag_id() as usize + 1));

    // Dismiss message -> SE 0x2b21 -> next tick unlocks immediately without step 5 stand-up wait.
    let stand_dismiss = orch.step(&mut sim, &dismiss_input, dt);
    assert!(stand_dismiss.clear_message);
    assert!(stand_dismiss.sound_effects.contains(&0x2b21));
    let stand_unlock = orch.step(&mut sim, &idle_input, dt);
    assert!(stand_unlock.allow_gameplay_sim);
    assert_eq!(sim.event_anim, PlayerEventAnimState::None);
    assert!(!sim.animation_locked);
}
