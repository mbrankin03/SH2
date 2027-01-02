//! Unified game-wide runtime stage ambient & horror SFX coordinator (`EvSoundCallAfterLoad` +
//! `EvAllTimeFunc` across all 58 retail stages).
//!
//! Pure simulation logic with zero `kira`, `sh2-audio`, `wgpu`, or `winit` dependencies
//! (`AGENTS.md` §1). Every SE ID, flag index, world coordinate (PS2 mm), and volume constant
//! is verified 1:1 against `sh2pc.exe` (`Stage_Data::sound_call_after_load_fn` & `all_time_fn`).

use crate::events::horror_triggers::{
    SpatialSoundCommand, StageEventDispatcher, StageHookContext, StageId,
};
use crate::events::{
    stage4_eval_sound_call_after_load, EventFlags, ForestAmbientState, Sh2Rng,
    STG4_FLAG_AMBIENT_MUTE, STG4_SE_AMBIENT_CROW, STG4_SE_AMBIENT_PASSER, STG4_SE_AMBIENT_RUSTLE,
    STG4_SE_FOREST_WIND,
};

use super::io::{CampaignEffects, StagePositionalSound};

// ============================================================================
// Verified Retail `EvSoundCallAfterLoad` Constants (`sh2pc.exe`)
// ============================================================================

/// PS2 `SeCallPos` flag `0x08` (`SE_FLAG_MANAGED_2D`: persistent looping managed ambient slot).
const SE_FLAG_MANAGED_2D: u32 = 0x08;
/// PS2 `SeCallPos` flag `0x0c` (`SE_FLAG_NO_DISTANCE | SE_FLAG_MANAGED_2D`).
const SE_FLAG_NO_DISTANCE_MANAGED_2D: u32 = 0x0c;
/// PS2 `SeCallPos` flag `0x02` (3D non-managed one-shot ambient emitter, e.g. Forest `0x9c86..0x9c88`).
const SE_FLAG_3D_ONESHOT: u32 = 0x02;

/// Stage 14 (`stg_town_west.c` `0x00593ac0`) ambient SE `0x4269` (`voice.afs[33]` / `sddata[359]`).
pub const SE_TOWN_WEST_AMBIENT: u32 = 0x4269;
/// Stage 14 (`0x00593acc` -> `0x008ddd28`) world anchor for `0x4269` in PS2 mm.
pub const TOWN_WEST_AMBIENT_POS_MM: [f32; 3] = [-70_640.0, -250.0, 61_850.0];
/// Stage 14 (`0x00593ac0`: `0x1f7a9f4 & 0x100`) flag `168` inhibiting `0x4269`.
pub const FLAG_TOWN_WEST_AMBIENT_MUTE: usize = 168;

