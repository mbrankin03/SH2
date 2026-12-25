//! `BloodEffectSystem` simulation state, Impact Queue, and Persistent Room Decals.

use std::collections::{HashMap, VecDeque};

use glam::Vec3;

use super::entities::{
    compute_splash_particle_velocity, next_lcg_f32, next_lcg_u32, BloodFootmark, BloodParticle,
    BloodPoolEmitter, BloodSplashEmitter, ExpandingPool, FloorStain, RoomBloodArchive,
    MAX_ARCHIVED_BLOOD_ROOMS, MAX_BLOOD_POOL_EMITTERS, MAX_BLOOD_SPLASH_EMITTERS,
};
use super::tables::{
    BLOOD_00_FADE_RATE_PER_SEC, BLOOD_00_HOLD_DURATION_SEC, BLOOD_00_SCALE_END_MM,
    BLOOD_01_ALPHA_END_GS, BLOOD_01_ALPHA_START_GS, BLOOD_01_GRAVITY_MM_S2, BLOOD_01_LIFETIME_SEC,
    BLOOD_01_SCALE_END, BLOOD_01_SCALE_START, BLOOD_01_VEL_XZ_SCALE, BLOOD_01_VEL_Y_SCALE,
    BLOOD_02_SCALE_END_MM, BLOOD_02_UV_RECTS, BLOOD_DT_30HZ, BLOOD_FOOTMARK_FADE_PER_30HZ,
    BLOOD_FOOTMARK_HOLD_SEC, BLOOD_FOOTMARK_STANCE_OFFSET_MM, BLOOD_POOL_00_MIN_OFFSET_MM,
    BLOOD_POOL_00_OFFSET_RANGE_MM, BLOOD_POOL_00_TIME_TABLE, BLOOD_SPLASH_00_DISCHARGE_TIME,
    BLOOD_SPLASH_00_DURATION_SEC, BLOOD_SPLASH_00_FULL_NUMBER, BLOOD_SPLASH_GUNSHOT_SPEED_MM_S,
    BLOOD_STICK_MAX_LIFETIME_SEC, EN_EFCT_BLOOD_POOL_Y_OFFSET_MM, MAX_BLOODY_STEPS,
};
use super::types::{
    evaluate_blood_parabola, BloodSystemConfig, ImpactDescriptor, ImpactKind, MAX_BLOOD_DROPS,
    MAX_BLOOD_FOOTMARKS, MAX_BLOOD_POOLS, MAX_BLOOD_STAINS,
};

/// Deterministic 60 Hz PS2/PC `Effect2` Impact Queue Blood System.
#[derive(Debug, Clone)]
pub struct BloodEffectSystem {
    rng_state: u32,
    splash_emitters: Vec<BloodSplashEmitter>,
    pool_emitters: Vec<BloodPoolEmitter>,
    pub(super) particles: VecDeque<BloodParticle>,
    pub(super) stains: VecDeque<FloorStain>,
    pub(super) pools: VecDeque<ExpandingPool>,
    pub(super) footmarks: VecDeque<BloodFootmark>,
    bloody_steps_remaining: u8,
    stick_timer_sec: f32,
    next_foot_side: u8,
    room_archives: HashMap<String, RoomBloodArchive>,
    room_archive_lru: VecDeque<String>,
    pending_impacts: Vec<ImpactDescriptor>,
    scratch_new_particles: Vec<ImpactDescriptor>,
    scratch_new_pools: Vec<ImpactDescriptor>,
    scratch_pending_drain: Vec<ImpactDescriptor>,
    last_blood_size_scale: f32,
}

impl Default for BloodEffectSystem {
    fn default() -> Self {
        Self::new()
    }
}

