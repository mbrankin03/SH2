//! Deterministic regression tests for `SH2-233`:
//! 1. Stage-resident NPCs (`EvRoomInit` `0x0048f810`), `Model_List` 3D props
//!    (`ConnectCharaWorkAdminOut` `0x001cafe0`), and uncollected room pickups remain resident
//!    across in-stage `DramaDemo`, `FmvPlayback`, `OverlayMenu`, and same-stage `DoorTransition`
//!    (eliminating the 1–2 s synchronous main-thread disk reload freeze on `haka_agl_i` and
//!    `machi.dds` exit) while still evicting cleanly on cross-stage transitions.
//! 2. `PlayerEventMoveIsEnd` (`SLUS_202.28` `0x00283ed0`, `Chacter/m3_play_event.c:311-315`) waits
//!    until the `Walk -> Idle` crossfade finishes (`!animation.is_transitioning()`) before ending,
//!    and locked event messages (`p.locked = true`) smoothly transition James to `Idle` and keep
//!    his idle animation advancing instead of freezing him mid-stride.

use glam::Vec3;
use sh2_core::animation::AnimationStateKind;
use sh2_core::campaign::{
    resolve_stage_manifest, CampaignOrchestrator, CampaignPhase, CampaignTickInput, ConnectStep,
    OverlayMenuKind, ScreenFadeState,
};
use sh2_core::config::OutdoorStreamingMode;
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::events::{
    StageTransitionCommand, STG4_FLAG_ANGELA_MET, STG5_BLOOD_TRAIL_DEMO_NO,
    STG5_BLOOD_TRAIL_START_PLAYER_POS, STG5_BLOOD_TRAIL_START_PLAYER_YAW,
    STG5_BLOOD_TRAIL_WALK_TARGET_POS,
};
use sh2_core::locomotion::LocomotionState;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

#[test]
fn sh2_233_stage4_haka_agl_i_keeps_angela_and_props_resident_across_drama_demo() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4;
    sim.scenario.current_room = "ca11".to_string();
    sim.scenario.flags.set(STG4_FLAG_ANGELA_MET, true);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        4,
        Some("ca11".to_string()),
        [0.0, 2500.0, 0.0],
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;

    let idle = CampaignTickInput::default();
    let eff_before = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(
        eff_before.active_npcs.len(),
        1,
        "Angela resident before haka_agl_i"
    );
    assert!(
        !eff_before.active_stage_props.is_empty(),
        "Stage 4 props resident before haka_agl_i"
    );

    // Enter `haka_agl_i` (`demo_no = 4`) DramaDemo.
    orch.phase = CampaignPhase::DramaDemo {
        demo_no: 4,
        post_pos: Some([-493.0, 2510.2, -1093.6]),
        post_yaw: Some(0.0),
        restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };
    let eff_during = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(
        eff_during.active_npcs.len(),
        eff_before.active_npcs.len(),
        "Angela must remain resident during haka_agl_i so cutscene exit never stalls reloading her"
    );
    assert_eq!(
        eff_during.active_stage_props.len(),
        eff_before.active_stage_props.len(),
        "Stage 4 props must remain resident during haka_agl_i"
    );

    // Finish `haka_agl_i` and return to ActiveGameplay.
    let done = CampaignTickInput {
        drama_demo_finished: true,
        ..CampaignTickInput::default()
    };
    let eff_after = orch.step(&mut sim, &done, 1.0 / 60.0);
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);
    assert_eq!(eff_after.active_npcs.len(), 1);
    assert_eq!(
        eff_after.active_stage_props.len(),
        eff_before.active_stage_props.len()
    );
}