/// Stage 22 (`stg_hospital_1fw_b.c` `0x0058be20`) & Stages 48–51 (`0x00440250`, `0x00440fd0`,
/// `0x0043f400`, `0x00574b70`) outdoor rain loop SE `0x4db8` (`voice.afs[13]`).
pub const SE_RAIN_AMBIENT: u32 = 0x4db8;
/// Stage 22 (`0x0058be25`) Hospital Otherworld Courtyard room ID (`0x49`).
pub const ROOM_HOSPITAL_1FW_B_COURTYARD: u16 = 0x49;
/// Stage 22 (`0x0058be2a`: `0x1f7a9f8 & 0x0100_0000`) flag `216` courtyard rain already heard.
pub const FLAG_HOSPITAL_COURTYARD_RAIN_SEEN: usize = 216;
/// Stage 22 (`0x0058c005`: `0x1f7a9f8 & 0x0040_0000`) flag `214` raised at `go_to_ura_b` frame
/// `> 430.0`, triggering Room `0x49` siren `0x2716` fade-out and rain SE `0x4db8` fade-in.
pub const FLAG_HOSPITAL_GO_TO_URA_B_DONE: usize = 214;
/// Stage 22 (`0x0058c054`) Brookhaven Otherworld transition siren SE `0x2716`.
pub const SE_HOSPITAL_SIREN: u32 = 0x2716;
/// Stage 22 `EvMain` (`sh2pc.exe` `0x0058c01a`, `0x0062bf7c` = `0.25f`): siren `0x2716` fade-out
/// rate per second once `flag(214)` is set in Room `0x49`.
pub const STG22_SIREN_FADE_OUT_RATE: f32 = 0.25;
/// Stage 22 `EvMain` (`sh2pc.exe` `0x0058c0ed`, `0x0069db64` = `0.4f`): siren `0x2716` fade-in
/// rate per second while `!flag(214)` in Room `0x49`.
pub const STG22_SIREN_FADE_IN_RATE: f32 = 0.4;
/// Stage 22 `EvMain` (`sh2pc.exe` `0x0058c066`, `0x20` = `32`): total rain SE / particle ramp steps
/// in Room `0x49` (`hp170`).
pub const STG22_COURTYARD_RAIN_STEPS: u8 = 32;
/// Stage 22 `EvMain` (`sh2pc.exe` `0x0058c077`, `0x0062fe1c` = `0.5f`): seconds between rain ramp
/// increments in Room `0x49` (`hp170`).
pub const STG22_COURTYARD_RAIN_STEP_SECS: f32 = 0.5;
/// Stage 22 `EvMain` (`sh2pc.exe` `0x0058c08e`, `0x006a7944` = `0.03125f` = `1/32`): rain SE
/// `0x4db8` volume increment per ramp step in Room `0x49`.
pub const STG22_COURTYARD_RAIN_VOL_STEP: f32 = 0.031_25;
/// Stages 48–51 (`0x00440250`: `0x1f7aa1c & 0x0200_0000`) flag `505` inhibiting ending rain loop.
pub const FLAG_ENDING_RAIN_MUTE: usize = 505;

/// Stage 34 (`stg_labyrinth_w.c` `0x00582d10`) Room `0x88` ambient SE `0x465a` (`voice.afs[22]`).
pub const SE_LAB_W_ROOM88_AMBIENT: u32 = 0x465a;
/// Stage 34 (`0x00582d1e` -> `0x008d16f8`) world anchor for `0x465a` in PS2 mm.
pub const LAB_W_ROOM88_AMBIENT_POS_MM: [f32; 3] = [20_000.0, -2_500.0, -100_000.0];
/// Stage 34 (`stg_labyrinth_w.c` `0x00582d36`) Room `0x87` ambient SE `0x42cb` (`sddata[416]`).
pub const SE_LAB_W_ROOM87_AMBIENT: u32 = 0x42cb;
/// Stage 34 (`0x00582d48` -> `0x008d1708`) world anchor for `0x42cb` in PS2 mm.
pub const LAB_W_ROOM87_AMBIENT_POS_MM: [f32; 3] = [19_656.1, -602.5, -25_420.5];
/// Stage 34 (`0x00582d3d`: `0x1f7aa08 & 0x80`) flag `327` enabling Room `0x87` SE `0x42cb`.
pub const FLAG_LAB_W_ROOM87_AMBIENT: usize = 327;

/// Stage 38 (`stg_boat.c` `0x0057e670`) Toluca Lake ambient loop SE `0x3cf0` (`voice.afs[30]`).
pub const SE_BOAT_LAKE_AMBIENT: u32 = 0x3cf0;

