//! Locomotion parity constants, Great Knife (`*_nata`) `.rodata` speed tables,
//! [`LocomotionState`] enum, and PS2 transition permission bitmasks (`0x6cf878`).

/// Conversion factor from game velocity units (m/s) to Silent Hill 2 world units per second.
///
/// In PS2/PC SH2 (`sh2pc.exe` `FUN_00548fa0` `0x00548fa0` / `FUN_0054f2c0` `0x0054f2c0`),
/// $1\text{ m/s} = 500\text{ world units/s}$.
pub const SH2_WORLD_UNIT_SCALE: f32 = 500.0;

/// Playable Maria (*Born From a Wish*, character model ID `0x10e`) speed multiplier (`0.8x`).
///
/// Ground truth: `sh2pc.exe` `FUN_00548fa0` (`PlayerUpdatePosition2D`, `0x00548fa0`,
/// `sh2pc_00540000.c:5403-5404`) and `FUN_0054f2c0` (`PlayerUpdatePosition3D`, `0x0054f2c0`,
/// `sh2pc_00540000.c:8188-8189`):
/// `if (*(short *)(param_1 + 0x10) == 0x10e) { *(float *)(param_1 + 0xac) *= 0.8; }`.
///
/// Applied after water wading (`0.65x`, `FUN_005348e0` / `PlayerWaterRoadIsOn` `0x00111360`).
/// Great Knife uses the 24-frame `*_nata` tables instead of `0.65x`. NPC companion Maria runs
/// `m3_maria_sub.c` and never enters `PlayerUpdatePosition2D`/`3D`.
///
/// Drift note: `SLUS_202.28` (`m3_play_2d.c`, `m3_play_3d.c`) has no `0x10e` branch because
/// *Born From a Wish* was added in *Restless Dreams* / retail PC (`sh2pc.exe`).
pub const MARIA_PLAYABLE_SPEED_MULTIPLIER: f32 = 0.8;

/// Quick turn 180° angular velocity in radians per second ($5.4977875\text{ rad/s}$, completing $180^\circ$ in $\approx 0.57\text{ s}$).
///
/// Ground truth: `SLUS_202.28` `lower_lturn180_3d` (`0x001196c0`) / `lower_rturn180_3d` (`0x00119860`).
pub const QUICK_TURN_SPEED_RAD_PER_SEC: f32 = 5.497_787_5;

/// Quick turn 180° angular velocity when carrying the Great Knife (`weapon == 8`, `4.712389 rad/s` = `3*PI/2`).
///
/// Ground truth: `SLUS_202.28` `lower_lturn180_3d` (`0x001196c0`) / `lower_rturn180_3d` (`0x00119860`).
pub const GREAT_KNIFE_QUICK_TURN_SPEED_RAD_PER_SEC: f32 = 4.712_389;

/// Water wading linear speed multiplier (`0.65x`).
///
/// Ground truth: `SLUS_202.28` `PlayerUpdatePosition3D` (`0x0011c340`) & `PlayerUpdatePosition2D` (`0x001153d0`).
pub const WATER_SPEED_MULTIPLIER: f32 = 0.65;

/// Water wading turning yaw-rate multiplier (`1.3x`).
///
/// Ground truth: `SLUS_202.28` `lower_walk_3d` (`0x00116630`) & `lower_back_3d` (`0x00116c70`).
pub const WATER_TURN_MULTIPLIER: f32 = 1.3;

/// Direction-offset easing rate (`2.0 rad/s`) for `Walk`, `StrafeWalk`, and `StrafeRun`.
///
/// Ground truth: `SLUS_202.28` `lower_walk_3d` (`0x00116630`), `lower_lswalk_3d` (`0x00117320`),
/// `lower_rswalk_3d` (`0x001178f0`), `lower_lsrun_3d` (`0x00118f20`), `lower_rsrun_3d` (`0x001192f0`).
pub const DIRECTION_OFFSET_EASE_WALK_RAD_PER_SEC: f32 = 2.0;

/// Direction-offset easing rate (`4.0 rad/s`) for `Run1`, `Run2`, and `Run3`.
///
/// Ground truth: `SLUS_202.28` `lower_run1_3d` (`0x00117ec0`), `lower_run2_3d` (`0x001183a0`),
/// `lower_run3_3d` (`0x001189d0`).
pub const DIRECTION_OFFSET_EASE_RUN_RAD_PER_SEC: f32 = 4.0;

