//! Combat Brass Shell Casings & Bullet Impact Sparks (`SH2-100`).
//!
//! Ported 1:1 from:
//! - `Effect/ef_cartridge.c` (`SLUS_202.28` `0x00222420..0x002237b0`)
//! - `Effect/ef_sparks.c` (`SLUS_202.28` `0x00232590..0x00232d30`)
//!
//! Shattering glass systems (`ef_broken_glass.c`, `hh_class_glass_break_phenomenon_00.c`,
//! `hh_class_glass_piece_00.c`) live in [`super::broken_glass`] and are re-exported here
//! for backwards compatibility.

use glam::Vec3;
use std::f32::consts::PI;

pub use super::broken_glass::{
    GlassBreakPhenomenon, GlassBreakSystem, GlassShard, GLASS_GRAVITY_MM_S2,
    GLASS_MAX_SHARDS_PER_BURST, GLASS_SPECULAR_COS_MIN, GLASS_UV_STEP, MAX_GLASS_BURSTS,
    MAX_GLASS_SHARDS,
};
use super::FxRng;

/// Maximum concurrent brass shell casings (`SLUS_202.28` `EFCTInit` `0x0013be90` ->
/// `shTSKInitTaskList(0x530670, 0x20000)` `0x00194eb0`, `_shTskTaskEmptyNum = (0x20000 >> 9) - 8 = 248`,
/// allocated by `EFCTSetDischargeCartridge` `0x00222420` via `shTSKSetTask(0x222ba0, 4)`).
pub const MAX_SHELL_CASINGS: usize = 248;

/// Maximum concurrent bullet impact spark quads (`SLUS_202.28` `EFCTInitEffectTask` `0x0013bf10` /
/// `EFCTEntryEffectTask` `0x0013c790`: `0x20` = 32 `EFCTLocalDataBuffer` task slots × 2 spark quads
/// per task in `MoveSparks` `0x00232c00`).
pub const MAX_IMPACT_SPARKS: usize = 64;

/// Maximum concurrent native-upgrade micro-point-light spark flashes (1 per `EFCTLocalDataBuffer`
/// slot, matching `0x20` = 32 at `SLUS_202.28` `0x0013bf10`).
pub const MAX_IMPACT_SPARK_FLASHES: usize = 32;

/// Weapon kind for `EFCTSetDischargeCartridge` (`0x00222420`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum ShellWeaponKind {
    Handgun = 1,
    Shotgun = 2,
    Rifle = 3,
}

/// Brass shell casing (`Effect/ef_cartridge.c` `0x00222420..0x00222bf0`).
#[derive(Debug, Clone, Copy)]
pub struct ShellCasing {
    pub pos: Vec3,
    pub vel: Vec3,
    pub rot_rad: Vec3,
    pub ang_vel: Vec3,
    pub weapon: ShellWeaponKind,
    pub life_ticks: f32,
    pub moving: bool,
    pub alive: bool,
}

/// Shell casing simulation (`ef_cartridge.c`).
#[derive(Debug, Clone, Default)]
pub struct ShellCasingSystem {
    pub shells: Vec<ShellCasing>,
}

/// Number of revolver casings ejected simultaneously by Eddie (`EFCTSetDischargeCartridgeEddie`
/// `SLUS_202.28` `0x00222940`, `ef_cartridge.c:219`: `for (iVar6 = 0; iVar6 < 6; iVar6++)`).
pub const EDDIE_REVOLVER_CASING_COUNT: usize = 6;

impl ShellCasingSystem {
    /// Spawns an ejected shell casing (`EFCTSetDischargeCartridge` `0x00222420`).
    pub fn spawn_shell(&mut self, origin: Vec3, weapon: ShellWeaponKind, rng: &mut FxRng) {
        let vel = match weapon {
            ShellWeaponKind::Rifle => Vec3::new(
                ((rng.next_f32() - 0.5) * 500.0) / 3.0,
                0.0,
                ((rng.next_f32() - 0.5) * 500.0) / 3.0,
            ),
            ShellWeaponKind::Handgun | ShellWeaponKind::Shotgun => Vec3::new(
                ((rng.next_f32() - 0.5) * 500.0) / 2.0 + 750.0,
                ((rng.next_f32() - 0.5) * 500.0) / 2.0 - 1000.0,
                ((rng.next_f32() - 0.5) * 500.0) / 2.0 - 400.0,
            ),
        };
        if self.shells.len() >= MAX_SHELL_CASINGS {
            let excess = self.shells.len() + 1 - MAX_SHELL_CASINGS;
            self.shells.drain(0..excess);
        }
        self.shells.push(ShellCasing {
            pos: origin,
            vel,
            rot_rad: Vec3::ZERO,
            ang_vel: Vec3::new(rng.next_f32() - 9.075_712, 0.0, rng.next_f32() + 7.330_383),
            weapon,
            life_ticks: 2.0,
            moving: true,
            alive: true,
        });
    }

