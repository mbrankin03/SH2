use super::*;

/// Single flame particle (`hh_class_flame_00.c` `0x50`-byte record).
#[derive(Debug, Clone, Copy)]
pub struct FlameParticle {
    pub local_pos: Vec3,
    pub vel: Vec3,
    pub buoyancy_y: f32,
    pub rgba: [f32; 4],
    pub age: f32,
    pub scale: f32,
    pub spread: f32,
    pub life: f32,
    pub quadrant: u8,
    pub world_offset: Vec3,
}

impl FlameParticle {
    /// Initializes a particle from `params` (`Particle_Initialize` `0x00281110`).
    pub fn init(params: &FlameInitParams, rng: &mut FxRng) -> Self {
        let mut radius_ref = (params.pos_span[0] + params.pos_span[2]) as f32 * 0.5;
        if params.axis_flags[0] != 0 {
            radius_ref = params.pos_span[0] as f32;
        }
        if params.axis_flags[1] != 0 {
            radius_ref = params.pos_span[1] as f32;
        }
        if params.axis_flags[2] != 0 {
            radius_ref = params.pos_span[2] as f32;
        }
        let local_pos = Vec3::new(
            rng.centered_i32(params.pos_span[0]),
            rng.centered_i32(params.pos_span[1]),
            rng.centered_i32(params.pos_span[2]),
        );
        let vel = Vec3::new(
            rng.centered_i32(params.vel_span[0]),
            rng.centered_i32(params.vel_span[1]),
            rng.centered_i32(params.vel_span[2]),
        );
        let norm_r2 = (local_pos.length_squared() / (radius_ref * radius_ref).max(1.0)).min(1.0);
        let life = params.life_base + params.life_center_bonus * (1.0 - norm_r2);
        let quadrant = (rng.next_u32() & 3) as u8;
        Self {
            local_pos,
            vel,
            buoyancy_y: params.buoyancy_scale * FLAME_GRAVITY_ACCEL_MM_S2,
            rgba: params.base_rgba,
            age: 0.0,
            scale: params.base_scale,
            spread: params.spread_init,
            life,
            quadrant,
            world_offset: Vec3::ZERO,
        }
    }

    /// Evaluates `Particle_Motion` + `Particle_Calculator` (`0x002813b0`, `0x00281510`).
    pub fn step(&mut self, params: &FlameInitParams, dt: f32, rng: &mut FxRng) {
        if self.age > self.life {
            *self = Self::init(params, rng);
        }
        let quarter_life = self.life * 0.25;
        let inv_life = 1.0 / self.life.max(1e-4);
        let env = if self.age < quarter_life {
            self.age / quarter_life.max(1e-4)
        } else {
            1.0 - inv_life * (self.age - quarter_life) * 1.333_333_4
        };
        // `Particle_Calculator`: `x = vx * age * spread`, `y = vy * age + buoyancy * age^2`, `z = vz * age * spread`
        let t = self.age;
        self.world_offset = Vec3::new(
            self.vel.x * t * self.spread,
            self.vel.y * t + self.buoyancy_y * t * t,
            self.vel.z * t * self.spread,
        );
        if self.spread > 0.0 {
            self.spread += params.spread_delta * (dt / PS2_EFFECT_DT_SEC);
        }
        self.age += dt;
        self.rgba[3] = (params.alpha_peak * env).max(0.0);
        self.scale = params.base_scale * (1.0 - t * inv_life).max(0.0);
    }
}

/// Multi-layered flame emitter (`hh_class_flame_00..03.c`).
#[derive(Debug, Clone)]
pub struct FlameEmitter {
    pub class_kind: FlameClassKind,
    pub origin: Vec3,
    pub params: FlameInitParams,
    pub particles: Vec<FlameParticle>,
    pub elapsed: f32,
}

impl FlameEmitter {
    /// Creates a new flame emitter at `origin` with randomized initial particle phases.
    #[must_use]
    pub fn new(
        class_kind: FlameClassKind,
        origin: Vec3,
        params: FlameInitParams,
        rng: &mut FxRng,
    ) -> Self {
        let mut particles = Vec::with_capacity(params.particle_count as usize);
        for _ in 0..params.particle_count {
            let mut p = FlameParticle::init(&params, rng);
            p.age = p.life * ((rng.next_u32() % 100) as f32) * 0.01;
            particles.push(p);
        }
        Self {
            class_kind,
            origin,
            params,
            particles,
            elapsed: 0.0,
        }
    }

    /// Advances all particles by `dt` seconds.
    pub fn step(&mut self, dt: f32, rng: &mut FxRng) {
        self.elapsed += dt;
        for p in &mut self.particles {
            p.step(&self.params, dt, rng);
        }
    }
}

