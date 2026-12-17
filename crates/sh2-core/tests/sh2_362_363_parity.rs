//! Layer 3 deterministic parity tests for `SH2-362` & `SH2-363`:
//! - `SH2-362` Part 1 (`ap42` Room 208 Z-fighting during `kao.dds`): `CampaignOrchestrator::step`
//!   preserves `CampaignEffects::map_visibility_filter` during `CampaignPhase::DramaDemo` matching
//!   `sh2pc.exe` `stg_apart_e2f` `EvAllTime` (`0x0059bc42..0x0059bd05`) -> `EvDispControlModelExec`
//!   (`0x004a2f60`) -> `SetDispOnOffMask` (`0x005b4760`), keeping mutually-exclusive coplanar
//!   TV-off (`0x0001`, `0x0104`, `0x0305`) vs TV-on (`0x0002`, `0x0105`, `0x0306`) `geo_id`
//!   variants separated.
//! - `SH2-362` Part 2 (`ap34` moths clumped & jittery):
//!   - `sh_sway_1f` (`SLUS_202.28` `0x0016f080` / `sh2pc.exe` `FUN_00448770` `0x00448770`) golden
//!     vectors and symmetric sign-flip bounds.
//!   - `RoomInsectController` 5-moth `ap34` swarm stays dispersed under `shSway1f` turbulence,
//!     gates flashlight attraction on `enCheckHitEyes` LOS (`SLUS_202.28` `0x0027dc70`), runs
//!     `enINSCheckWall` before `enMoveExec` zeroing `frame_vel` without zeroing `speed_mm_s`
//!     (`0x0027e0e0` / `0x004aba60`), and interpolates `(prev, curr)` smoothly by `alpha`.
//! - `SH2-363` (`ap104` / `ap54` post-message movement lock):
//!   - `PlayerLocomotionController::update()` refreshes `allowed_states` when `state == Stand`
//!     (`SLUS_202.28` `lower_stand` `0x0021d220` / `lower_flg_on` `0x00106400`), preventing any
//!     stale `Walk`/`Run` mask from blocking `TurnLeft`, `TurnRight`, or `Back` on frame 1 after
//!     dismissing locked-door or interactable flavor text.

use glam::Vec3;
use sh2_assets::formats::cld::HitPolyPlane;
use sh2_core::ai::creatures::insects::{
    sh_sway_1f, InsectState, RoomInsectController, APART_E2F_INSECT_COUNT,
    APART_E2F_INSECT_HOME_POS_MM, INSECT_SWAY_SHARPNESS, INSECT_SWAY_VEL_AMP, INSECT_SWAY_WING_AMP,
};
use sh2_core::ai::sensory::PerceivableTarget;
use sh2_core::campaign::{CampaignOrchestrator, CampaignPhase, CampaignTickInput};
use sh2_core::collision::CollisionWorld;
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::event_camera::PostSequenceRestorePolicy;
use sh2_core::locomotion::{LocomotionInput, LocomotionState};
use sh2_core::scenario::ScenarioKind;
use sh2_core::SimulationCore;

