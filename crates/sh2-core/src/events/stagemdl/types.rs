//! Constants and data types for animated stage-placed `.mdl` props (`stagemdl.c`).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

use crate::events::EventFlags;

/// Model kind ID for Lakeview Hotel Lobby Music Box (`Stage 40`, `sh2pc.exe` `0x0088a910`, `data/chr/item/org.mdl`).
pub const MODEL_KIND_HOTEL_MUSIC_BOX: u16 = 0x0524;
/// Model kind ID for Hotel 3F Corridor Key on Music Box (`Stage 40`, `sh2pc.exe` `0x0057b96a`, `data/chr/item/x_key3f.mdl`).
pub const MODEL_KIND_HOTEL_KEY_3F: u16 = 0x0747;
/// Model kind ID for Labyrinth Rotating Cube Room (`Stage 34`, `sh2pc.exe` `0x00582c55`, `data/chr/item/cub.mdl`).
pub const MODEL_KIND_LABYRINTH_CUBE: u16 = 0x0522;
/// Model kind ID for Labyrinth Spinning Fan (`Stage 34`, `sh2pc.exe` `0x00583844`, `data/chr/item/fan.mdl`).
pub const MODEL_KIND_LABYRINTH_FAN: u16 = 0x0523;
/// Model kind ID for Labyrinth Elevator Gate (`Stage 34`, `sh2pc.exe` `0x00582fe2`, `data/chr/item/b_ell.mdl`).
pub const MODEL_KIND_LABYRINTH_ELEVATOR_GATE: u16 = 0x0530;
/// Model kind ID for Labyrinth Hanging Noose Ropes (`Stage 36`, `sh2pc.exe` `0x0058020b`, `data/chr/item/b_rop.mdl`).
pub const MODEL_KIND_LABYRINTH_ROPE: u16 = 0x041c;
/// Model kind ID for Labyrinth Prisoner Cage (`Stage 36`, `sh2pc.exe` `0x0058035e`, `data/chr/item/b_ori.mdl`).
pub const MODEL_KIND_LABYRINTH_CAGE: u16 = 0x043a;
/// Model kind ID for Hotel 2F Employee Elevator (`Stage 41`, `sh2pc.exe` `0x0057a486`, `data/chr/item/evj.mdl`).
pub const MODEL_KIND_HOTEL_EMPLOYEE_ELEVATOR: u16 = 0x0556;
/// Model kind ID for Otherworld Hotel BF Elevator (`Stage 43`, `sh2pc.exe` `0x00577582`, `data/chr/item/evk.mdl`).
pub const MODEL_KIND_HOTEL_OTHERWORLD_ELEVATOR: u16 = 0x0519;
/// Model kind ID for Final Boss Rooftop Bed/Frame (`Stages 48..=51`, `sh2pc.exe` `0x0043f466`, `data/chr/item/lsi.mdl`).
pub const MODEL_KIND_ROOFTOP_BED_FRAME: u16 = 0x0517;
/// Model kind ID for BFW Baldwin Mansion 1F Door (`Stage 55`, `sh2pc.exe` `0x005729da`, `data/chr2/item/b_d2x.mdl`).
pub const MODEL_KIND_BFW_MANSION_DOOR: u16 = 0x0572;
/// Model kind ID for BFW Baldwin Mansion 1F Statue (intact, `Stage 55`, `sh2pc.exe` `0x00572b42`, `data/chr2/item/s0x.mdl`).
pub const MODEL_KIND_BFW_STATUE_INTACT: u16 = 0x0566;
/// Model kind ID for BFW Baldwin Mansion 1F Statue (moved/broken, `Stage 55`, `sh2pc.exe` `0x00572b66`, `data/chr2/item/s1x.mdl`).
pub const MODEL_KIND_BFW_STATUE_MOVED: u16 = 0x0567;
/// Model kind ID for Old Man Coin in Wood Side garbage chute (`Patches/OldManCoinFix.cpp:30`, `data/chr/item/x_coinelder.mdl`).
pub const MODEL_KIND_OLD_MAN_COIN: u16 = 0x071f;
/// Model kind ID for Maria resting in Brookhaven Room S3 (`sh2pc.exe` `0x0058ee0f`, `data/chr/mar/hhh_mar.mdl`).
pub const MODEL_KIND_MARIA_RESTING: u16 = 0x0106;
/// Model kind ID for Abstract Daddy room 24-bone wall pistons (`sh2pc.exe` `0x005814a5`, `data/chr/item/cda.mdl`).
pub const MODEL_KIND_ABSTRACT_DADDY_PISTONS: u16 = 0x051f;

