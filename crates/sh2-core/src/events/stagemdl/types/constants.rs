//! Stage-placed `.mdl` prop identifiers, story flags, placements, and retail `sh2pc.exe`
//! tuning constants (`stagemdl.c`).

use std::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI};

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

/// Number of animated wall pistons in `cda.mdl` (`sh2pc.exe` `0x00581568`, `cmp esi, 0x18`, `0x01d83570..0x01d835d0`).
pub const ABSTRACT_DADDY_PISTON_COUNT: usize = 24;
/// Abstract Daddy wall pistons (`cda.mdl`) world position in `ps97` (`ACT2_LABYRINTH_E_MODEL_LIST`
/// `sh2pc.exe` `0x008d0010`).
pub const ABSTRACT_DADDY_PISTONS_POS_MM: [f32; 3] = [20_000.0, -1_000.0, 60_000.0];
/// Per-bone angular velocity table for `cda.mdl`'s 24 pistons (`sh2pc.exe` `0x008d0518`, `0x005814cc`),
/// exact 6-decimal IEEE-754 floats extracted from retail `sh2pc.exe`.
pub const ABSTRACT_DADDY_PISTON_SPEEDS: [f32; ABSTRACT_DADDY_PISTON_COUNT] = [
    0.846_213, 0.461_351, 0.854_768, 0.987_341, 0.768_454, 0.846_245, 0.564_845, 0.874_651,
    0.213_578, 0.987_544, 0.246_870, 0.674_534, 0.443_547, 0.687_412, 0.789_654, 0.687_840,
    0.454_878, 0.157_684, 0.654_875, 0.526_464, 0.984_671, 0.548_721, 0.784_525, 0.487_146,
];
/// Per-bone piston thrust axis/direction (`0=+X, 1=-X, 2=+Z, 3=-Z`, `sh2pc.exe` `0x008d0578`).
pub const ABSTRACT_DADDY_PISTON_DIRS: [u8; ABSTRACT_DADDY_PISTON_COUNT] = [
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
/// Labyrinth Elevator companion shaft room IDs scrolled vertically via `FUN_0047d260`
/// (`sh2pc.exe` `0x0058341e..0x0058344a`: `0xb0043 = ps67`, `0xb0044 = ps68`, `0xb0045 = ps69`).
pub const LABYRINTH_SHAFT_ROOM_IDS: [u16; 3] = [67, 68, 69];
/// Labyrinth Elevator max speed factor (`500.0 mm/s`, `sh2pc.exe` `0x0062d230`).
pub const LABYRINTH_ELEVATOR_SPEED_MM_PER_SEC: f32 = 500.0;
/// Labyrinth Elevator per-frame displacement ramp (`6.0 * dt` mm/frame^2, `sh2pc.exe` `0x0069f344` at `0x00583388`/`0x0058339b`).
pub const LABYRINTH_ELEVATOR_SPEED_RAMP_FACTOR: f32 = 6.0;
/// Labyrinth Elevator gate bone vibration multiplier (`1.8`, `sh2pc.exe` `0x00582fdf`: `_DAT_01d835e4 * 1.8 / (dt * 500.0)`).
pub const LABYRINTH_ELEVATOR_GATE_JITTER_SCALE: f32 = 1.8;
/// Labyrinth Elevator shaft horizontal shake modulus (`6` -> `rand() % 6 - 3` mm, `sh2pc.exe` `0x00583334..0x00583364`).
pub const LABYRINTH_ELEVATOR_SHAKE_MOD: u32 = 6;
/// Labyrinth Elevator shaft horizontal shake bias (`3.0` mm, `sh2pc.exe` `0x0058333b`/`0x00583359`).
pub const LABYRINTH_ELEVATOR_SHAKE_BIAS_MM: f32 = 3.0;
/// Labyrinth Elevator cruise vertical jitter modulus (`0x258 = 600` mm/s, `sh2pc.exe` `0x005832dc`).
pub const LABYRINTH_ELEVATOR_JITTER_CRUISE_MOD: u32 = 600;
/// Labyrinth Elevator accel/decel vertical jitter modulus (`0x12c = 300` mm/s, `sh2pc.exe` `0x00583300`).
pub const LABYRINTH_ELEVATOR_JITTER_ACCEL_MOD: u32 = 300;
/// Secondary condition flag checked on Labyrinth elevator arrival (`DAT_01f7a9e0 & 0x10000000` -> flag `28`, `sh2pc.exe` `0x0058317b`).
pub const FLAG_LABYRINTH_ELEVATOR_ARRIVAL_COND: usize = 28;
/// Secondary completion flag raised on arrival if [`FLAG_LABYRINTH_ELEVATOR_ARRIVAL_COND`] is set (`DAT_01f7a9e0 |= 0x20000000` -> flag `29`, `sh2pc.exe` `0x00583192`).
pub const FLAG_LABYRINTH_ELEVATOR_ARRIVAL_DONE: usize = 29;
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
/// Vanilla Labyrinth Elevator `0x4654` volume scale (`0.8`, `sh2pc.exe` `0x0069f3ec` at `0x00582f5e`;
/// NOP'd to `1.0` by SH2:EE `LabyrinthElevatorVolumeFix.cpp:65`).
pub const LABYRINTH_ELEVATOR_VANILLA_LOOP_VOLUME: f32 = 0.8;

/// Gate-close one-shot sound played at `1.0` when `flag(312)` starts closing at `450.0 mm`
/// (`sh2pc.exe` `0x00582ecb..0x00582edc`: `FUN_00516e90(0x4653, 1.0, &DAT_008d1738, 0)`).
pub const SE_LABYRINTH_GATE_CLOSE: u16 = 0x4653;
/// Looping elevator rumble spawned silently at `0.0` (`0x00582f37..0x00582f40`: `FUN_00515580(0x4654, 0, 0)`),
/// faded via `FUN_005169f0` (`0x00582f48..0x00582f6c`), and stopped on arrival via `FUN_00515f10(0x4654)`
/// (`0x005831ad..0x005831b2`).
pub const SE_LABYRINTH_ELEVATOR_LOOP: u16 = 0x4654;
/// Gate-open one-shot sound played at `1.0` when `flag(314)` starts opening after `2.0 s`
/// (`sh2pc.exe` `0x00582e06..0x00582e17`: `FUN_00516e90(0x4655, 1.0, &DAT_008d1738, 0)`).
pub const SE_LABYRINTH_GATE_OPEN: u16 = 0x4655;
/// Elevator-arrived / unlock one-shot sound played at `1.0` when `flag(314)` first triggers
/// (`sh2pc.exe` `0x00582d94..0x00582da5`: `FUN_00516e90(0x4656, 1.0, &DAT_008d1748, 0)`).
pub const SE_LABYRINTH_ELEVATOR_STOP: u16 = 0x4656;

/// Camera shake mode set while Labyrinth elevator is descending (`sh2pc.exe` `FUN_00582d60`
/// `0x0058328e`: `FUN_0051d020(1)`).
pub const LABYRINTH_ELEVATOR_SHAKE_DESCENT: i32 = 1;
/// Camera shake mode set on Labyrinth elevator arrival (`sh2pc.exe` `FUN_00582d60`
/// `0x00582da9`: `FUN_0051d020(3)`).
pub const LABYRINTH_ELEVATOR_SHAKE_ARRIVAL: i32 = 3;
/// Duration in seconds before arrival camera shake clears to `0` (`sh2pc.exe` `FUN_00582d60`
/// `0x00582dc9`: `if (0.5 < open_wait_secs) FUN_0051d020(0)`).
pub const LABYRINTH_ELEVATOR_SHAKE_ARRIVAL_SECS: f32 = 0.5;
/// Controller rumble intensity while the Labyrinth elevator gate slides (`0x3f000000 = 0.5f`,
/// `sh2pc.exe` `FUN_00582d60` `0x00582fd6`: `FUN_004f4dc0(&DAT_008f0c90, 0, 0x3f000000)`).
pub const LABYRINTH_ELEVATOR_GATE_RUMBLE: f32 = 0.5;
/// Controller rumble base intensity during initial acceleration (`sh2pc.exe` `FUN_00582d60`
/// `0x0058321e`: `fade_ratio * 0.3 + 0.2`).
pub const LABYRINTH_ELEVATOR_ACCEL_RUMBLE_BASE: f32 = 0.2;
/// Controller rumble slope during initial acceleration (`sh2pc.exe` `FUN_00582d60`
/// `0x00583216`: `fade_ratio * 0.3 + 0.2`).
pub const LABYRINTH_ELEVATOR_ACCEL_RUMBLE_SCALE: f32 = 0.3;
/// Controller rumble base factor during cruise/decel (`sh2pc.exe` `FUN_00582d60`
/// `0x0058324c` / `0x00583276`: `(rand_f * 0.2 + 0.4) * fade_ratio`).
pub const LABYRINTH_ELEVATOR_CRUISE_RUMBLE_BASE: f32 = 0.4;
/// Controller rumble random jitter factor during cruise/decel (`sh2pc.exe` `FUN_00582d60`
/// `0x00583244` / `0x0058326e`: `(rand_f * 0.2 + 0.4) * fade_ratio`).
pub const LABYRINTH_ELEVATOR_CRUISE_RUMBLE_JITTER: f32 = 0.2;
/// Controller rumble intensity on elevator arrival (`0x3f800000 = 1.0f`, `sh2pc.exe`
/// `FUN_00582d60` `0x0058319b`: `FUN_004f4dc0(&DAT_008f0818, 0, 0x3f800000)`).
pub const LABYRINTH_ELEVATOR_ARRIVAL_RUMBLE: f32 = 1.0;
/// Vibration tick duration passed to `FUN_004f4d60(..., 5, 0)` (`sh2pc.exe` `FUN_004f4dc0`
/// `0x004f4e12`, doubled for 60 Hz simulation ticks = `10` ticks = `166.7 ms`).
pub const LABYRINTH_ELEVATOR_RUMBLE_TICKS_60HZ: u16 = 10;

/// Maria resting world position in Brookhaven Room S3 in PS2 mm (`sh2pc.exe` `0x008d85fc`).
pub const MARIA_ROOM_S3_POS_MM: [f32; 3] = [99_742.56, 203.282_56, 58_623.12];
/// Maria resting yaw in radians (`PI` = `0x40490fdb`, `sh2pc.exe` `0x0058ee2c`).
pub const MARIA_ROOM_S3_YAW_RAD: f32 = PI;
/// Maria resting animation ID (`0x0d49`, `sh2pc.exe` `0x0058ee39`, `p_hhh_mar_anim[1]` `0x006e754c`:
/// frames `0..=71`, `speed_q12 = 2048` = `15.0` fps, looping).
pub const MARIA_ROOM_S3_ANIM_ID: u16 = 0x0d49;
/// Maria resting `.anm` relative path under `data/` (`sh2pc.exe` `0x008d8bbc` + `0x08` -> `0x007d54c8` -> `0x006675fc`).
pub const MARIA_ROOM_S3_ANM_REL_PATH: &str = "demo/mar_hagureru/hhh_mar.anm";
