//! Integration tests for the Deterministic Campaign Input Replay Harness & Per-Tick State Diff (`SH2-327`).
//!
//! Verifies:
//! 1. All 5 `.replay` campaign & combat route files under `tests/replays/` pass double-run
//!    determinism checks with byte-identical `mtime = 0` gzip state dumps.
//! 2. Deliberate perturbations to physics/locomotion, `.cld` collision, and `EventFlags` are
//!    caught by `compare_dumps` with the exact diverging tick and field path.
//! 3. End-to-end headless `sh2-replay` CLI (`run`, `compare`, `verify-determinism`) works cleanly
//!    with zero GPU, window, or audio device dependencies.

use std::path::{Path, PathBuf};
use std::process::Command;

use glam::Vec3;
use sh2_assets::{AssetPathResolver, CldFile};
use sh2_core::campaign::replay::{
    compare_dumps, read_dump_file, verify_double_run_determinism, write_dump_file,
    CampaignReplayRunner, ReplayRecording, ReplayRunConfig,
};
use sh2_core::collision::CollisionWorld;

fn replays_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/replays")
}

const ALL_REPLAY_FILES: [&str; 5] = [
    "er01_restroom_explore.replay",
    "ob01_observation_deck.replay",
    "ca_forest_trail.replay",
    "ap_woodside_apartments.replay",
    "hp_brookhaven_combat.replay",
];

#[test]
fn sh2_327_all_five_recorded_routes_pass_double_run_determinism() {
    let resolver = AssetPathResolver::resolve();
    let cfg = ReplayRunConfig::default();

    for file_name in ALL_REPLAY_FILES {
        let path = replays_dir().join(file_name);
        let rec = ReplayRecording::load_from_file(&path)
            .unwrap_or_else(|e| panic!("failed to load {}: {e}", path.display()));

        let report = verify_double_run_determinism(&rec, &resolver, &cfg)
            .unwrap_or_else(|e| panic!("determinism check failed for {file_name}: {e}"));

        assert!(
            report.passed(),
            "route {file_name} failed determinism: byte_identical={}, diff={}",
            report.byte_identical,
            report.compare_report
        );
        assert_eq!(report.ticks_executed, rec.frames.len());
        assert_eq!(report.digest_a, report.digest_b);
        assert_eq!(report.gzip_bytes_a, report.gzip_bytes_b);
        assert!(report.gzip_bytes_a > 0);
    }
}

#[test]
fn sh2_327_routes_physically_advance_locomotion_and_combat_state() {
    let resolver = AssetPathResolver::resolve();
    let cfg = ReplayRunConfig::default();

    // Movement route: Observation Deck (`ob01`) must displace James > 200 mm.
    let ob_rec =
        ReplayRecording::load_from_file(&replays_dir().join("ob01_observation_deck.replay"))
            .expect("load ob01 replay");
    let ob_exec = CampaignReplayRunner::run_with_state_dump(&ob_rec, &resolver, &cfg)
        .expect("run ob01 replay");
    assert!(ob_exec.outcome.all_transforms_finite);
    let first_pos = Vec3::from_array(ob_exec.dump.ticks[0].player_pos_mm);
    let last_pos = Vec3::from_array(ob_exec.dump.ticks.last().unwrap().player_pos_mm);
    let moved_mm = (last_pos - first_pos).length();
    assert!(
        moved_mm > 200.0,
        "ob01 replay must advance player physically (moved={moved_mm:.1} mm)"
    );

    // Combat route: Brookhaven Hospital (`hp01`) must spawn enemies and deal damage via Handgun.
    let hp_rec =
        ReplayRecording::load_from_file(&replays_dir().join("hp_brookhaven_combat.replay"))
            .expect("load hp01 combat replay");
    let hp_exec = CampaignReplayRunner::run_with_state_dump(&hp_rec, &resolver, &cfg)
        .expect("run hp01 combat replay");
    assert!(hp_exec.outcome.all_transforms_finite);
    let first_enemies = &hp_exec.dump.ticks[0].enemies;
    let last_enemies = &hp_exec.dump.ticks.last().unwrap().enemies;
    assert_eq!(
        first_enemies.len(),
        2,
        "expected Nurse + LyingFigure spawned"
    );
    let initial_hp: f32 = first_enemies.iter().map(|e| e.hp).sum();
    let final_hp: f32 = last_enemies.iter().map(|e| e.hp).sum();
    assert!(
        final_hp < initial_hp,
        "Handgun combat route must reduce enemy HP (initial={initial_hp}, final={final_hp})"
    );
}