/// Stage 39 (`stg_hotel_1f_f.c` `0x0057d8e0`) Hotel 1F Rooms `0xa7`/`0xa9` ambient SE `0x44c6`
/// (`voice.afs[14]` / `sddata[350]`).
pub const SE_HOTEL_1F_AMBIENT: u32 = 0x44c6;
/// Stage 39 Room `0xa7` (`0x0057d8ee` -> `0x008cc6e8`) world anchor for `0x44c6` in PS2 mm.
pub const HOTEL_1F_ROOM_A7_AMBIENT_POS_MM: [f32; 3] = [-100_000.0, -500.0, -60_500.0];
/// Stage 39 Room `0xa9` (`0x0057d90f` -> `0x008cc6f8`) world anchor for `0x44c6` in PS2 mm.
pub const HOTEL_1F_ROOM_A9_AMBIENT_POS_MM: [f32; 3] = [-58_009.996, -500.0, -63_187.5];
/// Stage 39 Room `0xa9` (`0x0057d914`: `0x3e4ccccd` = `0.2f`) base volume for `0x44c6`.
pub const HOTEL_1F_ROOM_A9_AMBIENT_VOL: f32 = 0.2;

/// Persistent BSS state for Stage 22 Room `0x49` (`hp170`) `EvMain` (`sh2pc.exe` `0x0058c005..0x0058c130`).
#[derive(Debug, Clone, Default)]
pub struct Stage22CourtyardAudioState {
    /// Siren `0x2716` volume (`DAT_01d838a8`, `[0.0, 1.0]`).
    pub siren_vol: f32,
    /// Number of rain ramp steps completed (`DAT_01d838a4`, `0..=32`).
    pub rain_steps: u8,
    /// Elapsed seconds toward the next `0.5s` (`0x0062fe1c`) rain step.
    pub rain_timer_secs: f32,
}

/// Unified runtime coordinator for `EvSoundCallAfterLoad` and `EvAllTimeFunc` stage ambient
/// & horror SFX across all 58 stages (`CampaignOrchestrator::stage_audio`).
#[derive(Debug, Clone, Default)]
pub struct StageAudioCoordinator {
    /// Currently initialized stage ID (`None` before first stage load or after reset).
    pub active_stage_id: Option<u16>,
    /// Currently initialized numeric room ID (`RoomName` / `room_id_from_stage_code`).
    pub active_room_id: Option<u16>,
    /// Persistent BSS state for Stage 4 (`stg_forest.c` `0x0059fcf0`).
    pub forest: ForestAmbientState,
    /// Persistent BSS state for Stage 22 Room `0x49` (`hp170`, `0x0058c005`).
    pub stg22_courtyard: Stage22CourtyardAudioState,
}

impl StageAudioCoordinator {
    /// Creates a fresh coordinator with no active stage.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Resets tracked stage/room state (e.g. on New Game or returning to the Title Screen).
    pub fn reset(&mut self) {
        self.active_stage_id = None;
        self.active_room_id = None;
        self.forest = ForestAmbientState::default();
        self.stg22_courtyard = Stage22CourtyardAudioState::default();
    }