impl BloodEffectSystem {
    /// Creates an empty Impact Queue Blood System (`HH_Class_Object_Initialize`).
    #[must_use]
    pub fn new() -> Self {
        Self {
            rng_state: 0x1999_0901,
            splash_emitters: Vec::new(),
            pool_emitters: Vec::new(),
            particles: VecDeque::with_capacity(MAX_BLOOD_DROPS),
            stains: VecDeque::with_capacity(MAX_BLOOD_STAINS),
            pools: VecDeque::with_capacity(MAX_BLOOD_POOLS),
            footmarks: VecDeque::with_capacity(MAX_BLOOD_FOOTMARKS),
            bloody_steps_remaining: 0,
            stick_timer_sec: 0.0,
            next_foot_side: 0,
            room_archives: HashMap::new(),
            room_archive_lru: VecDeque::with_capacity(MAX_ARCHIVED_BLOOD_ROOMS),
            pending_impacts: Vec::new(),
            scratch_new_particles: Vec::new(),
            scratch_new_pools: Vec::new(),
            scratch_pending_drain: Vec::new(),
            last_blood_size_scale: 1.0,
        }
    }

    /// Strict 1:1 PS2 `blood_clear()` (`HH_Class_Object_Initialize` in `connectRoomInit` `0x0020be10`).
    pub fn blood_clear(&mut self) {
        self.splash_emitters.clear();
        self.pool_emitters.clear();
        self.particles.clear();
        self.stains.clear();
        self.pools.clear();
        self.footmarks.clear();
        self.pending_impacts.clear();
        self.bloody_steps_remaining = 0;
        self.stick_timer_sec = 0.0;
    }

    /// Clears all active blood effects AND persistent room archives (e.g. New Game / Load Game).
    pub fn reset_all(&mut self) {
        self.blood_clear();
        self.room_archives.clear();
        self.room_archive_lru.clear();
    }

    /// Handles a room transition:
    /// - When `persistent_room_decals == false`: calls strict 1:1 PS2 `blood_clear()`.
    /// - When `persistent_room_decals == true`: archives `prev_room` floor decals with
    ///   coagulation darkening and restores `next_room`'s decals.
    pub fn on_room_change(
        &mut self,
        prev_room: &str,
        next_room: &str,
        persistent_room_decals: bool,
    ) {
        if !persistent_room_decals {
            self.blood_clear();
            self.room_archives.clear();
            self.room_archive_lru.clear();
            return;
        }

        if !prev_room.is_empty() {
            if self.stains.is_empty() && self.pools.is_empty() && self.footmarks.is_empty() {
                self.room_archives.remove(prev_room);
                self.room_archive_lru.retain(|k| k != prev_room);
            } else {
                let mut stains = std::mem::take(&mut self.stains);
                let mut pools = std::mem::take(&mut self.pools);
                let mut footmarks = std::mem::take(&mut self.footmarks);
                for s in &mut stains {
                    s.coagulation = (s.coagulation + 0.35).min(1.0);
                }
                for p in &mut pools {
                    p.coagulation = (p.coagulation + 0.35).min(1.0);
                    // `BLOOD_02_MOTION_INFO` total expansion duration (`2.0 + 6.0 + 8.0 = 16.0s`,
                    // `tables.rs`) so archived `persistent_room_decals` pools don't re-grow on re-entry.
                    p.elapsed_sec = p.elapsed_sec.max(16.0);
                }
                for f in &mut footmarks {
                    f.coagulation = (f.coagulation + 0.35).min(1.0);
                }
                self.room_archive_lru.retain(|k| k != prev_room);
                self.room_archive_lru.push_back(prev_room.to_string());
                self.room_archives.insert(
                    prev_room.to_string(),
                    RoomBloodArchive {
                        stains,
                        pools,
                        footmarks,
                    },
                );
                while self.room_archives.len() > MAX_ARCHIVED_BLOOD_ROOMS {
                    if let Some(evicted) = self.room_archive_lru.pop_front() {
                        self.room_archives.remove(&evicted);
                    } else {
                        break;
                    }
                }
            }
        }

        self.splash_emitters.clear();
        self.pool_emitters.clear();
        self.particles.clear();
        self.pending_impacts.clear();

        if let Some(archive) = self.room_archives.remove(next_room) {
            self.room_archive_lru.retain(|k| k != next_room);
            self.stains = archive.stains;
            self.pools = archive.pools;
            self.footmarks = archive.footmarks;
        } else {
            self.stains.clear();
            self.pools.clear();
            self.footmarks.clear();
        }
    }

