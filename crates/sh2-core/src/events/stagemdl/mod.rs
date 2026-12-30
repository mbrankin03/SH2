//! Animated Stage-Placed Models (`stagemdl.c` — `Event/chara_data_load.c` `mdl_list`).
//!
//! Manages dynamic 3D `.mdl` props placed inside stages via `mdl_list` or `EvRoomInit`,
//! verified 1:1 against retail `sh2pc.exe` and SH2:EE patches:
//! - **Old Man Coin in Garbage Chute (`Stage 13`, `0x071f`, `x_coinelder.mdl`)**:
//!   SH2:EE `Patches/OldManCoinFix.cpp` (gated on Flag `0x5f`).
//! - **Maria Resting in Brookhaven Room S3 (`Stage 20`, `0x0106`, `hhh_mar.mdl` +
//!   `demo/mar_hagureru/hhh_mar.anm`)**: `sh2pc.exe` `0x0058ee0f`, `0x008d8bbc`, `p_hhh_mar_anim[1]` `0x006e754c`.
//! - **Labyrinth West (`Stage 34`)**: Rotating Cube (`0x0522` `cub.mdl`, `0x00582c55`),
//!   Elevator Gate (`0x0530` `b_ell.mdl`, `0x00582fe2`), Spinning Fan (`0x0523` `fan.mdl`, `0x00583844`).
//! - **Labyrinth East (`Stage 35`)**: Abstract Daddy 24-bone wall pistons (`0x051f` `cda.mdl`, `0x005814a3`).
//! - **Labyrinth North (`Stage 36`)**: 6 Hanging Noose Ropes (`0x041c` `b_rop.mdl`, `0x0058020b`) and
//!   Prisoner Cage (`0x043a` `b_ori.mdl`, `0x0058035e`).
//! - **Hotel 1F Lobby (`Stage 40`)**: Music Box (`0x0524` `org.mdl`, `0x0057b3f0`) & 3F Corridor Key
//!   (`0x0747` `x_key3f.mdl`, `0x0057b96a`).
//! - **Hotel 2F (`Stage 41`)**: Employee Elevator (`0x0556` `evj.mdl`, `0x0057a486`).
//! - **Otherworld Hotel BF (`Stage 43`)**: Elevator (`0x0519` `evk.mdl`, `0x00577582`).
//! - **Rooftop Endings (`Stages 48..=51`)**: Bed/Frame (`0x0517` `lsi.mdl`, `0x0043f460`).
//! - **BFW Baldwin Mansion 1F (`Stage 55`)**: Door (`0x0572` `b_d2x.mdl`) & Statue swap (`0x0566`/`0x0567`).

mod eddie_meat;
mod hotel_and_wish;
mod labyrinth;
mod labyrinth_en;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_sh2_474;
mod types;

pub use eddie_meat::*;
pub use types::*;

use crate::ai::creatures::eddie::tables::HangingMeatPendulum;
use crate::events::stageparts::FLAG_CANNED_JUICE_USED;

/// Manages all dynamic stage-placed `.mdl` props (`stagemdl.c`).
#[derive(Debug, Clone)]
pub struct StageModelManager {
    /// Hotel Lobby Music Box & 3F Corridor Key animation state (`Stage 40`).
    pub music_box: MusicBoxAnimState,
    /// Labyrinth Rotating Cube Room state (`Stage 34`).
    pub labyrinth_cube: LabyrinthCubeState,
    /// Labyrinth Elevator Gates & Cabin descent state (`Stage 34`).
    pub labyrinth_elevator: LabyrinthElevatorState,
    /// Labyrinth Spinning Fan (`0x0523`, `fan.mdl`) accumulated yaw in radians (`Stage 34`).
    pub labyrinth_fan_yaw_rad: f32,
    /// Per-bone sinusoidal phase angles in radians for Abstract Daddy room wall pistons
    /// (`Stage 35`, `ps97`, `0x051f` `cda.mdl`, `sh2pc.exe` `0x01d83570..0x01d835d0`).
    pub abstract_daddy_piston_phases: [f32; 24],
    /// Stage 37 (`ps193`) 11 hanging meat carcass hitback pendulums (`enNIKCtrlMain` `0x0014ddd0`).
    pub eddie_meats: [HangingMeatPendulum; EDDIE_MEAT_COUNT],
    /// Hotel 2F Employee Elevator (`0x0556`, `evj.mdl`) door state (`Stage 41`).
    pub hotel_employee_elevator: HotelElevatorDoorState,
    /// Otherworld Hotel BF Elevator (`0x0519`, `evk.mdl`) door state (`Stage 43`).
    pub hotel_otherworld_elevator: HotelElevatorDoorState,
    /// Final Boss Rooftop Bed/Frame (`0x0517`, `lsi.mdl`) collapse timers (`Stages 48..=51`).
    pub rooftop_bed_frame: RooftopBedFrameState,
}

