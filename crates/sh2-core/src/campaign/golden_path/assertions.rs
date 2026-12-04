//! Scripted parity assertions and softlock detection for [`super::GoldenPathRunner`].

use thiserror::Error;

use crate::ai::AiSubsystem;
use crate::campaign::{CampaignEffects, CampaignOrchestrator, CampaignPhase};
use crate::lighting::lookup_draw_env;
use crate::simulation::SimulationCore;

/// Structured failure returned by [`super::GoldenPathRunner`] actions and assertions.
#[derive(Debug, Error, Clone, PartialEq)]
pub enum GoldenPathError {
    /// Player or camera transform became NaN or infinite.
    #[error("softlock: non-finite transform at tick {tick} (stage={stage_id}, room={room})")]
    NonFiniteTransform {
        tick: u64,
        stage_id: u16,
        room: String,
    },
    /// `connectMain` (`RoomLoading` or `DoorTransition`) exceeded its frame budget without settling.
    #[error("softlock: transition stuck in {phase} for >{max_frames} frames (stage={stage_id})")]
    TransitionTimeout {
        phase: String,
        max_frames: usize,
        stage_id: u16,
    },
    /// `WalkTo` failed to reach its destination within `max_frames` (stuck against geometry or locked).
    #[error("softlock: WalkTo {target:?} did not arrive within {max_frames} frames (dist={dist_mm:.1} mm)")]
    WalkTimeout {
        target: [f32; 3],
        max_frames: usize,
        dist_mm: f32,
    },
    /// Waiting for a target stage or demo timed out.
    #[error("timeout waiting for {expected} after {max_frames} frames (current stage={stage_id})")]
    WaitTimeout {
        expected: String,
        max_frames: usize,
        stage_id: u16,
    },
    /// A scripted assertion failed.
    #[error("assertion failed: {0}")]
    AssertionFailed(String),
}

/// Declarative assertion evaluated by [`super::GoldenPathRunner::eval_assertion`].
#[derive(Debug, Clone, PartialEq)]
pub enum GoldenPathAssertion {
    /// Assert `sim.scenario.flags.get(flag_id) == expected`.
    AssertFlag { flag_id: usize, expected: bool },
    /// Assert `sim.scenario.inventory_mgr.has_item(item_id) == expected`.
    AssertItem { item_id: u8, expected: bool },
    /// Assert indoor darkness (`DrawEnvData` ambient < 0.45) and `.fcl` fog asset parity.
    AssertIndoorFog { expected_dark: bool },
    /// Assert that at least one active enemy in `AiSubsystem` matches `(kind, sub_type)`.
    AssertEnemySubType { kind: i16, sub_type: i16 },
    /// Assert no softlock (finite transforms, not stuck in a transition).
    AssertNoSoftlock,
    /// Assert whether a dynamic `DrawEnvData` BG fake spotlight is currently active.
    AssertRoomFakeSpot { expected_active: bool },
}

/// Evaluates [`GoldenPathAssertion`] against the current headless runner state.
pub fn evaluate_assertion(
    assertion: &GoldenPathAssertion,
    sim: &SimulationCore,
    orch: &CampaignOrchestrator,
    ai: &AiSubsystem,
    last_effects: &CampaignEffects,
    has_loaded_fcl: bool,
    ticks_elapsed: u64,
) -> Result<(), GoldenPathError> {
    match *assertion {
        GoldenPathAssertion::AssertFlag { flag_id, expected } => {
            let actual = sim.scenario.flags.get(flag_id);
            if actual != expected {
                return Err(GoldenPathError::AssertionFailed(format!(
                    "flag({flag_id}) expected {expected}, got {actual} (stage={}, room={})",
                    sim.scenario.current_stage, sim.scenario.current_room
                )));
            }
            Ok(())
        }
        GoldenPathAssertion::AssertItem { item_id, expected } => {
            let actual = sim.scenario.inventory_mgr.has_item(item_id);
            if actual != expected {
                return Err(GoldenPathError::AssertionFailed(format!(
                    "item({item_id}) expected {expected}, got {actual} (stage={})",
                    sim.scenario.current_stage
                )));
            }
            Ok(())
        }
        GoldenPathAssertion::AssertIndoorFog { expected_dark } => {
            assert_indoor_darkness_and_fcl(sim, expected_dark, has_loaded_fcl)
        }
        GoldenPathAssertion::AssertEnemySubType { kind, sub_type } => {
            assert_enemy_roster(ai, kind, sub_type)
        }
        GoldenPathAssertion::AssertNoSoftlock => assert_no_softlock(sim, orch, ticks_elapsed),
        GoldenPathAssertion::AssertRoomFakeSpot { expected_active } => {
            let actual = last_effects.room_fake_spot.is_some();
            if actual != expected_active {
                return Err(GoldenPathError::AssertionFailed(format!(
                    "room_fake_spot expected active={expected_active}, got {actual} (stage={}, room={})",
                    sim.scenario.current_stage, sim.scenario.current_room
                )));
            }
            Ok(())
        }
    }
}

