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
    /// Initializes a particle from `params` (`Particle_Initialize` `SLUS_202.28` `0x00281110`
    /// for flames; `0x00282610` / retail PC `0x004dadc0` for `Smoke_00`, where `tile = rand % 19`).
    pub fn init(params: &FlameInitParams, is_smoke_00: bool, rng: &mut FxRng) -> Self {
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
        let quadrant = if is_smoke_00 {
            (rng.next_u32() % (SMOKE_00_UV_RECTS.len() as u32)) as u8
        } else {
            (rng.next_u32() & 3) as u8
        };
        Self {
            local_pos,
            vel,
            buoyancy_y: params.buoyancy_scale * FLAME_GRAVITY_ACCEL_MM_S2,
            rgba: params.base_rgba,
            age: 0.0,
            scale: if is_smoke_00 { 0.0 } else { params.base_scale },
            spread: params.spread_init,
            life,
            quadrant,
            world_offset: Vec3::ZERO,
        }
    }

    /// Evaluates `Particle_Motion` + `Particle_Calculator`:
    /// - Flames (`0x002813b0` / `0x00281510`): tent alpha envelope peaking at `0.25 * life`,
    ///   linearly shrinking scale `base_scale * (1 - age / life)`.
    /// - `Smoke_00` (`SLUS_202.28` `0x002828c0` / retail PC `sh2pc.exe` `0x004db0b0`):
    ///   linearly growing `alpha = (age / life) * alpha_peak` and `scale = (age / life) * base_scale`.
    pub fn step(&mut self, params: &FlameInitParams, is_smoke_00: bool, dt: f32, rng: &mut FxRng) {
        if self.age > self.life {
            *self = Self::init(params, is_smoke_00, rng);
        }
        let inv_life = 1.0 / self.life.max(1e-4);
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
        if is_smoke_00 {
            let ratio = if self.life.abs() > 5e-6 {
                t / self.life
            } else {
                1.0
            };
            self.rgba[3] = (ratio * params.alpha_peak).max(0.0);
            self.scale = (ratio * params.base_scale).max(0.0);
        } else {
            let quarter_life = self.life * 0.25;
            let env = if t < quarter_life {
                t / quarter_life.max(1e-4)
            } else {
                1.0 - inv_life * (t - quarter_life) * 1.333_333_4
            };
            self.rgba[3] = (params.alpha_peak * env).max(0.0);
            self.scale = params.base_scale * (1.0 - t * inv_life).max(0.0);
        }
    }
}

/// Multi-layered flame / `Smoke_00` emitter (`hh_class_flame_00..03.c`, `hh_class_smoke_00.c`).
#[derive(Debug, Clone)]
pub struct FlameEmitter {
    pub class_kind: FlameClassKind,
    pub origin: Vec3,
    pub params: FlameInitParams,
    pub particles: Vec<FlameParticle>,
    pub elapsed: f32,
}

impl FlameEmitter {
    /// Creates a new flame or `Smoke_00` emitter at `origin` with randomized initial particle phases.
    #[must_use]
    pub fn new(
        class_kind: FlameClassKind,
        origin: Vec3,
        params: FlameInitParams,
        rng: &mut FxRng,
    ) -> Self {
        let is_smoke_00 = class_kind == FlameClassKind::Smoke00;
        let mut particles = Vec::with_capacity(params.particle_count as usize);
        for _ in 0..params.particle_count {
            let mut p = FlameParticle::init(&params, is_smoke_00, rng);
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
        let is_smoke_00 = self.class_kind == FlameClassKind::Smoke00;
        self.elapsed += dt;
        for p in &mut self.particles {
            p.step(&self.params, is_smoke_00, dt, rng);
        }
    }
}

/// Angela's staircase fire & smoke controller (`hh_class_fire_phenomenon_00.c` `0x00280c80`).
#[derive(Debug, Clone)]
pub struct FirePhenomenon {
    pub emitters: Vec<FlameEmitter>,
    pub time: f32,
    rng: FxRng,
}

fn params_for_class(cls: FlameClassKind, idx: usize) -> FlameInitParams {
    match cls {
        FlameClassKind::Smoke00 => SMOKE_00_PARM_TABLE[idx & 3],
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
            time: 0.0,
            rng,
        }
    }

    /// Steps all flame and `Smoke_00` emitters by `dt` seconds.
    pub fn step(&mut self, dt: f32) {
        self.time += dt;
        for emitter in &mut self.emitters {
            emitter.step(dt, &mut self.rng);
        }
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
        let mut p = FlameParticle::init(params, false, &mut rng);
        p.life = 1.0;
        p.age = 0.25;
        p.step(params, false, PS2_EFFECT_DT_SEC, &mut rng);
        assert!((p.rgba[3] - params.alpha_peak).abs() < 1e-3);
        assert!((p.scale - params.base_scale * 0.75).abs() < 1e-3);
    }

    #[test]
    fn smoke_00_particle_grows_linearly_and_hotel_staircase_matches_exact_counts() {
        let mut rng = FxRng::new(42);
        let params = &SMOKE_00_PARM_TABLE[0];
        let mut p = FlameParticle::init(params, true, &mut rng);
        assert!(p.quadrant < 19);
        p.life = 2.0;
        p.age = 1.0;
        p.step(params, true, PS2_EFFECT_DT_SEC, &mut rng);
        assert!((p.rgba[3] - 45.0).abs() < 1e-3);
        assert!((p.scale - 300.0).abs() < 1e-3);

        // `HOTEL_FIRE_POST_INFO_NORMAL` (`0x00376510`) totals exactly 1,390 flame + 156 smoke = 1,546.
        let fire = FirePhenomenon::new_hotel_staircase(1);
        let flame_count: usize = fire
            .emitters
            .iter()
            .filter(|e| e.class_kind != FlameClassKind::Smoke00)
            .map(|e| e.particles.len())
            .sum();
        let smoke_count: usize = fire
            .emitters
            .iter()
            .filter(|e| e.class_kind == FlameClassKind::Smoke00)
            .map(|e| e.particles.len())
            .sum();
        assert_eq!(flame_count, 1390);
        assert_eq!(smoke_count, 156);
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