/// Abstract Daddy wall pistons (`cda.mdl`) world position in `ps97` (`ACT2_LABYRINTH_E_MODEL_LIST`
/// `sh2pc.exe` `0x008d0010`).
pub const ABSTRACT_DADDY_PISTONS_POS_MM: [f32; 3] = [20_000.0, -1_000.0, 60_000.0];
/// Per-bone angular velocity table for `cda.mdl`'s 24 pistons (`sh2pc.exe` `0x008d0518`, `0x005814cc`).
pub const ABSTRACT_DADDY_PISTON_SPEEDS: [f32; 24] = [
    0.8462, 0.4614, 0.8548, 0.9873, 0.7685, 0.8462, 0.5648, 0.8747, 0.2136, 0.9875, 0.2469, 0.6745,
    0.4435, 0.6874, 0.7897, 0.6878, 0.4549, 0.1577, 0.6549, 0.5265, 0.9847, 0.5487, 0.7845, 0.4871,
];
/// Per-bone piston thrust axis/direction (`0=+X, 1=-X, 2=+Z, 3=-Z`, `sh2pc.exe` `0x008d0578`).
pub const ABSTRACT_DADDY_PISTON_DIRS: [u8; 24] = [
    2, 0, 0, 0, 1, 0, 0, 1, 2, 2, 1, 1, 3, 3, 3, 0, 1, 3, 3, 1, 2, 2, 1, 1,
];
/// Piston angular speed scale (`3.0`, `sh2pc.exe` `0x0062ede0` at `0x005814d3`).
pub const ABSTRACT_DADDY_PISTON_SPEED_SCALE: f32 = 3.0;
/// Piston sinusoidal half-stroke amplitude in mm (`212.5` mm -> `[0..425]` mm stroke, `sh2pc.exe` `0x0071d390`).
pub const ABSTRACT_DADDY_PISTON_AMPLITUDE_MM: f32 = 212.5;

/// Flag `118`: Old Man Coin (`0x071f`) picked up in Stage 13 courtyard (`tables_apart_stair_out.rs:179`, `sh2pc.exe` `0x008de900` `flag_0 = 118`).
pub const FLAG_OLD_MAN_COIN_TAKEN: usize = 118;
/// Flag `186` (`0xba`): Maria is resting on the bed in Brookhaven Hospital Room S3 (`Stage 20`).
pub const FLAG_MARIA_RESTING_ROOM_S3: usize = 186;
/// Flag `312` (`flag_work[9] & 0x01000000`): Close Labyrinth elevator gate & start descent (`sh2pc.exe` `0x00582eab`).
pub const FLAG_LABYRINTH_ELEVATOR_CLOSE: usize = 312;
/// Flag `313` (`flag_work[9] & 0x02000000`): Labyrinth elevator gate closed + 2.0 s wait elapsed (`0x00582fc4`).
pub const FLAG_LABYRINTH_ELEVATOR_CLOSED_READY: usize = 313;
/// Flag `314` (`flag_work[9] & 0x04000000`): Labyrinth elevator arrived; open gate after 2.0 s (`0x00582d71`).
pub const FLAG_LABYRINTH_ELEVATOR_OPEN: usize = 314;
/// Flag `315` (`flag_work[9] & 0x08000000`): Labyrinth elevator gate past `292.5 mm` open (`0x00582e77`).
pub const FLAG_LABYRINTH_ELEVATOR_OPENED: usize = 315;
/// Flag `653` (`flag_work[20] & 0x00002000`): Pause Labyrinth elevator gate update (`0x00582d60`).
pub const FLAG_LABYRINTH_ELEVATOR_PAUSE: usize = 653;
/// Flag `355` (`0x163`): First of 6 pulled Labyrinth noose rope flags (`355..=360`, `sh2pc.exe` `0x00580210`).
pub const FLAG_LABYRINTH_ROPE_BASE: usize = 355;
/// Flag `367` (`flag_work[11] & 0x8000`): Labyrinth prisoner cage (`0x043a`) raised (`sh2pc.exe` `0x0058034e`).
pub const FLAG_LABYRINTH_CAGE_RAISED: usize = 367;
/// Flag `398`: Hotel 3F Corridor Key (`0x0747`) picked up (`ACT2_HOTEL_1F_F_MODEL_LIST` `0x008cb970`).
pub const FLAG_HOTEL_KEY_3F_TAKEN: usize = 398;
/// Flag `472`: Hotel Lobby Music Box solved (`ACT2_HOTEL_1F_F_MODEL_LIST` `0x008cb970`).
pub const FLAG_HOTEL_MUSIC_BOX_SOLVED: usize = 472;
/// Flag `447` (`flag_work[13] & 0x80000000`): Hotel 2F Employee Elevator (`0x0556`) doors closed (`sh2pc.exe` `0x0057a2a2`).
pub const FLAG_HOTEL_EMPLOYEE_ELEVATOR_CLOSED: usize = 447;
/// Flag `479` (`flag_work[14] & 0x80000000`): Otherworld Hotel BF Elevator (`0x0519`) doors closed (`sh2pc.exe` `0x0057743c`, `0x00577571`).
pub const FLAG_HOTEL_OTHERWORLD_ELEVATOR_CLOSED: usize = 479;
/// Flag `503` (`flag_work[15] & 0x00800000`): Rooftop `lsi.mdl` (`0x0517`) phase-1 collapse (`sh2pc.exe` `0x0043f47d`).
pub const FLAG_ROOFTOP_BED_DROP_PHASE1: usize = 503;
/// Flag `504` (`flag_work[15] & 0x01000000`): Rooftop `lsi.mdl` (`0x0517`) phase-2 collapse (`sh2pc.exe` `0x0043f59c`).
pub const FLAG_ROOFTOP_BED_DROP_PHASE2: usize = 504;
/// Flag `722` (`flag_work[22] & 0x00040000`): BFW Baldwin Mansion statue swapped (`0x0566` -> `0x0567`, `sh2pc.exe` `0x00572b2b`).
pub const FLAG_BFW_STATUE_SWAPPED: usize = 722;

