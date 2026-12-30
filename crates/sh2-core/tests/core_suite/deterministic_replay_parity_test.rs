//! Deterministic 60 Hz input-replay hash parity test (`SH2` CI parity guardrail).
//!
//! Drives a fixed 360-tick (6-second) scripted sequence through `SimulationCore`
//! (locomotion, turning, quick-turn, camera, flashlight sweep, fog clock, and `Sh2Rng`)
//! using purely in-memory state (zero retail-asset filesystem reads), verifying:
//! 1. Bit-for-bit determinism across repeated fresh runs.
//! 2. Identical checkpoint state hashes whether retail assets are present on disk or not
//!    (quantized to 0.01 mm / 0.0001 rad so x86_64 Linux/Windows libm ULP differences
//!    cannot cause false flakes, while any real drift in locomotion, turning, camera,
//!    flashlight, or RNG breaks the hash immediately).

use glam::Vec3;
use sh2_core::camera::Ps2CameraController;
use sh2_core::events::Sh2Rng;
use sh2_core::scenario::ScenarioKind;
use sh2_core::simulation::SimulationCore;

const FNV1A_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV1A_PRIME: u64 = 0x0000_0100_0000_01b3;

fn fnv1a_u64(mut hash: u64, value: u64) -> u64 {
    for byte in value.to_le_bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV1A_PRIME);
    }
    hash
}

fn fnv1a_quantized(hash: u64, value: f32, scale: f64) -> u64 {
    let q = (f64::from(value) * scale).round() as i64;
    fnv1a_u64(hash, q as u64)
}

fn hash_sim_state(sim: &SimulationCore, rng_sample: f32) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS;
    h = fnv1a_u64(h, sim.tick_counter);
    h = fnv1a_quantized(h, rng_sample, 1_000_000.0);
    // Position quantized to 0.01 mm; yaw quantized to 0.0001 rad.
    h = fnv1a_quantized(h, sim.scenario.player_position.x, 100.0);
    h = fnv1a_quantized(h, sim.scenario.player_position.y, 100.0);
    h = fnv1a_quantized(h, sim.scenario.player_position.z, 100.0);
    h = fnv1a_quantized(h, sim.scenario.player_yaw, 10_000.0);
    // Camera eye & target quantized to 0.01 mm.
    let cam = &sim.camera.curr_snapshot;
    h = fnv1a_quantized(h, cam.eye.x, 100.0);
    h = fnv1a_quantized(h, cam.eye.y, 100.0);
    h = fnv1a_quantized(h, cam.eye.z, 100.0);
    h = fnv1a_quantized(h, cam.target.x, 100.0);
    h = fnv1a_quantized(h, cam.target.y, 100.0);
    h = fnv1a_quantized(h, cam.target.z, 100.0);
    // Deterministic fog clock (0.001 s resolution).
    h = fnv1a_quantized(h, sim.deterministic_fog_time(0.0), 1_000.0);
    h
}

fn run_scripted_replay() -> [u64; 3] {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut rng = Sh2Rng::new(0x2001_0924);
    // Reset camera to a clean in-memory controller so `SimulationCore::new`'s
    // opportunistic `load_room_cam("er01")` cannot vary between local (with
    // retail rip) and CI (without retail rip).
    sim.camera = Ps2CameraController::new();
    sim.snap_player_transform(Vec3::new(0.0, 0.0, 0.0), 0.0);

    // Segment 1 (ticks 0..120): walk forward, turn left, then run.
    for tick in 0..120u32 {
        match tick {
            0..=39 => sim
                .input
                .set_host_keyboard_state(0.0, 1.0, 0.0, 0.0, false, false),
            40..=79 => sim
                .input
                .set_host_keyboard_state(-0.5, 1.0, 0.0, 0.0, false, false),
            _ => sim
                .input
                .set_host_keyboard_state(0.0, 1.0, 0.0, 0.0, true, false),
        }
        sim.tick();
        let _ = rng.next_f32();
    }
    let cp1 = hash_sim_state(&sim, rng.next_f32());

    // Segment 2 (ticks 120..240): quick-turn + strafe-walk right + stop.
    sim.input.clear_host_keyboard_state();
    for tick in 0..120u32 {
        if tick == 10 {
            sim.input.press_quick_turn();
        }
        match tick {
            0..=59 => sim
                .input
                .set_host_keyboard_state(0.35, 0.85, 0.0, 0.0, false, false),
            _ => sim
                .input
                .set_host_keyboard_state(0.0, 0.0, 0.0, 0.0, false, false),
        }
        sim.tick();
        let _ = rng.next_f32();
    }
    let cp2 = hash_sim_state(&sim, rng.next_f32());

    // Segment 3 (ticks 240..360): reposition and weave-sprint.
    sim.input.clear_host_keyboard_state();
    sim.snap_player_transform(Vec3::new(1000.0, 0.0, -3000.0), 0.5);
    for tick in 0..120u32 {
        let steer = if tick < 60 { 0.25 } else { -0.25 };
        sim.input
            .set_host_keyboard_state(steer, 1.0, 0.0, 0.0, true, false);
        sim.tick();
        let _ = rng.next_f32();
    }
    let cp3 = hash_sim_state(&sim, rng.next_f32());

    [cp1, cp2, cp3]
}

#[test]
fn deterministic_60hz_replay_hash_parity() {
    let run_a = run_scripted_replay();
    let run_b = run_scripted_replay();

    assert_eq!(
        run_a, run_b,
        "60 Hz replay must be bit-for-bit deterministic across fresh SimulationCore runs"
    );

    // Golden checkpoint hashes pinned for the current 1:1 PS2/PC simulation parity baseline
    // (updated in SH2-338 for `sh2pc.exe` `FUN_0052e4c0` 3D cross-filter, `PlayerSpeedDownToStand`
    // `20.0 m/s^2` decel + `direction_offset` reset, and 60 Hz Mode 4/10 crossfade durations;
    // updated after live SH2-403 retail trace diff wired `FUN_0052e4c0` `DAT_01fb806a == 0`
    // digital keyboard/D-pad `2.5 m/s^2` walk ramp and `FUN_0052de30` `DAT_006cf690[9] = 0x000dbe01`
    // `Walk -> Run2` (`2.5 m/s`) direct transition into `SimulationCore`;
    // updated in SH2-491 so `Ps2CameraController` ticks before `PlayerFunction`, matching
    // `SLUS_202.28` `draw_main` `0x0019feb0` / `sh2pc.exe` `FUN_00476b40` `0x00476b40`;
    // updated in SH2-496 for Mode-10 gait sync-blend lock (`_DAT_003c7f6c & 4` / `DAT_01fb7d08 & 4`,
    // `PlayerCheckAnimeLower` `0x0010c600` / `Chacter/anime.c:1463-1465`) and `clCollectCharaPosition`
    // (`0x001321d0`) Y step-halving).
    // Purely in-memory (independent of retail assets on disk).
    const EXPECTED_CHECKPOINTS: [u64; 3] = [
        0xbfa0_d1b5_9954_aaf3,
        0x5958_e6b3_f51a_67e9,
        0x7ec1_332b_6d17_498d,
    ];
    assert_eq!(
        run_a, EXPECTED_CHECKPOINTS,
        "Simulation replay checkpoint hash drifted! Got: [{:#018x}, {:#018x}, {:#018x}]",
        run_a[0], run_a[1], run_a[2]
    );
}