#[test]
fn sh2_233_stage5_machi_and_menus_keep_props_and_pickups_resident_until_stage_change() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 5;
    sim.scenario.current_room = "cb05".to_string();
    let manifest = resolve_stage_manifest(5, Some("cb05"), false, false);
    assert!(
        !manifest.room_pickups.is_empty(),
        "Stage 5 Town East manifest must include room pickups"
    );
    // Position James right next to the first Stage 5 pickup so it is active in-range.
    let first_pickup_pos = manifest.room_pickups[0].position_mm;
    sim.snap_player_transform(Vec3::from_array(first_pickup_pos), 0.0);

    let mut orch = CampaignOrchestrator::from_saved_stage(
        5,
        Some("cb05".to_string()),
        first_pickup_pos,
        0.0,
        OutdoorStreamingMode::default(),
        false,
    );
    orch.active_manifest = Some(manifest);
    orch.phase = CampaignPhase::ActiveGameplay;
    orch.fade = ScreenFadeState::default();
    orch.player_locked = false;

    let idle = CampaignTickInput::default();
    let eff_gameplay = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert!(
        !eff_gameplay.active_stage_props.is_empty(),
        "Stage 5 Town East Model_List props must be active"
    );
    assert!(
        !eff_gameplay.active_room_pickups.is_empty(),
        "Stage 5 pickup near James must be active"
    );

    // 1. `machi.dds` (`demo_no = 42`) DramaDemo must keep all Stage 5 props & pickups resident.
    orch.phase = CampaignPhase::DramaDemo {
        demo_no: STG5_BLOOD_TRAIL_DEMO_NO,
        post_pos: Some(first_pickup_pos),
        post_yaw: Some(0.0),
        restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };
    let eff_demo = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(
        eff_demo.active_stage_props.len(),
        eff_gameplay.active_stage_props.len(),
        "Town East props must not be evicted during machi.dds"
    );
    assert_eq!(
        eff_demo.active_room_pickups.len(),
        eff_gameplay.active_room_pickups.len(),
        "Town East pickups must not be evicted during machi.dds"
    );

    // 2. Overlay menus (Inventory / Map) must also keep pickups & props resident.
    orch.phase = CampaignPhase::OverlayMenu(OverlayMenuKind::Inventory);
    let eff_menu = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(
        eff_menu.active_stage_props.len(),
        eff_gameplay.active_stage_props.len()
    );
    assert_eq!(
        eff_menu.active_room_pickups.len(),
        eff_gameplay.active_room_pickups.len(),
        "Pickups must remain resident while Inventory/Map overlay is open"
    );

    // 3. Same-stage DoorTransition (`dest_stage == 0` or `5`) keeps props & pickups resident.
    orch.phase = CampaignPhase::DoorTransition {
        command: StageTransitionCommand {
            dest_stage: 0,
            stage_change_mode: 0,
            is_connected_stage: false,
            observation_mode: false,
            dest_pos: first_pickup_pos,
            dest_rot_y: 0.0,
        },
        resolved_room: "cb07".to_string(),
        connect_step: ConnectStep::StageOverlay,
        fade_out_complete: false,
        assets_ready: false,
        loading_screen_active: false,
    };
    let eff_same_stage = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(
        eff_same_stage.active_stage_props.len(),
        eff_gameplay.active_stage_props.len()
    );

    // 4. Cross-stage DoorTransition (stage 5 -> stage 6 Wood Side) keeps source-stage props &
    //    pickups visible during the fade-out to black (`fade_out_complete == false`), then evicts
    //    them cleanly once opaque black (`fade_out_complete == true`).
    orch.phase = CampaignPhase::DoorTransition {
        command: StageTransitionCommand {
            dest_stage: 6,
            stage_change_mode: 0,
            is_connected_stage: false,
            observation_mode: false,
            dest_pos: [0.0, 0.0, 0.0],
            dest_rot_y: 0.0,
        },
        resolved_room: "ap01".to_string(),
        connect_step: ConnectStep::StageOverlay,
        fade_out_complete: false,
        assets_ready: false,
        loading_screen_active: false,
    };
    let eff_cross_fading = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert_eq!(
        eff_cross_fading.active_stage_props.len(),
        eff_gameplay.active_stage_props.len(),
        "Props must not pop out before a cross-stage door fade-out reaches black"
    );
    assert_eq!(
        eff_cross_fading.active_room_pickups.len(),
        eff_gameplay.active_room_pickups.len(),
        "Pickups must not pop out before a cross-stage door fade-out reaches black"
    );

    orch.phase = CampaignPhase::DoorTransition {
        command: StageTransitionCommand {
            dest_stage: 6,
            stage_change_mode: 0,
            is_connected_stage: false,
            observation_mode: false,
            dest_pos: [0.0, 0.0, 0.0],
            dest_rot_y: 0.0,
        },
        resolved_room: "ap01".to_string(),
        connect_step: ConnectStep::StageOverlay,
        fade_out_complete: true,
        assets_ready: false,
        loading_screen_active: false,
    };
    let eff_cross_stage = orch.step(&mut sim, &idle, 1.0 / 60.0);
    assert!(eff_cross_stage.active_stage_props.is_empty());
    assert!(eff_cross_stage.active_room_pickups.is_empty());
}