    /// `enEfctBloodPool` (`0x00146bb0`) -> `HH_Effect_Object_Blood_Pool_Impact_Post` (`0x0025a780`).
    pub fn post_enemy_death_pool(&mut self, enemy_pos_mm: Vec3) {
        self.post_impact(ImpactDescriptor {
            kind: ImpactKind::BloodPoolEmitter,
            position_mm: Vec3::new(
                enemy_pos_mm.x,
                enemy_pos_mm.y + EN_EFCT_BLOOD_POOL_Y_OFFSET_MM,
                enemy_pos_mm.z,
            ),
            velocity_mm_s: Vec3::ZERO,
            yaw_rad: 0.0,
            mode: 0,
        });
    }

    /// `SLUS_202.28` `HH_Effect_Object_Blood_Splash_Impact_Post` (`0x0025a8d0`,
    /// `Effect2/hh_class_object_execute.c:168-171`): normalizes `hit_dir` and scales by
    /// `BLOOD_SPLASH_GUNSHOT_SPEED_MM_S` (`0x44fa0000` = `2000.0` mm/s).
    pub fn post_hit_splash(&mut self, hit_pos_mm: Vec3, hit_dir: Vec3) {
        let dir = hit_dir.normalize_or(Vec3::Z);
        self.post_impact(ImpactDescriptor {
            kind: ImpactKind::BloodSplashEmitter,
            position_mm: hit_pos_mm,
            velocity_mm_s: dir * BLOOD_SPLASH_GUNSHOT_SPEED_MM_S,
            yaw_rad: 0.0,
            mode: 0,
        });
    }