/// Hotel Music Box base & figurine angular span (`5 * PI` rad = `15.707964`, `sh2pc.exe` `0x00715cf8`).
pub const MUSIC_BOX_ROTATION_SPAN_RAD: f32 = 5.0 * PI;
/// Hotel Music Box lid/crank (bone 2) angular span (`3.75 * PI` rad = `11.7809725`, `sh2pc.exe` `0x00715cf4`).
pub const MUSIC_BOX_LID_SPAN_RAD: f32 = 3.75 * PI;
/// Hotel Music Box opening phase end ratio (`0.1`, `sh2pc.exe` `0x0069e7e8`).
pub const MUSIC_BOX_PHASE_OPEN_END: f32 = 0.1;
/// Hotel Music Box closing phase start ratio (`0.9`, `sh2pc.exe` `0x0069f3a8`).
pub const MUSIC_BOX_PHASE_CLOSE_START: f32 = 0.9;
/// Hotel 3F Key (`0x0747`) music-box orbit start time in seconds (`1.5` s, `sh2pc.exe` `0x0057b970`).
pub const HOTEL_KEY_3F_ORBIT_START_SECS: f32 = 1.5;
/// Hotel 3F Key (`0x0747`) music-box orbit end time in seconds (`13.5` s, `sh2pc.exe` `0x0057b970`).
pub const HOTEL_KEY_3F_ORBIT_END_SECS: f32 = 13.5;
/// Hotel 3F Key (`0x0747`) orbit duration reciprocal (`1.0 / 15.0 = 0.06666667`, `sh2pc.exe` `0x0057b990`).
pub const HOTEL_KEY_3F_ORBIT_INV_DUR: f32 = 1.0 / 15.0;
/// Hotel 3F Key (`0x0747`) orbit radius in PS2 mm (`135.0` mm, `sh2pc.exe` `0x0057b9c0`).
pub const HOTEL_KEY_3F_ORBIT_RADIUS_MM: f32 = 135.0;
/// Hotel 3F Key (`0x0747`) orbit center offset in PS2 mm (`-103.0` mm, `sh2pc.exe` `0x0057b9c8`).
pub const HOTEL_KEY_3F_ORBIT_OFFSET_MM: f32 = 103.0;
/// Hotel 3F Key (`0x0747`) initial orbit phase offset (`PI / 4 = 0.7853982`, `sh2pc.exe` `0x0057b9b0`).
pub const HOTEL_KEY_3F_ORBIT_PHASE_OFFSET_RAD: f32 = FRAC_PI_4;
/// Hotel 3F Key (`0x0747`) settled orbit angle at `t >= 13.5` (`0x410a3ae6` = `8.6393795` rad, `sh2pc.exe` `0x0057ba20`).
pub const HOTEL_KEY_3F_SETTLED_ANGLE_RAD: f32 = 8.639_379_5;
/// Hotel 3F Key (`0x0747`) world placement before Music Box solved (`ACT2_HOTEL_1F_F_MODEL_LIST` `0x008cb970`).
pub const HOTEL_KEY_3F_PRE_POS_MM: [f32; 3] = [-20_013.0, -528.5, 24_134.5];
/// Hotel 3F Key (`0x0747`) world rotation before Music Box solved (`ACT2_HOTEL_1F_F_MODEL_LIST` `0x008cb970`).
pub const HOTEL_KEY_3F_PRE_ROT_RAD: [f32; 3] = [-FRAC_PI_2, 0.0, -2.443_461];
/// Hotel 3F Key (`0x0747`) world placement after Music Box solved (`ACT2_HOTEL_1F_F_MODEL_LIST` `0x008cb970`).
pub const HOTEL_KEY_3F_POST_POS_MM: [f32; 3] = [-19_987.0, -528.5, 23_865.5];
/// Hotel 3F Key (`0x0747`) world rotation after Music Box solved (`ACT2_HOTEL_1F_F_MODEL_LIST` `0x008cb970`).
pub const HOTEL_KEY_3F_POST_ROT_RAD: [f32; 3] = [-FRAC_PI_2, 0.0, 0.698_132];

/// Hotel Lobby Music Box world placement in PS2 mm (`sh2pc.exe` `0x008cb970`).
pub const HOTEL_MUSIC_BOX_POS_MM: [f32; 3] = [-20_000.0, 0.0, 24_000.0];
/// Labyrinth Rotating Cube world placement in PS2 mm (`Stage 34`, `sh2pc.exe` `0x008d1368`).
pub const LABYRINTH_CUBE_POS_MM: [f32; 3] = [20_000.0, -400.0, -24_050.0];
/// Labyrinth Elevator Gate world placement in PS2 mm (`Stage 34`, `sh2pc.exe` `0x008d12c8`).
pub const LABYRINTH_ELEVATOR_GATE_POS_MM: [f32; 3] = [-19_062.5, 0.0, -100_000.0];
/// Labyrinth Spinning Fan (`0x0523`, `fan.mdl`) world placement in PS2 mm (`Stage 34`, `ACT2_LABYRINTH_W_MODEL_LIST`).
pub const LABYRINTH_FAN_POS_MM: [f32; 3] = [20_000.002, -2_478.122_6, -100_000.0];
/// Labyrinth Spinning Fan (`0x0523`, `fan.mdl`) base Euler rotation (`Stage 34`, `ACT2_LABYRINTH_W_MODEL_LIST`).
#[allow(clippy::approx_constant)]
pub const LABYRINTH_FAN_BASE_ROT_RAD: [f32; 3] = [0.0, 1e-6, 3.141_592];
/// Labyrinth Spinning Fan angular speed (`PI` rad/s, `sh2pc.exe` `0x006a7938` at `0x00583850`).
pub const LABYRINTH_FAN_SPEED_RAD_PER_SEC: f32 = PI;