/// `WallF` recoil trigger dot-product threshold (`<= -0.85`, excluding `NaN`).
///
/// Ground truth: `SLUS_202.28` `PlayerUpdateStatusLower3D` (`0x0011a430`, `m3_play_3d.c:2416`) /
/// `PlayerUpdateStatusLower2D` (`0x00113470`, `m3_play_2d.c:1419`) and `sh2pc.exe`
/// `FUN_00547fa0` (`0x00547fa0`, x86 `0x005484da..0x005484eb`, `.rdata` `0x006cddb0 = -0.85f`) /
/// `FUN_0054e4a0` (`0x0054e4a0`, `sh2pc_00540000.c:7797`).
pub const WALL_F_NORMAL_DOT_THRESHOLD: f32 = -0.85;

/// `WallF` recoil trigger minimum continuous running duration in seconds (`>= 3.0 s`).
///
/// Ground truth: `SLUS_202.28` `PlayerUpdateStatusLower2D` (`0x00113470`, `m3_play_2d.c:1419`) /
/// `PlayerUpdateStatusLower3D` (`0x0011a430`, `m3_play_3d.c:2417`) (`3.0 <= _DAT_003c83d4`,
/// accumulated in `PlayerUpdateStatus` `0x0021c050`, `m3_play_common.c:154-159`) and `sh2pc.exe`
/// `FUN_00547fa0` (`0x00547fa0`, `sh2pc_00540000.c:5053`) / `FUN_0054e4a0` (`0x0054e4a0`,
/// `sh2pc_00540000.c:7798`) (`3.0 <= DAT_01fb80d8`, `.rdata` `0x0062ede0 = 3.0f`, accumulated in
/// `FUN_00556840` `0x00556840`, `sh2pc_00550000.c:3557-3562`).
pub const WALL_F_MIN_RUN_DURATION_SECS: f32 = 3.0;

/// Minimum retail PC action difficulty code required to trigger `WallF` wall-stumble recoil (`>= 3`,
/// i.e. [`crate::config::ActionDifficulty::Hard`]).
///
/// Ground truth: `sh2pc.exe` `FUN_00547fa0` (`0x00547fa0`, `sh2pc_00540000.c:5051`, x86
/// `0x005484c8`: `cmp byte ptr [0x01dbbff4], 3; jb`) and `FUN_0054e4a0` (`0x0054e4a0`,
/// `sh2pc_00540000.c:7796`, x86 `0x0054e6d8`).
///
/// Drift note: `SLUS_202.28` (`0x00113470` / `0x0011a430`) omits the `DAT_01dbbff4 >= 3` check;
/// retail PC restricts `WallF` stumbles to Hard action difficulty.
pub const WALL_F_MIN_ACTION_DIFFICULTY_CODE: u8 = 3;

/// Mode-10 lower-body gait sync-blend Q12 step per 60 Hz tick (`0x80` = `128.0`).
///
/// Ground truth: `SLUS_202.28` `shCharacterPlayingAnimeExecMain` (`Chacter/anime.c:1463-1464`):
/// `*(short *)((int)puVar17 + 0x2a) = *(short *)((int)puVar17 + 0x26) * sVar8; puVar17[8] += ...`
/// where gait Mode-10 blend speed is `0x80` (`128`) per 60 Hz tick, reaching `0x1000` (`4096`)
/// after 32 ticks.
pub const SYNC_BLEND_STEP_Q12_PER_60HZ_TICK: f32 = 128.0;

/// Mode-10 lower-body gait sync-blend completion threshold in Q12 fixed-point (`0x1000` = `4096.0`).
///
/// Ground truth: `SLUS_202.28` `shCharacterPlayingAnimeExecMain` (`Chacter/anime.c:1465`):
/// transitions Mode 9 back to Mode 1 once `puVar17[8] >= 0x1000`, allowing `PlayerCheckAnimeLower`
/// (`0x0010c600`, `m3_play.c:4178-4179`) / `FUN_00531db0` (`0x00531db0`, `sh2pc_00530000.c:1281-1282`)
/// to clear `_DAT_003c7f6c & 4` (`DAT_01fb7d08 & 4`).
pub const SYNC_BLEND_COMPLETE_Q12: f32 = 4096.0;