    /// Evaluates `EvSoundCallAfterLoad` (`Stage_Data::sound_call_after_load_fn`) whenever a stage
    /// or room finishes loading. If transitioning from a previous stage/room, marks
    /// `effects.stop_all_stage_ambient_se = true` so previous looping 2D & 3D ambient SEs fade out.
    pub fn on_stage_or_room_enter(
        &mut self,
        stage_id: u16,
        room_id: u16,
        flags: &mut EventFlags,
        horror_triggers: &mut StageEventDispatcher,
        rng: &mut Sh2Rng,
        effects: &mut CampaignEffects,
    ) {
        let prev = (self.active_stage_id, self.active_room_id);
        let next = (Some(stage_id), Some(room_id));
        if prev != next && self.active_stage_id.is_some() {
            effects.stop_all_stage_ambient_se = true;
        }
        self.active_stage_id = Some(stage_id);
        self.active_room_id = Some(room_id);

        match stage_id {
            // Stage 4 (`stg_forest.c` `0x0059fc70..0x0059fce3`):
            // Wind loop `0x2742` (`pos = NULL`, initial vol `0.0`, modulated by `EvAllTime`) and
            // NG+ chainsaw idle loop `0x4268` at `STG4_CHAINSAW_SE_POS`.
            4 => {
                self.forest = ForestAmbientState::init_from_rng(rng);
                let (se_2d, se_pos) = stage4_eval_sound_call_after_load(flags);
                for se_id in se_2d {
                    let initial_vol = if se_id == STG4_SE_FOREST_WIND {
                        0.0
                    } else {
                        1.0
                    };
                    effects.looping_se_starts.push((se_id, initial_vol));
                }
                for (se_id, pos) in se_pos {
                    effects.stage_positional_sounds.push(StagePositionalSound {
                        se_id,
                        pos: Some(pos),
                        volume: 1.0,
                        flags: SE_FLAG_MANAGED_2D,
                    });
                }
            }
            // Stages 6..=13, 28, 31..=33 (`StageEventDispatcher::on_sound_call_after_load`):
            // ApartE1f `0x3e90` (`0x0059cfe0`), ApartE2f `0x3e80` (`0x0059ba80`), etc.
            6..=13 | 28 | 31..=33 => {
                if let Some(sid) = StageId::from_raw(stage_id as u8) {
                    let out = horror_triggers.on_sound_call_after_load(sid, room_id as u8, flags);
                    emit_spatial_sound_commands(&out.sounds, effects);
                }
            }
            // Stage 14 (`stg_town_west.c` `0x00593ac0`): `0x4269` at `0x008ddd28` when `!flag(168)`.
            14 if !flags.get(FLAG_TOWN_WEST_AMBIENT_MUTE) => {
                effects.stage_positional_sounds.push(StagePositionalSound {
                    se_id: SE_TOWN_WEST_AMBIENT,
                    pos: Some(TOWN_WEST_AMBIENT_POS_MM),
                    volume: 1.0,
                    flags: SE_FLAG_MANAGED_2D,
                });
            }
            // Stage 22 (`stg_hospital_1fw_b.c` `0x0058be20`): Room `0x49` courtyard rain `0x4db8`.
            22 if room_id == ROOM_HOSPITAL_1FW_B_COURTYARD => {
                let vol = if flags.get(FLAG_HOSPITAL_COURTYARD_RAIN_SEEN) {
                    self.stg22_courtyard = Stage22CourtyardAudioState {
                        siren_vol: 0.0,
                        rain_steps: STG22_COURTYARD_RAIN_STEPS,
                        rain_timer_secs: 0.0,
                    };
                    1.0
                } else {
                    flags.set(FLAG_HOSPITAL_COURTYARD_RAIN_SEEN, true);
                    self.stg22_courtyard = Stage22CourtyardAudioState {
                        siren_vol: 1.0,
                        rain_steps: 0,
                        rain_timer_secs: 0.0,
                    };
                    0.0
                };
                effects.looping_se_starts.push((SE_RAIN_AMBIENT, vol));
            }
            // Stage 34 (`stg_labyrinth_w.c` `0x00582d10`): Room `0x88` `0x465a` & Room `0x87` `0x42cb`.
            34 => {
                if room_id == 0x88 {
                    effects.stage_positional_sounds.push(StagePositionalSound {
                        se_id: SE_LAB_W_ROOM88_AMBIENT,
                        pos: Some(LAB_W_ROOM88_AMBIENT_POS_MM),
                        volume: 1.0,
                        flags: SE_FLAG_MANAGED_2D,
                    });
                } else if room_id == 0x87 && flags.get(FLAG_LAB_W_ROOM87_AMBIENT) {
                    effects.stage_positional_sounds.push(StagePositionalSound {
                        se_id: SE_LAB_W_ROOM87_AMBIENT,
                        pos: Some(LAB_W_ROOM87_AMBIENT_POS_MM),
                        volume: 1.0,
                        flags: SE_FLAG_MANAGED_2D,
                    });
                }
            }
            // Stage 38 (`stg_boat.c` `0x0057e670`): Toluca Lake ambient loop `0x3cf0` routed
            // through `SePoolManager::slots_2d` (`pos = None`, `flags = 0x0c`) so retail
            // `Se2dManager` (`FUN_00516b90` `0x00516b90` lines 5066–5082) applies the
            // `player_pos.z >= -10000.0` spatial override and pause/demo ducking.
            38 => {
                effects.stage_positional_sounds.push(StagePositionalSound {
                    se_id: SE_BOAT_LAKE_AMBIENT,
                    pos: None,
                    volume: 1.0,
                    flags: SE_FLAG_NO_DISTANCE_MANAGED_2D,
                });
            }
            // Stage 40 (`stg_hotel_1f_f.c` `0x0057d8e0`, `Hotel1fNormal`): Room `0xa7` & `0xa9` ambient `0x44c6`.
            40 => {
                if room_id == 0xa7 {
                    effects.stage_positional_sounds.push(StagePositionalSound {
                        se_id: SE_HOTEL_1F_AMBIENT,
                        pos: Some(HOTEL_1F_ROOM_A7_AMBIENT_POS_MM),
                        volume: 1.0,
                        flags: SE_FLAG_NO_DISTANCE_MANAGED_2D,
                    });
                } else if room_id == 0xa9 {
                    effects.stage_positional_sounds.push(StagePositionalSound {
                        se_id: SE_HOTEL_1F_AMBIENT,
                        pos: Some(HOTEL_1F_ROOM_A9_AMBIENT_POS_MM),
                        volume: HOTEL_1F_ROOM_A9_AMBIENT_VOL,
                        flags: SE_FLAG_MANAGED_2D,
                    });
                }
            }
            // Stages 48–51 (`0x00440250`, `0x00440fd0`, `0x0043f400`, `0x00574b70`):
            // Ending rain loop `0x4db8` when `!flag(505)`.
            48..=51 if !flags.get(FLAG_ENDING_RAIN_MUTE) => {
                effects.looping_se_starts.push((SE_RAIN_AMBIENT, 1.0));
            }
            _ => {}
        }
    }