/// Labyrinth Hanging Noose Rope (`0x041c`, `b_rop.mdl`) pulled vertical drop in PS2 mm (`155.5` = `0x431b8000`, `sh2pc.exe` `0x00580200`).
pub const LABYRINTH_ROPE_PULLED_Y_MM: f32 = 155.5;
/// Labyrinth Hanging Noose Rope (`0x041c`) 6 placements `(pos_mm, rot_rad)` (`Stage 36`, `ACT2_LABYRINTH_N_MODEL_LIST` `0x008cef00`).
pub const LABYRINTH_ROPE_PLACEMENTS: [([f32; 3], [f32; 3]); 6] = [
    ([139_400.0, 0.0, -59_400.0], [0.0, 0.0, 0.0]),
    ([140_000.0, 0.0, -59_400.0], [0.0, 0.43, 0.0]),
    ([140_600.0, 0.0, -59_400.0], [0.0, -0.46, 0.0]),
    ([140_600.0, 0.0, -60_600.0], [0.0, 0.43, 0.0]),
    ([140_000.0, 0.0, -60_600.0], [0.0, -0.61, 0.0]),
    ([139_400.0, 0.0, -60_600.0], [1e-6, 1.082_104, 0.0]),
];
/// Labyrinth Prisoner Cage (`0x043a`, `b_ori.mdl`) base world placement in PS2 mm (`Stage 36`, `ACT2_LABYRINTH_N_MODEL_LIST`).
pub const LABYRINTH_CAGE_POS_MM: [f32; 3] = [56_550.0, 0.0, -62_000.0];
/// Labyrinth Prisoner Cage (`0x043a`) raise offset along `-Y` when Flag `367` is set (`1000.0` mm, `sh2pc.exe` `0x006388c8` at `0x00580366`).
pub const LABYRINTH_CAGE_RAISE_MM: f32 = 1_000.0;

/// Hotel 2F Employee Elevator (`0x0556`, `evj.mdl`) world placement (`Stage 41`, `ACT2_HOTEL_2F_F_MODEL_LIST` `0x008ca2a0`).
pub const HOTEL_EMPLOYEE_ELEVATOR_POS_MM: [f32; 3] = [60_450.0, 0.0, -60_000.0];
/// Hotel 2F Employee Elevator (`0x0556`) max door open offset (`300.0` mm = `0x43960000`, `sh2pc.exe` `0x0057a2bf`).
pub const HOTEL_EMPLOYEE_ELEVATOR_MAX_OPEN_MM: f32 = 300.0;
/// Hotel 2F Employee Elevator (`0x0556`) door speed (`300.0` mm/s, `sh2pc.exe` `0x0069f3fc` at `0x0057a840`).
pub const HOTEL_EMPLOYEE_ELEVATOR_SPEED_MM_PER_SEC: f32 = 300.0;

/// Otherworld Hotel BF Elevator (`0x0519`, `evk.mdl`) world placement (`Stage 43`, `ACT2_HOTEL_BF_B_MODEL_LIST` `0x008c8b90`).
pub const HOTEL_OTHERWORLD_ELEVATOR_POS_MM: [f32; 3] = [-15_512.5, 0.0, -56_600.0];
/// Otherworld Hotel BF Elevator (`0x0519`) initial open offset (`250.0` mm = `0x437a0000`, `sh2pc.exe` `0x00577480`).
pub const HOTEL_OTHERWORLD_ELEVATOR_MAX_OPEN_MM: f32 = 250.0;
/// Otherworld Hotel BF Elevator (`0x0519`) door close speed (`200.0` mm/s = `0x43480000`, `sh2pc.exe` `0x00577995`).
pub const HOTEL_OTHERWORLD_ELEVATOR_SPEED_MM_PER_SEC: f32 = 200.0;

/// Final Boss Rooftop Bed/Frame (`0x0517`, `lsi.mdl`) world placement across Stages `48..=51`
/// (`sh2pc.exe` `0x007b087c`, `0x007b1594`, `0x007b21a4`, `0x008c6b34`).
pub const ROOFTOP_BED_FRAME_POS_MM: [f32; 3] = [60_000.0, -8_000.0, 60_000.0];
/// Rooftop `lsi.mdl` gravitational drop acceleration coefficient (`1000.0` mm/s^2, `sh2pc.exe` `0x006388c8` at `0x0043f4c5`).
pub const ROOFTOP_BED_DROP_ACCEL_MM_PER_SEC2: f32 = 1_000.0;
/// Rooftop `lsi.mdl` phase-1 falling bone indices (`Flag 503`, `sh2pc.exe` `0x0043f4a8..0x0043f594`).
pub const ROOFTOP_BED_PHASE1_BONES: [u8; 4] = [0x12, 0x13, 0x32, 0x33];
/// Rooftop `lsi.mdl` phase-2 falling bone indices (`Flag 504`, `sh2pc.exe` `0x0043f5c4..0x0043f6b0`).
pub const ROOFTOP_BED_PHASE2_BONES: [u8; 4] = [0x1e, 0x1f, 0x3e, 0x3f];

/// BFW Baldwin Mansion 1F Door (`0x0572`, `b_d2x.mdl`) placement (`Stage 55`, `ACT2_WISH_1F_MODEL_LIST` `0x008c4080`).
pub const BFW_MANSION_DOOR_POS_MM: [f32; 3] = [-20_256.553, 0.0, 20_394.256];
/// BFW Baldwin Mansion 1F Door (`0x0572`) rotation (`Stage 55`, `ACT2_WISH_1F_MODEL_LIST` `0x008c4080`).
pub const BFW_MANSION_DOOR_ROT_RAD: [f32; 3] = [0.0, 1.396_263, 0.0];
/// BFW Baldwin Mansion 1F Statue (`0x0566`/`0x0567`) placement (`Stage 55`, `sh2pc.exe` `0x008c4630`).
pub const BFW_STATUE_POS_MM: [f32; 3] = [-19_000.0, 0.0, 20_600.0];