    /// Spawns 6 ejected revolver shell casings for Eddie's reload (`EFCTSetDischargeCartridgeEddie`
    /// `SLUS_202.28` `0x00222940`, `Effect/ef_cartridge.c:191-285`):
    /// - Vertical spawn jitter: `pos.y += (shRandF() - 0.5) * 500.0 / 5.0` (`±50.0` mm)
    /// - Local horizontal velocity: `vx, vz = (shRandF() - 0.5) * 500.0 / 3.0`, `vy = 0.0`,
    ///   rotated around Y by `yaw`
    /// - Angular velocity: `(shRandF() - 9.075712, 0.0, shRandF() + 7.330383)` rad/s
    /// - Lifetime: `2.0` seconds (`shGetFPS() * 2.0`), `ShellWeaponKind::Handgun` (`1`).
    pub fn spawn_eddie_revolver_casings(&mut self, origin: Vec3, yaw: f32, rng: &mut FxRng) {
        let (sin_y, cos_y) = yaw.sin_cos();
        for _ in 0..EDDIE_REVOLVER_CASING_COUNT {
            let y_jitter = ((rng.next_f32() - 0.5) * 500.0) / 5.0;
            let ang_x = rng.next_f32() - 9.075_712;
            let ang_z = rng.next_f32() + 7.330_383;
            let vx_local = ((rng.next_f32() - 0.5) * 500.0) / 3.0;
            let vz_local = ((rng.next_f32() - 0.5) * 500.0) / 3.0;
            let vel = Vec3::new(
                vx_local * cos_y + vz_local * sin_y,
                0.0,
                -vx_local * sin_y + vz_local * cos_y,
            );
            if self.shells.len() >= MAX_SHELL_CASINGS {
                let excess = self.shells.len() + 1 - MAX_SHELL_CASINGS;
                self.shells.drain(0..excess);
            }
            self.shells.push(ShellCasing {
                pos: Vec3::new(origin.x, origin.y + y_jitter, origin.z),
                vel,
                rot_rad: Vec3::ZERO,
                ang_vel: Vec3::new(ang_x, 0.0, ang_z),
                weapon: ShellWeaponKind::Handgun,
                life_ticks: 2.0,
                moving: true,
                alive: true,
            });
        }
    }

    /// Steps shell physics against `floor_y_mm` (`efCartridgeDischargeDisp` `0x00222bf0`).
    ///
    /// On PS2 at 30 Hz (`dt = 1/30`), `10.0 / dt = 300.0` mm/s per frame (`9000.0` mm/s^2).
    /// Bounces with `vy *= -0.3`, `vx *= 0.3`, `vz *= 0.3` when `|vy| > 750.0` mm/s, else rests.
    pub fn step(&mut self, dt: f32, floor_y_mm: f32) {
        for s in &mut self.shells {
            if !s.alive {
                continue;
            }
            s.life_ticks -= dt;
            if s.life_ticks <= 0.0 {
                s.alive = false;
                continue;
            }
            if !s.moving {
                continue;
            }
            s.pos += s.vel * dt;
            s.vel.y += 9000.0 * dt;
            s.rot_rad += s.ang_vel * dt;
            if s.pos.y >= floor_y_mm {
                s.pos.y = floor_y_mm;
                if s.vel.y.abs() > 750.0 {
                    s.vel.y *= -0.3;
                    s.vel.x *= 0.3;
                    s.vel.z *= 0.3;
                } else {
                    s.vel = Vec3::ZERO;
                    s.ang_vel = Vec3::ZERO;
                    s.rot_rad.x = 0.0;
                    s.rot_rad.z = 0.0;
                    s.moving = false;
                }
            }
        }
        self.shells.retain(|s| s.alive);
    }
}