    /// Evaluates per-frame `EvAllTimeFunc` ambient & horror SFX for the active stage and room,
    /// returning the full [`StageAllTimeOutcome`] (camera override, dynamic collision commands,
    /// and `.map` model state overrides) so none of `StageEventDispatcher`'s outputs are dropped.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_all_time_full(
        &mut self,
        stage_id: u16,
        room_id: u16,
        player_pos: [f32; 3],
        player_yaw: f32,
        player_speed: f32,
        dt: f32,
        demo_active: bool,
        active_sounds: &[u32],
        flags: &mut EventFlags,
        horror_triggers: &mut StageEventDispatcher,
        rng: &mut Sh2Rng,
        effects: &mut CampaignEffects,
    ) -> StageAllTimeOutcome {
        let mut outcome = StageAllTimeOutcome::default();
        if self.active_stage_id != Some(stage_id) || self.active_room_id != Some(room_id) {
            self.on_stage_or_room_enter(stage_id, room_id, flags, horror_triggers, rng, effects);
        }

        if dt <= 0.0 {
            return outcome;
        }

        match stage_id {
            // Stage 4 (`stg_forest.c` `0x0059fcf0..0x005a025a`):
            // Wind gust oscillator (`0x2742`), distant crow (`0x9c88`), behind-James rustle
            // (`0x9c86`), and distant passing footsteps (`0x9c87`).
            4 => {
                self.forest.sync_active_sounds(
                    active_sounds.contains(&STG4_SE_AMBIENT_CROW),
                    active_sounds.contains(&STG4_SE_AMBIENT_RUSTLE),
                    active_sounds.contains(&STG4_SE_AMBIENT_PASSER),
                );
                let out = self.forest.tick_all_time(
                    player_pos,
                    player_yaw,
                    player_speed,
                    dt,
                    demo_active,
                    flags,
                    rng,
                );
                if flags.get(STG4_FLAG_AMBIENT_MUTE) {
                    effects.stop_sound_effects.push(STG4_SE_FOREST_WIND);
                } else if let Some(vol) = out.wind_volume {
                    effects.looping_se_volumes.push((STG4_SE_FOREST_WIND, vol));
                }
                for (se_id, pos) in out.spawned_positional_se {
                    effects.stage_positional_sounds.push(StagePositionalSound {
                        se_id,
                        pos: Some(pos),
                        volume: 1.0,
                        flags: SE_FLAG_3D_ONESHOT,
                    });
                }
                for (se_id, pos) in out.updated_positional_se {
                    effects
                        .updated_positional_sounds
                        .push(StagePositionalSound {
                            se_id,
                            pos: Some(pos),
                            volume: 1.0,
                            flags: SE_FLAG_3D_ONESHOT,
                        });
                }
                effects.stop_sound_effects.extend(out.stopped_se);
            }
            // Stages 6..=13, 28, 31..=33 (`StageEventDispatcher::on_all_time`):
            // Apartments Room 209 whisper (`0x9c70`), Room 205 TV (`0x3e80`), 3F footsteps
            // (`0x9c51`), Staircase drain (`0x2716`), Historical Society (`0x9c73`, `0x4982`),
            // Toluca Prison (`0x427d`, `0x4682`).
            6..=13 | 28 | 31..=33 => {
                if let Some(sid) = StageId::from_raw(stage_id as u8) {
                    let mut active_arr = [0u32; 4];
                    for (dst, &src) in active_arr.iter_mut().zip(active_sounds.iter()) {
                        *dst = src;
                    }
                    let ctx = StageHookContext {
                        stage: sid,
                        room_id: room_id as u8,
                        dt,
                        player_pos,
                        player_rot_y: player_yaw,
                        active_sounds: active_arr,
                    };
                    let out = horror_triggers.on_all_time(&ctx, flags, rng);
                    emit_spatial_sound_commands(&out.sounds, effects);
                    outcome.camera_override = out.camera_override;
                    outcome.collision_commands = out.collision_commands;
                    outcome.model_states = out.model_states;
                }
            }
            // Stage 22 (`stg_hospital_1fw_b.c` `EvMain` `0x0058c005..0x0058c130`):
            // Room `0x49` (`hp170`) siren `0x2716` fade-out and rain SE `0x4db8` fade-in once
            // `flag(214)` is set at `go_to_ura_b` frame `> 430.0`.
            22 if room_id == ROOM_HOSPITAL_1FW_B_COURTYARD => {
                let st = &mut self.stg22_courtyard;
                if flags.get(FLAG_HOSPITAL_GO_TO_URA_B_DONE) {
                    if st.siren_vol > 0.0 {
                        st.siren_vol = (st.siren_vol - dt * STG22_SIREN_FADE_OUT_RATE).max(0.0);
                        effects
                            .looping_se_volumes
                            .push((SE_HOSPITAL_SIREN, st.siren_vol));
                        if st.siren_vol == 0.0 {
                            effects.stop_sound_effects.push(SE_HOSPITAL_SIREN);
                        }
                    }
                    if st.rain_steps < STG22_COURTYARD_RAIN_STEPS {
                        st.rain_timer_secs += dt;
                        while st.rain_steps < STG22_COURTYARD_RAIN_STEPS
                            && st.rain_timer_secs >= STG22_COURTYARD_RAIN_STEP_SECS
                        {
                            st.rain_timer_secs -= STG22_COURTYARD_RAIN_STEP_SECS;
                            let vol = (f32::from(st.rain_steps) * STG22_COURTYARD_RAIN_VOL_STEP)
                                .clamp(0.0, 1.0);
                            st.rain_steps += 1;
                            let target_vol = if st.rain_steps >= STG22_COURTYARD_RAIN_STEPS {
                                1.0
                            } else {
                                vol
                            };
                            effects
                                .looping_se_volumes
                                .push((SE_RAIN_AMBIENT, target_vol));
                        }
                    }
                } else {
                    st.siren_vol = (st.siren_vol + dt * STG22_SIREN_FADE_IN_RATE).min(1.0);
                    effects
                        .looping_se_volumes
                        .push((SE_HOSPITAL_SIREN, st.siren_vol));
                }
            }
            _ => {}
        }
        outcome
    }

    /// Evaluates per-frame `EvAllTimeFunc` ambient & horror SFX for the active stage and room.
    ///
    /// Convenience wrapper over [`Self::tick_all_time_full`] returning only `camera_override`.
    #[allow(clippy::too_many_arguments)]
    pub fn tick_all_time(
        &mut self,
        stage_id: u16,
        room_id: u16,
        player_pos: [f32; 3],
        player_yaw: f32,
        player_speed: f32,
        dt: f32,
        demo_active: bool,
        active_sounds: &[u32],
        flags: &mut EventFlags,
        horror_triggers: &mut StageEventDispatcher,
        rng: &mut Sh2Rng,
        effects: &mut CampaignEffects,
    ) -> Option<crate::events::CameraOverrideCommand> {
        self.tick_all_time_full(
            stage_id,
            room_id,
            player_pos,
            player_yaw,
            player_speed,
            dt,
            demo_active,
            active_sounds,
            flags,
            horror_triggers,
            rng,
            effects,
        )
        .camera_override
    }
}