#[test]
fn sh2_233_player_event_move_waits_for_walk_to_idle_crossfade_matching_slus_00283ed0() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.snap_player_transform(
        Vec3::from_array(STG5_BLOOD_TRAIL_START_PLAYER_POS),
        STG5_BLOOD_TRAIL_START_PLAYER_YAW,
    );
    sim.start_event_move(Vec3::from_array(STG5_BLOOD_TRAIL_WALK_TARGET_POS));

    let dt = 1.0 / 60.0;
    let mut finished = false;
    for _ in 0..300 {
        if sim.step_event_move(dt) {
            finished = true;
            break;
        }
    }

    assert!(finished, "PlayerEventMove must finish within 5 seconds");
    assert_eq!(sim.locomotion.state, LocomotionState::Stand);
    assert_eq!(sim.locomotion.speed_mps, 0.0);
    assert_eq!(sim.animation.state(), AnimationStateKind::Idle);
    assert!(
        !sim.animation.is_transitioning(),
        "James must be fully settled in Idle (not mid-stride) when PlayerEventMove finishes"
    );

    // Direct proof that `PlayerEventMoveIsEnd` (`0x00283ed0`) waits for the 8-VBlank Mode 4
    // `Walk -> Idle` crossfade even AFTER `is_stopped_in_stand()` (`speed_mps == 0.0`):
    // Start 150 mm from target (`EVENT_MOVE_STOP_RADIUS_MM = 87.5 mm`, so 62.5 mm walk) so James
    // enters `Stand` at < 1.33 m/s and hits `speed_mps == 0.0` before the 8-VBlank (`8 / 60.0s`)
    // Mode 4 crossfade finishes.
    let mut short_sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    short_sim.snap_player_transform(Vec3::ZERO, 0.0);
    short_sim.start_event_move(Vec3::new(0.0, 0.0, 150.0));
    let mut saw_stopped_waiting_for_blend = false;
    let mut short_finished = false;
    for _ in 0..120 {
        let done = short_sim.step_event_move(dt);
        if !done
            && short_sim.event_move.is_stopped_in_stand()
            && short_sim.animation.is_transitioning()
        {
            saw_stopped_waiting_for_blend = true;
        }
        if done {
            short_finished = true;
            break;
        }
    }
    assert!(short_finished, "Short PlayerEventMove must complete");
    assert!(
        saw_stopped_waiting_for_blend,
        "PlayerEventMoveIsEnd (0x00283ed0) must stay active while is_stopped_in_stand() && is_transitioning()"
    );
    assert!(!short_sim.animation.is_transitioning());
}

#[test]
fn sh2_233_locked_event_message_transitions_mid_stride_james_to_idle_and_ticks_anim() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 5;
    sim.scenario.current_room = "cb05".to_string();
    sim.locomotion.state = LocomotionState::Walk;
    sim.locomotion.speed_mps = 1.4;
    sim.animation
        .transition_to(AnimationStateKind::Walk, sim.locomotion_clips.walk);
    sim.animation
        .update(std::time::Duration::from_secs_f32(0.4));
    assert_eq!(sim.animation.state(), AnimationStateKind::Walk);

    // Simulate locked event message ticks (`p.locked = true` outside `event_move`).
    let dt = 1.0 / 60.0;
    for _ in 0..24 {
        sim.tick_locked_event_idle(dt);
    }
    assert_eq!(sim.locomotion.state, LocomotionState::Stand);
    assert_eq!(sim.locomotion.speed_mps, 0.0);
    assert_eq!(sim.animation.state(), AnimationStateKind::Idle);
    assert!(
        !sim.animation.is_transitioning(),
        "Mode 4 Walk->Idle crossfade (0.2667s) must complete during locked event message"
    );

    // Idle breathing animation must continue advancing while locked.
    let t_before = sim.animation.clip_time();
    sim.tick_locked_event_idle(dt);
    assert!(
        sim.animation.clip_time() > t_before,
        "Idle animation must keep advancing while player controls are locked"
    );
}
