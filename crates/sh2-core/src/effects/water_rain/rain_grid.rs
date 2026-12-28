//! Water wave height grid (`Effect2/hh_class_water_common.c`, `hh_class_water_00.c`) and
//! falling rain streaks / ground sprays (`Effect/ef_rain.c`).
//!
//! Ported 1:1 from `SLUS_202.28` `0x0025ba70..0x0025bb80`, `0x00268020`, and `0x0022c4b0..0x0022cce0`.

use glam::Vec3;
use std::f32::consts::{PI, TAU};

use super::super::FxRng;

/// Wave element for `hh_class_water_common.c` (`Wave_Calculator` `0x00268020`).
#[derive(Debug, Clone, Copy)]
pub struct WaveElement {
    pub center_x: usize,
    pub center_z: usize,
    pub radius_mm: f32,
    pub age: f32,
    pub max_age: f32,
    pub amplitude_mm: f32,
    pub freq_rad: f32,
    pub wavelength_mm: f32,
    pub speed_mm_s: f32,
    pub phase: f32,
}

impl WaveElement {
    /// Evaluates `Wave_Calculator` (`0x00268020`) at distance `dist_mm` and attenuation `atten`.
    #[must_use]
    pub fn eval_height(&self, dist_mm: f32, atten: f32) -> f32 {
        let mut theta = self.freq_rad * (self.phase + dist_mm / self.wavelength_mm.max(1e-3));
        theta %= TAU;
        if theta > PI {
            theta -= TAU;
        } else if theta < -PI {
            theta += TAU;
        }
        atten * self.amplitude_mm * theta.sin()
    }
}

/// 48x48 ping-pong water height grid (`hh_class_water_00.c` `Object_Motion_00` `0x0025ba70`,
/// `dev_0 = 2.0`, `dev_1 = 16.0`, `Specular_Calculator` `0x0025bb80` threshold `0.939692`).
#[derive(Debug, Clone)]
pub struct WaterGrid2D {
    pub buffers: [Vec<f32>; 2],
    pub active_idx: usize,
}

impl Default for WaterGrid2D {
    fn default() -> Self {
        Self {
            buffers: [vec![0.0; 48 * 48], vec![0.0; 48 * 48]],
            active_idx: 0,
        }
    }
}

impl WaterGrid2D {
    /// Steps `Object_Motion_00` (`0x0025ba70`): `v = (N+S+E+W)/2.0 - prev; next = v - v/16.0`.
    pub fn step(&mut self) {
        let cur = self.active_idx;
        let nxt = cur ^ 1;
        let (src, dst) = if cur == 0 {
            let (a, b) = self.buffers.split_at_mut(1);
            (&a[0], &mut b[0])
        } else {
            let (a, b) = self.buffers.split_at_mut(1);
            (&b[0], &mut a[0])
        };
        for z in 1..47 {
            for x in 1..47 {
                let idx = x + z * 48;
                let sum = src[idx - 1] + src[idx + 1] + src[idx - 48] + src[idx + 48];
                let v = sum / 2.0 - dst[idx];
                dst[idx] = v - v / 16.0;
            }
        }
        self.active_idx = nxt;
    }

    /// Evaluates `Specular_Calculator` (`0x0025bb80`, `cos_min = 0.939692`).
    #[must_use]
    pub fn eval_specular(view_dir: Vec3, light_dir: Vec3, normal: Vec3) -> f32 {
        let ndl = light_dir.dot(normal).abs();
        let refl = (normal * (ndl * 2.0) - light_dir).normalize_or_zero();
        let vdr = refl.dot(view_dir).abs();
        if vdr < 0.939_692 {
            0.0
        } else {
            1.0 - (1.0 - vdr) / 0.060_307_98
        }
    }
}