/// Bullet impact spark (`Effect/ef_sparks.c` `0x00232590..0x00232d30`).
#[derive(Debug, Clone, Copy)]
pub struct ImpactSpark {
    pub origin: Vec3,
    pub start_pos: Vec3,
    pub speed: Vec3,
    pub pos: Vec3,
    pub size_w: f32,
    pub size_h: f32,
    pub base_rgba: [f32; 4],
    pub rgba: [f32; 4],
    pub age: f32,
    pub life: f32,
}

/// Micro-point-light flash emitted at bullet impact (`spark.tbn2` enhancement).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SparkFlashLight {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub near_mm: f32,
    pub far_mm: f32,
}

/// Bullet impact spark system (`ef_sparks.c`).
#[derive(Debug, Clone, Default)]
pub struct ImpactSparkSystem {
    pub sparks: Vec<ImpactSpark>,
    pub flashes: Vec<(Vec3, f32, f32)>,
}

impl ImpactSparkSystem {
    /// Spawns 2 spark quads at `origin` (`MoveSparks` `0x00232c00`), plus a micro-point-light flash
    /// only when `native_upgrade` is enabled (strict Vanilla PS2 mode emits zero dynamic spark lights).
    pub fn spawn_impact(&mut self, origin: Vec3, native_upgrade: bool, rng: &mut FxRng) {
        for _ in 0..2 {
            let kind_pos = rng.next_f32() > 0.5;
            let sign = if kind_pos { 1.0 } else { -1.0 };
            let start_pos = Vec3::new(
                sign * rng.next_f32() * 150.0,
                rng.next_f32() * -375.0,
                rng.sway(-50.0, 50.0),
            );
            let speed = Vec3::new(
                sign * (rng.next_f32() * 100.0 + 50.0),
                rng.next_f32() * -150.0 - 625.0,
                rng.sway(-100.0, 100.0),
            );
            let bright = rng.next_f32() * 0.7 + 0.3;
            let base_rgba = [bright * 128.0, bright * 120.0, bright * 120.0, 98.0];
            if self.sparks.len() >= MAX_IMPACT_SPARKS {
                let excess = self.sparks.len() + 1 - MAX_IMPACT_SPARKS;
                self.sparks.drain(0..excess);
            }
            self.sparks.push(ImpactSpark {
                origin,
                start_pos,
                speed,
                pos: origin + start_pos,
                size_w: rng.next_f32() * 5.0 + 20.0,
                size_h: rng.next_f32() * 5.0 + 20.0,
                base_rgba,
                rgba: base_rgba,
                age: 0.0,
                life: 0.28,
            });
        }
        if native_upgrade {
            if self.flashes.len() >= MAX_IMPACT_SPARK_FLASHES {
                let excess = self.flashes.len() + 1 - MAX_IMPACT_SPARK_FLASHES;
                self.flashes.drain(0..excess);
            }
            self.flashes.push((origin, 0.0, 0.14));
        }
    }

    pub fn step(&mut self, dt: f32) {
        for s in &mut self.sparks {
            s.age += dt;
            let t = (s.age / s.life.max(1e-4)).clamp(0.0, 1.0);
            let sin_arc = (t * PI).sin();
            let rgb_s = ((t + 1.0) * 0.5 * PI).sin();
            s.pos = s.origin
                + s.start_pos
                + Vec3::new(s.speed.x * sin_arc, s.speed.y * t, s.speed.z * sin_arc);
            s.rgba = [
                s.base_rgba[0] * rgb_s,
                s.base_rgba[1] * rgb_s,
                s.base_rgba[2] * rgb_s,
                s.base_rgba[3] * sin_arc,
            ];
        }
        self.sparks.retain(|s| s.age < s.life);
        for (_, age, _) in &mut self.flashes {
            *age += dt;
        }
        self.flashes.retain(|(_, age, max_age)| *age < *max_age);
    }