#[test]
fn sh2_362_ap42_map_visibility_filter_persists_during_kao_drama_demo() {
    for tv_off_flag_69 in [false, true] {
        let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
        sim.scenario.current_stage = 7; // ApartE2f (Wood Side Apartments 2F)
        sim.scenario.current_room = "ap42".to_string();
        sim.scenario.player_position = Vec3::new(-58_782.617, 0.0, 19_028.523);
        sim.scenario.flags.set(69, tv_off_flag_69);

        let mut orch = CampaignOrchestrator::new_game(
            ScenarioKind::LetterFromSilentHeaven,
            ActionDifficulty::Normal,
            RiddleDifficulty::Normal,
            OutdoorStreamingMode::ClassicPs2LoadBg2x2,
            true,
        );
        orch.phase = CampaignPhase::DramaDemo {
            demo_no: 10, // `kao.dds` Room 208 dead body cutscene
            post_pos: Some([-58_782.617, 0.0, 19_028.523]),
            post_yaw: Some(std::f32::consts::PI),
            restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
            chain_cursor: 0,
        };

        let input = CampaignTickInput {
            drama_demo_frame: Some(241.7),
            ..Default::default()
        };
        let effects = orch.step(&mut sim, &input, 1.0 / 60.0);

        let filter = effects.map_visibility_filter.expect(
            "ap42 map_visibility_filter must remain active during kao.dds DramaDemo (SH2-362)",
        );

        // `sh2pc.exe` `0x0059bc42..0x0059bd05`: `ap42` (`0x2a = 42`) wall group `1` (`0x2b`)
        // variants `4` (`0x0104` / `geo=260`) and `5` (`0x0105` / `geo=261`) are mutually
        // exclusive coplanar wall meshes controlled by `flag(69)`.
        let wall_off_vis = filter.is_batch_visible(0x2a, 1, 4);
        let wall_on_vis = filter.is_batch_visible(0x2a, 1, 5);
        assert_ne!(
            wall_off_vis, wall_on_vis,
            "coplanar ap42 wall geo_ids 0x0104 and 0x0105 must be mutually exclusive (flag(69)={tv_off_flag_69})"
        );
        assert_eq!(wall_off_vis, tv_off_flag_69);
        assert_eq!(wall_on_vis, !tv_off_flag_69);

        // Floor group `0` (`0x2a`) variants `1` (`0x0001`) vs `2` (`0x0002`) must also stay mutually exclusive.
        assert_eq!(filter.is_batch_visible(0x2a, 0, 1), tv_off_flag_69);
        assert_eq!(filter.is_batch_visible(0x2a, 0, 2), !tv_off_flag_69);
    }
}

#[test]
fn sh2_362_forest_ca10_visible_during_drama_demo_hidden_in_gameplay() {
    // `sh2pc.exe` `0x0059fcf0` (`stg_tgs_trial` / `Forest` `EvAllTime`): group `0x0a` (`ca10`)
    // is hidden (`-1`) during active gameplay and visible (`0`) when `DAT_00932194 & 0x40`
    // (DramaDemo cutscene) is active.
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    sim.scenario.current_stage = 4; // Forest (Stage 4)
    sim.scenario.current_room = "ca10".to_string();
    sim.scenario.player_position = Vec3::new(-4000.0, 0.0, 2000.0);

    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );

    // 1. ActiveGameplay: `ca10` (`0x0a`) variant 1 must be hidden (`-1`).
    orch.phase = CampaignPhase::ActiveGameplay;
    let gp_effects = orch.step(&mut sim, &CampaignTickInput::default(), 1.0 / 60.0);
    let gp_filter = gp_effects
        .map_visibility_filter
        .expect("Forest ActiveGameplay must emit map_visibility_filter");
    assert!(
        !gp_filter.is_batch_visible(0x0a, 0, 1),
        "Forest ca10 (0x0a) must be hidden (-1) during ActiveGameplay"
    );

    // 2. DramaDemo: `ca10` (`0x0a`) variant 1 must be visible (`0`).
    orch.phase = CampaignPhase::DramaDemo {
        demo_no: 2,
        post_pos: None,
        post_yaw: None,
        restore_policy: PostSequenceRestorePolicy::ReevaluateAtPlayerPose,
        chain_cursor: 0,
    };
    let demo_effects = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_frame: Some(10.0),
            ..Default::default()
        },
        1.0 / 60.0,
    );
    let demo_filter = demo_effects
        .map_visibility_filter
        .expect("Forest DramaDemo must emit map_visibility_filter");
    assert!(
        demo_filter.is_batch_visible(0x0a, 0, 1),
        "Forest ca10 (0x0a) must stay visible (0) during DramaDemo per sh2pc.exe 0x0059fcf0"
    );
}