/// `ef_rain.c` `EFCTRainDropMain` (`0x0022c5b0`): `4000.0` mm/s fall speed.
pub const RAIN_FALL_SPEED_MM_S: f32 = 4000.0;
/// `ef_rain.c` `EFCTRainDropMain` (`0x0022c5b0` line 142): `100.0` mm vertical streak length.
pub const RAIN_STREAK_LEN_MM: f32 = 100.0;
/// `ef_rain.c` `EFCTRainDropMain` (`0x0022c5b0` line 159: `0x447a0000` = `1000.0` mm forward of camera).
pub const RAIN_SPAWN_FORWARD_MM: f32 = 1000.0;
/// `ef_rain.c` `EFCTRainDropMain` (`0x0022c5b0` lines 188, 194: `5.0 * 500.0` = `2500.0` mm XZ width).
pub const RAIN_VOLUME_XZ_MM: f32 = 2500.0;
/// `ef_rain.c` `EFCTRainDropMain` (`0x0022c5b0` line 191: `8.0 * 500.0` = `4000.0` mm vertical span).
pub const RAIN_VOLUME_Y_MM: f32 = 4000.0;
/// `ef_rain.c` `EFCTRainDropMain` (`0x0022c5b0` line 191: `-1000.0` mm Y bias above camera).
pub const RAIN_SPAWN_Y_OFFSET_MM: f32 = -1000.0;
/// `ef_rain.c` `EFCTRainDropMain` (`0x0022c5b0` line 151: `+2500.0` mm below camera respawn cutoff).
pub const RAIN_DESPAWN_BELOW_CAM_MM: f32 = 2500.0;
/// `ef_rain.c` `efRainDropInitSpray` (`0x0022ca80` line 222: `hit_y - 25.0` mm splash height).
pub const RAIN_SPRAY_Y_OFFSET_MM: f32 = -25.0;
/// `ef_rain.c` `efRainDropInitSpray` (`0x0022ca80` lines 237-243: `((rand - 0.5) / 10.0) * 500.0` = `±25.0` mm).
pub const RAIN_SPRAY_XZ_SPREAD_MM: f32 = 50.0;
/// `ef_rain.c` `efRainDropDrawLINE` (`0x0022cce0` line 332: top vertex RGB `0x80 - 0x40 = 0x40`).
pub const RAIN_PS2_TOP_RGB_U8: [u8; 3] = [0x40, 0x40, 0x40];
/// `ef_rain.c` `efRainDropDrawLINE` (`0x0022cce0` lines 99-102: bottom vertex RGB `0x80`).
pub const RAIN_PS2_BOTTOM_RGB_U8: [u8; 3] = [0x80, 0x80, 0x80];
/// `ef_rain.c` `efRainDropDrawLINE` (`0x0022cce0` line 347: `+0.3` spotlight ratio bias).
pub const RAIN_PS2_SPOTLIGHT_BASE_BIAS: f32 = 0.3;
/// `ef_rain.c` `efRainDropDrawLINE` (`0x0022cce0` lines 349-355: max alpha `0x50` = `80`).
pub const RAIN_PS2_SPOTLIGHT_MAX_ALPHA_U8: u8 = 0x50;
/// SH2:EE `RainParticles.cpp` line 150: teardrop half-width (`1.0` mm).
pub const RAIN_SH2EE_HALF_WIDTH_MM: f32 = 1.0;
/// SH2:EE `RainParticles.cpp` line 151: teardrop half-height (`50.0` mm).
pub const RAIN_SH2EE_HALF_HEIGHT_MM: f32 = 50.0;
/// SH2:EE `RainParticles.cpp` line 152: `cos(45°) = 0.70710677` flashlight cone threshold.
pub const RAIN_SH2EE_FLASHLIGHT_COS_45: f32 = 0.707_106_77;
/// Raindrops per PS2 rain task (`iVar4 < 0xf` in `EFCTRainDropMain` `SLUS_202.28` `0x0022c5b0`).
pub const RAIN_DROPS_PER_TASK: usize = 15;
/// Maximum simultaneous raindrops retained in [`RainDropSystem::drops`] (`SH2-176`).
///
/// Accommodates 16 PS2 rain tasks (`16 × 15 = 240`, well above `SLPM_123.45` `EFCTSetRainDrop(4)` = 60)
/// while preventing unbounded growth across repeated spawns.
pub const MAX_RAIN_DROPS: usize = 16 * RAIN_DROPS_PER_TASK;