    /// `HH_Effect_Object_Impact_Post` (`0x0026a1e0`).
    pub fn post_impact(&mut self, desc: ImpactDescriptor) {
        match desc.kind {
            ImpactKind::BloodPoolEmitter => {
                if self.pool_emitters.len() >= MAX_BLOOD_POOL_EMITTERS {
                    let excess = self.pool_emitters.len() + 1 - MAX_BLOOD_POOL_EMITTERS;
                    self.pool_emitters.drain(0..excess);
                }
                let row =
                    (next_lcg_u32(&mut self.rng_state) as usize) % BLOOD_POOL_00_TIME_TABLE.len();
                self.pool_emitters.push(BloodPoolEmitter {
                    origin_mm: desc.position_mm,
                    elapsed_sec: 0.0,
                    table_row: row,
                    spawned_count: 0,
                });
            }
            ImpactKind::BloodSplashEmitter => {
                if self.splash_emitters.len() >= MAX_BLOOD_SPLASH_EMITTERS {
                    let excess = self.splash_emitters.len() + 1 - MAX_BLOOD_SPLASH_EMITTERS;
                    self.splash_emitters.drain(0..excess);
                }
                self.splash_emitters.push(BloodSplashEmitter {
                    origin_mm: desc.position_mm,
                    velocity_mm_s: desc.velocity_mm_s,
                    elapsed_sec: 0.0,
                    next_emit_sec: [0.0, 0.0],
                    emitted_count: [0, 0],
                });
            }
            ImpactKind::BloodParticle => {
                if self.particles.len() >= MAX_BLOOD_DROPS {
                    self.particles.pop_front();
                }
                let quadrant = (next_lcg_u32(&mut self.rng_state) & 3) as u8;
                let mode = desc.mode.min(1);
                self.particles.push_back(BloodParticle {
                    origin_mm: desc.position_mm,
                    vel_mm_s: Vec3::new(
                        desc.velocity_mm_s.x * BLOOD_01_VEL_XZ_SCALE,
                        desc.velocity_mm_s.y * BLOOD_01_VEL_Y_SCALE,
                        desc.velocity_mm_s.z * BLOOD_01_VEL_XZ_SCALE,
                    ),
                    elapsed_sec: 0.0,
                    mode,
                    quadrant,
                    scale: BLOOD_01_SCALE_START[usize::from(mode)],
                    alpha_gs: BLOOD_01_ALPHA_START_GS[usize::from(mode)],
                    active: true,
                });
            }
            ImpactKind::FloorStain => {
                if self.stains.len() >= MAX_BLOOD_STAINS {
                    self.stains.pop_front();
                }
                let variant =
                    (next_lcg_u32(&mut self.rng_state) as usize) % BLOOD_00_SCALE_END_MM.len();
                let yaw_rad = next_lcg_f32(&mut self.rng_state) * std::f32::consts::TAU
                    - std::f32::consts::PI;
                self.stains.push_back(FloorStain {
                    position_mm: desc.position_mm,
                    yaw_rad,
                    variant,
                    elapsed_sec: 0.0,
                    fade_alpha: 1.0,
                    coagulation: 0.0,
                });
            }
            ImpactKind::ExpandingPool => {
                if self.pools.len() >= MAX_BLOOD_POOLS {
                    self.pools.pop_front();
                }
                let variant =
                    (next_lcg_u32(&mut self.rng_state) as usize) % BLOOD_02_SCALE_END_MM.len();
                let uv_variant =
                    (next_lcg_u32(&mut self.rng_state) as usize) % BLOOD_02_UV_RECTS.len();
                let yaw_rad = next_lcg_f32(&mut self.rng_state) * std::f32::consts::TAU
                    - std::f32::consts::PI;
                self.pools.push_back(ExpandingPool {
                    position_mm: desc.position_mm,
                    yaw_rad,
                    variant,
                    uv_variant,
                    elapsed_sec: 0.0,
                    size_scale: self.last_blood_size_scale,
                    coagulation: 0.0,
                });
            }
            ImpactKind::Footmark => {
                if self.footmarks.len() >= MAX_BLOOD_FOOTMARKS {
                    self.footmarks.pop_front();
                }
                let variant = (next_lcg_u32(&mut self.rng_state) & 1) as u8;
                self.footmarks.push_back(BloodFootmark {
                    position_mm: desc.position_mm,
                    yaw_rad: desc.yaw_rad,
                    side: desc.mode & 1,
                    variant,
                    elapsed_sec: 0.0,
                    alpha_scale: 1.0,
                    coagulation: 0.0,
                });
            }
        }
    }

