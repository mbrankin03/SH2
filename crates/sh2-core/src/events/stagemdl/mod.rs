//! Animated Stage-Placed Models (`stagemdl.c` — `Event/chara_data_load.c` `mdl_list`).
//!
//! Manages dynamic 3D `.mdl` props placed inside stages via `mdl_list`, verified 1:1 against
//! retail `sh2pc.exe` and SH2:EE patches:
//! - **Hotel Lobby Music Box (`Stage 40`, kind `0x524`, `data/chr/item/org.mdl`)**:
//!   `sh2pc.exe` `0x0057b5b0..0x0057b720` (`5 * PI` rad at `0x00715cf8`, figurine bones `6`, `7`, `8`).
//! - **Labyrinth Rotating Cube Room (`Stage 36`, kind `0x522`)**:
//!   `sh2pc.exe` `0x00582bd0..0x00582d0b` (`PI / 2` at `0x006a14e4`, bone `1`, lookup table `0x008d14d4`).
//! - **Labyrinth Elevator Gates (`Stage 35/36`)**:
//!   `sh2pc.exe` `0x00583160..0x005832be` (`-45600.0 mm` at `0x0071eb68`, sounds `0x4653`..`0x4656`,
//!   SH2:EE `Patches/LabyrinthElevatorVolumeFix.cpp`).
//! - **Old Man Coin in Garbage Chute (`Stage 13`, kind `0x71f`)**:
//!   SH2:EE `Patches/OldManCoinFix.cpp` (gated on Flag `0x5f` — canned juice used on chute).
//! - **Maria Resting in Brookhaven Room S3 (`Stage 20`, kind `0x106`)**:
//!   `sh2pc.exe` `0x0058ee0f` (pos `0x008d85fc`, yaw `PI` `0x40490fdb`, anim `0x0d49`, Flag `186`).

#[cfg(test)]
mod tests;
mod types;

pub use types::*;

use std::f32::consts::{PI, TAU};

use crate::events::stageparts::FLAG_CANNED_JUICE_USED;

/// Manages all dynamic stage-placed `.mdl` props (`stagemdl.c`).
#[derive(Debug, Clone, Default)]
pub struct StageModelManager {
    /// Hotel Lobby Music Box animation state (`Stage 40`).
    pub music_box: MusicBoxAnimState,
    /// Labyrinth Rotating Cube Room state (`Stage 36`).
    pub labyrinth_cube: LabyrinthCubeState,
    /// Labyrinth Elevator Gates & Cabin descent state (`Stage 35/36`).
    pub labyrinth_elevator: LabyrinthElevatorState,
    /// Per-bone sinusoidal phase angles in radians for Abstract Daddy room wall pistons
    /// (`Stage 35`, `ps97`, `0x051f` `cda.mdl`, `sh2pc.exe` `0x01d83570..0x01d835d0`).
    pub abstract_daddy_piston_phases: [f32; 24],
}

impl StageModelManager {
    /// Creates a new `StageModelManager` with default initial prop states.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts playing the Hotel Lobby Music Box (`Stage 40`) for `duration_secs` seconds.
    pub fn start_music_box(&mut self, duration_secs: f32) {
        self.music_box.playing = true;
        self.music_box.elapsed_secs = 0.0;
        self.music_box.duration_secs = duration_secs.max(0.1);
    }

    /// Sets the Labyrinth Rotating Cube puzzle orientation (`x_steps`, `y_steps` modulo 4)
    /// and updates the doorway alignment flags from `sh2pc.exe` `0x008d14d4`.
    pub fn set_labyrinth_cube_orientation(&mut self, x_steps: u8, y_steps: u8) {
        let x = x_steps & 3;
        let y = y_steps & 3;
        self.labyrinth_cube.x_quarter_turns = x;
        self.labyrinth_cube.y_quarter_turns = y;
        let val = LABYRINTH_CUBE_ALIGNMENT_TABLE[(x as usize) * 4 + (y as usize)];
        self.labyrinth_cube.doorway_flag_20 = val > 0;
        self.labyrinth_cube.doorway_flag_40 = val > 1;
    }

    /// Commands the Labyrinth Elevator gates to open or close, returning the corresponding audio cue.
    pub fn set_labyrinth_gate_open(
        &mut self,
        open: bool,
        enable_sh2ee_fixes: bool,
    ) -> StageModelAudioCue {
        self.labyrinth_elevator.gate_target_open = open;
        StageModelAudioCue {
            sound_id: if open {
                SE_LABYRINTH_GATE_OPEN
            } else {
                SE_LABYRINTH_GATE_CLOSE
            },
            volume: if enable_sh2ee_fixes { 1.0 } else { 0.8 },
        }
    }