/// Great Knife (`weapon == 8`) 24-frame forward walk speed table (`m/s`).
///
/// Ground truth: `SLUS_202.28` `lower_walk_3d_nata` (`0x00115d30`, `.rodata` at `0x002a9060`).
pub const GREAT_KNIFE_WALK_SPEEDS: [f32; 24] = [
    0.9, 1.05, 0.45, 0.045, 0.3, 0.9, 1.05, 1.2, 1.425, 1.5, 1.425, 1.35, 0.975, 0.6, 0.15, 0.045,
    0.3, 0.6, 0.9, 0.975, 1.05, 1.2, 1.35, 1.05,
];

/// Great Knife (`weapon == 8`) 24-frame backward walk speed table (`m/s`).
///
/// Ground truth: `SLUS_202.28` `lower_back_3d_nata` (`0x00115e50`, `.rodata` at `0x002a90f0`).
pub const GREAT_KNIFE_BACK_SPEEDS: [f32; 24] = [
    0.9, 1.05, 1.2, 0.0, 0.3, 0.9, 1.05, 1.2, 1.35, 1.425, 1.35, 1.2, 0.975, 0.75, 0.525, 0.075,
    0.0, 0.3, 0.45, 0.675, 1.35, 1.2, 1.35, 1.05,
];

/// Great Knife (`weapon == 8`) 24-frame strafe walk speed table (`m/s`).
///
/// Ground truth: `SLUS_202.28` `lower_lswalk_3d_nata` (`0x00115f70`, `0x002a9180`) &
/// `lower_rswalk_3d_nata` (`0x00116090`, `0x002a9210`).
pub const GREAT_KNIFE_STRAFE_SPEEDS: [f32; 24] = [
    0.9, 1.05, 0.45, 0.15, 0.0, 0.9, 1.05, 1.2, 1.425, 1.5, 1.425, 1.35, 0.975, 0.75, 0.525, 0.075,
    0.0, 0.0, 0.225, 0.675, 0.9, 1.2, 1.35, 1.05,
];

/// Authentic standard locomotion heel-strike frames (`5` and `17` / `0x11` in the 24-frame cycle).
///
/// Ground truth: `SLUS_202.28` `Chacter/m3_play_efect.c` `PlayerCheckSoundLower` (`0x002843f0:266-267`),
/// used for `Back`, `Walk`, `StrafeLeftWalk`, `StrafeRightWalk`, `Run1..3`, `StrafeLeftRun`, and
/// `StrafeRightRun` when not carrying the Great Knife (`DAT_003c8408 != 8`).
pub const HEEL_STRIKE_FRAMES_STANDARD: [f32; 2] = [5.0, 17.0];

/// Authentic Great Knife (`DAT_003c8408 == 8`) heel-strike frames (`3` and `14` / `0x0e` in the
/// 24-frame cycle).
///
/// Ground truth: `SLUS_202.28` `Chacter/m3_play_efect.c` `PlayerCheckSoundLower` (`0x002843f0:261-263`).
pub const HEEL_STRIKE_FRAMES_GREAT_KNIFE: [f32; 2] = [3.0, 14.0];

/// Authentic in-place turn (`TurnLeft` / `TurnRight`, `DAT_003c7f51 == 6 || 7`) heel-strike frames
/// (`6` and `13` / `0x0d` in the 24-frame cycle).
///
/// Ground truth: `SLUS_202.28` `Chacter/m3_play_efect.c` `PlayerCheckSoundLower` (`0x002843f0:254-256`).
pub const HEEL_STRIKE_FRAMES_TURN: [f32; 2] = [6.0, 13.0];

/// Minimum time interval in seconds between consecutive footstep triggers (`SH2:EE DoubleFootstepFix.cpp` mitigation).
///
/// Gated behind [`crate::config::AudioOptions::enable_double_footstep_fix`] (defaults to `false`
/// for strict 1:1 Vanilla PS2/PC parity, since `SLUS_202.28` `PlayerCheckSoundLower` `0x002843f0`
/// has no inter-step cooldown).
pub const MIN_FOOTSTEP_INTERVAL_SECS: f32 = 0.20;