#[test]
fn sh2_327_perturbing_physics_collision_and_flags_reports_exact_tick_and_field() {
    let resolver = AssetPathResolver::resolve();
    let cfg = ReplayRunConfig::default();
    let rec = ReplayRecording::load_from_file(&replays_dir().join("ob01_observation_deck.replay"))
        .expect("load ob01 replay");

    let baseline = CampaignReplayRunner::run_with_state_dump(&rec, &resolver, &cfg)
        .expect("run baseline")
        .dump;

    // 1. Event-flag perturbation at tick 40 -> must pinpoint `tick == 40`, `field == "event_flags[777]"`.
    let flag_perturbed =
        CampaignReplayRunner::run_with_state_dump_hook(&rec, &resolver, &cfg, |tick, runner| {
            if tick == 40 {
                runner.sim.scenario.flags.set(777, true);
            }
        })
        .expect("run flag-perturbed")
        .dump;
    let flag_diff = compare_dumps(&baseline, &flag_perturbed);
    assert!(!flag_diff.is_identical());
    let div = flag_diff
        .first_divergence
        .expect("expected exact flag divergence");
    assert_eq!(div.tick, 40);
    assert_eq!(div.field, "event_flags[777]");
    assert_eq!(div.baseline_value, "false");
    assert_eq!(div.candidate_value, "true");

    // 2. Physics / locomotion perturbation at tick 20 (altering yaw by 0.15 rad before movement)
    //    -> must pinpoint `tick == 20` and a player pose field (`player_pos_mm[..]` or `player_yaw_rad`).
    let phys_perturbed =
        CampaignReplayRunner::run_with_state_dump_hook(&rec, &resolver, &cfg, |tick, runner| {
            if tick == 20 {
                runner.sim.scenario.player_yaw += 0.15;
            }
        })
        .expect("run physics-perturbed")
        .dump;
    let phys_diff = compare_dumps(&baseline, &phys_perturbed);
    assert!(!phys_diff.is_identical());
    let div = phys_diff
        .first_divergence
        .expect("expected exact physics divergence");
    assert_eq!(div.tick, 20);
    assert!(
        div.field.starts_with("player_pos_mm[") || div.field == "player_yaw_rad",
        "unexpected diverging field for physics perturbation: {}",
        div.field
    );

    // 3. Collision perturbation at tick 10 (replacing `.cld` with a tight 600 mm synthetic box
    //    translated onto the player's current `(x, z)` pose so it blocks forward motion on both
    //    retail-asset hosts and asset-free CI runners) -> must diverge in `player_pos_mm[..]`.
    let col_perturbed =
        CampaignReplayRunner::run_with_state_dump_hook(&rec, &resolver, &cfg, |tick, runner| {
            if tick == 10 {
                let p = runner.sim.scenario.player_position;
                let mut tight_cld = CldFile::create_synthetic_room(600.0, 600.0, 2_500.0, 0.0, 0.0);
                tight_cld.origin = [p.x, p.z];
                for wall in &mut tight_cld.walls {
                    wall.start[0] += p.x;
                    wall.start[1] += p.z;
                    wall.end[0] += p.x;
                    wall.end[1] += p.z;
                    wall.y_top += p.y;
                    wall.y_bottom += p.y;
                }
                for tri in &mut tight_cld.floors {
                    for v in &mut tri.v {
                        v[0] += p.x;
                        v[1] += p.y;
                        v[2] += p.z;
                    }
                }
                for plane in tight_cld
                    .raw_walls
                    .iter_mut()
                    .chain(tight_cld.raw_floors.iter_mut())
                {
                    for pt in &mut plane.p {
                        pt[0] += p.x;
                        pt[1] += p.y;
                        pt[2] += p.z;
                    }
                }
                runner.sim.collision = CollisionWorld::from_cld(&tight_cld);
            }
        })
        .expect("run collision-perturbed")
        .dump;
    let col_diff = compare_dumps(&baseline, &col_perturbed);
    assert!(!col_diff.is_identical());
    let div = col_diff
        .first_divergence
        .expect("expected collision divergence");
    assert!(
        div.tick >= 10,
        "collision perturbation injected at tick 10 cannot diverge earlier (got tick {})",
        div.tick
    );
    assert!(
        div.field.starts_with("player_pos_mm[")
            || div.field.starts_with("camera_eye_mm[")
            || div.field == "floor_material",
        "unexpected diverging field for collision perturbation: {}",
        div.field
    );
}