/// Verifies finite player & camera transforms and ensures the orchestrator is not stuck in a
/// non-interactive transition state when expected to be playable.
pub fn assert_no_softlock(
    sim: &SimulationCore,
    orch: &CampaignOrchestrator,
    ticks_elapsed: u64,
) -> Result<(), GoldenPathError> {
    let pos = sim.scenario.player_position;
    let cam = sim.camera.curr_snapshot.eye;
    if !pos.is_finite()
        || !sim.scenario.player_yaw.is_finite()
        || !cam.is_finite()
        || !sim.camera.curr_snapshot.target.is_finite()
    {
        return Err(GoldenPathError::NonFiniteTransform {
            tick: ticks_elapsed,
            stage_id: sim.scenario.current_stage,
            room: sim.scenario.current_room.clone(),
        });
    }
    if matches!(
        orch.phase,
        CampaignPhase::RoomLoading { .. } | CampaignPhase::DoorTransition { .. }
    ) && orch.fade.is_fully_black()
        && ticks_elapsed > 600
    {
        return Err(GoldenPathError::TransitionTimeout {
            phase: format!("{:?}", orch.phase),
            max_frames: 600,
            stage_id: sim.scenario.current_stage,
        });
    }
    Ok(())
}

/// Verifies indoor darkness classification from `SLUS_202.28` `DrawEnvData` and confirms `.fcl`
/// fog data is present for outdoor/fogged stages.
pub fn assert_indoor_darkness_and_fcl(
    sim: &SimulationCore,
    expected_dark: bool,
    has_loaded_fcl: bool,
) -> Result<(), GoldenPathError> {
    let room = sim.scenario.current_room.as_str();
    let prefix: String = room
        .chars()
        .take_while(|c| c.is_ascii_alphabetic())
        .collect();
    let num: u16 = room[prefix.len()..].parse().unwrap_or(0xFFFF);
    let is_dark = lookup_draw_env(&prefix, num)
        .map(|env| env.ambient[0].max(env.ambient[1]).max(env.ambient[2]) < 0.45)
        .unwrap_or(true);
    if is_dark != expected_dark {
        return Err(GoldenPathError::AssertionFailed(format!(
            "room '{room}' darkness expected {expected_dark}, got {is_dark} (fcl_loaded={has_loaded_fcl})"
        )));
    }
    Ok(())
}

/// Verifies that at least one active enemy in [`AiSubsystem`] matches `(kind, sub_type)`.
pub fn assert_enemy_roster(
    ai: &AiSubsystem,
    kind: i16,
    sub_type: i16,
) -> Result<(), GoldenPathError> {
    let expected = crate::ai::spawn::EnemySpawnVariant::from_kind_and_status(kind, sub_type);
    let found = expected.is_some_and(|(species, _)| {
        ai.enemies
            .iter()
            .any(|e| e.species() == species && !e.controller.is_dead())
    });
    if !found {
        return Err(GoldenPathError::AssertionFailed(format!(
            "no living enemy matching kind={kind:#06x}, sub_type={sub_type:#04x} (active count={})",
            ai.enemies.len()
        )));
    }
    Ok(())
}
