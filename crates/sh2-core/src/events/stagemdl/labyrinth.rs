//! Labyrinth animated stage models (Stages `34`, `35`, `36`).
//!
//! Verified 1:1 against retail `sh2pc.exe`:
//! - **Stage 34 (`stg_labyrinth_w`)**:
//!   - Rotating Cube (`0x0522`, `cub.mdl`): `0x00582bd0..0x00582d0b` (`PI / 2` at `0x006a14e4`,
//!     bone `1`, alignment table `0x008d14d4`).
//!   - Elevator Gate (`0x0530`, `b_ell.mdl`): `0x00582d60..0x005832be` (bones `0` `-offset` and
//!     `1` `+offset`, descent to `-45600.0 mm`, sounds `0x4653..0x4656`, SH2:EE volume fix).
//!   - Spinning Fan (`0x0523`, `fan.mdl`): `0x0058383d..0x0058386a` (`rot.y += dt * PI`).
//! - **Stage 35 (`stg_labyrinth_e`, `ps97`)**:
//!   - Abstract Daddy 24-bone wall pistons (`0x051f`, `cda.mdl`): `0x005814a3..0x0058156b`.
//! - **Stage 36 (`stg_labyrinth_n`)**:
//!   - 6 Hanging Noose Ropes (`0x041c`, `b_rop.mdl`): `0x005801f0..0x00580244`
//!     (`pos.y = 155.5 mm` when `flag(355 + i)` set, else `0.0`).
//!   - Prisoner Cage (`0x043a`, `b_ori.mdl`): `0x00580347..0x00580374`
//!     (`pos.y -= 1000.0 mm` when `flag(367)` set).

use std::f32::consts::TAU;

use super::types::*;
use super::StageModelManager;

/// Deterministic 31-bit LCG matching retail `sh2pc.exe` `FUN_00448670` (`0x00448670`):
/// `imul ecx, ecx, 0x3e39b193; mov eax, 0x3039; sub eax, ecx; and eax, 0x7fffffff`
/// (`state * 0xc1c64e6d + 0x3039 & 0x7fffffff`, raw 31-bit value) and `FUN_00448690` (`0x00448690`).
#[inline]
fn next_rand_i(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(0xc1c6_4e6d).wrapping_add(0x3039) & 0x7fff_ffff;
    *state
}

#[inline]
fn next_rand_f(state: &mut u32) -> f32 {
    (next_rand_i(state) as f32) * (1.0 / 2_147_483_648.0)
}

impl StageModelManager {
    /// Applies Stage `Data::room_init_fn` (`sh2pc.exe` `0x00582a97..0x00582b66`) resets and
    /// post-arrival latches to stage-placed model state.
    ///
    /// For Stage 34 (`stage_labyrinth_w`) Room `0x78` (`ps66`):
    /// - Zeroes all 10 DWORD elevator globals (`0x01d835dc`, `0x01d835e4`,
    ///   `0x01d835f4..=0x01d83600` including `0x01d83600`, and `0x01d83610..=0x01d8361c`)
    ///   and clears companion room translations `0xb0043..=0xb0045` (`ps67..=ps69`) via
    ///   `FUN_0047d2f0`.
    /// - When `flag(314)` (`FLAG_LABYRINTH_ELEVATOR_OPEN`, `0x01f7aa04 & 0x04000000`) is set,
    ///   sets `flag(653)` (`FLAG_LABYRINTH_ELEVATOR_PAUSE`, `0x01f7aa30 |= 0x2000`),
    ///   `open_wait_secs = 2.0f` (`0x40000000`), `cabin_y_mm = -45600.0f` (`0xc7322000`), and
    ///   `gate_offset_mm = 450.0f` (`0x43e10000`).
    pub fn on_room_init(
        &mut self,
        stage_id: u16,
        room_id: u16,
        flags: &mut crate::events::EventFlags,
    ) {
        if stage_id == 34 && room_id == 0x78 {
            let el = &mut self.labyrinth_elevator;
            el.audio_speed_frame_mm = 0.0;
            el.accel_dist_mm = 0.0;
            el.shake_xz_mm = [0.0, 0.0];
            el.cabin_y_mm = 0.0;
            el.gate_offset_mm = 0.0;
            el.gate_velocity_mm_per_sec = 0.0;
            el.close_wait_secs = 0.0;
            el.open_wait_secs = 0.0;
            el.descending = false;
            el.audio_fade_secs = 0.0;
            if flags.get(FLAG_LABYRINTH_ELEVATOR_OPEN) {
                flags.set(FLAG_LABYRINTH_ELEVATOR_PAUSE, true);
                el.open_wait_secs = LABYRINTH_ELEVATOR_GATE_WAIT_SECS;
                el.cabin_y_mm = LABYRINTH_ELEVATOR_BOTTOM_Y_MM;
                el.gate_offset_mm = LABYRINTH_ELEVATOR_GATE_TRAVEL_MM;
                el.gate_open_ratio = 1.0;
                el.gate_target_open = true;
                el.arrived = true;
            } else {
                el.gate_open_ratio = 0.0;
                el.gate_target_open = false;
                el.arrived = false;
            }
        }
    }
}

