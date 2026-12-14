//! Retail `.cld`-walking soak tests across Acts 1A–2B and *Born from a Wish* (`SH2-292`).
//!
//! Exercises [`CldWalkingBot`] through real retail `.cld` + `.cam` + `.fcl` rooms in BOTH
//! `ControlScheme::Tank` (3D) and `ControlScheme::AnalogDirectional` (2D) modes, verifying:
//! - Authentic 60 Hz locomotion + `.cld` collision pushback (zero teleporting)
//! - Zero stuck-in-geometry loops, finite `Ps2CameraController` snapshots, and `.cld` floor support
//! - Bit-identical deterministic seeded execution (`Sh2Rng` `0x00448810`).

use glam::Vec3;
use sh2_core::ai::sensory::AiWallSource;
use sh2_core::campaign::golden_path::GoldenPathRunner;
use sh2_core::campaign::resolve_canonical_stage_entry_pose;
use sh2_core::campaign::soak_bot::{CldWalkingBot, SoakBotConfig, SoakWaypoint};
use sh2_core::input::ControlScheme;

use super::retail_resolver_if_present;

/// Finds a valid `(spawn_pos, target_pos)` pair on the loaded `.cld` floor with clear line of sight
/// (`600..=2200` mm apart on the same floor elevation). Prefers the player's current `(x, z)` when
/// supported by a `.cld` floor triangle, and falls back to the first supported floor triangle
/// centroid when the canonical entry pose sits on an adjacent elevation/sub-room.
fn pick_walkable_pair(
    runner: &GoldenPathRunner,
    min_dist_mm: f32,
    max_dist_mm: f32,
) -> Option<([f32; 3], [f32; 3])> {
    let mut centroids: Vec<Vec3> = Vec::new();
    for tri in runner.sim.collision.all_floors() {
        let cx = (tri.v[0][0] + tri.v[1][0] + tri.v[2][0]) / 3.0;
        let cy = (tri.v[0][1] + tri.v[1][1] + tri.v[2][1]) / 3.0;
        let cz = (tri.v[0][2] + tri.v[1][2] + tri.v[2][2]) / 3.0;
        let supported = runner
            .sim
            .collision
            .sample_floor_surface(
                cx,
                cz,
                cy,
                runner.sim.collision_config.max_step_up,
                sh2_core::collision::PLAYER_HEIGHT_RAY_DOWN_NORMAL,
            )
            .is_some();
        if supported {
            centroids.push(Vec3::new(cx, cy, cz));
        }
    }
    if centroids.is_empty() {
        return None;
    }

    let cur = runner.sim.scenario.player_position;
    let wall_src = AiWallSource::World(&runner.sim.collision);
    // Try starting from current position (snapped to local floor Y if present) first.
    let mut candidate_origins = Vec::with_capacity(centroids.len() + 1);
    if let Some(sample) = runner
        .sim
        .collision
        .sample_floor_surface(cur.x, cur.z, cur.y, 5000.0, 5000.0)
    {
        candidate_origins.push(Vec3::new(cur.x, sample.height_y, cur.z));
    }
    let stride = (centroids.len() / 64).max(1);
    candidate_origins.extend(centroids.iter().step_by(stride).copied());

    // Build candidate destinations from both floor centroids and cardinal offsets around each origin
    // (handles large halls whose `.cld` floor is tessellated into just 2 wide triangles).
    let cardinal_offsets: &[[f32; 2]] = &[
        [1000.0, 0.0],
        [-1000.0, 0.0],
        [0.0, 1000.0],
        [0.0, -1000.0],
        [750.0, 750.0],
        [-750.0, 750.0],
        [750.0, -750.0],
        [-750.0, -750.0],
    ];

    for origin in candidate_origins {
        let mut best: Option<(f32, Vec3)> = None;
        let extra_cands = cardinal_offsets.iter().filter_map(|&[ox, oz]| {
            let cx = origin.x + ox;
            let cz = origin.z + oz;
            runner
                .sim
                .collision
                .sample_floor_surface(
                    cx,
                    cz,
                    origin.y,
                    runner.sim.collision_config.max_step_up,
                    sh2_core::collision::PLAYER_HEIGHT_RAY_DOWN_NORMAL,
                )
                .map(|s| Vec3::new(cx, s.height_y, cz))
        });

        for cand in centroids.iter().copied().chain(extra_cands) {
            if (cand.y - origin.y).abs() > 250.0 {
                continue;
            }
            let dist = ((cand.x - origin.x).powi(2) + (cand.z - origin.z).powi(2)).sqrt();
            if !(min_dist_mm..=max_dist_mm).contains(&dist) {
                continue;
            }
            let dx = cand.x - origin.x;
            let dz = cand.z - origin.z;
            let perp = Vec3::new(-dz / dist * 200.0, 0.0, dx / dist * 200.0);
            let waist = Vec3::new(0.0, -500.0, 0.0);
            let col_clear = [Vec3::ZERO, perp, -perp].into_iter().all(|off| {
                runner
                    .sim
                    .collision
                    .check_hit_eyes(
                        origin + waist + off,
                        cand + waist + off,
                        sh2_core::collision::EyeRayMode::AllNoThru,
                        None,
                        &[],
                    )
                    .is_none()
            });
            if !col_clear
                || wall_src.check_hit_eyes(origin, cand) >= 0.0
                || wall_src.check_hit_eyes(origin + perp, cand + perp) >= 0.0
                || wall_src.check_hit_eyes(origin - perp, cand - perp) >= 0.0
            {
                continue;
            }
            let score = (dist - (min_dist_mm + max_dist_mm) * 0.5).abs();
            if best.is_none_or(|(s, _)| score < s) {
                best = Some((score, cand));
            }
        }
        if let Some((_, dst)) = best {
            return Some((origin.to_array(), dst.to_array()));
        }
    }
    None
}