/// Non-audio per-frame side-effect commands returned by [`StageAudioCoordinator::tick_all_time_full`].
#[derive(Debug, Clone, Default)]
pub struct StageAllTimeOutcome {
    /// Optional scripted camera lock/release (`Event_CamSet` / `vcReleaseLockCam`).
    pub camera_override: Option<crate::events::CameraOverrideCommand>,
    /// Dynamic collision wall/floor activation commands (`clChangeActWall` / `clChangeActFloor`).
    pub collision_commands: Vec<crate::events::horror_triggers::CollisionWallCommand>,
    /// Stage `.map` model state overrides (`EvDispControlModelEntry` `0x004a2f10`).
    pub model_states: Vec<crate::events::horror_triggers::ModelStateCommand>,
}

/// Translates [`SpatialSoundCommand`]s from [`StageEventDispatcher`] into [`CampaignEffects`].
fn emit_spatial_sound_commands(commands: &[SpatialSoundCommand], effects: &mut CampaignEffects) {
    for &cmd in commands {
        match cmd {
            SpatialSoundCommand::CallPos {
                se_id,
                volume,
                pos,
                channel,
            } => {
                effects.stage_positional_sounds.push(StagePositionalSound {
                    se_id,
                    pos: Some(pos),
                    volume,
                    flags: u32::from(channel),
                });
            }
            SpatialSoundCommand::PosMove { se_id, volume, pos } => {
                effects
                    .updated_positional_sounds
                    .push(StagePositionalSound {
                        se_id,
                        pos: Some(pos),
                        volume,
                        flags: 0,
                    });
            }
            SpatialSoundCommand::PosSet {
                se_id,
                volume,
                pos,
                channel,
            } => {
                effects
                    .updated_positional_sounds
                    .push(StagePositionalSound {
                        se_id,
                        pos: Some(pos),
                        volume,
                        flags: u32::from(channel),
                    });
            }
            SpatialSoundCommand::SetVolume { se_id, volume } => {
                effects.looping_se_volumes.push((se_id, volume));
            }
            SpatialSoundCommand::Call2D { se_id, .. } => {
                effects.sound_effects.push(se_id);
            }
            SpatialSoundCommand::Stop { se_id } => {
                effects.stop_sound_effects.push(se_id);
            }
        }
    }
}

#[cfg(test)]
mod tests;