/// Locomotion state flags matching PS2 lower-body state machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum LocomotionState {
    /// Idle stationary standing.
    #[default]
    Stand = 0,
    /// Subtle breathing / relax animation.
    Relax = 1,
    /// Heavy panting / stamina exhausted.
    Tired = 2,
    /// Turn left on spot.
    TurnLeft = 3,
    /// Turn right on spot.
    TurnRight = 4,
    /// Backward walking step.
    Back = 5,
    /// Forward walking.
    Walk = 6,
    /// Left strafe walk.
    StrafeLeftWalk = 7,
    /// Right strafe walk.
    StrafeRightWalk = 8,
    /// Running stage 1 (up to 3.5 m/s = 1750 units/s).
    Run1 = 9,
    /// Running stage 2 (up to 4.0 m/s = 2000 units/s).
    Run2 = 10,
    /// Running stage 3 (sprint at high stamina, up to 4.8 m/s = 2400 units/s).
    Run3 = 11,
    /// Left strafe run (up to 3.8 m/s = 1900 units/s).
    StrafeLeftRun = 12,
    /// Right strafe run (up to 3.8 m/s = 1900 units/s).
    StrafeRightRun = 13,
    /// Quick 180° turn left.
    QuickTurnLeft = 14,
    /// Quick 180° turn right.
    QuickTurnRight = 15,
    /// Alert posture (enemy detected nearby).
    Alert = 16,
    /// Wall collision recoil stumble after sprinting head-on into a wall (`lower_wall_f_3d` `0x0011a170`).
    WallF = 17,
    /// Freefall / drop-off state triggered when floor drops > 250 mm (`lower_fall` `0x0021f5c0`).
    Fall = 18,
}

impl LocomotionState {
    /// Whether this state is any of the running states.
    #[inline]
    pub fn is_running(&self) -> bool {
        matches!(
            self,
            Self::Run1 | Self::Run2 | Self::Run3 | Self::StrafeLeftRun | Self::StrafeRightRun
        )
    }

    /// Whether this state involves translation movement across the floor.
    #[inline]
    pub fn is_moving(&self) -> bool {
        matches!(
            self,
            Self::Back
                | Self::Walk
                | Self::StrafeLeftWalk
                | Self::StrafeRightWalk
                | Self::Run1
                | Self::Run2
                | Self::Run3
                | Self::StrafeLeftRun
                | Self::StrafeRightRun
        )
    }

    /// Whether this state is an active quick 180° turn.
    #[inline]
    pub fn is_quick_turn(&self) -> bool {
        matches!(self, Self::QuickTurnLeft | Self::QuickTurnRight)
    }

    /// Whether this state is one of the 8 lower-body gaits (`0x09..=0x10`) that arm Mode-10
    /// animation sync-blend (`_DAT_003c7f6c |= 4` / `DAT_01fb7d08 |= 4`) on gait-to-gait
    /// transitions (`SLUS_202.28` `PlayerCheckAnimeLower` `0x0010c600`, `m3_play.c:3185-3261`;
    /// `sh2pc.exe` `FUN_00531db0` `0x00531db0`, `sh2pc_00530000.c:330-462`).
    #[inline]
    pub fn is_sync_blend_gait(&self) -> bool {
        matches!(
            self,
            Self::Walk
                | Self::StrafeLeftWalk
                | Self::StrafeRightWalk
                | Self::Run1
                | Self::Run2
                | Self::Run3
                | Self::StrafeLeftRun
                | Self::StrafeRightRun
        )
    }
}

/// Bitmask helper for valid state transitions matching `0x6cf878` in `move.c`.
pub(crate) const fn state_bit(s: LocomotionState) -> u32 {
    1u32 << (s as u8)
}

const FREE_GO: u32 = state_bit(LocomotionState::TurnLeft)
    | state_bit(LocomotionState::TurnRight)
    | state_bit(LocomotionState::Back)
    | state_bit(LocomotionState::Walk)
    | state_bit(LocomotionState::StrafeLeftWalk)
    | state_bit(LocomotionState::StrafeRightWalk)
    | state_bit(LocomotionState::Run1)
    | state_bit(LocomotionState::StrafeLeftRun)
    | state_bit(LocomotionState::StrafeRightRun)
    | state_bit(LocomotionState::QuickTurnLeft)
    | state_bit(LocomotionState::QuickTurnRight);

