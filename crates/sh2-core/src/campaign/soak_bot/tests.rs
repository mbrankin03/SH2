//! Synthetic `.cld` unit tests verifying [`SoakInvariantTracker`], [`CldWalkingBot`]
//! Tank 3D + Analog 2D navigation, and deterministic seeded execution (`SH2-292`).

use glam::Vec3;
use sh2_assets::formats::cld::{FloorTriangle, WallSegment};
use sh2_assets::AssetPathResolver;

use crate::campaign::golden_path::GoldenPathRunner;
use crate::campaign::{CampaignOrchestrator, CampaignPhase};
use crate::config::OutdoorStreamingMode;
use crate::input::ControlScheme;
use crate::scenario::ScenarioKind;
use crate::simulation::SimulationCore;

use super::{CldWalkingBot, SoakBotConfig, SoakInvariantTracker, SoakViolation, SoakWaypoint};

fn wall(start: [f32; 2], end: [f32; 2]) -> WallSegment {
    WallSegment {
        start,
        end,
        y_top: -2500.0,
        y_bottom: 500.0,
        group: 1,
        material: 1,
    }
}

fn synthetic_runner_with_walls(walls: Vec<WallSegment>) -> GoldenPathRunner {
    let resolver = AssetPathResolver::resolve();
    let mut runner = GoldenPathRunner::from_checkpoint(
        resolver,
        1,
        Some("test_synth".into()),
        [0.0, 0.0, 0.0],
        0.0,
        &[],
        &[],
    );
    runner.orch.phase = CampaignPhase::ActiveGameplay;
    runner.sim.snap_player_transform(Vec3::ZERO, 0.0);
    runner.sim.collision.walls = walls;
    runner.sim.collision.floors = vec![
        FloorTriangle::new(
            [
                [-5000.0, 0.0, -5000.0],
                [5000.0, 0.0, -5000.0],
                [5000.0, 0.0, 5000.0],
            ],
            1,
        ),
        FloorTriangle::new(
            [
                [-5000.0, 0.0, -5000.0],
                [5000.0, 0.0, 5000.0],
                [-5000.0, 0.0, 5000.0],
            ],
            1,
        ),
    ];
    runner.sim.camera.curr_snapshot.eye = Vec3::new(0.0, -2200.0, -2600.0);
    runner.sim.camera.curr_snapshot.target = Vec3::new(0.0, -1000.0, 0.0);
    runner
}

#[test]
fn invariant_tracker_detects_non_finite_transform() {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::from_saved_stage(
        1,
        Some("test_synth".into()),
        [0.0, 0.0, 0.0],
        0.0,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        false,
    );
    orch.phase = CampaignPhase::ActiveGameplay;
    sim.scenario.player_position = Vec3::new(f32::NAN, 0.0, 0.0);

    let mut tracker = SoakInvariantTracker::new(SoakBotConfig::default());
    tracker.observe_tick(&sim, &orch, 1, true);

    assert!(
        tracker
            .violations()
            .iter()
            .any(|v| matches!(v, SoakViolation::NonFiniteTransform { .. })),
        "expected NonFiniteTransform violation, got {:?}",
        tracker.violations()
    );
}

#[test]
fn invariant_tracker_detects_camera_obstruction_and_clear_sightline() {
    let mut runner = synthetic_runner_with_walls(vec![
        // Solid wall across Z = -1000 blocking camera at (0, -2200, -2600) -> head at (0, ~-1500, 0).
        wall([-2000.0, -1000.0], [2000.0, -1000.0]),
    ]);
    let cfg = SoakBotConfig {
        max_camera_obstructed_ticks: 1,
        check_camera_obstruction: true,
        check_floor_support: false,
        ..Default::default()
    };
    let mut tracker = SoakInvariantTracker::new(cfg.clone());
    tracker.observe_tick(&runner.sim, &runner.orch, 1, false);
    assert!(
        tracker
            .violations()
            .iter()
            .any(|v| matches!(v, SoakViolation::CameraObstructed { .. })),
        "expected CameraObstructed violation, got {:?}",
        tracker.violations()
    );

    // Move camera in front of the wall: sightline must be clear.
    runner.sim.camera.curr_snapshot.eye = Vec3::new(0.0, -1800.0, -500.0);
    let mut clear_tracker = SoakInvariantTracker::new(cfg);
    clear_tracker.observe_tick(&runner.sim, &runner.orch, 2, false);
    assert!(
        clear_tracker.violations().is_empty(),
        "expected clear sightline, got {:?}",
        clear_tracker.violations()
    );
}

