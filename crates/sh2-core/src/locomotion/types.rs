//! Input and output data types for [`super::PlayerLocomotionController`].

use glam::Vec3;

use crate::config::ActionDifficulty;

use super::LocomotionState;

/// Movement input parameters provided per tick to the locomotion controller.
#[derive(Debug, Clone, Copy)]
pub struct LocomotionInput {
    /// Left analog stick X axis (-1.0 to 1.0, positive = right).
    pub stick_x: f32,
    /// Left analog stick Y axis (-1.0 to 1.0, positive = forward/up).
    pub stick_y: f32,
    /// Run button held or analog trigger running threshold reached.
    pub run_held: bool,
    /// Strafe left button held.
    pub strafe_left: bool,
    /// Strafe right button held.
    pub strafe_right: bool,
    /// Quick turn 180° button pressed this frame.
    pub quick_turn_pressed: bool,
    /// Wall obstacle detected immediately ahead (< 250 units): prevents sprint/run (`DAT_003c8405`).
    pub wall_ahead: bool,
    /// Head-height forward probe hit a wall (`PlayerCheckStraightLine` `0x00110890`).
    pub wall_head_hit: bool,
    /// Dot product of sloped forward ray direction with hit wall normal (`_DAT_003c7f34`; `<= -0.85` triggers `WallF`).
    pub wall_normal_dot: f32,
    /// Enemy detected nearby (triggers alert idle rather than relax).
    pub enemy_near: bool,
    /// Normalized character health `(hp / max_hp)` in `[0.0, 1.0]`.
    pub health_fraction: f32,
    /// Playable Maria (*Born From a Wish*, model ID `0x10e`) flag.
    ///
    /// When `true`, applies the `0.8x` speed multiplier (`sh2pc.exe` `FUN_00548fa0` `0x00548fa0` /
    /// `FUN_0054f2c0` `0x0054f2c0`, `*(short *)(param_1 + 0x10) == 0x10e`) and skips James's
    /// `WallF` frames `5..=9` recoil (`FUN_00547eb0` `0x00547eb0` / `FUN_0054e310` `0x0054e310`).
    /// NPC companion Maria runs `m3_maria_sub.c` and never enters player locomotion.
    pub is_playable_maria: bool,
    /// Camera yaw in world space (used for Directional / 2D movement mode).
    pub camera_yaw: f32,
    /// Whether the active camera moved smoothly this tick (`vcRetCamMvSmoothF` `SLUS_202.28` `0x00196360` /
    /// `sh2pc.exe` `0x005190d0`). `false` on hard camera cuts, triggering the 2D double-buffered yaw latch.
    pub camera_move_smooth: bool,
    /// Whether Search View (`L2`) is currently active (`PlayerSearchVIewButtonCheck` `SLUS_202.28` `0x00110e10` /
    /// `sh2pc.exe` `0x00534660`), which latches the 2D camera yaw slot on retail PC (`0x00547fa0`).
    pub search_view_active: bool,
    /// Digital D-pad/keyboard input mode (`DAT_003c836a == 0`) vs analog stick (`1`, default `false`).
    pub is_digital_input: bool,
    /// Weapon readied / aiming flag (`DAT_003c8403`: enables Aim+Run 2.25/1.8 m/s & suppresses tank turn).
    pub is_aiming: bool,
    /// Ampoule infinite-stamina efficacy active (`ItemAmpolueEfficacy() != 0.0`).
    pub ampoule_active: bool,
    /// Standing/wading in water (`PlayerWaterRoadIsOn` / `DAT_003c7f44 == 2`: 0.65x speed, 1.3x turn, no Run3).
    pub in_water: bool,
    /// Carrying the Great Knife (`DAT_003c8408 == 8`: enables `*_nata` speed/turn overrides & disables Run).
    pub is_great_knife: bool,
    /// Current lower-body animation frame index (`0..24`), used by Great Knife `*_nata` speed tables.
    pub anim_frame: u8,
    /// Normalized floor surface normal from `PlayerCheckFootLine` (`_DAT_003c8140..48`) for `cos^2` slope scaling.
    pub floor_normal: Vec3,
    /// External `PlayerSetHeight` drop trigger (`> 250 mm`) requesting transition to `LocomotionState::Fall`.
    pub trigger_fall: bool,
    /// Lower-body animation completion flag (`_DAT_003c7f70 & 1`), used by `lower_wall_f_3d` (`0x0011a170`)
    /// and `lower_fall` (`0x0021f5c0`) to re-enable transition back to `LocomotionState::Stand`.
    pub lower_anim_finished: bool,
    /// Accumulated freefall vertical velocity (`+0xb4` in `SLUS_202.28`, meters/tick from `PlayerSetHeight`
    /// `0x00107aa0`: `fall_velocity += 9.8 * dt * dt`). Integrated into `delta_position.y` as
    /// `fall_velocity * 500.0` (`PlayerUpdatePosition3D` `0x0011c340`, `m3_play_3d.c:3038,3044`).
    pub fall_velocity: f32,
    /// When `true`, reverses horizontal tank turning while walking backward (`SLUS_202.28`
    /// `Chacter/m3_play_3d.c` `lower_back_3d` `0x00116c70`, `DAT_0122b391` Retreat Turn = Reverse).
    pub retreat_turn_reverse: bool,
    /// When `true`, enables the SH2:EE `DoubleFootstepFix.cpp` `0.20 s` inter-step cooldown
    /// (`AudioOptions::enable_double_footstep_fix`). Defaults to `false` (strict 1:1 Vanilla PS2).
    pub enable_double_footstep_fix: bool,
    /// When `true`, applies 3D Tank `WallF` backward recoil bounce (`lower_wall_f_3d` `0x0011a170` /
    /// `sh2pc.exe` `FUN_0054e310` `0x0054e310`) even while running on the 2D analog strafe path
    /// (used by modern First-Person `modern_fps_strafe`). Defaults to `false` (strict 1:1 Vanilla 2D).
    pub use_3d_wall_f_recoil: bool,
    /// Active Action Difficulty (`sh2pc.exe` `DAT_01dbbff4`: `0 = Beginner`, `1 = Easy`,
    /// `2 = Normal`, `3 = Hard`). Retail PC `FUN_00547fa0` (`0x00547fa0`) / `FUN_0054e4a0`
    /// (`0x0054e4a0`) gate `WallF` wall-stumble recoil on `DAT_01dbbff4 >= 3` (`Hard`).
    pub action_difficulty: ActionDifficulty,
}