#[test]
fn sh2_362_sh_sway_1f_matches_sh2pc_golden_vectors() {
    // Exact `sh2pc.exe` `FUN_00448770` (`0x00448770`) golden check:
    // Positive amplitude: single LCG step, always in `[0, amplitude]`.
    let mut seed = 0x1234_5678u32;
    let s1 = sh_sway_1f(&mut seed, 250.0, INSECT_SWAY_SHARPNESS);
    let expected_seed = 0x1234_5678u32
        .wrapping_mul(0x41c6_4e6d)
        .wrapping_add(0x3039)
        & 0x7fff_ffff;
    assert_eq!(seed, expected_seed);
    let r = (expected_seed as f32) * (1.0 / 2_147_483_648.0);
    let expected = (((0.1 + 1.0) * 0.1) / (r + 0.1) - 0.1) * 250.0;
    assert!((s1 - expected).abs() < 1e-4);

    // Negative amplitude (`-250.0`, `-5.0`): produces both negative and positive impulses bounded
    // within `[-|amp|, +|amp|]`.
    let mut neg_seen = false;
    let mut pos_seen = false;
    let mut seed2 = 0x00ab_cdef;
    for _ in 0..200 {
        let v = sh_sway_1f(&mut seed2, INSECT_SWAY_VEL_AMP, INSECT_SWAY_SHARPNESS);
        assert!(v.abs() <= INSECT_SWAY_VEL_AMP.abs() + 1e-3);
        if v < 0.0 {
            neg_seen = true;
        } else if v > 0.0 {
            pos_seen = true;
        }
        let w = sh_sway_1f(&mut seed2, INSECT_SWAY_WING_AMP, INSECT_SWAY_SHARPNESS);
        assert!(w.abs() <= INSECT_SWAY_WING_AMP.abs() + 1e-3);
    }
    assert!(
        neg_seen && pos_seen,
        "shSway1f(-250.0, 0.1) must flip sign symmetrically"
    );
}

#[test]
fn sh2_362_ap34_moth_swarm_stays_dispersed_with_sway_and_interpolates() {
    let home = Vec3::from_array(APART_E2F_INSECT_HOME_POS_MM);
    let mut moths =
        RoomInsectController::spawn_en_set_insect_swarm(100, home, APART_E2F_INSECT_COUNT);
    assert_eq!(moths.len(), 5);

    let target = PerceivableTarget::new(home + Vec3::new(400.0, 0.0, 400.0), -2.0, true, false);

    for _ in 0..300 {
        for m in &mut moths {
            m.update_with_collision(&target, None, false, None, 1.0 / 60.0);
        }
    }

    // With all 3 `shSway1f` turbulence terms active, the 5 moths must stay dispersed rather than
    // collapsing onto one stacked point.
    let mut max_pair_dist = 0.0f32;
    for i in 0..moths.len() {
        for j in (i + 1)..moths.len() {
            max_pair_dist = max_pair_dist.max(moths[i].position.distance(moths[j].position));
        }
    }
    assert!(
        max_pair_dist > 80.0,
        "expected dispersed ap34 moth swarm (>80mm spread), got max_pair_dist={max_pair_dist:.1}mm"
    );

    // Verify linear render-frame interpolation between `prev_position` and `position`.
    let m0 = &moths[0];
    let (p0, c0) = m0.interpolated_positions(0.0);
    let (p_mid, c_mid) = m0.interpolated_positions(0.5);
    let (p1, c1) = m0.interpolated_positions(1.0);
    assert!(p0.distance(m0.prev_position) < 1e-4);
    assert!(p1.distance(m0.position) < 1e-4);
    assert!(p_mid.distance(m0.prev_position.lerp(m0.position, 0.5)) < 1e-4);
    assert!(c_mid.distance(c0.lerp(c1, 0.5)) < 1e-4);
}