    /// Starts the Labyrinth Elevator descent toward `-45600.0 mm`.
    pub fn start_labyrinth_elevator_descent(&mut self) {
        self.labyrinth_elevator.descending = true;
        self.labyrinth_elevator.arrived = false;
    }

    /// Advances all active stage-placed `.mdl` prop animations and returns the stage's instances.
    #[must_use]
    pub fn tick(&mut self, input: &StageModelTickInput<'_>) -> StageModelTickOutput {
        let mut out = StageModelTickOutput::default();
        let dt = input.dt_secs.max(0.0);

        match input.stage_id {
            // Stage 13: Blue Creek / Wood Side exterior — Old Man Coin in garbage chute
            13 => {
                // SH2:EE `OldManCoinFix` (`Patches/OldManCoinFix.cpp:24`):
                // Only visible after Flag 0x5f (canned juice used in 2F laundry chute).
                let visible = if input.enable_sh2ee_fixes {
                    input.flags.get(FLAG_CANNED_JUICE_USED)
                } else {
                    true
                };
                out.instances.push(StageModelInstance {
                    kind: StageModelKind::OldManCoin,
                    model_kind_id: MODEL_KIND_OLD_MAN_COIN,
                    asset_rel_path: StageModelKind::OldManCoin.asset_rel_path(),
                    visible,
                    position_mm: OLD_MAN_COIN_POS_MM,
                    rotation_rad: [0.0, OLD_MAN_COIN_YAW_RAD, 0.0],
                    anim_id: None,
                    bone_overrides: Vec::new(),
                });
            }

            // Stage 20: Brookhaven Hospital 3F (Room S3) — Maria resting on bed
            20 => {
                let visible = input.flags.get(FLAG_MARIA_RESTING_ROOM_S3);
                out.instances.push(StageModelInstance {
                    kind: StageModelKind::MariaRestingRoomS3,
                    model_kind_id: MODEL_KIND_MARIA_RESTING,
                    asset_rel_path: StageModelKind::MariaRestingRoomS3.asset_rel_path(),
                    visible,
                    position_mm: MARIA_ROOM_S3_POS_MM,
                    rotation_rad: [0.0, MARIA_ROOM_S3_YAW_RAD, 0.0],
                    anim_id: Some(MARIA_ROOM_S3_ANIM_ID),
                    bone_overrides: Vec::new(),
                });
            }

            // Stage 35 & 36: Labyrinth East / North — Rotating Cube Room & Elevator Gates
            35 | 36 => {
                // SH2:EE `LabyrinthElevatorVolumeFix` (`Patches/LabyrinthElevatorVolumeFix.cpp:24, 65`):
                // Uses 1/60 s (60 FPS) vs 1/30 s (30 FPS) frame time for audio fade and full `1.0`
                // volume instead of vanilla `0.8`, while physical gate & cabin motion uses real `dt`.
                let base_volume = if input.enable_sh2ee_fixes { 1.0 } else { 0.8 };
                let audio_fade_dt = if input.enable_sh2ee_fixes {
                    if input.sixty_fps_mode {
                        1.0 / 60.0
                    } else {
                        1.0 / 30.0
                    }
                } else {
                    dt
                };

                // Animate lift gate bone translation (`sh2pc.exe` `0x00582f06`, `0x00582fd0`, `0x00583012`).
                let travel = self.labyrinth_elevator.gate_travel_mm.max(1.0);
                let ratio_step = (LABYRINTH_ELEVATOR_GATE_SPEED_MM_PER_SEC / travel) * dt;
                if self.labyrinth_elevator.gate_target_open {
                    self.labyrinth_elevator.gate_open_ratio =
                        (self.labyrinth_elevator.gate_open_ratio + ratio_step).min(1.0);
                } else {
                    self.labyrinth_elevator.gate_open_ratio =
                        (self.labyrinth_elevator.gate_open_ratio - ratio_step).max(0.0);
                }

                // Animate elevator descent toward -45600.0 mm (`sh2pc.exe` `0x00583164..0x005832a2`).
                if self.labyrinth_elevator.descending {
                    self.labyrinth_elevator.audio_fade_secs += audio_fade_dt;
                    // `sh2pc.exe` `0x00583224..0x00583230`: fade ramp `0.2 + 0.3 * progress` clamped to `1.0`.
                    let fade_gain = (0.2 + 0.3 * self.labyrinth_elevator.audio_fade_secs).min(1.0);
                    let loop_volume = base_volume * fade_gain;

                    self.labyrinth_elevator.cabin_y_mm -= LABYRINTH_ELEVATOR_SPEED_MM_PER_SEC * dt;
                    if self.labyrinth_elevator.cabin_y_mm <= LABYRINTH_ELEVATOR_BOTTOM_Y_MM {
                        self.labyrinth_elevator.cabin_y_mm = LABYRINTH_ELEVATOR_BOTTOM_Y_MM;
                        self.labyrinth_elevator.descending = false;
                        if !self.labyrinth_elevator.arrived {
                            self.labyrinth_elevator.arrived = true;
                            out.audio_cues.push(StageModelAudioCue {
                                sound_id: SE_LABYRINTH_ELEVATOR_STOP,
                                volume: base_volume,
                            });
                        }
                    } else {
                        out.audio_cues.push(StageModelAudioCue {
                            sound_id: SE_LABYRINTH_ELEVATOR_LOOP,
                            volume: loop_volume,
                        });
                    }
                }

                // `sh2pc.exe` `0x00583012..0x00583094`: bone 0 translated by `-gate_pos` along Z.
                let gate_offset_z = self.labyrinth_elevator.gate_open_ratio * travel;
                out.instances.push(StageModelInstance {
                    kind: StageModelKind::LabyrinthElevatorGate,
                    model_kind_id: MODEL_KIND_LABYRINTH_ELEVATOR_GATE,
                    asset_rel_path: StageModelKind::LabyrinthElevatorGate.asset_rel_path(),
                    visible: true,
                    position_mm: [
                        LABYRINTH_ELEVATOR_GATE_POS_MM[0],
                        LABYRINTH_ELEVATOR_GATE_POS_MM[1] + self.labyrinth_elevator.cabin_y_mm,
                        LABYRINTH_ELEVATOR_GATE_POS_MM[2],
                    ],
                    rotation_rad: [0.0, 0.0, 0.0],
                    anim_id: None,
                    bone_overrides: vec![BoneTransformOverride {
                        bone_index: 0,
                        translation_mm: [0.0, 0.0, -gate_offset_z],
                        rotation_rad: [0.0, 0.0, 0.0],
                    }],
                });

                // Stage 35 (`ps97`): Abstract Daddy room 24-bone wall pistons (`0x051f`, `cda.mdl`,
                // `sh2pc.exe` `stage_labyrinth_e` `EvAllTime` `0x005814a3..0x0058156b`).
                if input.stage_id == 35 {
                    let mut overrides = Vec::with_capacity(24);
                    for (i, phase) in self.abstract_daddy_piston_phases.iter_mut().enumerate() {
                        *phase = (*phase
                            + dt * ABSTRACT_DADDY_PISTON_SPEEDS[i]
                                * ABSTRACT_DADDY_PISTON_SPEED_SCALE)
                            .rem_euclid(TAU);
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
                        model_kind_id: MODEL_KIND_ABSTRACT_DADDY_PISTONS,
                        asset_rel_path: StageModelKind::AbstractDaddyPistons.asset_rel_path(),
                        visible: true,
                        position_mm: ABSTRACT_DADDY_PISTONS_POS_MM,
                        rotation_rad: [0.0, 0.0, 0.0],
                        anim_id: None,
                        bone_overrides: overrides,
                    });
                }

                // Stage 36 also hosts the Labyrinth Rotating Cube Room (`0x0522`, `sh2pc.exe` `0x00582bd0`).
                if input.stage_id == 36 {
                    let rx =
                        f32::from(self.labyrinth_cube.x_quarter_turns) * LABYRINTH_CUBE_STEP_RAD;
                    let ry =
                        f32::from(self.labyrinth_cube.y_quarter_turns) * LABYRINTH_CUBE_STEP_RAD;
                    out.instances.push(StageModelInstance {
                        kind: StageModelKind::LabyrinthRotatingCube,
                        model_kind_id: MODEL_KIND_LABYRINTH_CUBE,
                        asset_rel_path: StageModelKind::LabyrinthRotatingCube.asset_rel_path(),
                        visible: true,
                        position_mm: LABYRINTH_CUBE_POS_MM,
                        rotation_rad: [rx, ry, 0.0],
                        anim_id: None,
                        bone_overrides: vec![BoneTransformOverride {
                            bone_index: 1,
                            translation_mm: [0.0, 0.0, 0.0],
                            rotation_rad: [rx, ry, 0.0],
                        }],
                    });
                }
            }

            // Stage 40: Lakeview Hotel 1F Lobby — Music Box (`0x0524`, `data/chr/item/org.mdl`, `0x0057b400..0x0057b720`)
            40 => {
                if self.music_box.playing {
                    let dur = self.music_box.duration_secs.max(0.1);
                    self.music_box.elapsed_secs += dt;
                    let t = self.music_box.elapsed_secs;
                    let t_open_end = dur * MUSIC_BOX_PHASE_OPEN_END;
                    let t_close_start = dur * MUSIC_BOX_PHASE_CLOSE_START;

                    let base_omega = MUSIC_BOX_ROTATION_SPAN_RAD / dur;
                    let lid_omega = MUSIC_BOX_LID_SPAN_RAD / dur;

                    // Bone 0 (`sh2pc.exe` `0x0057b435..0x0057b4cf`): `-5*PI*dt/dur` on [0, 0.1*dur],
                    // `+5*PI*dt/dur` on [0.9*dur, dur], resets to 0.0 at `t >= dur`.
                    if t <= t_open_end {
                        self.music_box.cylinder_angle_rad =
                            (self.music_box.cylinder_angle_rad - base_omega * dt).rem_euclid(TAU);
                    } else if t >= t_close_start && t <= dur {
                        self.music_box.cylinder_angle_rad =
                            (self.music_box.cylinder_angle_rad + base_omega * dt).rem_euclid(TAU);
                    }

                    // Bone 2 (`sh2pc.exe` `0x0057b4f3..0x0057b58f`): `+3.75*PI*dt/dur` on (0.1*dur, 0.9*dur],
                    // clamped to `PI` (`0x40490fdb`) at `t >= 0.9*dur`.
                    if t > t_open_end && t <= t_close_start {
                        self.music_box.lid_angle_rad =
                            (self.music_box.lid_angle_rad + lid_omega * dt).rem_euclid(TAU);
                    } else if t >= t_close_start {
                        self.music_box.lid_angle_rad = PI;
                    }

                    // Bones 6, 7, 8 (`sh2pc.exe` `0x0057b5a6..0x0057b720`): `+5*PI*dt/dur` on [0, 0.1*dur],
                    // `-5*PI*dt/dur` on [0.9*dur, dur], resets to 0.0 at `t >= dur`.
                    if t <= t_open_end {
                        for angle in &mut self.music_box.figurine_angles_rad {
                            *angle = (*angle + base_omega * dt).rem_euclid(TAU);
                        }
                    } else if t >= t_close_start && t <= dur {
                        for angle in &mut self.music_box.figurine_angles_rad {
                            *angle = (*angle - base_omega * dt).rem_euclid(TAU);
                        }
                    }

                    if t >= dur {
                        self.music_box.playing = false;
                        self.music_box.cylinder_angle_rad = 0.0;
                        self.music_box.figurine_angles_rad = [0.0; 3];
                    }
                }

                out.instances.push(StageModelInstance {
                    kind: StageModelKind::HotelMusicBox,
                    model_kind_id: MODEL_KIND_HOTEL_MUSIC_BOX,
                    asset_rel_path: StageModelKind::HotelMusicBox.asset_rel_path(),
                    visible: true,
                    position_mm: HOTEL_MUSIC_BOX_POS_MM,
                    rotation_rad: [0.0, 0.0, 0.0],
                    anim_id: None,
                    bone_overrides: vec![
                        // Cylinder/base bone 0 (`sh2pc.exe` `0x0057b4d9`) & lid/crank bone 2 (`0x0057b588`)
                        BoneTransformOverride {
                            bone_index: 0,
                            translation_mm: [0.0, 0.0, 0.0],
                            rotation_rad: [self.music_box.cylinder_angle_rad, 0.0, 0.0],
                        },
                        BoneTransformOverride {
                            bone_index: 2,
                            translation_mm: [0.0, 0.0, 0.0],
                            rotation_rad: [self.music_box.lid_angle_rad, 0.0, 0.0],
                        },
                        // 3 Princess figurines: bones 6, 7, 8 (`sh2pc.exe` `0x0057b646`, `0x0057b658`, `0x0057b713`)
                        BoneTransformOverride {
                            bone_index: 6,
                            translation_mm: [0.0, 0.0, 0.0],
                            rotation_rad: [0.0, self.music_box.figurine_angles_rad[0], 0.0],
                        },
                        BoneTransformOverride {
                            bone_index: 7,
                            translation_mm: [0.0, 0.0, 0.0],
                            rotation_rad: [0.0, self.music_box.figurine_angles_rad[1], 0.0],
                        },
                        BoneTransformOverride {
                            bone_index: 8,
                            translation_mm: [0.0, 0.0, 0.0],
                            rotation_rad: [0.0, self.music_box.figurine_angles_rad[2], 0.0],
                        },
                    ],
                });
            }

            _ => {}
        }

        out
    }
}
