//! Stage 4 (`stg_forest.c`) `EvAllTime` ambient audio & oscillator state (`sh2pc.exe` `0x0059fcf0..0x005a025a`).

use std::f32::consts::{FRAC_PI_2, PI, TAU};

use super::super::{EventFlags, Sh2Rng};
use super::{
    STG4_CROW_Z_MAX_MM, STG4_CROW_Z_MIN_MM, STG4_FLAG_LEAVE_ENDING_REQ, STG4_FLAG_NG_PLUS,
    STG4_PASSER_SWEEP_SPEED_MM_S, STG4_PASSER_Z_MAX_MM, STG4_RUSTLE_MIN_SPEED,
    STG4_RUSTLE_RADIUS_MM, STG4_RUSTLE_YAW_MAX_RAD, STG4_RUSTLE_YAW_MIN_RAD, STG4_SE_AMBIENT_CROW,
    STG4_SE_AMBIENT_PASSER, STG4_SE_AMBIENT_RUSTLE, STG4_WIND_ATTEN_INV_RANGE,
    STG4_WIND_ATTEN_THRESHOLD_MM, STG4_WIND_MIN_VOLUME,
};

/// Persistent BSS state for Stage 4 `EvAllTime` (`sh2pc.exe` `0x0059fcf0..0x005a025a`:
/// `0x01d83b3c..0x01d83b74`).
#[derive(Debug, Clone)]
pub struct ForestAmbientState {
    /// Wind oscillator speed factor (`0x01d83b3c`, in `[0.0, 1.0)`).
    pub wind_speed_rand: f32,
    /// Wind oscillator amplitude factor (`0x01d83b40`, in `[0.0, 1.0)`).
    pub wind_amp_rand: f32,
    /// Wind oscillator phase in radians (`0x01d83b44`, wrapped mod `2π`).
    pub wind_phase: f32,
    /// Countdown timer in seconds for distant crow SE `0x9c88` (`0x01d83b54`).
    pub crow_timer: f32,
    /// Countdown timer in seconds for behind-James rustle SE `0x9c86` (`0x01d83b58`).
    pub rustle_timer: f32,
    /// Countdown timer in seconds for passing footsteps SE `0x9c87` (`0x01d83b60`).
    pub passer_timer: f32,
    /// Active rustle orbit angle in radians (`0x01d83b74`).
    pub rustle_angle: f32,
    /// Active passing footsteps world position (`0x01d83b64..0x01d83b6c`).
    pub passer_pos: [f32; 3],
    /// Whether `0x9c86` is currently playing.
    pub rustle_playing: bool,
    /// Whether `0x9c87` is currently playing.
    pub passer_playing: bool,
    /// Whether `0x9c88` is currently playing.
    pub crow_playing: bool,
}

impl Default for ForestAmbientState {
    fn default() -> Self {
        Self {
            wind_speed_rand: 0.5,
            wind_amp_rand: 0.5,
            wind_phase: 0.0,
            crow_timer: -1.0,
            rustle_timer: -1.0,
            passer_timer: 90.0,
            rustle_angle: 0.0,
            passer_pos: [0.0; 3],
            rustle_playing: false,
            passer_playing: false,
            crow_playing: false,
        }
    }
}

/// Per-frame output from [`ForestAmbientState::tick_all_time`] (`sh2pc.exe` `0x0059fcf0`).
#[derive(Debug, Default, Clone, PartialEq)]
pub struct ForestAllTimeEffects {
    /// Whether model group `0x14` (NG+ chainsaw log) is visible (`0` when `flag(12)`, `-1` otherwise).
    pub chainsaw_log_visible: bool,
    /// Whether model group `0x0a` (cutscene prop) is visible (`0` when `demo_active`, `-1` otherwise).
    pub demo_prop_visible: bool,
    /// Modulated volume for forest wind loop SE `0x2742` (when `!flag(512)`).
    pub wind_volume: Option<f32>,
    /// Newly spawned 3D ambient sound effects `(se_id, pos_mm)`.
    pub spawned_positional_se: Vec<(u32, [f32; 3])>,
    /// Updated 3D positions for currently playing ambient sound effects `(se_id, pos_mm)`.
    pub updated_positional_se: Vec<(u32, [f32; 3])>,
    /// Ambient sound effects to stop (e.g. `0x9c86` when James stops moving or turns away).
    pub stopped_se: Vec<u32>,
}

