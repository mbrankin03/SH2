//! Deterministic 60 Hz input-replay hash parity test (`SH2` CI parity guardrail).
//!
//! Drives a fixed 360-tick (6-second) scripted sequence through `SimulationCore`,
//! `CampaignOrchestrator`, and `Sh2Rng` across `er01` -> `ob01` -> `wp01`, verifying:
//! 1. Bit-for-bit determinism across repeated fresh runs.
//! 2. Exact checkpoint state-hash stability (quantized to 0.01 mm / 0.0001 rad so
//!    x86_64 Linux/Windows libm ULP differences cannot cause false flakes, while
//!    any real drift in locomotion, turning, camera, RNG, or stage transitions
//!    breaks the hash immediately).

use sh2_core::campaign::{
    CampaignOrchestrator, CampaignPhase, CampaignTickInput, MAIN_SCENARIO_START_STAGE,
};
use sh2_core::config::{ActionDifficulty, OutdoorStreamingMode, RiddleDifficulty};
use sh2_core::events::StageTransitionCommand;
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

fn hash_sim_state(sim: &SimulationCore, orch: &CampaignOrchestrator) -> u64 {
    let mut h = FNV1A_OFFSET_BASIS;
    h = fnv1a_u64(h, sim.tick_counter);
    h = fnv1a_u64(h, u64::from(sim.scenario.current_stage));
    for b in sim.scenario.current_room.as_bytes() {
        h = fnv1a_u64(h, u64::from(*b));
    }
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
    // Deterministic fog clock (0.001 s resolution) & orchestrator play time.
    h = fnv1a_quantized(h, sim.deterministic_fog_time(0.0), 1_000.0);
    h = fnv1a_u64(h, (orch.play_time_secs * 1_000.0).round() as u64);
    h
}

fn drive_connect(orch: &mut CampaignOrchestrator, sim: &mut SimulationCore) {
    let input = CampaignTickInput {
        prefer_sh2ee: true,
        ..CampaignTickInput::default()
    };
    for _ in 0..96 {
        let eff = orch.step(sim, &input, 1.0 / 60.0);
        if eff.load_room.is_some() {
            orch.notify_room_assets_loaded();
        }
        if !matches!(
            orch.phase,
            CampaignPhase::Prologue { .. }
                | CampaignPhase::RoomLoading { .. }
                | CampaignPhase::DoorTransition { .. }
        ) {
            break;
        }
    }
}

fn run_scripted_replay() -> [u64; 3] {
    let mut sim = SimulationCore::new(ScenarioKind::LetterFromSilentHeaven);
    let mut orch = CampaignOrchestrator::new_game(
        ScenarioKind::LetterFromSilentHeaven,
        ActionDifficulty::Normal,
        RiddleDifficulty::Normal,
        OutdoorStreamingMode::ClassicPs2LoadBg2x2,
        true,
    );

    // Boot into Stage 2 (`er01`), finish intro FMV + first_toilet cutscene.
    drive_connect(&mut orch, &mut sim);
    assert_eq!(sim.scenario.current_stage, MAIN_SCENARIO_START_STAGE);
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            fmv_finished: true,
            prefer_sh2ee: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    let _ = orch.step(
        &mut sim,
        &CampaignTickInput {
            drama_demo_finished: true,
            prefer_sh2ee: true,
            ..CampaignTickInput::default()
        },
        1.0 / 60.0,
    );
    assert_eq!(orch.phase, CampaignPhase::ActiveGameplay);

    let tick_input = CampaignTickInput {
        prefer_sh2ee: true,
        ..CampaignTickInput::default()
    };

    // Segment 1 (ticks 0..120 in er01): walk forward, turn left, then run.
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
        let _ = orch.step(&mut sim, &tick_input, 1.0 / 60.0);
    }
    let cp1 = hash_sim_state(&sim, &orch);

    // Segment 2 (ticks 120..240 in ob01): transition to Stage 3, quick-turn + walk right.
    sim.input.clear_host_keyboard_state();
    orch.request_transition(
        sim.scenario.current_stage,
        StageTransitionCommand {
            dest_stage: 3,
            dest_pos: [0.0, 0.0, 0.0],
            dest_rot_y: 0.0,
            is_connected_stage: true,
            stage_change_mode: 0,
            observation_mode: false,
        },
        Some("ob01".to_string()),
    );
    drive_connect(&mut orch, &mut sim);
    assert_eq!(sim.scenario.current_stage, 3);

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
        let _ = orch.step(&mut sim, &tick_input, 1.0 / 60.0);
    }
    let cp2 = hash_sim_state(&sim, &orch);

    // Segment 3 (ticks 240..360 in wp01): transition to Stage 4, sprint forward.
    sim.input.clear_host_keyboard_state();
    orch.request_transition(
        sim.scenario.current_stage,
        StageTransitionCommand {
            dest_stage: 4,
            dest_pos: [1000.0, 0.0, -3000.0],
            dest_rot_y: 0.5,
            is_connected_stage: true,
            stage_change_mode: 0,
            observation_mode: false,
        },
        Some("wp01".to_string()),
    );
    drive_connect(&mut orch, &mut sim);
    assert_eq!(sim.scenario.current_stage, 4);

    for tick in 0..120u32 {
        let steer = if tick < 60 { 0.25 } else { -0.25 };
        sim.input
            .set_host_keyboard_state(steer, 1.0, 0.0, 0.0, true, false);
        sim.tick();
        let _ = orch.step(&mut sim, &tick_input, 1.0 / 60.0);
    }
    let cp3 = hash_sim_state(&sim, &orch);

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

    // Golden checkpoint hashes pinned for the current 1:1 PS2 simulation parity baseline.
    // If an intentional physics/camera/campaign parity fix changes these, update the
    // expected constants below and explain the delta in the PR description.
    const EXPECTED_CHECKPOINTS: [u64; 3] = [
        0xf6c8_056c_2006_8eca,
        0xb124_885d_84c1_d6e9,
        0xd86c_d78f_b302_e99b,
    ];
    assert_eq!(
        run_a, EXPECTED_CHECKPOINTS,
        "Simulation replay checkpoint hash drifted! Got: [{:#018x}, {:#018x}, {:#018x}]",
        run_a[0], run_a[1], run_a[2]
    );
}