pub(crate) const fn get_allowed_transitions(state: LocomotionState) -> u32 {
    match state {
        LocomotionState::Stand => {
            FREE_GO
                | state_bit(LocomotionState::Relax)
                | state_bit(LocomotionState::Tired)
                | state_bit(LocomotionState::Alert)
        }
        LocomotionState::Relax | LocomotionState::Tired | LocomotionState::Alert => {
            FREE_GO | state_bit(LocomotionState::Stand)
        }
        LocomotionState::TurnLeft | LocomotionState::TurnRight => {
            FREE_GO | state_bit(LocomotionState::Stand)
        }
        LocomotionState::Back => {
            state_bit(LocomotionState::Stand)
                | state_bit(LocomotionState::Back)
                | state_bit(LocomotionState::QuickTurnLeft)
                | state_bit(LocomotionState::QuickTurnRight)
        }
        // `sh2pc.exe` `FUN_0052de30` (`0x0052de30`) `DAT_006cf690[9] = 0x000dbe01`:
        // includes `Run2` (`bit 0x0d` = `0x2000`) so pressing Run while already walking enters
        // `Run2` (`2.5 m/s`, anim `107`) directly rather than starting at `Run1` (`1.5 m/s`).
        LocomotionState::Walk => {
            state_bit(LocomotionState::Stand)
                | state_bit(LocomotionState::Walk)
                | state_bit(LocomotionState::StrafeLeftWalk)
                | state_bit(LocomotionState::StrafeRightWalk)
                | state_bit(LocomotionState::Run1)
                | state_bit(LocomotionState::Run2)
                | state_bit(LocomotionState::StrafeLeftRun)
                | state_bit(LocomotionState::StrafeRightRun)
                | state_bit(LocomotionState::QuickTurnLeft)
                | state_bit(LocomotionState::QuickTurnRight)
        }
        LocomotionState::StrafeLeftWalk => {
            state_bit(LocomotionState::Stand)
                | state_bit(LocomotionState::Walk)
                | state_bit(LocomotionState::StrafeLeftWalk)
                | state_bit(LocomotionState::Run1)
                | state_bit(LocomotionState::StrafeLeftRun)
                | state_bit(LocomotionState::QuickTurnLeft)
                | state_bit(LocomotionState::QuickTurnRight)
        }
        LocomotionState::StrafeRightWalk => {
            state_bit(LocomotionState::Stand)
                | state_bit(LocomotionState::Walk)
                | state_bit(LocomotionState::StrafeRightWalk)
                | state_bit(LocomotionState::Run1)
                | state_bit(LocomotionState::StrafeRightRun)
                | state_bit(LocomotionState::QuickTurnLeft)
                | state_bit(LocomotionState::QuickTurnRight)
        }
        LocomotionState::Run1 => {
            state_bit(LocomotionState::Stand)
                | state_bit(LocomotionState::Walk)
                | state_bit(LocomotionState::StrafeLeftWalk)
                | state_bit(LocomotionState::StrafeRightWalk)
                | state_bit(LocomotionState::Run1)
                | state_bit(LocomotionState::StrafeLeftRun)
                | state_bit(LocomotionState::StrafeRightRun)
        }
        // `lower_run2_3d` (`0x001183a0`) / `lower_run3_3d` (`0x001189d0`) / `lower_lsrun_3d`
        // (`0x00118f20`) / `lower_rsrun_3d` (`0x001192f0`) and 2D equivalents (`0x00112450`,
        // `0x00112930`, `0x00112be0`, `0x00112d80`) enable `0x20000` (`WallF`) when
        // `DAT_003c8405 == 0` (`!wall_ahead`); `Run1` never sets `0x20000`.
        LocomotionState::Run2 => {
            state_bit(LocomotionState::Stand)
                | state_bit(LocomotionState::Walk)
                | state_bit(LocomotionState::StrafeLeftWalk)
                | state_bit(LocomotionState::StrafeRightWalk)
                | state_bit(LocomotionState::Run2)
                | state_bit(LocomotionState::StrafeLeftRun)
                | state_bit(LocomotionState::StrafeRightRun)
                | state_bit(LocomotionState::WallF)
        }
        LocomotionState::Run3 => {
            state_bit(LocomotionState::Stand)
                | state_bit(LocomotionState::Walk)
                | state_bit(LocomotionState::StrafeLeftWalk)
                | state_bit(LocomotionState::StrafeRightWalk)
                | state_bit(LocomotionState::Run3)
                | state_bit(LocomotionState::StrafeLeftRun)
                | state_bit(LocomotionState::StrafeRightRun)
                | state_bit(LocomotionState::WallF)
        }
        LocomotionState::StrafeLeftRun => {
            state_bit(LocomotionState::Stand)
                | state_bit(LocomotionState::Walk)
                | state_bit(LocomotionState::StrafeLeftWalk)
                | state_bit(LocomotionState::Run1)
                | state_bit(LocomotionState::StrafeLeftRun)
                | state_bit(LocomotionState::WallF)
        }
        LocomotionState::StrafeRightRun => {
            state_bit(LocomotionState::Stand)
                | state_bit(LocomotionState::Walk)
                | state_bit(LocomotionState::StrafeRightWalk)
                | state_bit(LocomotionState::Run1)
                | state_bit(LocomotionState::StrafeRightRun)
                | state_bit(LocomotionState::WallF)
        }
        LocomotionState::QuickTurnLeft | LocomotionState::QuickTurnRight => 0, // Quick turn locks out interruptions until finished
        LocomotionState::WallF | LocomotionState::Fall => state_bit(LocomotionState::Stand),
    }
}