/// Old Man Coin world placement in PS2 mm (`sh2pc.exe` `0x008de900` + `0x08`).
pub const OLD_MAN_COIN_POS_MM: [f32; 3] = [-103_369.96, -495.0, 9_170.001];
/// Old Man Coin world yaw in radians (`0x3ffafb5d`, `sh2pc.exe` `0x008de900` + `0x18`).
pub const OLD_MAN_COIN_YAW_RAD: f32 = 1.960_796;

/// Labyrinth Rotating Cube quarter-turn angle (`PI / 2` rad = `1.5707964`, `sh2pc.exe` `0x006a14e4`).
pub const LABYRINTH_CUBE_STEP_RAD: f32 = FRAC_PI_2;
/// Labyrinth Rotating Cube 4x4 `(x_step * 4 + y_step)` doorway alignment table (`sh2pc.exe` `0x008d14d4`).
///
/// Value `> 0` sets flag bit `0x20` (`sh2pc.exe` `0x00582cdd`); value `> 1` sets flag bit `0x40` (`0x00582cf2`).
pub const LABYRINTH_CUBE_ALIGNMENT_TABLE: [u8; 16] =
    [2, 1, 2, 0, 1, 0, 1, 0, 0, 1, 1, 0, 0, 0, 0, 0];

/// Labyrinth Elevator bottom floor Y coordinate in PS2 mm (`-45600.0`, `sh2pc.exe` `0x0071eb68`).
pub const LABYRINTH_ELEVATOR_BOTTOM_Y_MM: f32 = -45_600.0;
/// Labyrinth Elevator speed factor (`500.0 mm/s`, `sh2pc.exe` `0x0062d230`).
pub const LABYRINTH_ELEVATOR_SPEED_MM_PER_SEC: f32 = 500.0;
/// Labyrinth Elevator Gate travel distance in PS2 mm (`450.0` = `0x43e10000`, `sh2pc.exe` `0x00582fd0`).
pub const LABYRINTH_ELEVATOR_GATE_TRAVEL_MM: f32 = 450.0;
/// Labyrinth Elevator Gate translation speed in PS2 mm/s (`1000.0` = `0x447a0000`, `sh2pc.exe` `0x00582f06`).
pub const LABYRINTH_ELEVATOR_GATE_SPEED_MM_PER_SEC: f32 = 1_000.0;
/// Labyrinth Elevator Gate acceleration in PS2 mm/s^2 (`800.0`, `sh2pc.exe` `0x006c86a8` at `0x00582e24`/`0x00582ee9`).
pub const LABYRINTH_ELEVATOR_GATE_ACCEL_MM_PER_SEC2: f32 = 800.0;
/// Labyrinth Elevator Gate wait delay in seconds before setting `flag(313)` / opening after `flag(314)` (`2.0`, `sh2pc.exe` `0x006315bc`).
pub const LABYRINTH_ELEVATOR_GATE_WAIT_SECS: f32 = 2.0;
/// Labyrinth Elevator Gate opening threshold in PS2 mm that sets `flag(315)` (`292.5`, `sh2pc.exe` `0x0071eb6c` at `0x00582e64`).
pub const LABYRINTH_ELEVATOR_GATE_OPEN_FLAG_MM: f32 = 292.5;

/// Labyrinth Elevator sound IDs (`sh2pc.exe` `0x005831ad` & `Patches/LabyrinthElevatorVolumeFix.cpp:48`).
pub const SE_LABYRINTH_ELEVATOR_LOOP: u16 = 0x4653;
pub const SE_LABYRINTH_ELEVATOR_STOP: u16 = 0x4654;
pub const SE_LABYRINTH_GATE_OPEN: u16 = 0x4655;
pub const SE_LABYRINTH_GATE_CLOSE: u16 = 0x4656;

/// Maria resting world position in Brookhaven Room S3 in PS2 mm (`sh2pc.exe` `0x008d85fc`).
pub const MARIA_ROOM_S3_POS_MM: [f32; 3] = [99_742.56, 203.282_56, 58_623.12];
/// Maria resting yaw in radians (`PI` = `0x40490fdb`, `sh2pc.exe` `0x0058ee2c`).
pub const MARIA_ROOM_S3_YAW_RAD: f32 = PI;
/// Maria resting animation ID (`0x0d49`, `sh2pc.exe` `0x0058ee39`, `p_hhh_mar_anim[1]` `0x006e754c`:
/// frames `0..=71`, `speed_q12 = 2048` = `15.0` fps, looping).
pub const MARIA_ROOM_S3_ANIM_ID: u16 = 0x0d49;
/// Maria resting `.anm` relative path under `data/` (`sh2pc.exe` `0x008d8bbc` + `0x08` -> `0x007d54c8` -> `0x006675fc`).
pub const MARIA_ROOM_S3_ANM_REL_PATH: &str = "demo/mar_hagureru/hhh_mar.anm";