    /// Writes active micro-point-light flashes for metallic bullet impacts into caller-owned
    /// `out` when `native_upgrade` is enabled; clears `out` in strict 1:1 Vanilla PS2 mode.
    pub fn active_flash_lights_into(&self, native_upgrade: bool, out: &mut Vec<SparkFlashLight>) {
        out.clear();
        if !native_upgrade {
            return;
        }
        for (pos, age, max_age) in &self.flashes {
            let k = (1.0 - age / max_age).clamp(0.0, 1.0);
            out.push(SparkFlashLight {
                position: [pos.x, pos.y, pos.z],
                color: [1.0 * k, 0.78 * k, 0.35 * k],
                near_mm: 200.0,
                far_mm: 1800.0,
            });
        }
    }

    /// Returns active micro-point-light flashes for metallic bullet impacts when `native_upgrade`
    /// is enabled; returns empty in strict 1:1 Vanilla PS2 mode.
    #[must_use]
    pub fn active_flash_lights(&self, native_upgrade: bool) -> Vec<SparkFlashLight> {
        if !native_upgrade || self.flashes.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(self.flashes.len());
        self.active_flash_lights_into(native_upgrade, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shell_casing_bounces_on_floor_with_0_3_restitution() {
        let mut rng = FxRng::new(9);
        let mut sys = ShellCasingSystem::default();
        sys.spawn_shell(
            Vec3::new(0.0, -1000.0, 0.0),
            ShellWeaponKind::Handgun,
            &mut rng,
        );
        sys.shells[0].vel = Vec3::new(500.0, 1000.0, 0.0);
        sys.shells[0].pos = Vec3::new(0.0, -5.0, 0.0);
        sys.step(0.02, 0.0);
        assert!(sys.shells[0].vel.y < 0.0);
        assert!((sys.shells[0].vel.x - 150.0).abs() < 1e-3);
    }

    #[test]
    fn spark_flash_lights_gate_on_native_upgrade() {
        let mut rng = FxRng::new(21);
        let mut vanilla = ImpactSparkSystem::default();
        vanilla.spawn_impact(Vec3::ZERO, false, &mut rng);
        assert!(vanilla.active_flash_lights(false).is_empty());
        assert!(vanilla.active_flash_lights(true).is_empty());

        let mut native = ImpactSparkSystem::default();
        native.spawn_impact(Vec3::ZERO, true, &mut rng);
        assert!(native.active_flash_lights(false).is_empty());
        assert_eq!(native.active_flash_lights(true).len(), 1);
    }

    #[test]
    fn shell_casing_and_spark_systems_enforce_ps2_pool_caps() {
        let mut rng = FxRng::new(123);
        let mut shells = ShellCasingSystem::default();
        for i in 0..(MAX_SHELL_CASINGS + 40) {
            shells.spawn_shell(
                Vec3::new(i as f32, 0.0, 0.0),
                ShellWeaponKind::Handgun,
                &mut rng,
            );
        }
        assert_eq!(shells.shells.len(), MAX_SHELL_CASINGS);
        assert!(
            (shells.shells.last().unwrap().pos.x - (MAX_SHELL_CASINGS + 39) as f32).abs() < 1e-4
        );

        let mut sparks = ImpactSparkSystem::default();
        for i in 0..60 {
            sparks.spawn_impact(Vec3::new(i as f32, 0.0, 0.0), true, &mut rng);
        }
        assert_eq!(sparks.sparks.len(), MAX_IMPACT_SPARKS);
        assert_eq!(sparks.flashes.len(), MAX_IMPACT_SPARK_FLASHES);
    }

    #[test]
    fn eddie_revolver_casings_spawn_six_shells_per_slus_00222940() {
        let mut rng = FxRng::new(0xED01);
        let mut sys = ShellCasingSystem::default();
        let origin = Vec3::new(1000.0, -900.0, 2000.0);
        sys.spawn_eddie_revolver_casings(origin, 0.5, &mut rng);
        assert_eq!(sys.shells.len(), EDDIE_REVOLVER_CASING_COUNT);
        for s in &sys.shells {
            assert_eq!(s.weapon, ShellWeaponKind::Handgun);
            assert!((s.life_ticks - 2.0).abs() < 1e-6);
            assert!((s.pos.y - origin.y).abs() <= 50.0 + 1e-4);
            assert_eq!(s.vel.y, 0.0);
        }
    }
}
