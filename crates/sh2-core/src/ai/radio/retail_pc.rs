use super::*;

impl RadioNoiseEvaluator {
    /// Steps retail `sh2pc.exe` `FUN_0048c710` (`0x0048c710`, `sh2pc_00480000.c:7773-7980`)
    /// Pocket Radio evaluation using per-species per-track detection radii (`DAT_0088a108`),
    /// per-species track weights (`DAT_0088a0f8`), `1.5` mm inner deadzone, threat-score gating
    /// (`>= 9`) for track 3, descending contributor sorting per track, and `1/3^k` geometric decay.
    pub fn evaluate_enemies_retail_pc(
        &mut self,
        radio_enabled: bool,
        camera_pos: Vec3,
        player_pos: Vec3,
        wvs_matrix: Mat4,
        enemies: &[RadioEnemySample],
        dt_secs: f32,
    ) -> RadioStaticOutput {
        if !radio_enabled {
            self.active = false;
            self.track_volumes = [0.0; RADIO_TRACK_COUNT];
            self.track_pans = [0.0; RADIO_TRACK_COUNT];
            self.global_duck = 0.0;
            return RadioStaticOutput::default();
        }
        if !self.active {
            self.track_volumes = [0.0; RADIO_TRACK_COUNT];
            self.track_pans = [0.0; RADIO_TRACK_COUNT];
            self.global_duck = 0.0;
            self.active = true;
        }

        let dt = dt_secs.max(0.0);
        match self.mode {
            // Retail `sh2pc.exe` `FUN_0048c710` Mode 1 (`0x0048c7cc..0x0048c955`):
            // World-positioned radio on the Vachss Rd tunnel floor before pickup (`tracks 1..=2`,
            // `global_duck` ramped at `±dt * 0.5`, `pan = 64 - track_pan * 32`).
            RadioMode::WorldSource { position } => {
                let pos_v = Vec3::from_array(position);
                let dist_byte =
                    radio_pos_distance_byte(RADIO_MODE1_BASE_VOLUME, camera_pos, player_pos, pos_v)
                        as f32;
                let mut dir = radio_pos_direction_deg(wvs_matrix, pos_v);
                if dir > 90 {
                    dir = 180 - dir;
                }
                if dir < -90 {
                    dir = -180 - dir;
                }
                let base_atten = (255.0 - dist_byte) / 255.0;
                let norm_dir = (dir as f32) / 90.0;
                // `_DAT_0088a118 = 1.0`, `_DAT_0088a11c = 1.0` (`sh2pc.exe` `0x0048c845..0x0048c860`).
                self.track_volumes = [base_atten, base_atten, 0.0, 0.0];
                self.track_pans = [norm_dir, norm_dir, 0.0, 0.0];

                let target_duck = self.ducking_state.target_gain();
                let duck_step = dt * SH2PC_RADIO_DUCK_RAMP_RATE;
                if self.global_duck < target_duck {
                    self.global_duck = (self.global_duck + duck_step).min(target_duck);
                } else if target_duck < self.global_duck {
                    self.global_duck = (self.global_duck - duck_step).max(target_duck);
                }

                let mut driver_volumes = [0u8; RADIO_TRACK_COUNT];
                let mut driver_pans = [64u8; RADIO_TRACK_COUNT];
                for t in 0..2 {
                    driver_volumes[t] =
                        (self.track_volumes[t] * self.global_duck * 127.0).clamp(0.0, 127.0) as u8;
                    driver_pans[t] = (64.0 - self.track_pans[t] * 32.0).clamp(0.0, 127.0) as u8;
                }
                let max_vol = self.track_volumes[0].max(self.track_volumes[1]) * self.global_duck;
                return RadioStaticOutput {
                    is_active: true,
                    volume: max_vol,
                    nearest_enemy_dist: (pos_v - player_pos).length(),
                    track_volumes: self.track_volumes,
                    track_pans: self.track_pans,
                    driver_volumes,
                    driver_pans,
                    global_duck: self.global_duck,
                };
            }
            // Retail `sh2pc.exe` `FUN_0048c710` Mode 2 (`0x0048c960..0x0048ca85`):
            // First Lying Figure battle — ramps `track_volumes[0..2]` toward `0.4` at `±dt * 0.4`,
            // `track_pans[0..2]` toward `0.0` at `±dt * 0.5`, `global_duck = 1.0`, outputs tracks `1..=2`.
            RadioMode::ForcedFirstEnemy => {
                let vol_step = dt / RADIO_VOLUME_RAMP_DIVISOR;
                let pan_step = dt / RADIO_PAN_RAMP_DIVISOR;
                for t in 0..2 {
                    if self.track_volumes[t] < SH2PC_RADIO_MODE2_TARGET_VOL {
                        self.track_volumes[t] =
                            (self.track_volumes[t] + vol_step).min(SH2PC_RADIO_MODE2_TARGET_VOL);
                    } else if SH2PC_RADIO_MODE2_TARGET_VOL < self.track_volumes[t] {
                        self.track_volumes[t] =
                            (self.track_volumes[t] - vol_step).max(SH2PC_RADIO_MODE2_TARGET_VOL);
                    }
                    if self.track_pans[t] < 0.0 {
                        self.track_pans[t] = (self.track_pans[t] + pan_step).min(0.0);
                    } else if 0.0 < self.track_pans[t] {
                        self.track_pans[t] = (self.track_pans[t] - pan_step).max(0.0);
                    }
                }
                self.track_volumes[2] = 0.0;
                self.track_volumes[3] = 0.0;
                self.track_pans[2] = 0.0;
                self.track_pans[3] = 0.0;
                self.global_duck = 1.0;

                let mut driver_volumes = [0u8; RADIO_TRACK_COUNT];
                let mut driver_pans = [64u8; RADIO_TRACK_COUNT];
                for t in 0..2 {
                    driver_volumes[t] =
                        (self.track_volumes[t] * self.global_duck * 127.0).clamp(0.0, 127.0) as u8;
                    driver_pans[t] = (64.0 - self.track_pans[t] * 32.0).clamp(0.0, 127.0) as u8;
                }
                let max_vol = self.track_volumes[0].max(self.track_volumes[1]);
                return RadioStaticOutput {
                    is_active: true,
                    volume: max_vol,
                    nearest_enemy_dist: f32::MAX,
                    track_volumes: self.track_volumes,
                    track_pans: self.track_pans,
                    driver_volumes,
                    driver_pans,
                    global_duck: self.global_duck,
                };
            }
            RadioMode::Normal => {}
        }
        // Retail `sh2pc.exe` `FUN_0048c710` (`sh2pc_00480000.c:7701`) uses fixed stack arrays for
        // the `32` `enLocalWork` slots (`local_80[32]`), keeping 60 Hz ticks strictly zero-allocation.
        const MAX_ENEMY_SLOTS: usize = 32;
        let mut active_enemies = [(0usize, 0.0f32, 0.0f32); MAX_ENEMY_SLOTS];
        let mut active_count = 0usize;
        let mut threat_score: i32 = 0;
        let mut nearest_enemy_dist = f32::MAX;

        for (idx, enemy) in enemies.iter().enumerate() {
            if enemy.kind == 0 {
                continue;
            }
            let rv = enemy.radio_volume();
            if rv == 0.0 {
                continue;
            }
            let kind = (enemy.kind as usize).min(15);
            let radii = SH2PC_RADIO_TRACK_RADII_MM[kind];
            let dist = (enemy.position - player_pos).length();
            if dist <= radii[0] || dist <= radii[1] || dist <= radii[2] || dist <= radii[3] {
                if dist < nearest_enemy_dist {
                    nearest_enemy_dist = dist;
                }
                if dist < radii[3] {
                    threat_score += sh2pc_radio_threat_score(enemy.kind);
                }
                if active_count < MAX_ENEMY_SLOTS {
                    active_enemies[active_count] = (idx, dist, rv);
                    active_count += 1;
                }
            }
        }

        let active_slice = &active_enemies[..active_count];
        let vol_step = dt / RADIO_VOLUME_RAMP_DIVISOR;
        let pan_step = dt / RADIO_PAN_RAMP_DIVISOR;
        let mut per_enemy = [(0.0f32, 0.0f32); MAX_ENEMY_SLOTS];

        for t in 0..RADIO_TRACK_COUNT {
            for (slot_idx, &(idx, dist, rv)) in active_slice.iter().enumerate() {
                let kind = (enemies[idx].kind as usize).min(15);
                let max_r = SH2PC_RADIO_TRACK_RADII_MM[kind][t];
                if (t == 3 && threat_score < SH2PC_RADIO_TRACK3_THREAT_THRESHOLD) || dist > max_r {
                    per_enemy[slot_idx] = (0.0, 0.0);
                } else {
                    let atten = sh2pc_radio_cosine_attenuation(dist, max_r);
                    let vol = SH2PC_RADIO_TRACK_WEIGHTS[kind][t] * rv * atten;
                    let dir = radio_pos_direction_deg(wvs_matrix, enemies[idx].position);
                    let pan = (dir as f32) * (1.0 / 90.0);
                    per_enemy[slot_idx] = (vol, pan);
                }
            }

            let track_slice = &mut per_enemy[..active_count];
            // Descending sort by track volume (`sh2pc_00480000.c:7860-7933`).
            track_slice.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));