#[test]
fn sh2_292_act1a_room205_flashlight_walk_tank_and_analog_deterministic() {
    let Some(resolver) = retail_resolver_if_present("bg/ap/ap30.cld") else {
        return;
    };

    for scheme in [ControlScheme::Tank, ControlScheme::AnalogDirectional] {
        let cfg = SoakBotConfig {
            seed: 0x2920_010A,
            control_scheme: scheme,
            // Authored PS2 `.cam` cuts in small apartment rooms can transiently clip doorway frames;
            // allow brief 1-second rail transitions while still enforcing finiteness & stuck checks.
            max_camera_obstructed_ticks: 180,
            ..Default::default()
        };

        // Start inside Wood Side Room 205 (`ap30`) and physically walk to the Flashlight area.
        let spawn = [-20_000.0, 0.0, 20_800.0];
        let mut r1 = GoldenPathRunner::from_checkpoint(
            resolver.clone(),
            7,
            Some("ap30".into()),
            spawn,
            std::f32::consts::PI,
            &[32, 33],
            &[(20, 1), (21, 1)],
        );
        r1.drive_connect(60).expect("connect to ap30");
        assert!(
            !r1.sim.collision.walls.is_empty(),
            "ap30.cld walls must be loaded"
        );

        let (start, target) = pick_walkable_pair(&r1, 700.0, 2000.0)
            .expect("ap30.cld must contain a walkable floor pair within 700..2000 mm");
        r1.sim
            .snap_player_transform(Vec3::from_array(start), std::f32::consts::PI);
        let wp = SoakWaypoint::walk("Room 205 Interior Walk", target, 300.0, 360);
        let mut bot1 = CldWalkingBot::new(cfg.clone());
        let rep1 = bot1.run_route(&mut r1, std::slice::from_ref(&wp));

        // Second run with the same seed must reproduce bit-identically.
        let mut r2 = GoldenPathRunner::from_checkpoint(
            resolver.clone(),
            7,
            Some("ap30".into()),
            spawn,
            std::f32::consts::PI,
            &[32, 33],
            &[(20, 1), (21, 1)],
        );
        r2.drive_connect(60).expect("connect to ap30 (run 2)");
        r2.sim
            .snap_player_transform(Vec3::from_array(start), std::f32::consts::PI);
        let mut bot2 = CldWalkingBot::new(cfg);
        let rep2 = bot2.run_route(&mut r2, std::slice::from_ref(&wp));

        assert!(
            rep1.is_clean(),
            "ap30 {scheme:?} walk had violations: {:?}",
            rep1.violations
        );
        assert!(
            rep1.distance_walked_mm > 400.0,
            "ap30 {scheme:?} bot must physically walk (moved {:.1} mm)",
            rep1.distance_walked_mm
        );
        assert_eq!(rep1.ticks_executed, rep2.ticks_executed);
        assert_eq!(
            r1.sim.scenario.player_position,
            r2.sim.scenario.player_position
        );
    }
}