impl ForestAmbientState {
    /// Initializes timers matching `EvRoomInit` (`0x0059fc30..0x0059fc65`) and
    /// `EvSoundCallAfterLoad` (`0x0059fc8d..0x0059fcaa`).
    pub fn init_from_rng(rng: &mut Sh2Rng) -> Self {
        Self {
            wind_speed_rand: rng.next_f32(),
            wind_amp_rand: rng.next_f32(),
            wind_phase: 0.0,
            crow_timer: -1.0,
            rustle_timer: -1.0,
            passer_timer: rng.next_f32() * 120.0 + 30.0,
            rustle_angle: 0.0,
            passer_pos: [0.0; 3],
            rustle_playing: false,
            passer_playing: false,
            crow_playing: false,
        }
    }

    /// Synchronizes `crow_playing`, `rustle_playing`, and `passer_playing` with the live audio
    /// pool (`SeCheck` `sh2pc.exe` `0x00515890`, called at `0x0059ff06` for `0x9c87`, `0x005a00b3`
    /// for `0x9c86`, `0x005a0168` for `0x9c88`, and `0x005a021d` for `0x9c87`) so finished 3D
    /// voices clear their busy flags and can re-trigger over time.
    pub fn sync_active_sounds(
        &mut self,
        crow_active: bool,
        rustle_active: bool,
        passer_active: bool,
    ) {
        if !crow_active {
            self.crow_playing = false;
        }
        if !rustle_active {
            self.rustle_playing = false;
        }
        if !passer_active {
            self.passer_playing = false;
        }
    }