#[test]
fn invariant_tracker_detects_stuck_in_geometry_against_closed_box() {
    // Tight 500x500 mm box trapping the player around the origin.
    let box_walls = vec![
        wall([-250.0, 250.0], [250.0, 250.0]),
        wall([250.0, 250.0], [250.0, -250.0]),
        wall([250.0, -250.0], [-250.0, -250.0]),
        wall([-250.0, -250.0], [-250.0, 250.0]),
    ];
    let mut runner = synthetic_runner_with_walls(box_walls);
    let cfg = SoakBotConfig {
        stuck_window_ticks: 30,
        stuck_min_displacement_mm: 80.0,
        check_camera_obstruction: false,
        ..Default::default()
    };
    let mut bot = CldWalkingBot::new(cfg);
    let wp = SoakWaypoint::walk("Outside Box", [0.0, 0.0, 2000.0], 200.0, 90);
    let out = bot.walk_to(&mut runner, &wp);

    assert!(
        !out.arrived,
        "target outside closed box must not be reached"
    );
    assert!(
        bot.tracker()
            .violations()
            .iter()
            .any(|v| matches!(v, SoakViolation::StuckInGeometry { .. })),
        "expected StuckInGeometry violation, got {:?}",
        bot.tracker().violations()
    );
    assert!(
        bot.tracker()
            .violations()
            .iter()
            .any(|v| matches!(v, SoakViolation::UnreachableTarget { .. })),
        "expected UnreachableTarget violation, got {:?}",
        bot.tracker().violations()
    );
}

#[test]
fn walking_bot_navigates_around_pillar_in_tank_and_analog_deterministically() {
    // 1000 mm wide pillar centered at (0, 0, 1400) directly between spawn (0,0,0) and goal (0,0,2800).
    let pillar = vec![
        wall([-500.0, 1200.0], [500.0, 1200.0]),
        wall([500.0, 1200.0], [500.0, 1600.0]),
        wall([500.0, 1600.0], [-500.0, 1600.0]),
        wall([-500.0, 1600.0], [-500.0, 1200.0]),
    ];

    for scheme in [ControlScheme::Tank, ControlScheme::AnalogDirectional] {
        let cfg = SoakBotConfig {
            seed: 0x00C0_FFEE,
            control_scheme: scheme,
            check_camera_obstruction: false,
            ..Default::default()
        };
        let wp = SoakWaypoint::walk("Beyond Pillar", [0.0, 0.0, 2800.0], 300.0, 480);

        let mut r1 = synthetic_runner_with_walls(pillar.clone());
        let mut b1 = CldWalkingBot::new(cfg.clone());
        let rep1 = b1.run_route(&mut r1, std::slice::from_ref(&wp));

        let mut r2 = synthetic_runner_with_walls(pillar.clone());
        let mut b2 = CldWalkingBot::new(cfg);
        let rep2 = b2.run_route(&mut r2, std::slice::from_ref(&wp));

        assert!(
            rep1.is_clean(),
            "{scheme:?} failed to navigate around pillar cleanly: {:?}",
            rep1.violations
        );
        assert_eq!(
            rep1.ticks_executed, rep2.ticks_executed,
            "{scheme:?} seeded runs must execute identical ticks"
        );
        assert_eq!(
            r1.sim.scenario.player_position, r2.sim.scenario.player_position,
            "{scheme:?} seeded runs must finish at bit-identical coordinates"
        );
    }
}

#[test]
fn invariant_tracker_deduplicates_consecutive_missing_floor_support() {
    let mut runner = synthetic_runner_with_walls(Vec::new());
    let cfg = SoakBotConfig {
        check_camera_obstruction: false,
        check_floor_support: true,
        ..Default::default()
    };
    let mut tracker = SoakInvariantTracker::new(cfg);

    // Move player outside the [-5000..5000] synthetic floor quad for 5 consecutive ticks:
    // must record 5 total_missing_floor_ticks but only 1 deduplicated MissingFloorSupport violation.
    runner
        .sim
        .snap_player_transform(Vec3::new(9000.0, 0.0, 9000.0), 0.0);
    for tick in 1..=5 {
        tracker.observe_tick(&runner.sim, &runner.orch, tick, false);
    }
    assert_eq!(tracker.total_missing_floor_ticks(), 5);
    assert_eq!(
        tracker
            .violations()
            .iter()
            .filter(|v| matches!(v, SoakViolation::MissingFloorSupport { .. }))
            .count(),
        1
    );

    // Return to supported floor, then step off again: must emit a second violation on the new edge.
    runner.sim.snap_player_transform(Vec3::ZERO, 0.0);
    tracker.observe_tick(&runner.sim, &runner.orch, 6, false);
    runner
        .sim
        .snap_player_transform(Vec3::new(9000.0, 0.0, 9000.0), 0.0);
    tracker.observe_tick(&runner.sim, &runner.orch, 7, false);
    assert_eq!(tracker.total_missing_floor_ticks(), 6);
    assert_eq!(
        tracker
            .violations()
            .iter()
            .filter(|v| matches!(v, SoakViolation::MissingFloorSupport { .. }))
            .count(),
        2
    );
}