/// Native-upgrade glowing ember particle (`enable_fire_heat_haze = true`).
#[derive(Debug, Clone, Copy)]
pub struct FireEmber {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
    pub life: f32,
    pub size_mm: f32,
}

/// Native-upgrade flickering orange point light bounce (`enable_fire_heat_haze = true`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FirePointLight {
    pub position: [f32; 3],
    pub color: [f32; 3],
    pub near_mm: f32,
    pub far_mm: f32,
}

/// Angela's staircase fire controller (`hh_class_fire_phenomenon_00.c` `0x00280c80`).
#[derive(Debug, Clone)]
pub struct FirePhenomenon {
    pub emitters: Vec<FlameEmitter>,
    pub embers: Vec<FireEmber>,
    pub time: f32,
    rng: FxRng,
}

fn params_for_class(cls: FlameClassKind, idx: usize) -> FlameInitParams {
    match cls {
        FlameClassKind::Flame02 => FLAME_02_PARM_TABLE[idx & 3],
        _ => FLAME_00_PARM_TABLE[idx & 7],
    }
}

impl FirePhenomenon {
    /// Creates the Lakeview Hotel staircase fire from all 16 entries of `_post_info_normal` (`0x00376510`),
    /// dispatching both `cls_0` at `pos` and `cls_1` at `pos + offset` (`hh_class_fire_phenomenon_00.c`).
    #[must_use]
    pub fn new_hotel_staircase(seed: u32) -> Self {
        let mut rng = FxRng::new(seed);
        let mut emitters = Vec::with_capacity(HOTEL_FIRE_POST_INFO_NORMAL.len() * 2);
        for entry in &HOTEL_FIRE_POST_INFO_NORMAL {
            let base = Vec3::from_array(entry.pos);
            let c0 = FlameClassKind::from_raw(entry.cls_0);
            if c0 != FlameClassKind::None {
                emitters.push(FlameEmitter::new(
                    c0,
                    base,
                    params_for_class(c0, entry.parm_idx_0),
                    &mut rng,
                ));
            }
            let c1 = FlameClassKind::from_raw(entry.cls_1);
            if c1 != FlameClassKind::None {
                emitters.push(FlameEmitter::new(
                    c1,
                    base + Vec3::from_array(entry.offset),
                    params_for_class(c1, entry.parm_idx_1),
                    &mut rng,
                ));
            }
        }
        Self {
            emitters,
            embers: Vec::new(),
            time: 0.0,
            rng,
        }
    }

    /// Steps all flame emitters and (when `native_upgrade` is true) glowing embers.
    pub fn step(&mut self, dt: f32, native_upgrade: bool) {
        self.time += dt;
        for emitter in &mut self.emitters {
            emitter.step(dt, &mut self.rng);
        }
        if native_upgrade {
            for e in &mut self.embers {
                e.pos += e.vel * dt;
                e.vel.x += (self.time * 5.0 + e.pos.y * 0.01).sin() * 120.0 * dt;
                e.age += dt;
            }
            self.embers.retain(|e| e.age < e.life);
            if self.embers.len() < 48 {
                if let Some(em) = self.emitters.first() {
                    self.embers.push(FireEmber {
                        pos: em.origin
                            + Vec3::new(
                                self.rng.sway(-350.0, 350.0),
                                self.rng.sway(-100.0, 50.0),
                                self.rng.sway(-350.0, 350.0),
                            ),
                        vel: Vec3::new(
                            self.rng.sway(-80.0, 80.0),
                            -self.rng.sway(450.0, 950.0),
                            self.rng.sway(-80.0, 80.0),
                        ),
                        age: 0.0,
                        life: self.rng.sway(0.8, 1.8),
                        size_mm: self.rng.sway(14.0, 28.0),
                    });
                }
            }
        } else {
            self.embers.clear();
        }
    }

    /// Returns the flickering orange dynamic point-light bounce when `native_upgrade` is enabled.
    #[must_use]
    pub fn flickering_point_light(&self, native_upgrade: bool) -> Option<FirePointLight> {
        if !native_upgrade {
            return None;
        }
        let origin = self.emitters.first()?.origin;
        let flicker = 0.82 + 0.12 * (self.time * 13.7).sin() + 0.06 * (self.time * 29.3).cos();
        Some(FirePointLight {
            position: [origin.x, origin.y - 600.0, origin.z],
            color: [1.0 * flicker, 0.42 * flicker, 0.08 * flicker],
            near_mm: 1200.0,
            far_mm: 6500.0,
        })
    }
}

/// 3 UV tiles for `ef_smoke.c` `SetSmokeSTValue` (`0x0022dc20`, 8x8 grid `0.125` step).
pub const SMOKE_UV_TILES: [[f32; 4]; 3] = [
    [2.0 * 0.125, 7.0 * 0.125, 3.0 * 0.125, 8.0 * 0.125],
    [3.0 * 0.125, 6.0 * 0.125, 4.0 * 0.125, 7.0 * 0.125],
    [3.0 * 0.125, 7.0 * 0.125, 4.0 * 0.125, 8.0 * 0.125],
];