impl Default for LocomotionInput {
    fn default() -> Self {
        Self {
            stick_x: 0.0,
            stick_y: 0.0,
            run_held: false,
            strafe_left: false,
            strafe_right: false,
            quick_turn_pressed: false,
            wall_ahead: false,
            wall_head_hit: false,
            wall_normal_dot: 0.0,
            enemy_near: false,
            health_fraction: 1.0,
            is_playable_maria: false,
            camera_yaw: 0.0,
            camera_move_smooth: true,
            search_view_active: false,
            is_digital_input: false,
            is_aiming: false,
            ampoule_active: false,
            in_water: false,
            is_great_knife: false,
            anim_frame: 0,
            floor_normal: Vec3::new(0.0, -1.0, 0.0),
            trigger_fall: false,
            lower_anim_finished: false,
            fall_velocity: 0.0,
            retreat_turn_reverse: false,
            enable_double_footstep_fix: false,
            use_3d_wall_f_recoil: false,
            action_difficulty: ActionDifficulty::Normal,
        }
    }
}

/// Results and movement delta produced by a single locomotion update tick.
#[derive(Debug, Clone, Copy)]
pub struct LocomotionOutput {
    /// Displacement vector in world space for this tick (world units).
    pub delta_position: Vec3,
    /// Instantaneous turning yaw speed in radians per second.
    pub turn_speed_rad_per_sec: f32,
    /// Current active locomotion state.
    pub state: LocomotionState,
    /// Current scalar movement speed in world units per second.
    pub linear_speed: f32,
    /// Footstep acoustic trigger for this tick (true if foot struck ground).
    pub footstep_triggered: bool,
    /// Footstep audio playback volume (0.5 for walk, 0.8 for run).
    pub footstep_volume: f32,
}