/// Applies the 1:1 retail PC 3D/Tank mode analog stick cross-axis filter and axis rescaling.
///
/// Ground truth: `sh2pc.exe` `FUN_0052e4c0` (`0x0052e4c0`, `sh2pc_00520000.c:7791-7901`,
/// `DAT_01dbc008 == 0` 3D/Tank branch):
/// - Scales radial-filtered `[-1.0, 1.0]` axes to signed `[-127, 127]`.
/// - Cross-axis thresholds: `c_x = (|ly| / 2).clamp(0, 64)`, `c_y = (|lx| / 2).clamp(0, 64)`.
/// - Hard cutoff: zeroes `lx` if `|lx| < c_x`, zeroes `ly` if `|ly| < c_y`.
/// - X rescale (`DAT_01fb8054`): floor `f_x = if c_x < 32 { 0.0 } else { c_x as f32 }`,
///   `tx = clamp((|lx| - f_x) / (85.0 - f_x), 0.0, 1.0)` preserving sign.
/// - Y rescale (`DAT_01fb8058`): `ty = clamp(|ly| / 100.0, 0.0, 1.0)` preserving sign
///   (no cross-axis `c_y` subtraction on Y).
///
/// Drift note: `SLUS_202.28` `PlayerCheckKeyInput` (`0x00106c90`, `m3_play.c:571-674`) used
/// an earlier per-axis `< 0x26` (`38`) deadzone, X floor threshold `< 0x13` (`19`), and `104.0`
/// max divisor on both axes; retail PC `sh2pc.exe` moved radial deadzone to `FUN_00457db0` and
/// retuned X/Y floors and divisors to `32` / `85.0` / `100.0`.
pub fn filter_tank_stick_3d(stick_x: f32, stick_y: f32) -> (f32, f32) {
    if !stick_x.is_finite() || !stick_y.is_finite() {
        return (0.0, 0.0);
    }
    let raw_x = (stick_x.clamp(-1.0, 1.0) * 127.0) as i32;
    let raw_y = (stick_y.clamp(-1.0, 1.0) * 127.0) as i32;
    let abs_x = raw_x.abs();
    let abs_y = raw_y.abs();

    let c_x = (abs_y / 2).clamp(0, 64);
    let c_y = (abs_x / 2).clamp(0, 64);

    let lx = if abs_x < c_x { 0 } else { raw_x };
    let ly = if abs_y < c_y { 0 } else { raw_y };

    let f_x = if c_x < 32 { 0.0 } else { c_x as f32 };
    let tx_mag = ((lx.abs() as f32).clamp(f_x, 85.0) - f_x) / (85.0 - f_x);
    let tx = if lx < 0 { -tx_mag } else { tx_mag };

    let ty_mag = (ly.abs() as f32).min(100.0) * 0.01;
    let ty = if ly < 0 { -ty_mag } else { ty_mag };

    (tx, ty)
}