/// Identifies which stage-placed `.mdl` prop an instance represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StageModelKind {
    /// Hotel Lobby Music Box (`Stage 40`, `0x0524`, `data/chr/item/org.mdl`).
    HotelMusicBox,
    /// Hotel 3F Corridor Key orbiting on Music Box (`Stage 40`, `0x0747`, `data/chr/item/x_key3f.mdl`).
    HotelKey3F,
    /// Labyrinth Rotating Cube Room (`Stage 34`, `0x0522`, `data/chr/item/cub.mdl`).
    LabyrinthRotatingCube,
    /// Labyrinth Spinning Fan (`Stage 34`, `0x0523`, `data/chr/item/fan.mdl`).
    LabyrinthFan,
    /// Labyrinth Elevator Gate (`Stage 34`, `0x0530`, `data/chr/item/b_ell.mdl`).
    LabyrinthElevatorGate,
    /// Labyrinth Hanging Noose Ropes (`Stage 36`, `0x041c`, `data/chr/item/b_rop.mdl`, 6 instances).
    LabyrinthRope,
    /// Labyrinth Prisoner Cage (`Stage 36`, `0x043a`, `data/chr/item/b_ori.mdl`).
    LabyrinthCage,
    /// Hotel 2F Employee Elevator (`Stage 41`, `0x0556`, `data/chr/item/evj.mdl`).
    HotelEmployeeElevator,
    /// Otherworld Hotel BF Elevator (`Stage 43`, `0x0519`, `data/chr/item/evk.mdl`).
    HotelOtherworldElevator,
    /// Final Boss Rooftop Bed/Frame (`Stages 48..=51`, `0x0517`, `data/chr/item/lsi.mdl`).
    RooftopBedFrame,
    /// BFW Baldwin Mansion 1F Door (`Stage 55`, `0x0572`, `data/chr2/item/b_d2x.mdl`).
    BfwMansionDoor,
    /// BFW Baldwin Mansion 1F Intact Statue (`Stage 55`, `0x0566`, `data/chr2/item/s0x.mdl`).
    BfwStatueIntact,
    /// BFW Baldwin Mansion 1F Moved Statue (`Stage 55`, `0x0567`, `data/chr2/item/s1x.mdl`).
    BfwStatueMoved,
    /// Old Man Coin in Garbage Chute (`Stage 13`, `0x071f`, `data/chr/item/x_coinelder.mdl`).
    OldManCoin,
    /// Maria Resting in Brookhaven Room S3 (`Stage 20`, `0x0106`, `data/chr/mar/hhh_mar.mdl`).
    MariaRestingRoomS3,
    /// Abstract Daddy Room 24-Bone Wall Pistons (`Stage 35`, `ps97`, `0x051f`, `data/chr/item/cda.mdl`).
    AbstractDaddyPistons,
    /// Eddie Boss Room 2 (`ps193`) Hanging Meat Carcasses (`Stage 37`, `0x0421`, `data/chr/item/b_nik.mdl`, 11 instances).
    EddieHangingMeat,
}

impl StageModelKind {
    /// Returns the original PS2/PC `chara_data_load` model kind ID.
    #[inline]
    #[must_use]
    pub const fn model_kind_id(self) -> u16 {
        match self {
            Self::HotelMusicBox => MODEL_KIND_HOTEL_MUSIC_BOX,
            Self::HotelKey3F => MODEL_KIND_HOTEL_KEY_3F,
            Self::LabyrinthRotatingCube => MODEL_KIND_LABYRINTH_CUBE,
            Self::LabyrinthFan => MODEL_KIND_LABYRINTH_FAN,
            Self::LabyrinthElevatorGate => MODEL_KIND_LABYRINTH_ELEVATOR_GATE,
            Self::LabyrinthRope => MODEL_KIND_LABYRINTH_ROPE,
            Self::LabyrinthCage => MODEL_KIND_LABYRINTH_CAGE,
            Self::HotelEmployeeElevator => MODEL_KIND_HOTEL_EMPLOYEE_ELEVATOR,
            Self::HotelOtherworldElevator => MODEL_KIND_HOTEL_OTHERWORLD_ELEVATOR,
            Self::RooftopBedFrame => MODEL_KIND_ROOFTOP_BED_FRAME,
            Self::BfwMansionDoor => MODEL_KIND_BFW_MANSION_DOOR,
            Self::BfwStatueIntact => MODEL_KIND_BFW_STATUE_INTACT,
            Self::BfwStatueMoved => MODEL_KIND_BFW_STATUE_MOVED,
            Self::OldManCoin => MODEL_KIND_OLD_MAN_COIN,
            Self::MariaRestingRoomS3 => MODEL_KIND_MARIA_RESTING,
            Self::AbstractDaddyPistons => MODEL_KIND_ABSTRACT_DADDY_PISTONS,
            Self::EddieHangingMeat => super::eddie_meat::MODEL_KIND_EDDIE_HANGING_MEAT,
        }
    }