impl Default for StageModelManager {
    fn default() -> Self {
        Self {
            music_box: MusicBoxAnimState::default(),
            labyrinth_cube: LabyrinthCubeState::default(),
            labyrinth_elevator: LabyrinthElevatorState::default(),
            labyrinth_fan_yaw_rad: 0.0,
            abstract_daddy_piston_phases: [0.0; 24],
            eddie_meats: default_eddie_meats(),
            hotel_employee_elevator: HotelElevatorDoorState::default(),
            hotel_otherworld_elevator: HotelElevatorDoorState::default(),
            rooftop_bed_frame: RooftopBedFrameState::default(),
        }
    }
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
        self.music_box.key_3f_angle_rad = 0.0;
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

    /// Commands the Labyrinth Elevator gates (`Stage 34`) to open or close, returning the audio cue.
    ///
    /// Both `0x4655` (`0x00582e0d`) and `0x4653` (`0x00582ed2`) are always triggered at `1.0f`
    /// (`LabyrinthElevatorVolumeFix` only NOPs the `0.8` scale on `0x4654` at `0x00582f5e`).
    pub fn set_labyrinth_gate_open(
        &mut self,
        open: bool,
        _enable_sh2ee_fixes: bool,
    ) -> StageModelAudioCue {
        self.labyrinth_elevator.gate_target_open = open;
        self.labyrinth_elevator.gate_offset_mm = if open {
            self.labyrinth_elevator.gate_travel_mm
        } else {
            0.0
        };
        self.labyrinth_elevator.gate_open_ratio = if open { 1.0 } else { 0.0 };
        StageModelAudioCue {
            sound_id: if open {
                SE_LABYRINTH_GATE_OPEN
            } else {
                SE_LABYRINTH_GATE_CLOSE
            },
            volume: 1.0,
        }
    }

    /// Starts the Labyrinth Elevator descent toward `-45600.0 mm` (`Stage 34`).
    pub fn start_labyrinth_elevator_descent(&mut self) {
        self.labyrinth_elevator.descending = true;
        self.labyrinth_elevator.arrived = false;
    }

    /// Commands the Stage 41 Hotel 2F Employee Elevator (`0x0556`, `evj.mdl`) doors to open or close.
    pub fn set_hotel_employee_elevator_open(&mut self, open: bool) {
        self.hotel_employee_elevator.initialized = true;
        self.hotel_employee_elevator.target_open = open;
    }

    /// Commands the Stage 43 Otherworld Hotel BF Elevator (`0x0519`, `evk.mdl`) doors to open or close.
    pub fn set_hotel_otherworld_elevator_open(&mut self, open: bool) {
        self.hotel_otherworld_elevator.initialized = true;
        self.hotel_otherworld_elevator.target_open = open;
    }

    /// Injects a weapon hitback impulse into one of the 11 Stage 37 (`ps193`) hanging meat
    /// carcasses (`enNIKCtrlMain` `SLUS_202.28` `0x0014ddd0`, `Enemy/en_edb.c:2376-2395`).
    pub fn apply_eddie_meat_impulse(&mut self, meat_idx: usize, dir_xz: [f32; 2], impulse: f32) {
        if let Some(meat) = self.eddie_meats.get_mut(meat_idx) {
            meat.apply_impulse(dir_xz, impulse);
        }
    }

