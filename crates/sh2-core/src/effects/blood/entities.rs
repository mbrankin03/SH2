//! Internal entity structs and LCG helpers for [`super::BloodEffectSystem`].

use std::collections::VecDeque;

use glam::{Quat, Vec3};

use super::tables::{
    BLOOD_02_COLLISION_SCALE_SQ, BLOOD_02_MOTION_INFO, BLOOD_02_SCALE_END_MM,
    BLOOD_SPLASH_CH1_BASE_VEL_Y_MM_S, BLOOD_SPLASH_PITCH_SPREAD_HALF_RAD,
    BLOOD_SPLASH_YAW_SPREAD_BASE_RAD, BLOOD_SPLASH_YAW_SPREAD_PITCH_MULT,
};
use super::types::evaluate_three_stage_envelope;

/// Maximum number of persistent room blood archives retained in LRU order (modern multi-room
/// persistence cache with no PS2 counterpart, `SH2-294`).
pub const MAX_ARCHIVED_BLOOD_ROOMS: usize = 16;

/// Maximum concurrent active blood splash phenomenon emitters (`SLUS_202.28`
/// `HH_Effect_Object_MemoryBlock_Allocate` `0x0026a300`, `MemoryPool` table `0x00370910`
/// entry `0x05` `HH_Class_Blood_Splash_Phenomenon_00` at `0x00370a00`: `max = 20`).
pub const MAX_BLOOD_SPLASH_EMITTERS: usize = 20;

/// Maximum concurrent active blood pool phenomenon emitters (`SLUS_202.28`
/// `HH_Effect_Object_MemoryBlock_Allocate` `0x0026a300`, `MemoryPool` table `0x00370910`
/// entry `0x03` `HH_Class_Blood_Pool_Phenomenon_00` at `0x003709a0`: `max = 4`).
pub const MAX_BLOOD_POOL_EMITTERS: usize = 4;

#[inline]
pub(super) fn next_lcg_u32(state: &mut u32) -> u32 {
    *state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
    *state
}

#[inline]
pub(super) fn next_lcg_f32(state: &mut u32) -> f32 {
    (next_lcg_u32(state) >> 8) as f32 / (1u32 << 24) as f32
}

/// Evaluates the exact `SLUS_202.28` `Effect2/hh_class_blood_splash_phenomenon_00.c`
/// `Object_Initialize` (`0x00256370`) + `Impact_Parameter_Calculator` (`0x00256510`) +
/// `HH_Class_Blood_Splash_Phenomenon_00` (`0x00256ba0:221-226`) particle emission velocity.
pub(super) fn compute_splash_particle_velocity(
    emitter_vel: Vec3,
    channel: usize,
    rng: &mut u32,
) -> Vec3 {
    const RAD_TO_DEG: f32 = 57.295_776;
    const DEG_TO_RAD: f32 = 0.017_453_292;

    let speed = emitter_vel.length();
    let pitch = if speed > 1e-6 {
        (emitter_vel.y / speed).clamp(-1.0, 1.0).asin()
    } else {
        0.0
    };
    let yaw_spread =
        (pitch * BLOOD_SPLASH_YAW_SPREAD_PITCH_MULT + BLOOD_SPLASH_YAW_SPREAD_BASE_RAD).abs();
    let pitch_spread_half = BLOOD_SPLASH_PITCH_SPREAD_HALF_RAD;

    let yaw_deg_range = (yaw_spread * RAD_TO_DEG) as u32;
    let pitch_deg_range = (pitch_spread_half * 2.0 * RAD_TO_DEG) as u32;
    let rand_yaw = if yaw_deg_range != 0 {
        (next_lcg_u32(rng) % yaw_deg_range) as f32 * DEG_TO_RAD - yaw_spread * 0.5
    } else {
        0.0
    };
    let rand_pitch = if pitch_deg_range != 0 {
        (next_lcg_u32(rng) % pitch_deg_range) as f32 * DEG_TO_RAD - pitch_spread_half
    } else {
        0.0
    };

    let vert_speed = (speed * pitch.sin()).abs();
    let base_vel = if channel == 1 {
        Vec3::new(0.0, BLOOD_SPLASH_CH1_BASE_VEL_Y_MM_S, 0.0)
    } else {
        emitter_vel
    };
    let mut v = Vec3::new(base_vel.x + vert_speed, base_vel.y, base_vel.z + vert_speed);
    if v.x != 0.0 {
        let ax = v.x.abs();
        let bound = ax as u32;
        if bound != 0 {
            v.x += (next_lcg_u32(rng) % bound) as f32 - ax * 0.5;
        }
    }
    if v.z != 0.0 {
        let az = v.z.abs();
        let bound = az as u32;
        if bound != 0 {
            v.z += (next_lcg_u32(rng) % bound) as f32 - az * 0.5;
        }
    }
    (Quat::from_rotation_y(rand_yaw) * Quat::from_rotation_x(rand_pitch)) * v
}

