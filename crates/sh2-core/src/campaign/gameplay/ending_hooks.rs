//! Ending telemetry, Stage 44 Room `0xba` Mary hallway monologue (`sh2pc.exe` `0x005767e0`),
//! and `ClearDataRecordEnding` (`sh2pc.exe` `0x0048d330`) bit-to-stage mapping helpers extracted
//! from `campaign/gameplay/active.rs` (`AGENTS.md` §2).

use crate::campaign::io::{AmbientVoiceStream, CampaignEffects, CampaignTickInput};
use crate::campaign::room_name;
use crate::endings::{
    MaryCorridorMonologueState, FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE,
    FLAG_MARY_HALLWAY_MONOLOGUE_STARTED, MARY_CORRIDOR_SUBTITLE_MSG_START,
    MARY_CORRIDOR_SUBTITLE_WINDOWS, MARY_CORRIDOR_VOICE_AFS_INDEX, SE_MARY_CORRIDOR_MONOLOGUE,
};
use crate::simulation::SimulationCore;

/// Advances per-frame ending telemetry (`EndingPointTracker`) during `ActiveGameplay` and returns
/// the resolved numeric room ID for the player's current position:
/// - `sh2pc.exe` `0x0048eccb..0x0048ed1a`: low-HP urgency (`< 0.5` HP ratio)
/// - `sh2pc.exe` `0x0048ed1e..0x0048ed8c`: Maria escort proximity & bump count (`flag 15`)
/// - `sh2pc.exe` `0x005767e0` (`stg_hotel_1f_b` `EvAllTime` Stage 44 Room `0xba`): Mary's hallway
///   monologue — sets `flag 623` (`0x0057684b`) and emits [`AmbientVoiceStream`] (`voice.afs[120]`,
///   `0xead8`, `msg_id = 17`) when entering `Playing`, and sets `flag 624` (`0x00576807`) at
///   `>= 2400.0` 30 Hz frames.
pub(super) fn tick_ending_telemetry_and_room(
    sim: &mut SimulationCore,
    input: &CampaignTickInput,
    dt_sec: f32,
    effects: &mut CampaignEffects,
) -> u16 {
    sim.scenario
        .ending_tracker
        .tick_low_hp(sim.scenario.health, sim.scenario.max_health, dt_sec);
    if sim.scenario.flags.get(15) {
        if let Some(dist_mm) = input.maria_distance_mm {
            sim.scenario
                .ending_tracker
                .tick_maria_escort(dist_mm, input.maria_bumped, dt_sec);
        }
    }
    let mut numeric_room = room_name::room_name_for_stage_pos(
        sim.scenario.current_stage,
        sim.scenario.player_position.to_array(),
    );
    if numeric_room == 0 {
        numeric_room = crate::fog::room_id_from_stage_code(&sim.scenario.current_room) as u16;
    }
    let prev_monologue = sim.scenario.ending_tracker.corridor_monologue;
    let completed = sim
        .scenario
        .ending_tracker
        .tick_mary_corridor_monologue(numeric_room, dt_sec);
    let next_monologue = sim.scenario.ending_tracker.corridor_monologue;
    if !matches!(prev_monologue, MaryCorridorMonologueState::Playing { .. })
        && matches!(next_monologue, MaryCorridorMonologueState::Playing { .. })
    {
        sim.scenario
            .flags
            .set(FLAG_MARY_HALLWAY_MONOLOGUE_STARTED, true);
        effects.ambient_voice_stream = Some(AmbientVoiceStream {
            voice_afs_index: MARY_CORRIDOR_VOICE_AFS_INDEX,
            se_id: SE_MARY_CORRIDOR_MONOLOGUE,
            stage_id: 44,
            msg_start: MARY_CORRIDOR_SUBTITLE_MSG_START,
            subtitle_windows: &MARY_CORRIDOR_SUBTITLE_WINDOWS,
        });
    } else if matches!(prev_monologue, MaryCorridorMonologueState::Playing { .. })
        && matches!(next_monologue, MaryCorridorMonologueState::SkippedEarly)
    {
        effects.stop_ambient_voice = true;
    }
    if completed {
        sim.scenario
            .flags
            .set(FLAG_MARY_HALLWAY_MONOLOGUE_COMPLETE, true);
    }
    numeric_room
}

/// Maps a retail `ClearDataRecordEnding` (`sh2pc.exe` `0x0048d330`) ending bit to its canonical
/// `CampaignPhase::EndingCredits` stage ID:
/// - `0x01` (`0x0059fa16`, Stage 4 `stage_forest`) -> `48` (Leave)
/// - `0x02` (`0x005a12a7`, Stage 3 #6 `stage_observation`) -> `49` (Maria)
/// - `0x04` (`0x0043f244`, Stage 50 #4 `stage_end_suicide`) -> `50` (In Water)
/// - `0x08` (`0x0057df72`, Stage 38 `stage_lake`) -> `51` (Rebirth)
/// - `0x10` (`0x005745c2`, Stage 52 #1 `stage_end_dog`) -> `52` (Dog)
/// - `0x20` (`0x00578ed6`, Stage 42 #5 `EvProgUfoMado`) -> `42` (UFO)
/// - `0x40` (`0x00573b8d`, Stage 54 `stage_wish_end`) -> `54` (Born from a Wish)
#[must_use]
pub const fn ending_stage_for_clear_bit(ending_bit: u8, fallback_stage: u16) -> u16 {
    match ending_bit {
        0x01 => 48,
        0x02 => 49,
        0x04 => 50,
        0x08 => 51,
        0x10 => 52,
        0x20 => 42,
        0x40 => 54,
        _ => fallback_stage,
    }
}