            let mut target_vol = track_slice.first().map(|v| v.0).unwrap_or(0.0);
            let mut target_pan = track_slice.first().map(|v| v.1).unwrap_or(0.0);
            let mut decay = 1.0f32;
            for (rank, &(v, p)) in track_slice.iter().enumerate().skip(1) {
                decay *= SH2PC_RADIO_GEOMETRIC_DECAY;
                let dv = v * decay;
                let dp = p * decay;
                if rank > 2 && dv < SH2PC_RADIO_DECAY_CUTOFF {
                    break;
                }
                target_vol += dv;
                target_pan += dp;
            }
            target_vol = target_vol.clamp(0.0, 1.0);
            target_pan = target_pan.clamp(-1.0, 1.0);

            if self.track_volumes[t] < target_vol {
                self.track_volumes[t] = (self.track_volumes[t] + vol_step).min(target_vol);
            } else if target_vol < self.track_volumes[t] {
                self.track_volumes[t] = (self.track_volumes[t] - vol_step).max(target_vol);
            }
            if self.track_pans[t] < target_pan {
                self.track_pans[t] = (self.track_pans[t] + pan_step).min(target_pan);
            } else if target_pan < self.track_pans[t] {
                self.track_pans[t] = (self.track_pans[t] - pan_step).max(target_pan);
            }
        }

        let target_duck = self.ducking_state.target_gain();
        let duck_step = dt * SH2PC_RADIO_DUCK_RAMP_RATE;
        if self.global_duck < target_duck {
            self.global_duck = (self.global_duck + duck_step).min(target_duck);
        } else if target_duck < self.global_duck {
            self.global_duck = (self.global_duck - duck_step).max(target_duck);
        }

        let level_ratio = (self.volume_level.min(RADIO_MAX_VOLUME_LEVEL) as f32)
            / (RADIO_MAX_VOLUME_LEVEL as f32);
        let mut driver_volumes = [0u8; RADIO_TRACK_COUNT];
        let mut driver_pans = [64u8; RADIO_TRACK_COUNT];
        for t in 0..RADIO_TRACK_COUNT {
            driver_volumes[t] = (self.track_volumes[t] * 127.0 * self.global_duck * level_ratio)
                .clamp(0.0, 127.0) as u8;
            // `sh2pc.exe` `0x0048d25a..0x0048d262`: `64.0 - track_pan * 32.0` (`fsubr`).
            driver_pans[t] = (64.0 - self.track_pans[t] * 32.0).clamp(0.0, 127.0) as u8;
        }

        let max_vol =
            self.track_volumes.into_iter().fold(0.0f32, f32::max) * self.global_duck * level_ratio;

        RadioStaticOutput {
            is_active: true,
            volume: max_vol,
            nearest_enemy_dist,
            track_volumes: self.track_volumes,
            track_pans: self.track_pans,
            driver_volumes,
            driver_pans,
            global_duck: self.global_duck,
        }
    }
}