/// Rising smoke particle (`Effect/ef_smoke.c` `0x0022d700..0x0022e5b0`).
#[derive(Debug, Clone, Copy)]
pub struct SmokeParticle {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
    pub life: f32,
    pub size_x: f32,
    pub size_y: f32,
    pub rgba: [f32; 4],
    pub uv_rect: [f32; 4],
    pub active: bool,
}

/// Smoke emitter (`Effect/ef_smoke.c`, 16 particles per emitter).
#[derive(Debug, Clone)]
pub struct SmokeSystem {
    pub origin: Vec3,
    pub particles: Vec<SmokeParticle>,
}

impl SmokeSystem {
    /// Creates a 16-particle smoke burst at `origin` (`CreateSmokeObject` `0x0022d7f0`).
    #[must_use]
    pub fn new(origin: Vec3, rng: &mut FxRng) -> Self {
        let mut particles = Vec::with_capacity(16);
        for _ in 0..16 {
            let life = rng.sway(1.5, 1.5) + 5.95;
            let size_x = (rng.next_f32() * 1.05 + 1.0) * 300.0;
            let size_y = (rng.next_f32() * 1.0 + 1.05) * 300.0;
            let vel = Vec3::new(
                rng.sway(-110.0, 110.0),
                rng.next_f32() * 100.0 + 40.0,
                rng.sway(-110.0, 110.0),
            );
            let tile = (rng.next_u32() % 3) as usize;
            particles.push(SmokeParticle {
                pos: origin
                    + Vec3::new(
                        rng.sway(-300.0, 300.0),
                        rng.sway(-80.0, 80.0),
                        rng.sway(-300.0, 300.0),
                    ),
                vel,
                age: 0.0,
                life,
                size_x,
                size_y,
                rgba: [112.0, 104.0, 104.0, 0.0],
                uv_rect: SMOKE_UV_TILES[tile],
                active: true,
            });
        }
        Self { origin, particles }
    }

    /// Evaluates `RenewSmokeRGBA`, `DiffuseSmoke`, `RenewSmokePos`, and `CountSmokeDiffusionTimer`.
    pub fn step(&mut self, dt: f32) {
        for p in &mut self.particles {
            if !p.active {
                continue;
            }
            p.age += dt;
            if p.age > p.life {
                p.age = 0.0;
                p.active = false;
                continue;
            }
            let ratio = p.age / p.life.max(1e-4);
            let rgb_s = ((ratio + 1.0) * 0.5 * PI).sin();
            let alpha_s = (ratio * PI).sin();
            p.rgba = [rgb_s * 112.0, rgb_s * 104.0, rgb_s * 104.0, alpha_s * 20.0];
            p.pos = self.origin + Vec3::new(p.age * p.vel.x, -p.age * p.vel.y, p.age * p.vel.z);
        }
    }

    /// Returns `true` when all 16 smoke particles have finished (`IsFinishSmoke` `0x0022e5b0`).
    #[must_use]
    pub fn is_finished(&self) -> bool {
        self.particles.iter().all(|p| !p.active)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flame_particle_matches_slus_002813b0_envelope() {
        let mut rng = FxRng::new(42);
        let params = &FLAME_00_PARM_TABLE[0];
        let mut p = FlameParticle::init(params, &mut rng);
        p.life = 1.0;
        p.age = 0.25;
        p.step(params, PS2_EFFECT_DT_SEC, &mut rng);
        assert!((p.rgba[3] - params.alpha_peak).abs() < 1e-3);
        assert!((p.scale - params.base_scale * 0.75).abs() < 1e-3);
    }

    #[test]
    fn fire_phenomenon_gates_native_upgrade_embers_and_light() {
        let mut fire = FirePhenomenon::new_hotel_staircase(1);
        fire.step(PS2_EFFECT_DT_SEC, false);
        assert!(fire.embers.is_empty());
        assert!(fire.flickering_point_light(false).is_none());

        fire.step(PS2_EFFECT_DT_SEC, true);
        assert!(!fire.embers.is_empty());
        assert!(fire.flickering_point_light(true).is_some());
    }

    #[test]
    fn smoke_system_rises_upward_in_ps2_y_down_and_finishes() {
        let mut rng = FxRng::new(7);
        let mut smoke = SmokeSystem::new(Vec3::ZERO, &mut rng);
        smoke.step(0.5);
        assert!(smoke.particles[0].pos.y < 0.0);
        assert!(smoke.particles[0].rgba[3] > 0.0);
        smoke.step(10.0);
        assert!(smoke.is_finished());
    }
}