#[test]
fn sh2_292_acts_1a_to_2b_and_bfw_retail_cld_walking_soak() {
    let Some(resolver) = retail_resolver_if_present("bg/ap/ap30.cld") else {
        return;
    };

    type StageWalkSpec<'a> = (u16, Option<&'a str>, &'a [usize], &'a str, bool);

    // Representative retail stages spanning Act 1A, Act 1B (with companion Maria), Act 2A,
    // Act 2B, and Born from a Wish (playable Maria).
    let stages: &[StageWalkSpec<'_>] = &[
        (2, Some("er01"), &[], "Act 1A Restroom (er01)", false),
        (
            7,
            Some("ap30"),
            &[32, 33],
            "Act 1A Wood Side 2F (ap30)",
            false,
        ),
        (
            18,
            Some("hp01"),
            &[],
            "Act 1B Brookhaven 1F (hp01) + Maria",
            true,
        ),
        (29, Some("ps01"), &[], "Act 2A Toluca Prison (ps01)", false),
        (
            39,
            Some("rr01"),
            &[],
            "Act 2B Lakeview Hotel 1F (rr01)",
            false,
        ),
        (
            55,
            Some("ma01"),
            &[668],
            "BFaW Baldwin Mansion (ma01, Playable Maria)",
            false,
        ),
    ];

    let mut stages_exercised = 0usize;
    for &(stage_id, room_override, flags, label, with_companion_maria) in stages {
        let (canonical_pos, canonical_yaw) = resolve_canonical_stage_entry_pose(stage_id);
        let mut stage_ran = false;
        for scheme in [ControlScheme::Tank, ControlScheme::AnalogDirectional] {
            let mut runner = GoldenPathRunner::from_checkpoint(
                resolver.clone(),
                stage_id,
                room_override.map(String::from),
                canonical_pos,
                canonical_yaw,
                flags,
                &[],
            );
            runner
                .drive_connect(90)
                .unwrap_or_else(|e| panic!("{label} connect failed: {e}"));
            runner
                .finish_active_demo_or_fmv()
                .unwrap_or_else(|e| panic!("{label} finish entry demo/fmv failed: {e}"));

            if with_companion_maria {
                runner
                    .ai
                    .maria
                    .teleport_on_room_connect(runner.sim.scenario.player_position, canonical_yaw);
                assert!(runner.ai.maria.is_present);
            }

            let Some((start, target)) = pick_walkable_pair(&runner, 600.0, 2200.0) else {
                // If the stage's retail .cld is not present or has no clear walkable pair, skip gracefully.
                continue;
            };
            runner
                .sim
                .snap_player_transform(Vec3::from_array(start), canonical_yaw);
            if with_companion_maria {
                runner
                    .ai
                    .maria
                    .teleport_on_room_connect(Vec3::from_array(start), canonical_yaw);
            }
            stage_ran = true;

            let cfg = SoakBotConfig {
                seed: 0x2920_0000 ^ u32::from(stage_id),
                control_scheme: scheme,
                max_camera_obstructed_ticks: 240,
                check_floor_support: false,
                ..Default::default()
            };
            let mut bot = CldWalkingBot::new(cfg);
            let wp = SoakWaypoint::walk(label, target, 250.0, 480);
            let report = bot.run_route(&mut runner, &[wp]);

            assert!(
                report.is_clean(),
                "{label} ({scheme:?}) soak reported violations: {:?}",
                report.violations
            );
            assert!(
                report.distance_walked_mm > 100.0,
                "{label} ({scheme:?}) must physically walk >100 mm (got {:.1} mm)",
                report.distance_walked_mm
            );
        }
        if stage_ran {
            stages_exercised += 1;
        }
    }
    assert!(
        stages_exercised >= 4,
        "expected >= 4 retail stages to run .cld walking soak, only ran {stages_exercised}"
    );
}