/// Evaluates `efRainDropDrawLINE` (`SLUS_202.28` `0x0022cce0` lines 334-357) PS2 rain alpha
/// in `[0.0, 1.0]` (normalized from PS2 GS `0..128` full-opacity alpha).
///
/// - When `spotlight_active` is true: `clamp(spotlight_ratio + 0.3, 0.0, 1.0) * 80.0 / 128.0`.
/// - When `spotlight_active` is false: `clamp(depth_weight_64 * (ambient_b * 0.5), 0.0, 255.0) / 128.0`.
#[must_use]
pub fn compute_ps2_rain_alpha(
    spotlight_active: bool,
    spotlight_ratio: f32,
    ambient_b: f32,
    depth_weight_64: f32,
) -> f32 {
    if spotlight_active {
        let ratio = (spotlight_ratio + RAIN_PS2_SPOTLIGHT_BASE_BIAS).clamp(0.0, 1.0);
        let alpha_u8 = (ratio * f32::from(RAIN_PS2_SPOTLIGHT_MAX_ALPHA_U8))
            .clamp(0.0, f32::from(RAIN_PS2_SPOTLIGHT_MAX_ALPHA_U8));
        (alpha_u8 / 128.0).clamp(0.0, 1.0)
    } else {
        let z_clamped = depth_weight_64.clamp(0.0, 64.0);
        let alpha_u8 = (z_clamped * (ambient_b * 0.5)).clamp(0.0, 255.0);
        (alpha_u8 / 128.0).clamp(0.0, 1.0)
    }
}

/// Emitted 3D rain line segment (either a falling vertical streak or one of the 4 ground splash
/// spray rays from `efRainDropInitSpray` `0x0022ca80`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RainSegment {
    /// Top endpoint in PS2 world mm (`0x40` RGB in Vanilla PS2 mode).
    pub start: Vec3,
    /// Bottom endpoint in PS2 world mm (`0x80` RGB in Vanilla PS2 mode).
    pub end: Vec3,
    /// True for ground splash spray rays (`efRainDropDrawSpray` `0x0022cc20`), false for falling drops.
    pub is_spray: bool,
}

/// Single raindrop particle (`Effect/ef_rain.c` `0x0022c5b0..0x0022cc20`).
#[derive(Debug, Clone, Copy)]
pub struct RainDrop {
    /// World-space top position in PS2 mm (Y-down).
    pub pos: Vec3,
    /// Four ground-splash target endpoints (`efRainDropInitSpray` `0x0022ca80`: `hit_y - 25.0`,
    /// `±25.0` mm XZ offsets).
    pub spray_tips: [Vec3; 4],
    /// Remaining ground-splash duration in seconds (`1/30..2/30 s`, dt-normalized from PS2 30 Hz
    /// `rand & 1` counter at `0x0022ca80` lines 244-249).
    pub spray_timer_secs: f32,
    /// True while emitting the 4-line ground splash (`state == 2` in `EFCTRainDropMain`).
    pub spraying: bool,
}

/// Rain streak & ground splash system (`Effect/ef_rain.c` `0x0022c4b0..0x0022cce0`).
#[derive(Debug, Clone, Default)]
pub struct RainDropSystem {
    pub drops: Vec<RainDrop>,
}

impl RainDropSystem {
    /// Clears all active raindrops on room/area transition (`EFCTDelRainDrop` `SLUS_202.28` `0x0022c540`, `SH2-176`).
    pub fn clear(&mut self) {
        self.drops.clear();
    }

    /// Computes the camera-yaw `+1000.0 mm` forward spawn center (`EFCTRainDropMain` `0x0022c5b0`
    /// lines 159-184).
    #[inline]
    #[must_use]
    pub fn spawn_center(cam_pos: Vec3, cam_yaw_rad: f32) -> Vec3 {
        let (s, c) = cam_yaw_rad.sin_cos();
        cam_pos + Vec3::new(s * RAIN_SPAWN_FORWARD_MM, 0.0, c * RAIN_SPAWN_FORWARD_MM)
    }

    #[inline]
    fn random_drop_pos(center: Vec3, rng: &mut FxRng) -> Vec3 {
        Vec3::new(
            center.x + (rng.next_f32() - 0.5) * RAIN_VOLUME_XZ_MM,
            center.y - (rng.next_f32() - 0.5) * RAIN_VOLUME_Y_MM + RAIN_SPAWN_Y_OFFSET_MM,
            center.z + (rng.next_f32() - 0.5) * RAIN_VOLUME_XZ_MM,
        )
    }

    /// Spawns up to `count` raindrops around `cam_pos` offset `+1000.0 mm` along `cam_yaw_rad`
    /// (`EFCTRainDropMain` `0x0022c5b0`), evicting oldest drops FIFO so
    /// `self.drops.len() <= MAX_RAIN_DROPS` (`SH2-176`).
    pub fn spawn_around_yaw(
        &mut self,
        cam_pos: Vec3,
        cam_yaw_rad: f32,
        count: usize,
        rng: &mut FxRng,
    ) {
        let center = Self::spawn_center(cam_pos, cam_yaw_rad);
        let to_spawn = count.min(MAX_RAIN_DROPS);
        let overflow = (self.drops.len() + to_spawn).saturating_sub(MAX_RAIN_DROPS);
        if overflow > 0 {
            self.drops.drain(..overflow);
        }
        for _ in 0..to_spawn {
            self.drops.push(RainDrop {
                pos: Self::random_drop_pos(center, rng),
                spray_tips: [Vec3::ZERO; 4],
                spray_timer_secs: 0.0,
                spraying: false,
            });
        }
    }