    /// Advances all active stage-placed `.mdl` prop animations and returns the stage's instances.
    #[must_use]
    pub fn tick(&mut self, input: &StageModelTickInput<'_>) -> StageModelTickOutput {
        let mut out = StageModelTickOutput::default();
        let dt = input.dt_secs.max(0.0);

        match input.stage_id {
            // Stage 13: Blue Creek / Wood Side exterior — Old Man Coin in garbage chute
            13 => {
                // Retail `sh2pc.exe` `0x008de900` hides `0x071f` once picked up (`flag_0 = 118`).
                // SH2:EE `OldManCoinFix` (`Patches/OldManCoinFix.cpp:24`) additionally gates
                // visibility on Flag `0x5f` (`95`, canned juice used in 2F laundry chute).
                let not_taken = !input.flags.get(FLAG_OLD_MAN_COIN_TAKEN);
                let visible = not_taken
                    && (!input.enable_sh2ee_fixes || input.flags.get(FLAG_CANNED_JUICE_USED));
                out.instances.push(StageModelInstance {
                    kind: StageModelKind::OldManCoin,
                    instance_id: 0,
                    model_kind_id: MODEL_KIND_OLD_MAN_COIN,
                    asset_rel_path: StageModelKind::OldManCoin.asset_rel_path(),
                    anm_rel_path: None,
                    visible,
                    position_mm: OLD_MAN_COIN_POS_MM,
                    // `sh2pc.exe` `0x008de900 + 0x18`: `rot.x = 1.960796` (`0x3ffafb5d`).
                    rotation_rad: [OLD_MAN_COIN_YAW_RAD, 0.0, 0.0],
                    anim_id: None,
                    anim_start_frame_offset: 0,
                    bone_overrides: Vec::new(),
                });
            }

            // Stage 20: Brookhaven Hospital 3F (Room S3) — Maria resting on bed
            20 => {
                let visible = input.flags.get(FLAG_MARIA_RESTING_ROOM_S3);
                out.instances.push(StageModelInstance {
                    kind: StageModelKind::MariaRestingRoomS3,
                    instance_id: 0,
                    model_kind_id: MODEL_KIND_MARIA_RESTING,
                    asset_rel_path: StageModelKind::MariaRestingRoomS3.asset_rel_path(),
                    anm_rel_path: StageModelKind::MariaRestingRoomS3.anm_rel_path(),
                    visible,
                    position_mm: MARIA_ROOM_S3_POS_MM,
                    rotation_rad: [0.0, MARIA_ROOM_S3_YAW_RAD, 0.0],
                    anim_id: Some(MARIA_ROOM_S3_ANIM_ID),
                    anim_start_frame_offset: 0,
                    bone_overrides: Vec::new(),
                });
            }

            // Stage 34: Labyrinth West — Rotating Cube (`0x0522`), Elevator Gate (`0x0530`), Fan (`0x0523`)
            34 => labyrinth::tick_stage34_labyrinth_w(self, input, dt, &mut out),
            // Stage 35: Labyrinth East (`ps97`) — Abstract Daddy 24-bone wall pistons (`0x051f`)
            35 => labyrinth_en::tick_stage35_labyrinth_e(self, input, dt, &mut out),
            // Stage 36: Labyrinth North — 6 Hanging Noose Ropes (`0x041c`) & Prisoner Cage (`0x043a`)
            36 => labyrinth_en::tick_stage36_labyrinth_n(input, &mut out),
            // Stage 37: Eddie Boss (`ps193`) — 11 Hanging Meat Carcasses (`0x0421`, `b_nik.mdl` + `b_nik.anm`)
            37 => eddie_meat::tick_stage37_eddie_boss(self, input, dt, &mut out),
            // Stage 40: Lakeview Hotel 1F Lobby — Music Box (`0x0524`) & 3F Corridor Key (`0x0747`)
            40 => hotel_and_wish::tick_stage40_hotel_lobby(self, input, dt, &mut out),
            // Stage 41: Lakeview Hotel 2F — Employee Elevator (`0x0556`)
            41 => hotel_and_wish::tick_stage41_hotel_employee_elevator(self, input, dt, &mut out),
            // Stage 43: Otherworld Hotel BF — Elevator (`0x0519`)
            43 => hotel_and_wish::tick_stage43_hotel_otherworld_elevator(self, input, dt, &mut out),
            // Stages 48..=51: Rooftop Final Boss Endings — Bed/Frame (`0x0517`)
            48..=51 => {
                hotel_and_wish::tick_stages48_51_rooftop_bed_frame(self, input, dt, &mut out)
            }
            // Stage 55: Born From a Wish Baldwin Mansion 1F — Door (`0x0572`) & Statue swap (`0x0566`/`0x0567`)
            55 => hotel_and_wish::tick_stage55_bfw_mansion(input, &mut out),

            _ => {}
        }

        out
    }
}