#[test]
fn sh2_362_stay_moth_los_gate_and_pre_integration_wall_push() {
    // Build a vertical `.cld` wall at X = 0 spanning Z ∈ [-2000, 2000], Y ∈ [-3000, 1000]
    // with normal pointing toward -X (`(-1, 0, 0)`).
    let mut world = CollisionWorld::new();
    world.raw_walls.push(HitPolyPlane {
        kind: 1,
        shape: 1,
        wall_id: 0,
        weight: 0,
        material: 0,
        flg: 0,
        p: [
            [0.0, -3000.0, 2000.0, 1.0],
            [0.0, -3000.0, -2000.0, 1.0],
            [0.0, 1000.0, -2000.0, 1.0],
            [0.0, 1000.0, 2000.0, 1.0],
        ],
    });

    // 1. `enCheckHitEyes` LOS gate: moth at X = -500, player with flashlight behind wall at X = +500.
    //    Moth must stay near `home_pos` (-500, -700, 0) instead of flying across X = 0 into the wall.
    let home = Vec3::new(-500.0, -700.0, 0.0);
    let mut moth = RoomInsectController::new_ambient_stay_at(1, home, home, 0.0);
    let blocked_player = PerceivableTarget::new(Vec3::new(500.0, -700.0, 0.0), 0.0, true, false);
    for _ in 0..120 {
        moth.update_with_collision(&blocked_player, None, false, Some(&world), 1.0 / 60.0);
    }
    assert!(
        moth.position.x <= -49.0,
        "LOS-blocked Stay moth must stay on -X side of wall, got x={}",
        moth.position.x
    );

    // 2. Pre-integration `enINSCheckWall` (`0x0027e0e0` / `0x004aba60`): when a Stay moth probes
    //    within 50 mm of the wall (`dist_xz - 50.0 < 500.0`), `check_wall` pushes it 50 mm along
    //    the wall normal and zeroes `frame_vel` WITHOUT zeroing `speed_mm_s` (preventing the
    //    0 -> 750 mm/s next-tick clamp slam).
    let mut wall_moth = RoomInsectController::new_ambient_stay_at(
        2,
        Vec3::new(-20.0, -700.0, 0.0),
        Vec3::new(-20.0, -700.0, 0.0),
        std::f32::consts::FRAC_PI_2, // facing +X directly into the wall
    );
    wall_moth.state = InsectState::Stay;
    wall_moth.speed_mm_s = 800.0;
    wall_moth.frame_vel = Vec3::new(800.0, 0.0, 0.0);
    assert!(wall_moth.check_wall(&world));
    assert_eq!(wall_moth.frame_vel, Vec3::ZERO);
    assert!(
        (wall_moth.speed_mm_s - 800.0).abs() < 1e-3,
        "enINSCheckWall must zero frame_vel (+0x30..+0x3c), NOT speed_mm_s (+0xc8)"
    );
    assert!((wall_moth.position.x - (-50.0)).abs() < 1e-3);
}

#[test]
fn sh2_363_stand_update_refreshes_stale_allowed_states_and_unlocks_door_message() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut yaw = 0.0f32;

    // 1. Run into a locked door so `allowed_states` is restricted to `Run1`/`Walk` (which excludes
    //    `TurnLeft`, `TurnRight`, and `Back`).
    let run_input = LocomotionInput {
        stick_x: 0.0,
        stick_y: 1.0,
        run_held: true,
        health_fraction: 1.0,
        ..Default::default()
    };
    for _ in 0..20 {
        sim.locomotion
            .update(&run_input, &mut yaw, 1.0 / 60.0, true);
    }
    assert!(!sim.locomotion.can_transition_to(LocomotionState::Back));
    assert!(!sim.locomotion.can_transition_to(LocomotionState::TurnLeft));

    // Simulate a legacy direct `state = Stand` mutation without touching `allowed_states`.
    sim.locomotion.state = LocomotionState::Stand;
    assert!(
        !sim.locomotion.can_transition_to(LocomotionState::Back),
        "precondition: stale allowed_states excludes Back before update()"
    );

    // On the very first `update()` tick in Tank controls, `lower_stand` (`0x0021d220`) must
    // refresh `allowed_states` and immediately honor `Back` (and `TurnLeft`/`TurnRight`).
    let back_input = LocomotionInput {
        stick_x: 0.0,
        stick_y: -1.0,
        health_fraction: 1.0,
        ..Default::default()
    };
    let out_back = sim
        .locomotion
        .update(&back_input, &mut yaw, 1.0 / 60.0, true);
    assert_eq!(out_back.state, LocomotionState::Back);

    // 2. Also verify `tick_locked_event_idle` -> immediate `TurnLeft` on post-message frame 1.
    sim.tick_locked_event_idle(1.0 / 60.0);
    assert_eq!(sim.locomotion.state, LocomotionState::Stand);
    let turn_left_input = LocomotionInput {
        stick_x: -1.0,
        stick_y: 0.0,
        health_fraction: 1.0,
        ..Default::default()
    };
    let out_turn = sim
        .locomotion
        .update(&turn_left_input, &mut yaw, 1.0 / 60.0, true);
    assert_eq!(out_turn.state, LocomotionState::TurnLeft);
}