    /// Returns the canonical relative `.mdl` path under `data/` (`sh2pc.exe` `item_list` `0x0088a910`
    /// and `0x008d8bbc` for Maria Room S3 `0x0106`).
    #[inline]
    #[must_use]
    pub const fn asset_rel_path(self) -> &'static str {
        match self {
            Self::HotelMusicBox => "chr/item/org.mdl",
            Self::HotelKey3F => "chr/item/x_key3f.mdl",
            Self::LabyrinthRotatingCube => "chr/item/cub.mdl",
            Self::LabyrinthFan => "chr/item/fan.mdl",
            Self::LabyrinthElevatorGate => "chr/item/b_ell.mdl",
            Self::LabyrinthRope => "chr/item/b_rop.mdl",
            Self::LabyrinthCage => "chr/item/b_ori.mdl",
            Self::HotelEmployeeElevator => "chr/item/evj.mdl",
            Self::HotelOtherworldElevator => "chr/item/evk.mdl",
            Self::RooftopBedFrame => "chr/item/lsi.mdl",
            Self::BfwMansionDoor => "chr2/item/b_d2x.mdl",
            Self::BfwStatueIntact => "chr2/item/s0x.mdl",
            Self::BfwStatueMoved => "chr2/item/s1x.mdl",
            Self::OldManCoin => "chr/item/x_coinelder.mdl",
            Self::MariaRestingRoomS3 => "chr/mar/hhh_mar.mdl",
            Self::AbstractDaddyPistons => "chr/item/cda.mdl",
            Self::EddieHangingMeat => "chr/item/b_nik.mdl",
        }
    }

    /// Returns the optional relative `.anm` path under `data/` for skeletally animated stage models.
    #[inline]
    #[must_use]
    pub const fn anm_rel_path(self) -> Option<&'static str> {
        match self {
            Self::MariaRestingRoomS3 => Some(MARIA_ROOM_S3_ANM_REL_PATH),
            Self::EddieHangingMeat => Some(super::eddie_meat::EDDIE_MEAT_ANM_REL_PATH),
            _ => None,
        }
    }
}

/// Per-bone local transform override applied to a stage-placed `.mdl` skeleton.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoneTransformOverride {
    /// Target bone index in the `.mdl` skeleton.
    pub bone_index: u8,
    /// Local translation offset in PS2 mm `[x, y, z]`.
    pub translation_mm: [f32; 3],
    /// Local Euler rotation in radians `[pitch_x, yaw_y, roll_z]`.
    pub rotation_rad: [f32; 3],
}

/// Positional sound cue emitted by an animated stage model (e.g. Labyrinth lift gates & descent).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StageModelAudioCue {
    /// Retail `sddata.bin` sound effect ID (`0x4653`..`0x4656`).
    pub sound_id: u16,
    /// Normalized playback volume (`1.0` with SH2:EE `LabyrinthElevatorVolumeFix`, `0.8` vanilla).
    pub volume: f32,
}

/// Runtime descriptor for a placed stage `.mdl` prop ready for `sh2-renderer` consumption.
#[derive(Debug, Clone, PartialEq)]
pub struct StageModelInstance {
    /// Prop kind identifier.
    pub kind: StageModelKind,
    /// Per-kind instance index (e.g. `0..=5` for Stage 36's 6 `b_rop.mdl` hanging ropes).
    pub instance_id: u8,
    /// Original PS2/PC `chara_data_load` model kind ID.
    pub model_kind_id: u16,
    /// Relative `.mdl` path under `data/`.
    pub asset_rel_path: &'static str,
    /// Optional relative `.anm` path under `data/` when driven by a skeletal clip (`anim_id`).
    pub anm_rel_path: Option<&'static str>,
    /// Whether this prop should currently be rendered.
    pub visible: bool,
    /// World-space position in PS2 mm `[x, y, z]`.
    pub position_mm: [f32; 3],
    /// World-space Euler rotation in radians `[pitch_x, yaw_y, roll_z]`.
    pub rotation_rad: [f32; 3],
    /// Optional skeletal animation ID (e.g. `0x0d49` for Maria resting on bed, `8301..=8303` for `b_nik.anm`).
    pub anim_id: Option<u16>,
    /// Initial frame offset within `anim_id`'s clip applied when the instance first initializes its
    /// animation clock (`_920` `SLUS_202.28` `0x0034c470` / `sh2pc.exe` `0x00555594`).
    pub anim_start_frame_offset: u16,
    /// Per-bone local transform overrides (cylinder, figurines, rotating cube bone 1, lift gates).
    pub bone_overrides: Vec<BoneTransformOverride>,
}

/// Hotel Lobby Music Box runtime animation state (`Stage 40`, `sh2pc.exe` `0x0057b400..0x0057ba50`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct MusicBoxAnimState {
    /// Whether the music box tune is currently playing.
    pub playing: bool,
    /// Elapsed playback time in seconds (`0x01d83350`).
    pub elapsed_secs: f32,
    /// Total tune duration in seconds.
    pub duration_secs: f32,
    /// Base/cylinder bone `0` rotation angle in radians (`0x01d83354`).
    pub cylinder_angle_rad: f32,
    /// Lid/crank bone `2` rotation angle in radians (`0x01d8335c`, clamps to `PI` at `>= 0.9 * dur`).
    pub lid_angle_rad: f32,
    /// Per-figurine Y rotation angles for bones `6`, `7`, `8` (`0x01d8336c`, `0x01d83370`, `0x01d83374`).
    pub figurine_angles_rad: [f32; 3],
    /// Hotel 3F Corridor Key (`0x0747`) bone 0 Z-spin angle in radians (`0x01d83384`).
    pub key_3f_angle_rad: f32,
}

/// Labyrinth Rotating Cube Room state (`Stage 34`, `sh2pc.exe` `0x00582bd0`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LabyrinthCubeState {
    /// Quarter-turn index around X axis (`0..=3`, `edi`).
    pub x_quarter_turns: u8,
    /// Quarter-turn index around Y axis (`0..=3`, `ebx`).
    pub y_quarter_turns: u8,
    /// Doorway alignment bit `0x20` (`table[x*4 + y] > 0`).
    pub doorway_flag_20: bool,
    /// Doorway alignment bit `0x40` (`table[x*4 + y] > 1`).
    pub doorway_flag_40: bool,
}