/// Advances Stage 34 (`labyrinth_w`) animated stage models: Elevator Gate (`0x0530`),
/// Rotating Cube (`0x0522`), and Spinning Fan (`0x0523`).
pub(super) fn tick_stage34_labyrinth_w(
    mgr: &mut StageModelManager,
    input: &StageModelTickInput<'_>,
    dt: f32,
    out: &mut StageModelTickOutput,
) {
    let frozen = dt <= 0.0;
    // SH2:EE `LabyrinthElevatorVolumeFix` (`Patches/LabyrinthElevatorVolumeFix.cpp:24, 65`):
    // Uses 1/60 s (60 FPS) vs 1/30 s (30 FPS) frame time for audio fade and full `1.0`
    // volume instead of vanilla `0.8`, while physical gate & cabin motion uses real `dt`.
    let base_volume = if input.enable_sh2ee_fixes {
        1.0
    } else {
        LABYRINTH_ELEVATOR_VANILLA_LOOP_VOLUME
    };
    let audio_fade_dt = if input.enable_sh2ee_fixes {
        if input.sixty_fps_mode {
            1.0 / 60.0
        } else {
            1.0 / 30.0
        }
    } else {
        dt
    };

    // Exact 1:1 port of `sh2pc.exe` `FUN_00582d60` (`0x00582d60..0x00582fda`):
    // - `flag(653)` pauses gate update completely.
    // - `!flag(312) && !flag(314)` forces `gate_offset_mm = 450.0` (WIDE OPEN).
    // - `flag(312)` closes with `vel = (vel + 800*dt).min(1000)`, emits `0x4653` (1.0) &
    //   `0x4654` (0.0), fades `0x4654` via `FUN_005169f0` (`0x00582f48..0x00582f6c`), and after
    //   2.0 s at `0.0 mm` raises `flag(313)`.
    // - `flag(314)` emits `0x4656`, waits 2.0 s, emits `0x4655`, opens to `450.0 mm`,
    //   and raises `flag(315)` past `292.5 mm`.
    let travel = mgr.labyrinth_elevator.gate_travel_mm.max(1.0);
    let paused = input.flags.get(FLAG_LABYRINTH_ELEVATOR_PAUSE);
    let f_close = input.flags.get(FLAG_LABYRINTH_ELEVATOR_CLOSE);
    let f_closed_ready = input.flags.get(FLAG_LABYRINTH_ELEVATOR_CLOSED_READY);
    let f_open = input.flags.get(FLAG_LABYRINTH_ELEVATOR_OPEN);
    let el = &mut mgr.labyrinth_elevator;
    let mut emitted_loop_fade = false;

    if !paused && !frozen {
        let mut gate_sliding = false;
        if f_open {
            if el.open_wait_secs == 0.0 {
                out.audio_cues.push(StageModelAudioCue {
                    sound_id: SE_LABYRINTH_ELEVATOR_STOP,
                    volume: 1.0,
                });
                // `sh2pc.exe` `FUN_00582d60` (`0x00582da9`): `FUN_0051d020(3)`.
                out.set_camera_shake_mode = Some(LABYRINTH_ELEVATOR_SHAKE_ARRIVAL);
            }
            el.open_wait_secs += dt;
            if el.open_wait_secs > LABYRINTH_ELEVATOR_SHAKE_ARRIVAL_SECS {
                // `sh2pc.exe` `FUN_00582d60` (`0x00582dc9..0x00582dd6`): `FUN_0051d020(0)`.
                out.set_camera_shake_mode = Some(0);
            }
            if el.open_wait_secs > LABYRINTH_ELEVATOR_GATE_WAIT_SECS {
                if el.gate_offset_mm == 0.0 {
                    out.audio_cues.push(StageModelAudioCue {
                        sound_id: SE_LABYRINTH_GATE_OPEN,
                        volume: 1.0,
                    });
                }
                el.gate_velocity_mm_per_sec = (el.gate_velocity_mm_per_sec
                    + dt * LABYRINTH_ELEVATOR_GATE_ACCEL_MM_PER_SEC2)
                    .min(LABYRINTH_ELEVATOR_GATE_SPEED_MM_PER_SEC);
                let next = el.gate_offset_mm + dt * el.gate_velocity_mm_per_sec;
                if next > LABYRINTH_ELEVATOR_GATE_OPEN_FLAG_MM {
                    out.set_flags.push(FLAG_LABYRINTH_ELEVATOR_OPENED);
                }
                if next <= travel {
                    gate_sliding = true;
                }
                el.gate_offset_mm = next.min(travel);
            }
            el.gate_target_open = true;
        } else if f_close {
            if el.gate_offset_mm == travel {
                // `sh2pc.exe` `0x00582ecb..0x00582edc`: `FUN_00516e90(0x4653, 1.0, &DAT_008d1738, 0)`.
                out.audio_cues.push(StageModelAudioCue {
                    sound_id: SE_LABYRINTH_GATE_CLOSE,
                    volume: 1.0,
                });
            }
            el.gate_velocity_mm_per_sec = (el.gate_velocity_mm_per_sec
                + dt * LABYRINTH_ELEVATOR_GATE_ACCEL_MM_PER_SEC2)
                .min(LABYRINTH_ELEVATOR_GATE_SPEED_MM_PER_SEC);
            if el.gate_offset_mm == travel {
                // `sh2pc.exe` `FUN_00582d60` (`0x00582f18..0x00582f45`):
                // `FUN_00515580(0x4654, 0, 0)` spawns `0x4654` silently at volume `0.0`.
                out.audio_cues.push(StageModelAudioCue {
                    sound_id: SE_LABYRINTH_ELEVATOR_LOOP,
                    volume: 0.0,
                });
            }
            // `sh2pc.exe` `0x00582f48..0x00582f6c`:
            // `FUN_005169f0(0x4654, (_DAT_01d835e4 / (dt * 500.0)) * base_volume, 0, 0)`
            // where `0x0069f3ec = 0.8` vanilla (NOP'd to `1.0` by `LabyrinthElevatorVolumeFix.cpp:65`).
            let max_frame_mm = audio_fade_dt * LABYRINTH_ELEVATOR_SPEED_MM_PER_SEC;
            let fade_ratio = if max_frame_mm > 0.0 {
                (el.audio_speed_frame_mm / max_frame_mm).clamp(0.0, 1.0)
            } else {
                0.0
            };
            out.audio_volume_updates
                .push((SE_LABYRINTH_ELEVATOR_LOOP, fade_ratio * base_volume));
            emitted_loop_fade = true;
            let next = el.gate_offset_mm - dt * el.gate_velocity_mm_per_sec;
            if next < 0.0 {
                el.gate_offset_mm = 0.0;
                el.close_wait_secs += dt;
                if el.close_wait_secs > LABYRINTH_ELEVATOR_GATE_WAIT_SECS && !f_closed_ready {
                    out.set_flags.push(FLAG_LABYRINTH_ELEVATOR_CLOSED_READY);
                }
            } else {
                el.gate_offset_mm = next;
                gate_sliding = true;
            }
            el.gate_target_open = false;
        } else {
            el.gate_offset_mm = travel;
            el.gate_velocity_mm_per_sec = 0.0;
            el.close_wait_secs = 0.0;
            el.open_wait_secs = 0.0;
            el.gate_target_open = true;
        }
        if gate_sliding {
            // `sh2pc.exe` `FUN_00582d60` (`0x00582fd6`): `FUN_004f4dc0(&DAT_008f0c90, 0, 0.5f)`.
            out.haptic_rumble = Some(crate::input::HapticFeedback {
                heavy_rumble: LABYRINTH_ELEVATOR_GATE_RUMBLE,
                light_rumble: LABYRINTH_ELEVATOR_GATE_RUMBLE,
                heartbeat_pulse: 0.0,
                duration_ticks: LABYRINTH_ELEVATOR_RUMBLE_TICKS_60HZ,
            });
        }
    }
    el.gate_open_ratio = (el.gate_offset_mm / travel).clamp(0.0, 1.0);

    // Animate elevator shaft descent toward -45600.0 mm (`sh2pc.exe` `FUN_00582d60`
    // `0x00583135..0x00583418`):
    // - Gated directly on `flag(313) && !flag(314)` (or explicit debug `el.descending`).
    // - Ramps `_DAT_01d835e4` (`audio_speed_frame_mm`) by `±dt * 6.0`, clamped to `[0, dt * 500.0]`.
    // - On arrival (`cabin_y_mm < -45600.0`), clamps to `-45600.0`, raises `flag(314)` (and `29`
    //   if `28` is set), stops `0x4654`, and restores `DAT_0079b830 = 1` (`can_quicksave`).
    let el = &mut mgr.labyrinth_elevator;
    if !frozen && f_open {
        el.cabin_y_mm = LABYRINTH_ELEVATOR_BOTTOM_Y_MM;
        el.descending = false;
        el.shake_xz_mm = [0.0, 0.0];
    } else if !frozen && (f_closed_ready || el.descending) {
        el.descending = true;
        el.audio_fade_secs += audio_fade_dt;
        let max_frame_mm = audio_fade_dt * LABYRINTH_ELEVATOR_SPEED_MM_PER_SEC;
        let fade_ratio = if max_frame_mm > 0.0 {
            (el.audio_speed_frame_mm / max_frame_mm).clamp(0.0, 1.0)
        } else {
            0.0
        };

        // `sh2pc.exe` `0x005832be..0x00583328`: random vertical jitter added to speed displacement.
        let at_cruise = el.audio_speed_frame_mm >= max_frame_mm && max_frame_mm > 0.0;
        let jitter_mod = if at_cruise {
            LABYRINTH_ELEVATOR_JITTER_CRUISE_MOD
        } else {
            LABYRINTH_ELEVATOR_JITTER_ACCEL_MOD
        };
        let jitter_mm = dt * ((next_rand_i(&mut el.rng_state) % jitter_mod) as f32);
        // Scale `audio_speed_frame_mm` when `dt != audio_fade_dt` (e.g. large test steps).
        let step_speed_mm = if audio_fade_dt > 0.0 {
            el.audio_speed_frame_mm * (dt / audio_fade_dt)
        } else {
            0.0
        };
        el.cabin_y_mm -= jitter_mm + step_speed_mm;

        // Check arrival right after advancing (matching `0x00583153..0x005831ba` without a
        // 1-frame overshoot below `-45600.0 mm`).
        if el.cabin_y_mm <= LABYRINTH_ELEVATOR_BOTTOM_Y_MM {
            el.cabin_y_mm = LABYRINTH_ELEVATOR_BOTTOM_Y_MM;
            el.descending = false;
            el.audio_speed_frame_mm = 0.0;
            el.shake_xz_mm = [0.0, 0.0];
            if !el.arrived {
                el.arrived = true;
                out.set_flags.push(FLAG_LABYRINTH_ELEVATOR_OPEN);
                if input.flags.get(FLAG_LABYRINTH_ELEVATOR_ARRIVAL_COND) {
                    out.set_flags.push(FLAG_LABYRINTH_ELEVATOR_ARRIVAL_DONE);
                }
                // `sh2pc.exe` `0x0058319b..0x005831ba`: heavy arrival rumble `FUN_004f4dc0(&DAT_008f0818, 0, 1.0f)`,
                // `FUN_00515f10(0x4654)` stops looping rumble, and restores `DAT_0079b830 = 1` (`can_quicksave`).
                out.haptic_rumble = Some(crate::input::HapticFeedback {
                    heavy_rumble: LABYRINTH_ELEVATOR_ARRIVAL_RUMBLE,
                    light_rumble: LABYRINTH_ELEVATOR_ARRIVAL_RUMBLE,
                    heartbeat_pulse: 0.0,
                    duration_ticks: LABYRINTH_ELEVATOR_RUMBLE_TICKS_60HZ,
                });
                out.stop_sound_ids.push(SE_LABYRINTH_ELEVATOR_LOOP);
                out.set_can_quicksave = Some(true);
            }
        } else {
            // `sh2pc.exe` `0x00583159`: `DAT_0079b830 = 0` while Labyrinth elevator is descending.
            out.set_can_quicksave = Some(false);
            // `sh2pc.exe` `0x00583200..0x0058328e`: descent vibration `FUN_004f4dc0` + camera shake `FUN_0051d020(1)`.
            let rumble_strength = if el.accel_dist_mm == 0.0 {
                (fade_ratio * LABYRINTH_ELEVATOR_ACCEL_RUMBLE_SCALE
                    + LABYRINTH_ELEVATOR_ACCEL_RUMBLE_BASE)
                    .clamp(0.0, 1.0)
            } else {
                ((next_rand_f(&mut el.rng_state) * LABYRINTH_ELEVATOR_CRUISE_RUMBLE_JITTER
                    + LABYRINTH_ELEVATOR_CRUISE_RUMBLE_BASE)
                    * fade_ratio)
                    .clamp(0.0, 1.0)
            };
            out.haptic_rumble = Some(crate::input::HapticFeedback {
                heavy_rumble: rumble_strength,
                light_rumble: rumble_strength,
                heartbeat_pulse: 0.0,
                duration_ticks: LABYRINTH_ELEVATOR_RUMBLE_TICKS_60HZ,
            });
            out.set_camera_shake_mode = Some(LABYRINTH_ELEVATOR_SHAKE_DESCENT);
            if !emitted_loop_fade {
                out.audio_volume_updates
                    .push((SE_LABYRINTH_ELEVATOR_LOOP, fade_ratio * base_volume));
            }
            // `sh2pc.exe` `0x0058332e..0x00583364`: `rand() % 6 - 3` mm X/Z shake.
            el.shake_xz_mm = [
                (next_rand_i(&mut el.rng_state) % LABYRINTH_ELEVATOR_SHAKE_MOD) as f32
                    - LABYRINTH_ELEVATOR_SHAKE_BIAS_MM,
                (next_rand_i(&mut el.rng_state) % LABYRINTH_ELEVATOR_SHAKE_MOD) as f32
                    - LABYRINTH_ELEVATOR_SHAKE_BIAS_MM,
            ];
            // `sh2pc.exe` `0x0058336a..0x00583418`: accelerate until `-45600.0 - accel_dist_mm`,
            // then decelerate; clamp `_DAT_01d835e4` to `[0.0, audio_fade_dt * 500.0]`.
            let decel_start_y = LABYRINTH_ELEVATOR_BOTTOM_Y_MM - el.accel_dist_mm;
            let ramp = audio_fade_dt * LABYRINTH_ELEVATOR_SPEED_RAMP_FACTOR;
            if el.cabin_y_mm >= decel_start_y {
                el.audio_speed_frame_mm += ramp;
            } else {
                el.audio_speed_frame_mm -= ramp;
            }
            if el.audio_speed_frame_mm >= max_frame_mm {
                el.audio_speed_frame_mm = max_frame_mm;
                if el.accel_dist_mm == 0.0 {
                    el.accel_dist_mm = el.cabin_y_mm;
                }
            }
            if el.audio_speed_frame_mm < 0.0 {
                el.audio_speed_frame_mm = 0.0;
            }
        }
    }

    // `sh2pc.exe` `FUN_00582d60` (`0x00582fe2..0x005830a0`): `b_ell.mdl` stays fixed at `Y = 0`
    // while bones `0` (`-gate_offset_z`) and `1` (`+gate_offset_z`) vibrate when closed/moving.
    let gate_offset_z = el.gate_open_ratio * travel;
    let max_frame_mm = audio_fade_dt * LABYRINTH_ELEVATOR_SPEED_MM_PER_SEC;
    let gate_jitter_amp = if !frozen && max_frame_mm > 0.0 && el.gate_offset_mm != travel {
        (el.audio_speed_frame_mm * LABYRINTH_ELEVATOR_GATE_JITTER_SCALE) / max_frame_mm
    } else {
        0.0
    };
    let mut jitter_xyz = || -> [f32; 3] {
        if gate_jitter_amp == 0.0 {
            [0.0, 0.0, 0.0]
        } else {
            [
                (next_rand_f(&mut el.rng_state) - 0.5) * gate_jitter_amp,
                (next_rand_f(&mut el.rng_state) - 0.5) * gate_jitter_amp,
                (next_rand_f(&mut el.rng_state) - 0.5) * gate_jitter_amp,
            ]
        }
    };
    let j0 = jitter_xyz();
    let j1 = jitter_xyz();
    let shaft_offset = [el.shake_xz_mm[0], el.cabin_y_mm, el.shake_xz_mm[1]];
    if shaft_offset != [0.0, 0.0, 0.0] {
        // `sh2pc.exe` `0x0058341e..0x0058344a`: `FUN_0047d260(0xb0043..=0xb0045, &DAT_01d835f4)`.
        for &room_id in &LABYRINTH_SHAFT_ROOM_IDS {
            out.room_translations.push(RoomTranslationOverride {
                room_id,
                offset_mm: shaft_offset,
            });
        }
    }
    out.instances.push(StageModelInstance {
        kind: StageModelKind::LabyrinthElevatorGate,
        instance_id: 0,
        model_kind_id: MODEL_KIND_LABYRINTH_ELEVATOR_GATE,
        asset_rel_path: StageModelKind::LabyrinthElevatorGate.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: LABYRINTH_ELEVATOR_GATE_POS_MM,
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: vec![
            BoneTransformOverride {
                bone_index: 0,
                translation_mm: [j0[0], j0[1], -gate_offset_z + j0[2]],
                rotation_rad: [0.0, 0.0, 0.0],
            },
            BoneTransformOverride {
                bone_index: 1,
                translation_mm: [j1[0], j1[1], gate_offset_z + j1[2]],
                rotation_rad: [0.0, 0.0, 0.0],
            },
        ],
    });

    // Rotating Cube Room (`0x0522`, `cub.mdl`, `sh2pc.exe` `0x00582c50..0x00582cca`):
    // Root rotates around Y only (`[esi+0x30]`, `0x00582c73`) so the pedestal stays upright,
    // while bone 1 (the sculpted head) pitches around X only (`0x00582c8e..0x00582cc5`).
    let rx = f32::from(mgr.labyrinth_cube.x_quarter_turns) * LABYRINTH_CUBE_STEP_RAD;
    let ry = f32::from(mgr.labyrinth_cube.y_quarter_turns) * LABYRINTH_CUBE_STEP_RAD;
    out.instances.push(StageModelInstance {
        kind: StageModelKind::LabyrinthRotatingCube,
        instance_id: 0,
        model_kind_id: MODEL_KIND_LABYRINTH_CUBE,
        asset_rel_path: StageModelKind::LabyrinthRotatingCube.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: LABYRINTH_CUBE_POS_MM,
        rotation_rad: [0.0, ry, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: vec![BoneTransformOverride {
            bone_index: 1,
            translation_mm: [0.0, 0.0, 0.0],
            rotation_rad: [rx, 0.0, 0.0],
        }],
    });

    // Spinning Fan (`0x0523`, `fan.mdl`, `sh2pc.exe` `0x0058383d..0x0058386a`):
    // `rot.y = wrap(rot.y + dt * PI)`.
    mgr.labyrinth_fan_yaw_rad =
        (mgr.labyrinth_fan_yaw_rad + dt * LABYRINTH_FAN_SPEED_RAD_PER_SEC).rem_euclid(TAU);
    out.instances.push(StageModelInstance {
        kind: StageModelKind::LabyrinthFan,
        instance_id: 0,
        model_kind_id: MODEL_KIND_LABYRINTH_FAN,
        asset_rel_path: StageModelKind::LabyrinthFan.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: LABYRINTH_FAN_POS_MM,
        rotation_rad: [
            LABYRINTH_FAN_BASE_ROT_RAD[0],
            (LABYRINTH_FAN_BASE_ROT_RAD[1] + mgr.labyrinth_fan_yaw_rad).rem_euclid(TAU),
            LABYRINTH_FAN_BASE_ROT_RAD[2],
        ],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: Vec::new(),
    });
}

/// Advances Stage 35 (`labyrinth_e`, `ps97`) Abstract Daddy 24-bone wall pistons (`0x051f`, `cda.mdl`,
/// `sh2pc.exe` `0x005814a3..0x0058156b`), optionally applying the SH2:EE `Patches/PistonRoom.cpp`
/// (`0x005814d9`) `+2.50f` phase replacement on bone `1` (`PistonList[1]`, `0x01d83574`) when
/// `input.enable_sh2ee_fixes && input.retract_doorway_piston`.
pub(super) fn tick_stage35_labyrinth_e(
    mgr: &mut StageModelManager,
    input: &StageModelTickInput<'_>,
    dt: f32,
    out: &mut StageModelTickOutput,
) {
    let mut overrides = Vec::with_capacity(24);
    for (i, phase) in mgr.abstract_daddy_piston_phases.iter_mut().enumerate() {
        let delta = dt * ABSTRACT_DADDY_PISTON_SPEEDS[i] * ABSTRACT_DADDY_PISTON_SPEED_SCALE;
        if input.enable_sh2ee_fixes
            && input.retract_doorway_piston
            && i == crate::cutscene::DOORWAY_PISTON_INDEX
        {
            // SH2:EE `Patches/PistonRoom.cpp:50..56` hooks `0x005814d9`
            // (`fadd dword ptr [esi*4 + 0x01d83570]`) and replaces the previous phase addend
            // with `0x40200000` (`+2.50f`) on `PistonList[1]` (`0x01d83574`, bone `1`), yielding
            // `phase[1] = wrap(2.50 + dt * speed[1] * 3.0)` before `fsin(phase) + 1.0`.
            // (In `PistonRoom.cpp:42..59`, `ConditionVal` is cleared on `esi != 1`; latching via
            // `PistonRoomFixState::doorway_piston_culled` keeps bone `1` retracted post-trigger.)
            *phase = (crate::cutscene::PISTON_DOORWAY_PROP_OFFSET + delta).rem_euclid(TAU);
        } else {
            *phase = (*phase + delta).rem_euclid(TAU);
        }
        let disp = (phase.sin() + 1.0) * ABSTRACT_DADDY_PISTON_AMPLITUDE_MM;
        let translation_mm = match ABSTRACT_DADDY_PISTON_DIRS[i] {
            0 => [disp, 0.0, 0.0],
            1 => [-disp, 0.0, 0.0],
            2 => [0.0, 0.0, disp],
            _ => [0.0, 0.0, -disp],
        };
        overrides.push(BoneTransformOverride {
            bone_index: i as u8,
            translation_mm,
            rotation_rad: [0.0, 0.0, 0.0],
        });
    }
    out.instances.push(StageModelInstance {
        kind: StageModelKind::AbstractDaddyPistons,
        instance_id: 0,
        model_kind_id: MODEL_KIND_ABSTRACT_DADDY_PISTONS,
        asset_rel_path: StageModelKind::AbstractDaddyPistons.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: ABSTRACT_DADDY_PISTONS_POS_MM,
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: overrides,
    });
}

/// Advances Stage 36 (`labyrinth_n`) animated stage models: 6 Hanging Noose Ropes (`0x041c`,
/// `b_rop.mdl`) and Prisoner Cage (`0x043a`, `b_ori.mdl`).
pub(super) fn tick_stage36_labyrinth_n(
    input: &StageModelTickInput<'_>,
    out: &mut StageModelTickOutput,
) {
    // 6 hanging noose ropes (`0x041c`, `sh2pc.exe` `0x005801f0..0x00580244`):
    // `pos.y = 155.5` (`0x431b8000`) when `flag(355 + i)` is set, else `0.0`.
    for (i, &(base_pos, rot)) in LABYRINTH_ROPE_PLACEMENTS.iter().enumerate() {
        let pulled = input.flags.get(FLAG_LABYRINTH_ROPE_BASE + i);
        let y_mm = if pulled {
            LABYRINTH_ROPE_PULLED_Y_MM
        } else {
            0.0
        };
        out.instances.push(StageModelInstance {
            kind: StageModelKind::LabyrinthRope,
            instance_id: i as u8,
            model_kind_id: MODEL_KIND_LABYRINTH_ROPE,
            asset_rel_path: StageModelKind::LabyrinthRope.asset_rel_path(),
            anm_rel_path: None,
            visible: true,
            position_mm: [base_pos[0], y_mm, base_pos[2]],
            rotation_rad: rot,
            anim_id: None,
            anim_start_frame_offset: 0,
            bone_overrides: Vec::new(),
        });
    }

    // Prisoner cage (`0x043a`, `sh2pc.exe` `0x00580347..0x00580374`):
    // When `flag(367)` (`flag_work[11] & 0x8000`) is set, `pos.y -= 1000.0 mm`.
    let cage_y = if input.flags.get(FLAG_LABYRINTH_CAGE_RAISED) {
        LABYRINTH_CAGE_POS_MM[1] - LABYRINTH_CAGE_RAISE_MM
    } else {
        LABYRINTH_CAGE_POS_MM[1]
    };
    out.instances.push(StageModelInstance {
        kind: StageModelKind::LabyrinthCage,
        instance_id: 0,
        model_kind_id: MODEL_KIND_LABYRINTH_CAGE,
        asset_rel_path: StageModelKind::LabyrinthCage.asset_rel_path(),
        anm_rel_path: None,
        visible: true,
        position_mm: [LABYRINTH_CAGE_POS_MM[0], cage_y, LABYRINTH_CAGE_POS_MM[2]],
        rotation_rad: [0.0, 0.0, 0.0],
        anim_id: None,
        anim_start_frame_offset: 0,
        bone_overrides: Vec::new(),
    });
}