    /// Advances the Impact Queue blood simulation by `dt_sec`.
    pub fn step<F>(
        &mut self,
        dt_sec: f32,
        mut floor_y_at_xz: F,
        player_pos_mm: Vec3,
        player_yaw: f32,
        footstep_triggered: bool,
        config: BloodSystemConfig,
    ) where
        F: FnMut(Vec3) -> f32,
    {
        if dt_sec <= 0.0 {
            return;
        }
        self.last_blood_size_scale = config.blood_size_scale;

        self.scratch_new_particles.clear();
        let rng = &mut self.rng_state;
        for emitter in &mut self.splash_emitters {
            for ch in 0..2usize {
                while emitter.elapsed_sec >= emitter.next_emit_sec[ch]
                    && emitter.emitted_count[ch] < BLOOD_SPLASH_00_FULL_NUMBER[ch]
                {
                    let base_vel = compute_splash_particle_velocity(emitter.velocity_mm_s, ch, rng);
                    self.scratch_new_particles.push(ImpactDescriptor {
                        kind: ImpactKind::BloodParticle,
                        position_mm: emitter.origin_mm,
                        velocity_mm_s: base_vel,
                        yaw_rad: 0.0,
                        mode: ch as u8,
                    });
                    emitter.emitted_count[ch] += 1;
                    emitter.next_emit_sec[ch] += BLOOD_SPLASH_00_DISCHARGE_TIME[ch];
                }
            }
            emitter.elapsed_sec += dt_sec;
        }
        self.splash_emitters
            .retain(|e| e.elapsed_sec <= BLOOD_SPLASH_00_DURATION_SEC);

        self.scratch_new_pools.clear();
        for emitter in &mut self.pool_emitters {
            let times = BLOOD_POOL_00_TIME_TABLE[emitter.table_row];
            while emitter.spawned_count < 3 && emitter.elapsed_sec >= times[emitter.spawned_count] {
                let angle = next_lcg_f32(rng) * std::f32::consts::TAU;
                let radius =
                    BLOOD_POOL_00_MIN_OFFSET_MM + next_lcg_f32(rng) * BLOOD_POOL_00_OFFSET_RANGE_MM;
                self.scratch_new_pools.push(ImpactDescriptor {
                    kind: ImpactKind::ExpandingPool,
                    position_mm: emitter.origin_mm
                        + Vec3::new(angle.sin() * radius, 0.0, angle.cos() * radius),
                    velocity_mm_s: Vec3::ZERO,
                    yaw_rad: 0.0,
                    mode: 0,
                });
                emitter.spawned_count += 1;
            }
            emitter.elapsed_sec += dt_sec;
        }
        self.pool_emitters.retain(|e| e.spawned_count < 3);

        for i in 0..self.scratch_new_particles.len() {
            let p = self.scratch_new_particles[i];
            self.post_impact(p);
        }
        for i in 0..self.scratch_new_pools.len() {
            let p = self.scratch_new_pools[i];
            self.post_impact(p);
        }
        for p in &mut self.pools {
            p.size_scale = config.blood_size_scale;
            p.elapsed_sec += dt_sec;
        }

        for p in &mut self.particles {
            if !p.active {
                continue;
            }
            let idx = usize::from(p.mode);
            let t_norm = (p.elapsed_sec / BLOOD_01_LIFETIME_SEC[idx]).clamp(0.0, 1.0);
            p.scale = BLOOD_01_SCALE_START[idx] * (1.0 - t_norm) + BLOOD_01_SCALE_END[idx] * t_norm;
            p.alpha_gs =
                BLOOD_01_ALPHA_START_GS[idx] * (1.0 - t_norm) + BLOOD_01_ALPHA_END_GS[idx] * t_norm;

            let world_pos = p.origin_mm
                + evaluate_blood_parabola(p.vel_mm_s, BLOOD_01_GRAVITY_MM_S2, p.elapsed_sec);
            if p.mode == 1 {
                // `SLUS_202.28` `HH_Class_Blood_01` (`0x002548e0`, `Effect2/hh_class_blood_01.c:270`):
                // `if (0.0 < fStack_4c + *(float *)(iVar3 + 0x14))` -> strict `world_pos.y > floor_y`.
                let floor_y = floor_y_at_xz(world_pos);
                if world_pos.y > floor_y {
                    self.pending_impacts.push(ImpactDescriptor {
                        kind: ImpactKind::FloorStain,
                        position_mm: Vec3::new(world_pos.x, floor_y, world_pos.z),
                        velocity_mm_s: Vec3::ZERO,
                        yaw_rad: 0.0,
                        mode: 0,
                    });
                    p.active = false;
                    continue;
                }
            } else if p.elapsed_sec >= BLOOD_01_LIFETIME_SEC[idx] {
                p.active = false;
                continue;
            }
            p.elapsed_sec += dt_sec;
        }
        self.particles.retain(|p| p.active);

        self.scratch_pending_drain.clear();
        std::mem::swap(&mut self.pending_impacts, &mut self.scratch_pending_drain);
        for i in 0..self.scratch_pending_drain.len() {
            let desc = self.scratch_pending_drain[i];
            self.post_impact(desc);
        }

        for s in &mut self.stains {
            s.elapsed_sec += dt_sec;
            if !config.persistent_room_decals && s.elapsed_sec > BLOOD_00_HOLD_DURATION_SEC {
                // `SLUS_202.28` `HH_Class_Blood_00` (`0x002541a0:236`): `-1.0` GS alpha per 30 Hz
                // tick from `_rgba_end_list` (`0x0036da00`) alpha `128.0`.
                s.fade_alpha = (s.fade_alpha - dt_sec * BLOOD_00_FADE_RATE_PER_SEC).max(0.0);
            }
        }
        if !config.persistent_room_decals {
            self.stains.retain(|s| s.fade_alpha > 0.0);
        }

        let stepped_in_pool = self
            .pools
            .iter()
            .any(|pool| pool.contains_xz(player_pos_mm));
        if stepped_in_pool {
            self.bloody_steps_remaining = MAX_BLOODY_STEPS;
            self.stick_timer_sec = 0.0;
        } else if self.bloody_steps_remaining > 0 {
            self.stick_timer_sec += dt_sec;
            if self.stick_timer_sec > BLOOD_STICK_MAX_LIFETIME_SEC {
                self.bloody_steps_remaining = 0;
            }
        }

        if footstep_triggered && self.bloody_steps_remaining > 0 && !stepped_in_pool {
            self.bloody_steps_remaining -= 1;
            let side = self.next_foot_side & 1;
            self.next_foot_side = side ^ 1;
            // `SLUS_202.28` `shJamesEffectFoot` (`0x002842f0`, `Chacter/m3_play_efect.c:86-96`):
            // `side=0` queries left ankle/toe bones `0x19`/`0x1d` (`-right_vec`, `u=[0.125, 0.25]`),
            // `side=1` queries right ankle/toe bones `0x1a`/`0x1e` (`+right_vec`, `u=[0.0, 0.125]`).
            let sign = if side == 0 { -1.0 } else { 1.0 };
            let right_vec = Vec3::new(player_yaw.cos(), 0.0, -player_yaw.sin());
            let foot_xz = player_pos_mm + right_vec * (sign * BLOOD_FOOTMARK_STANCE_OFFSET_MM);
            let floor_y = floor_y_at_xz(foot_xz);
            self.post_impact(ImpactDescriptor {
                kind: ImpactKind::Footmark,
                position_mm: Vec3::new(foot_xz.x, floor_y, foot_xz.z),
                velocity_mm_s: Vec3::ZERO,
                yaw_rad: player_yaw,
                mode: side,
            });
        }

        let fade_rate = BLOOD_FOOTMARK_FADE_PER_30HZ / BLOOD_DT_30HZ;
        for f in &mut self.footmarks {
            f.elapsed_sec += dt_sec;
            if !config.persistent_room_decals && f.elapsed_sec > BLOOD_FOOTMARK_HOLD_SEC {
                f.alpha_scale = (f.alpha_scale - fade_rate * dt_sec).max(0.0);
            }
        }
        if !config.persistent_room_decals {
            self.footmarks.retain(|f| f.alpha_scale > 0.0);
        }
    }

    /// Returns the number of bloody footsteps currently remaining on James's shoes (`0..=10`).
    #[must_use]
    pub fn bloody_steps_remaining(&self) -> u8 {
        self.bloody_steps_remaining
    }

    /// Returns the number of rooms currently stored in the persistent blood archive.
    #[must_use]
    pub fn archived_room_count(&self) -> usize {
        self.room_archives.len()
    }

    /// Returns the active `(splash_emitters, pool_emitters)` counts for diagnostics/tests.
    #[must_use]
    pub fn active_emitter_counts(&self) -> (usize, usize) {
        (self.splash_emitters.len(), self.pool_emitters.len())
    }

    /// Returns the active `(particles, stains, pools, footmarks)` counts for diagnostics/tests.
    #[must_use]
    pub fn active_counts(&self) -> (usize, usize, usize, usize) {
        (
            self.particles.len(),
            self.stains.len(),
            self.pools.len(),
            self.footmarks.len(),
        )
    }
}