    /// Convenience wrapper around [`Self::spawn_around_yaw`] with `cam_yaw_rad = 0.0`.
    pub fn spawn_around(&mut self, cam_pos: Vec3, count: usize, rng: &mut FxRng) {
        self.spawn_around_yaw(cam_pos, 0.0, count, rng);
    }

    /// Advances falling raindrops and 4-line ground splash sprays (`EFCTRainDropMain` `0x0022c5b0`,
    /// `efRainDropInitSpray` `0x0022ca80`, `efRainDropDrawSpray` `0x0022cc20`).
    pub fn step_with_yaw(
        &mut self,
        cam_pos: Vec3,
        cam_yaw_rad: f32,
        floor_y: f32,
        dt: f32,
        rng: &mut FxRng,
    ) {
        let center = Self::spawn_center(cam_pos, cam_yaw_rad);
        for d in &mut self.drops {
            if d.spraying {
                d.spray_timer_secs -= dt;
                if d.spray_timer_secs <= 0.0 {
                    d.spraying = false;
                    d.spray_timer_secs = 0.0;
                    d.pos = Self::random_drop_pos(center, rng);
                }
            } else {
                d.pos.y += RAIN_FALL_SPEED_MM_S * dt;
                let bottom_y = d.pos.y + RAIN_STREAK_LEN_MM;
                if bottom_y >= floor_y {
                    // `efRainDropInitSpray` (`0x0022ca80`): hit_y - 25.0 and ±25.0 mm XZ offsets
                    let hit = Vec3::new(d.pos.x, floor_y, d.pos.z);
                    let tip_y = floor_y + RAIN_SPRAY_Y_OFFSET_MM;
                    let off0 = (rng.next_f32() - 0.5) * RAIN_SPRAY_XZ_SPREAD_MM;
                    let off1 = (rng.next_f32() - 0.5) * RAIN_SPRAY_XZ_SPREAD_MM;
                    let off2 = (rng.next_f32() - 0.5) * RAIN_SPRAY_XZ_SPREAD_MM;
                    let off3 = (rng.next_f32() - 0.5) * RAIN_SPRAY_XZ_SPREAD_MM;
                    d.pos = hit;
                    d.spray_tips = [
                        Vec3::new(hit.x, tip_y, hit.z),
                        Vec3::new(hit.x + off0, tip_y, hit.z),
                        Vec3::new(hit.x, tip_y, hit.z + off1),
                        Vec3::new(hit.x + off2, tip_y, hit.z + off3),
                    ];
                    d.spraying = true;
                    // `rand & 1` = 0 or 1 extra 30 Hz frames -> 1/30 s or 2/30 s total
                    let frames = 1 + (rng.next_u32() & 1);
                    d.spray_timer_secs = (frames as f32) / 30.0;
                } else if bottom_y >= cam_pos.y + RAIN_DESPAWN_BELOW_CAM_MM {
                    d.pos = Self::random_drop_pos(center, rng);
                }
            }
        }
    }

    /// Convenience wrapper around [`Self::step_with_yaw`] with `cam_yaw_rad = 0.0`.
    pub fn step(&mut self, cam_pos: Vec3, floor_y: f32, dt: f32, rng: &mut FxRng) {
        self.step_with_yaw(cam_pos, 0.0, floor_y, dt, rng);
    }

    /// Collects all visible rain streaks and 4-line ground splash segments into `out` without
    /// reallocating across frames.
    pub fn collect_segments_into(&self, out: &mut Vec<RainSegment>) {
        out.clear();
        for d in &self.drops {
            if d.spraying {
                for tip in d.spray_tips {
                    out.push(RainSegment {
                        start: tip,
                        end: d.pos,
                        is_spray: true,
                    });
                }
            } else {
                out.push(RainSegment {
                    start: d.pos,
                    end: Vec3::new(d.pos.x, d.pos.y + RAIN_STREAK_LEN_MM, d.pos.z),
                    is_spray: false,
                });
            }
        }
    }
}