/// Labyrinth Elevator Gates & Cabin descent state (`Stage 34`, `sh2pc.exe` `0x00582d60`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LabyrinthElevatorState {
    /// Whether the elevator cabin is currently descending.
    pub descending: bool,
    /// Current cabin Y position in PS2 mm (`0.0` top -> `-45600.0` bottom).
    pub cabin_y_mm: f32,
    /// Gate open ratio (`0.0` closed -> `1.0` fully open). Default `1.0` (`450.0 mm`, wide open).
    pub gate_open_ratio: f32,
    /// Target gate open state (`true` = opening, `false` = closing).
    pub gate_target_open: bool,
    /// Gate translation travel in PS2 mm when fully open (`450.0 mm`, `0x006c86e0`).
    pub gate_travel_mm: f32,
    /// Current gate offset in PS2 mm (`_DAT_01d83610`: `450.0` open -> `0.0` closed).
    pub gate_offset_mm: f32,
    /// Current gate speed in PS2 mm/s (`_DAT_01d83614`, ramps by `800*dt` capped at `1000`).
    pub gate_velocity_mm_per_sec: f32,
    /// Delay timer after gate closes before setting `flag(313)` (`_DAT_01d83618`, `> 2.0 s`).
    pub close_wait_secs: f32,
    /// Delay timer after `flag(314)` before gate opens (`_DAT_01d8361c`, `> 2.0 s`).
    pub open_wait_secs: f32,
    /// Tracks whether the arrival stop sound (`0x4654`) has already fired.
    pub arrived: bool,
    /// Accumulated audio fade time in seconds (`0x01d835e4`, stepped by `LabyrinthElevatorVolumeFix` `1/60` vs `1/30`).
    pub audio_fade_secs: f32,
}

impl Default for LabyrinthElevatorState {
    fn default() -> Self {
        Self {
            descending: false,
            cabin_y_mm: 0.0,
            gate_open_ratio: 1.0,
            gate_target_open: true,
            gate_travel_mm: LABYRINTH_ELEVATOR_GATE_TRAVEL_MM,
            gate_offset_mm: LABYRINTH_ELEVATOR_GATE_TRAVEL_MM,
            gate_velocity_mm_per_sec: 0.0,
            close_wait_secs: 0.0,
            open_wait_secs: 0.0,
            arrived: false,
            audio_fade_secs: 0.0,
        }
    }
}

/// Sliding two-leaf elevator door state for Stage 41 (`evj.mdl`, `0x01d83348`) and
/// Stage 43 (`evk.mdl`, `0x01d83140`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HotelElevatorDoorState {
    /// Current per-leaf Z opening distance in PS2 mm (`0.0` closed -> `max_open_mm` open).
    pub open_offset_mm: f32,
    /// Whether the doors are actively opening (`true`) or closing (`false`).
    pub target_open: bool,
    /// Tracks whether the initial flag-based state has been synchronized.
    pub initialized: bool,
}

impl Default for HotelElevatorDoorState {
    fn default() -> Self {
        Self {
            open_offset_mm: 0.0,
            target_open: true,
            initialized: false,
        }
    }
}

/// Rooftop Final Boss Bed/Frame (`0x0517`, `lsi.mdl`, Stages `48..=51`) collapse timers
/// (`sh2pc.exe` `0x0093295c` for Flag `503`, `0x00932910` for Flag `504`).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RooftopBedFrameState {
    /// Elapsed collapse time in seconds for phase 1 (bones `0x12, 0x13, 0x32, 0x33`).
    pub phase1_secs: f32,
    /// Elapsed collapse time in seconds for phase 2 (bones `0x1e, 0x1f, 0x3e, 0x3f`).
    pub phase2_secs: f32,
}

/// Inputs to [`super::StageModelManager::tick`] for one simulation step.
#[derive(Debug, Clone, Copy)]
pub struct StageModelTickInput<'a> {
    /// Retail stage ID (`1..=58`).
    pub stage_id: u16,
    /// Delta time in seconds (e.g. `1.0 / 60.0` or `1.0 / 30.0`).
    pub dt_secs: f32,
    /// Global `16384`-bit story progression flag bank.
    pub flags: &'a EventFlags,
    /// Whether SH2:EE fixes (`OldManCoinFix`, `LabyrinthElevatorVolumeFix`) are enabled.
    pub enable_sh2ee_fixes: bool,
    /// Whether the game is running in 60 FPS mode (used by `LabyrinthElevatorVolumeFix`).
    pub sixty_fps_mode: bool,
    /// Optional active indoor room numeric ID (`ConnectCharaWorkAdminIn` `0x001cb8c0:422`) used to
    /// scope multi-room stage props (e.g. Stage 37 `ps193` hanging meats vs `ps189`).
    pub room_id: Option<u16>,
    /// Optional active camera world position in PS2 mm (`vwGetViewPosition` in `enNIKCtrlMain`
    /// `0x0014ddd0:2427-2437`) for `< 300.0 mm` camera proximity hiding.
    pub camera_pos_mm: Option<[f32; 3]>,
}

/// Output produced by [`super::StageModelManager::tick`] for the current frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StageModelTickOutput {
    /// Active stage-placed `.mdl` prop instances for the current stage.
    pub instances: Vec<StageModelInstance>,
    /// Sound effect cues triggered during this frame.
    pub audio_cues: Vec<StageModelAudioCue>,
    /// Global `EventFlags` bits raised by stage model state machines this frame (e.g. `flag(313)`,
    /// `flag(315)` from `FUN_00582d60`).
    pub set_flags: Vec<usize>,
}