    /// Evaluates one frame of `stg_forest.c` `EvAllTime` (`sh2pc.exe` `0x0059fcf0..0x005a025a`).
    #[allow(clippy::too_many_arguments)]
    pub fn tick_all_time(
        &mut self,
        player_pos: [f32; 3],
        player_yaw: f32,
        player_speed: f32,
        dt: f32,
        demo_active: bool,
        flags: &EventFlags,
        rng: &mut Sh2Rng,
    ) -> ForestAllTimeEffects {
        let mut out = ForestAllTimeEffects {
            chainsaw_log_visible: flags.get(STG4_FLAG_NG_PLUS),
            demo_prop_visible: demo_active,
            ..ForestAllTimeEffects::default()
        };

        // 1. Forest wind SE `0x2742` oscillator & spatial distance attenuation (`0x0059fd7a..0x0059fe8e`).
        if !flags.get(STG4_FLAG_LEAVE_ENDING_REQ) {
            self.wind_phase += dt * (self.wind_speed_rand * 1.5 + 0.5) * FRAC_PI_2;
            if self.wind_phase >= TAU {
                self.wind_phase -= TAU;
                self.wind_speed_rand = rng.next_f32();
                self.wind_amp_rand = rng.next_f32();
            }
            let mut vol = self.wind_phase.sin() * self.wind_amp_rand * 0.2 + 0.8;
            if player_pos[0] > STG4_WIND_ATTEN_THRESHOLD_MM
                && player_pos[2] > STG4_WIND_ATTEN_THRESHOLD_MM
            {
                let min_axis = player_pos[0].min(player_pos[2]);
                let scale = 1.0 - (min_axis + 20_000.0) * STG4_WIND_ATTEN_INV_RANGE;
                vol *= scale;
                if vol <= 0.0 {
                    vol = STG4_WIND_MIN_VOLUME;
                }
            }
            out.wind_volume = Some(vol);
        }

        // 2. Distant crow/forest SE `0x9c88` (`0x0059fec8..0x0059ff9c`).
        self.crow_timer -= dt;
        if self.crow_timer <= 0.0 {
            self.crow_timer = rng.next_f32() * 25.0 + 3.0;
            if !self.passer_playing
                && player_pos[0] > 0.0
                && player_pos[2] < STG4_CROW_Z_MAX_MM
                && player_pos[2] > STG4_CROW_Z_MIN_MM
            {
                let pos = [
                    player_pos[0] + 2000.0,
                    player_pos[1],
                    player_pos[2] + rng.next_f32() * 2000.0 - 1000.0,
                ];
                self.crow_playing = true;
                out.spawned_positional_se.push((STG4_SE_AMBIENT_CROW, pos));
            }
        }

        // 3. Behind-James rustling SE `0x9c86` (`0x0059ff9f..0x005a0160`).
        self.rustle_timer -= dt;
        if self.rustle_timer <= 0.0 {
            self.rustle_timer = rng.next_f32() * 15.0 + 5.0;
            if player_pos[0] < STG4_WIND_ATTEN_THRESHOLD_MM
                && player_yaw < STG4_RUSTLE_YAW_MAX_RAD
                && player_yaw > STG4_RUSTLE_YAW_MIN_RAD
            {
                let raw_angle = player_yaw + PI + rng.next_f32() * 0.392_698_8 - 0.196_349_38;
                self.rustle_angle = wrap_angle_pi(raw_angle);
                let pos = [
                    player_pos[0] + self.rustle_angle.cos() * STG4_RUSTLE_RADIUS_MM,
                    player_pos[1],
                    player_pos[2] + self.rustle_angle.sin() * STG4_RUSTLE_RADIUS_MM,
                ];
                self.rustle_playing = true;
                out.spawned_positional_se
                    .push((STG4_SE_AMBIENT_RUSTLE, pos));
            }
        }
        if self.rustle_playing {
            let pos = [
                player_pos[0] + self.rustle_angle.cos() * STG4_RUSTLE_RADIUS_MM,
                player_pos[1],
                player_pos[2] + self.rustle_angle.sin() * STG4_RUSTLE_RADIUS_MM,
            ];
            out.updated_positional_se
                .push((STG4_SE_AMBIENT_RUSTLE, pos));
            if player_speed < STG4_RUSTLE_MIN_SPEED
                || player_yaw > STG4_RUSTLE_YAW_MAX_RAD
                || player_yaw < STG4_RUSTLE_YAW_MIN_RAD
            {
                self.rustle_playing = false;
                out.stopped_se.push(STG4_SE_AMBIENT_RUSTLE);
            }
        }

        // 4. Distant passing footsteps SE `0x9c87` (`0x005a0163..0x005a0257`).
        if !self.crow_playing
            && self.passer_timer > 0.0
            && player_pos[0] > 0.0
            && player_pos[2] < STG4_PASSER_Z_MAX_MM
        {
            self.passer_timer -= dt;
            if self.passer_timer <= 0.0 {
                self.passer_pos = [
                    player_pos[0] - 1000.0,
                    player_pos[1],
                    player_pos[2] - 2000.0,
                ];
                self.passer_playing = true;
                out.spawned_positional_se
                    .push((STG4_SE_AMBIENT_PASSER, self.passer_pos));
            }
        }
        if self.passer_playing {
            self.passer_pos[0] += dt * STG4_PASSER_SWEEP_SPEED_MM_S;
            out.updated_positional_se
                .push((STG4_SE_AMBIENT_PASSER, self.passer_pos));
        }

        out
    }
}

/// Wraps an angle in radians into `[-π, π]` (`sh2pc.exe` `0x00448280` `shRadianFix`).
#[inline]
fn wrap_angle_pi(mut rad: f32) -> f32 {
    while rad > PI {
        rad -= TAU;
    }
    while rad < -PI {
        rad += TAU;
    }
    rad
}