#[derive(Debug, Clone)]
pub(super) struct BloodSplashEmitter {
    pub(super) origin_mm: Vec3,
    pub(super) velocity_mm_s: Vec3,
    pub(super) elapsed_sec: f32,
    pub(super) next_emit_sec: [f32; 2],
    pub(super) emitted_count: [u16; 2],
}

#[derive(Debug, Clone)]
pub(super) struct BloodPoolEmitter {
    pub(super) origin_mm: Vec3,
    pub(super) elapsed_sec: f32,
    pub(super) table_row: usize,
    pub(super) spawned_count: usize,
}

#[derive(Debug, Clone)]
pub(super) struct BloodParticle {
    pub(super) origin_mm: Vec3,
    pub(super) vel_mm_s: Vec3,
    pub(super) elapsed_sec: f32,
    pub(super) mode: u8,
    pub(super) quadrant: u8,
    pub(super) scale: f32,
    pub(super) alpha_gs: f32,
    pub(super) active: bool,
}

#[derive(Debug, Clone)]
pub(super) struct FloorStain {
    pub(super) position_mm: Vec3,
    pub(super) yaw_rad: f32,
    pub(super) variant: usize,
    pub(super) elapsed_sec: f32,
    pub(super) fade_alpha: f32,
    pub(super) coagulation: f32,
}

#[derive(Debug, Clone)]
pub(super) struct ExpandingPool {
    pub(super) position_mm: Vec3,
    pub(super) yaw_rad: f32,
    pub(super) variant: usize,
    pub(super) uv_variant: usize,
    pub(super) elapsed_sec: f32,
    pub(super) size_scale: f32,
    pub(super) coagulation: f32,
}

impl ExpandingPool {
    pub(super) fn current_half_extents(&self) -> [f32; 2] {
        let (s_t, _) = evaluate_three_stage_envelope(self.elapsed_sec, &BLOOD_02_MOTION_INFO);
        let end = BLOOD_02_SCALE_END_MM[self.variant % BLOOD_02_SCALE_END_MM.len()];
        [
            end[0] * s_t * self.size_scale,
            end[1] * s_t * self.size_scale,
        ]
    }

    pub(super) fn contains_xz(&self, pos_mm: Vec3) -> bool {
        let [hx, hz] = self.current_half_extents();
        let min_r = hx.min(hz);
        if min_r <= 1.0 {
            return false;
        }
        let dx = pos_mm.x - self.position_mm.x;
        let dz = pos_mm.z - self.position_mm.z;
        (dx * dx + dz * dz) < (min_r * min_r) * BLOOD_02_COLLISION_SCALE_SQ
    }
}

#[derive(Debug, Clone)]
pub(super) struct BloodFootmark {
    pub(super) position_mm: Vec3,
    pub(super) yaw_rad: f32,
    pub(super) side: u8,
    pub(super) variant: u8,
    pub(super) elapsed_sec: f32,
    pub(super) alpha_scale: f32,
    pub(super) coagulation: f32,
}

#[derive(Debug, Clone, Default)]
pub(super) struct RoomBloodArchive {
    pub(super) stains: VecDeque<FloorStain>,
    pub(super) pools: VecDeque<ExpandingPool>,
    pub(super) footmarks: VecDeque<BloodFootmark>,
}