#[test]
fn sh2_327_cli_run_compare_and_verify_determinism_end_to_end() {
    let bin = env!("CARGO_BIN_EXE_sh2-replay");
    let route_path = replays_dir().join("er01_restroom_explore.replay");

    let tmp_dir = std::env::temp_dir().join(format!("sh2_327_cli_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp_dir);
    std::fs::create_dir_all(&tmp_dir).expect("create temp dir");

    let dump_a = tmp_dir.join("run_a.dump.json.gz");
    let dump_b = tmp_dir.join("run_b.dump.json.gz");
    let dump_mut = tmp_dir.join("run_mut.dump.json.gz");

    // 1. Run twice via CLI and assert byte-identical gzip with mtime=0.
    for out in [&dump_a, &dump_b] {
        let status = Command::new(bin)
            .args([
                "run",
                route_path.to_str().unwrap(),
                "--out",
                out.to_str().unwrap(),
            ])
            .status()
            .expect("invoke sh2-replay run");
        assert!(status.success(), "sh2-replay run failed: {status}");
    }
    let bytes_a = std::fs::read(&dump_a).expect("read dump_a");
    let bytes_b = std::fs::read(&dump_b).expect("read dump_b");
    assert_eq!(bytes_a, bytes_b, "CLI gzip dumps must be byte-identical");
    assert_eq!(&bytes_a[4..8], &[0, 0, 0, 0], "CLI gzip mtime must be 0");

    // 2. `compare` on identical dumps exits 0 and prints IDENTICAL.
    let cmp_ok = Command::new(bin)
        .args([
            "compare",
            dump_a.to_str().unwrap(),
            dump_b.to_str().unwrap(),
        ])
        .output()
        .expect("invoke sh2-replay compare (ok)");
    assert!(cmp_ok.status.success());
    let stdout_ok = String::from_utf8_lossy(&cmp_ok.stdout);
    assert!(
        stdout_ok.contains("IDENTICAL"),
        "unexpected stdout: {stdout_ok}"
    );

    // 3. Perturb tick 15 HP in dump_mut and verify `compare` exits non-zero with exact tick/field.
    let mut mutated = read_dump_file(&dump_b).expect("read dump_b");
    mutated.ticks[15].player_hp -= 12.5;
    write_dump_file(&dump_mut, &mutated).expect("write dump_mut");

    let cmp_fail = Command::new(bin)
        .args([
            "compare",
            dump_a.to_str().unwrap(),
            dump_mut.to_str().unwrap(),
        ])
        .output()
        .expect("invoke sh2-replay compare (divergent)");
    assert!(
        !cmp_fail.status.success(),
        "sh2-replay compare must exit non-zero on divergence"
    );
    let stdout_fail = String::from_utf8_lossy(&cmp_fail.stdout);
    assert!(
        stdout_fail.contains("tick 15") && stdout_fail.contains("player_hp"),
        "expected exact tick 15 + player_hp in output, got: {stdout_fail}"
    );

    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[test]
fn ca_forest_trail_starts_in_ca04_with_snapped_camera() {
    let built_in = sh2_core::campaign::replay::find_built_in_route("ca_forest_trail")
        .expect("built-in ca_forest_trail route must exist");
    assert_eq!(
        built_in.recording.start_room_override.as_deref(),
        Some("ca04")
    );
    assert!(
        built_in.description.contains("ca04"),
        "route description should reference ca04, got: {}",
        built_in.description
    );

    let fixture_path = replays_dir().join("ca_forest_trail.replay");
    let fixture =
        ReplayRecording::load_from_file(&fixture_path).expect("parse ca_forest_trail.replay");
    assert_eq!(fixture.start_room_override.as_deref(), Some("ca04"));

    let resolver = AssetPathResolver::resolve();
    let exec = CampaignReplayRunner::run_with_state_dump(
        &built_in.recording,
        &resolver,
        &ReplayRunConfig::default(),
    )
    .expect("run ca_forest_trail replay");
    let first = exec.dump.ticks.first().expect("non-empty replay dump");
    assert_eq!(first.room_id, "ca04");

    let pos = glam::Vec3::from_array(first.player_pos_mm);
    let eye = glam::Vec3::from_array(first.camera_eye_mm);
    let dist_mm = eye.distance(pos);
    assert!(
        dist_mm < 10_000.0,
        "ca_forest_trail tick 0 camera eye {eye:?} must snap near James {pos:?} (< 10 m, got {dist_mm:.1} mm)"
    );
}

#[test]
fn golden_path_load_room_assets_snaps_camera_and_clears_missing_cam() {
    let empty_resolver = AssetPathResolver {
        game_root: PathBuf::from("/nonexistent/sh2"),
        data_dir: PathBuf::from("/nonexistent/sh2/data"),
        sh2e_dir: None,
    };
    let spawn = [25_451.0, -13_616.0, -99_554.0];
    let mut runner = sh2_core::campaign::golden_path::GoldenPathRunner::from_checkpoint(
        empty_resolver,
        4,
        Some("ca04".to_string()),
        spawn,
        0.0,
        &[],
        &[],
    );
    // Seed stale prior-room camera state far from the destination spawn.
    runner
        .sim
        .camera
        .set_cam_file(Some(sh2_assets::formats::cam::CamFile { records: vec![] }));
    runner.sim.camera.raw_state.cam_pos = [90_000.0, 0.0, 90_000.0, 1.0];

    runner
        .drive_connect(90)
        .expect("drive_connect should succeed with empty resolver");

    assert!(
        runner.sim.camera.cam_file.is_none(),
        "load_room_assets must clear stale cam_file when destination room has no .cam on disk"
    );
    let eye = runner.sim.camera.curr_snapshot.eye;
    let dist_mm = eye.distance(glam::Vec3::from_array(spawn));
    assert!(
        dist_mm < 10_000.0,
        "load_room_assets must snap camera near spawn {spawn:?} (got eye={eye:?}, dist={dist_mm:.1} mm)"
    );
}
