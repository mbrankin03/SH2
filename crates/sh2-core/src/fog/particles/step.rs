use super::*;
use crate::fog::wind::FOG_PARTICLE_VELOCITY_DAMPING;

impl FogParticleVolume {
    /// Backwards-compatible step wrapper that maps a non-unit `speed_mult` (`0.25` / `0.50`) to
    /// `grid_repulsion_override` ONLY — never scaling `dt_scale` or wind velocity (`FogAdjustments.cpp:238-306`).
    pub fn step(
        &mut self,
        dt_secs: f32,
        speed_mult: f32,
        anchor_world: [f32; 3],
        player_world_pos: [f32; 3],
        james_fog_influence_mm: f32,
    ) {
        let grid_repulsion_override = if (speed_mult - 1.0).abs() > 1e-4 {
            Some(speed_mult)
        } else {
            None
        };
        self.step_ps2(
            dt_secs,
            grid_repulsion_override,
            anchor_world,
            player_world_pos,
            james_fog_influence_mm,
        );
    }

    /// Exact 1:1 PS2/PC `fogMoveParticle` (`SLUS_202.28` `0x0016a540`, `sh2pc.exe` `FUN_00489100` `0x00489100`).
    ///
    /// - `dt_secs`: frame delta time in seconds (`dt_scale = dt_secs * 60.0`, NEVER scaled by `FogSpeedFix`).
    /// - `grid_repulsion_override`: optional SH2:EE `FogSpeedFix` (`0.25` / `0.50`) replacing ONLY
    ///   `FogEnv +0x14` (`_DAT_01f7a68c`) inside `fog_part_grid` (`FUN_00486260` `0x0048683D`).
    /// - `anchor_world`: fog volume center in PS2 mm (`_DAT_00581480` / `DAT_01f7a5f0`).
    /// - `player_world_pos`: James world position in PS2 mm for `fog_part_obj` (`0x0016b780`).
    /// - `james_fog_influence_mm`: James radial parting radius in PS2 mm (`200.0` default, `10.0` on Forest trail band).
    pub fn step_ps2(
        &mut self,
        dt_secs: f32,
        grid_repulsion_override: Option<f32>,
        anchor_world: [f32; 3],
        player_world_pos: [f32; 3],
        james_fog_influence_mm: f32,
    ) {
        if self.particles.is_empty() {
            self.anchor_world = anchor_world;
            self.prev_player_world = Some(player_world_pos);
            return;
        }

        let dt_scale = (dt_secs.max(0.0) * 60.0).min(6.0);
        let delta_anchor = [
            anchor_world[0] - self.anchor_world[0],
            anchor_world[1] - self.anchor_world[1],
            anchor_world[2] - self.anchor_world[2],
        ];
        let anchor_jump_xz =
            (delta_anchor[0] * delta_anchor[0] + delta_anchor[2] * delta_anchor[2]).sqrt();
        self.anchor_world = anchor_world;

        // `fogMoveParticle` (`Fog/fog.c:1081-1085`): if anchor teleports > 30000 mm, re-init volume
        if anchor_jump_xz > FOG_TELEPORT_REINIT_DIST_MM {
            self.init_particles();
            self.grid_prev.fill(1.0);
        }

        // Countdown `fogSetEnvironment` wind timer (`Fog/fog.c:227-231`)
        if self.wind.tick(dt_scale, &mut self.rng) {
            // `FUN_00487c40:4891-4898`: refresh per-particle grid jitter on wind change
            for p in &mut self.particles {
                p.grid_jitter = self.rng.rand_v_scale(0.5);
            }
        }

        let player_vel = match self.prev_player_world {
            Some(prev) => [
                player_world_pos[0] - prev[0],
                player_world_pos[1] - prev[1],
                player_world_pos[2] - prev[2],
            ],
            None => [0.0, 0.0, 0.0],
        };
        self.prev_player_world = Some(player_world_pos);

        let part_num = self.particles.len() as f32;
        let area_mm = self.env.range_z_mm;
        let rx = self.env.range_x_mm;
        let rz = self.env.range_z_mm;
        let grid_scale = 4.0 / area_mm; // `DAT_002ab448 = 4.0 / area` (`FUN_00486260:3824`)
        let y_grid_scale = if self.env.subdiv == 0 {
            1.0
        } else {
            (1u32 << (self.env.subdiv & 0x1f)) as f32
        };
        // Exact `FogAdjustments.cpp:238-306` (`0x0048683D`): `FogSpeedFix` ONLY replaces `FogEnv +0x14`!
        let effective_grid_repulsion = grid_repulsion_override.unwrap_or(self.env.grid_repulsion);
        let repulsion_scale = effective_grid_repulsion / part_num;
        let wind_vec = self.wind.wind_vec;
        // Smoothly integrate `ModernVolumetric` UV drift (`fog_view_screen_fog` `0x0016c1c0`
        // `wind * (dt_scale * 0.005) * 0.25`) so `fogChangeWind` rotations curve smoothly without snap.
        let drift_scale = dt_scale * 0.005 * 0.25;
        self.volumetric_wind_drift[0] =
            (self.volumetric_wind_drift[0] + wind_vec[0] * drift_scale).rem_euclid(1.0);
        self.volumetric_wind_drift[1] =
            (self.volumetric_wind_drift[1] + wind_vec[2] * drift_scale).rem_euclid(1.0);
        let base_alpha = f32::from(self.env.alpha_u8);
        let alt_fade_enabled =
            (self.env.flags & 0x01) != 0 && self.env.alt_fade_span_mm.abs() > 1e-4;
        let alt_fade_top = self.env.alt_fade_y_mm;
        let alt_fade_bot = self.env.alt_fade_y_mm - self.env.alt_fade_span_mm;
        let alpha_boost_y = self.env.alpha_boost_y_mm;
        let obj_enabled = (self.env.flags & 0x80) == 0;
        let obj_r_inner = self.env.size_mm + james_fog_influence_mm.max(0.0);
        let obj_soft = self.env.soft_thickness_mm.max(1.0);
        let obj_r_outer = obj_r_inner + obj_soft;
        let obj_r_outer_sq = obj_r_outer * obj_r_outer;

        self.grid_curr.fill(0.0);

        // Pass 1: integrate position, add wind acceleration, run `fog_part_grid` & `fog_part_alp`
        // (`fogMoveParticle` `Fog/fog.c:1131-1235`, `FUN_00489100` `sh2pc_00480000.c:5249-5292`).
        for p in &mut self.particles {
            if p.fading_out {
                p.alpha_raw *= 0.75;
                if p.alpha_raw <= 1.0 {
                    let pr = self.rng.rand_v_scale(1.0);
                    let y_span = if self.env.subdiv == 0 {
                        rz
                    } else {
                        (2.0 * rz) / ((1u32 << (self.env.subdiv & 0x1f)) as f32)
                    };
                    p.local_pos = [
                        pr[0] * rx,
                        if self.env.subdiv == 0 {
                            pr[1] * rz
                        } else {
                            -pr[1].abs() * y_span
                        },
                        pr[2] * rz,
                    ];
                    p.velocity = self.rng.rand_v_scale(1.0);
                    p.grid_jitter = self.rng.rand_v_scale(0.5);
                    p.alpha_raw = 0.0;
                    p.alpha_vel = 0.0;
                    p.clamped_alpha_raw = 0.0;
                    p.hit_count = 0;
                    p.fading_out = false;
                }
            } else if p.hit_count > 0 {
                p.fading_out = true;
            }

            // `pos += vel * dt_scale` (keep in anchor-relative local coordinates)
            if anchor_jump_xz <= FOG_TELEPORT_REINIT_DIST_MM {
                p.local_pos[0] += p.velocity[0] * dt_scale - delta_anchor[0];
                p.local_pos[1] += p.velocity[1] * dt_scale - delta_anchor[1];
                p.local_pos[2] += p.velocity[2] * dt_scale - delta_anchor[2];
            }
            p.hit_count = 0;

            // `vel += wind_vec` (`Fog/fog.c:1179-1182`, `FUN_00489100:5280-5284`)
            p.velocity[0] += wind_vec[0];
            p.velocity[1] += wind_vec[1];
            p.velocity[2] += wind_vec[2];

            // `fog_part_grid` (`0x0016b230`, `FUN_00486260` `sh2pc_00480000.c:3824-3962`)
            let wx = anchor_world[0] + p.local_pos[0];
            let wy = anchor_world[1] + p.local_pos[1];
            let wz = anchor_world[2] + p.local_pos[2];

            let gx = wx * grid_scale;
            let gy = wy * grid_scale * y_grid_scale;
            let gz = wz * grid_scale;

            let ix_f = gx.floor();
            let iy_f = gy.floor();
            let iz_f = gz.floor();
            let fx = gx - ix_f;
            let fy = gy - iy_f;
            let fz = gz - iz_f;
            let ifx = 1.0 - fx;
            let ify = 1.0 - fy;
            let ifz = 1.0 - fz;

            let ix0 = (ix_f as i32 & 7) as usize;
            let iy0 = (iy_f as i32 & 7) as usize;
            let iz0 = (iz_f as i32 & 7) as usize;
            let ix1 = (ix0 + 1) & 7;
            let iy1 = (iy0 + 1) & 7;
            let iz1 = (iz0 + 1) & 7;

            let z0_off = iz0 << 6;
            let z1_off = iz1 << 6;
            let y0_off = iy0 << 3;
            let y1_off = iy1 << 3;

            self.grid_curr[z0_off | y0_off | ix0] += ifx + ify + ifz;
            self.grid_curr[z0_off | y0_off | ix1] += fx + ify + ifz;
            self.grid_curr[z0_off | y1_off | ix0] += ifx + fy + ifz;
            self.grid_curr[z0_off | y1_off | ix1] += fx + fy + ifz;
            self.grid_curr[z1_off | y0_off | ix0] += ifx + ify + fz;
            self.grid_curr[z1_off | y0_off | ix1] += fx + ify + fz;
            self.grid_curr[z1_off | y1_off | ix0] += ifx + fy + fz;
            self.grid_curr[z1_off | y1_off | ix1] += fx + fy + fz;

            // Sample density gradient from `grid_prev` at `(gx, gy, gz) + grid_jitter`
            let gx2 = gx + p.grid_jitter[0];
            let gy2 = gy + p.grid_jitter[1];
            let gz2 = gz + p.grid_jitter[2];
            let jx_f = gx2.floor();
            let jy_f = gy2.floor();
            let jz_f = gz2.floor();
            let tfx = gx2 - jx_f;
            let tfy = gy2 - jy_f;
            let tfz = gz2 - jz_f;

            let jx0 = (jx_f as i32 & 7) as usize;
            let jy0 = (jy_f as i32 & 7) as usize;
            let jz0 = (jz_f as i32 & 7) as usize;
            let jx1 = (jx0 + 1) & 7;
            let jy1 = (jy0 + 1) & 7;
            let jz1 = (jz0 + 1) & 7;
            let jxm = (jx0.wrapping_sub(1)) & 7;
            let jxp = (jx1 + 1) & 7;
            let jym = (jy0.wrapping_sub(1)) & 7;
            let jyp = (jy1 + 1) & 7;
            let jzm = (jz0.wrapping_sub(1)) & 7;
            let jzp = (jz1 + 1) & 7;

            let g = &self.grid_prev;
            let cell = |cx: usize, cy: usize, cz: usize| -> f32 { g[(cz << 6) | (cy << 3) | cx] };

            let sx_p = cell(jxp, jy0, jz0)
                + cell(jxp, jy1, jz0)
                + cell(jxp, jy0, jz1)
                + cell(jxp, jy1, jz1);
            let sx_0 = cell(jx0, jy0, jz0)
                + cell(jx0, jy1, jz0)
                + cell(jx0, jy0, jz1)
                + cell(jx0, jy1, jz1);
            let sx_1 = cell(jx1, jy0, jz0)
                + cell(jx1, jy1, jz0)
                + cell(jx1, jy0, jz1)
                + cell(jx1, jy1, jz1);
            let sx_m = cell(jxm, jy0, jz0)
                + cell(jxm, jy1, jz0)
                + cell(jxm, jy0, jz1)
                + cell(jxm, jy1, jz1);
            let grad_x = (sx_p - sx_0) * (1.0 - tfx) + (sx_1 - sx_m) * tfx;

            let sy_p = cell(jx0, jyp, jz0)
                + cell(jx1, jyp, jz0)
                + cell(jx0, jyp, jz1)
                + cell(jx1, jyp, jz1);
            let sy_0 = cell(jx0, jy0, jz0)
                + cell(jx1, jy0, jz0)
                + cell(jx0, jy0, jz1)
                + cell(jx1, jy0, jz1);
            let sy_1 = cell(jx0, jy1, jz0)
                + cell(jx1, jy1, jz0)
                + cell(jx0, jy1, jz1)
                + cell(jx1, jy1, jz1);
            let sy_m = cell(jx0, jym, jz0)
                + cell(jx1, jym, jz0)
                + cell(jx0, jym, jz1)
                + cell(jx1, jym, jz1);
            let grad_y = (sy_p - sy_0) * (1.0 - tfy) + (sy_1 - sy_m) * tfy;

            let sz_p = cell(jx0, jy0, jzp)
                + cell(jx1, jy0, jzp)
                + cell(jx0, jy1, jzp)
                + cell(jx1, jy1, jzp);
            let sz_0 = cell(jx0, jy0, jz0)
                + cell(jx1, jy0, jz0)
                + cell(jx0, jy1, jz0)
                + cell(jx1, jy1, jz0);
            let sz_1 = cell(jx0, jy0, jz1)
                + cell(jx1, jy0, jz1)
                + cell(jx0, jy1, jz1)
                + cell(jx1, jy1, jz1);
            let sz_m = cell(jx0, jy0, jzm)
                + cell(jx1, jy0, jzm)
                + cell(jx0, jy1, jzm)
                + cell(jx1, jy1, jzm);
            let grad_z = (sz_p - sz_0) * (1.0 - tfz) + (sz_1 - sz_m) * tfz;

            p.velocity[0] =
                (p.velocity[0] - repulsion_scale * grad_x) * FOG_PARTICLE_VELOCITY_DAMPING;
            p.velocity[1] =
                (p.velocity[1] - repulsion_scale * grad_y) * FOG_PARTICLE_VELOCITY_DAMPING;
            p.velocity[2] =
                (p.velocity[2] - repulsion_scale * grad_z) * FOG_PARTICLE_VELOCITY_DAMPING;

            // `fog_part_alp` (`0x0016b9a0`, `FUN_00486c30` `sh2pc_00480000.c:4111-4138`)
            let mut target_alpha = base_alpha;
            if alt_fade_enabled && wy < alt_fade_top {
                if wy >= alt_fade_bot {
                    target_alpha =
                        ((wy - alt_fade_bot) / (alt_fade_top - alt_fade_bot)) * base_alpha;
                } else {
                    target_alpha = 0.0;
                }
            }
            if wy > alpha_boost_y {
                target_alpha = FOG_ALPHA_RAW_MAX;
            }
            let sway = self
                .rng
                .sway_1f(base_alpha * FOG_ALPHA_SWAY_SCALE, FOG_ALPHA_SWAY_BIAS);
            p.alpha_vel = (p.alpha_vel + sway - (p.alpha_raw - target_alpha) * FOG_ALPHA_SPRING_K)
                * FOG_ALPHA_VEL_DAMPING;
            p.alpha_raw = (p.alpha_raw + p.alpha_vel).clamp(0.0, FOG_ALPHA_RAW_MAX);

            // `fogMoveParticle` (`Fog/fog.c:1190-1192`): fast upward velocity triggers fade-out
            if p.velocity[1] < -2.0 {
                p.fading_out = true;
            }
        }

        // Swap `grid_curr` -> `grid_prev` (`FUN_00489100:5295-5301`)
        self.grid_prev = self.grid_curr;

        // Pass 2: `fog_part_obj` (James radial parting) + `fog_part_clamp` (toroidal wrap & border fade)
        // (`Fog/fog.c:1283-1373`, `FUN_004868c0` `0x004868c0`, `FUN_00486d10` `0x00486d10`).
        for p in &mut self.particles {
            if obj_enabled {
                let wx = anchor_world[0] + p.local_pos[0];
                let wy = anchor_world[1] + p.local_pos[1];
                let wz = anchor_world[2] + p.local_pos[2];
                let dx = wx - player_world_pos[0];
                let dy = wy - player_world_pos[1];
                let dz = wz - player_world_pos[2];
                let dist_sq = dx * dx + dy * dy + dz * dz;
                if dist_sq < obj_r_outer_sq && dist_sq > 1e-6 {
                    let dist = dist_sq.sqrt();
                    let inv_dist = 1.0 / dist;
                    let nx = dx * inv_dist;
                    let ny = dy * inv_dist;
                    let nz = dz * inv_dist;
                    let weight = if dist >= obj_r_inner {
                        (obj_r_outer - dist) / obj_soft
                    } else {
                        p.hit_count += 1;
                        1.0
                    };
                    let mut rel_dot = ((p.velocity[0] - player_vel[0]) * nx
                        + (p.velocity[1] - player_vel[1]) * ny
                        + (p.velocity[2] - player_vel[2]) * nz)
                        * weight;
                    if rel_dot >= 0.0 {
                        rel_dot *= FOG_OBJ_OUTGOING_DAMPING;
                    }
                    p.velocity[0] -= nx * rel_dot;
                    p.velocity[1] -= ny * rel_dot;
                    p.velocity[2] -= nz * rel_dot;
                }
            }

            // `fog_part_clamp` (`0x0016ba50`, `FUN_00486d10` `sh2pc_00480000.c:4156-4257`)
            // When `observation_deck_ultrawide_x` is active (SH2:EE `ObservationDeckFogFix.cpp`),
            // wrap X via `observation_deck_wrap_particle_x` and apply the single-pass XZ border
            // fade via `observation_deck_border_alpha_factor` (zero double-fade; Vanilla PS2 mode
            // keeps `observation_deck_ultrawide_x == false`).
            let mut clamped_alpha = p.alpha_raw;
            if self.observation_deck_ultrawide_x {
                let prev_x = p.local_pos[0];
                let wrapped_x = crate::cutscene::observation_deck_wrap_particle_x(prev_x);
                p.local_pos[0] = wrapped_x;
                if (wrapped_x - prev_x).abs() > 1e-3 {
                    // `ObservationDeckFogFix.cpp`: flip Z on horizontal X wrap (`FlipZPos`).
                    p.local_pos[2] = -p.local_pos[2];
                }

                let (wy_local, reset_alpha) =
                    wrap_vertical_ps2(p.local_pos[1], area_mm, self.env.subdiv);
                p.local_pos[1] = wy_local;
                if reset_alpha {
                    p.alpha_raw = 0.0;
                    clamped_alpha = 0.0;
                }

                let (wz_local, flip_x) = wrap_symmetric_with_parity(p.local_pos[2], rz);
                p.local_pos[2] = wz_local;
                if flip_x {
                    p.local_pos[0] =
                        crate::cutscene::observation_deck_wrap_particle_x(-p.local_pos[0]);
                }

                clamped_alpha *= crate::cutscene::observation_deck_border_alpha_factor(
                    p.local_pos[0],
                    p.local_pos[2],
                    -rz,
                    rz,
                );
            } else {
                let (wx_local, flip_z) = wrap_symmetric_with_parity(p.local_pos[0], rx);
                p.local_pos[0] = wx_local;
                if flip_z {
                    p.local_pos[2] = -p.local_pos[2];
                }

                let (wy_local, reset_alpha) =
                    wrap_vertical_ps2(p.local_pos[1], area_mm, self.env.subdiv);
                p.local_pos[1] = wy_local;
                if reset_alpha {
                    p.alpha_raw = 0.0;
                    clamped_alpha = 0.0;
                }

                let (wz_local, flip_x) = wrap_symmetric_with_parity(p.local_pos[2], rz);
                p.local_pos[2] = wz_local;
                if flip_x {
                    p.local_pos[0] = -p.local_pos[0];
                }

                // Border fade (`300.0 mm`, `FUN_00486d10:4217-4253`)
                if p.local_pos[0] < PS2_FOG_BORDER_FADE_MM - rx {
                    clamped_alpha *=
                        ((rx + p.local_pos[0]) * INV_FOG_BORDER_FADE_MM).clamp(0.0, 1.0);
                } else if p.local_pos[0] > rx - PS2_FOG_BORDER_FADE_MM {
                    clamped_alpha *=
                        ((rx - p.local_pos[0]) * INV_FOG_BORDER_FADE_MM).clamp(0.0, 1.0);
                }

                if p.local_pos[2] < PS2_FOG_BORDER_FADE_MM - rz {
                    clamped_alpha *=
                        ((rz + p.local_pos[2]) * INV_FOG_BORDER_FADE_MM).clamp(0.0, 1.0);
                } else if p.local_pos[2] > rz - PS2_FOG_BORDER_FADE_MM {
                    clamped_alpha *=
                        ((rz - p.local_pos[2]) * INV_FOG_BORDER_FADE_MM).clamp(0.0, 1.0);
                }
            }

            if self.env.subdiv == 0 {
                if p.local_pos[1] < PS2_FOG_BORDER_FADE_MM - area_mm {
                    clamped_alpha *=
                        ((area_mm + p.local_pos[1]) * INV_FOG_BORDER_FADE_MM).clamp(0.0, 1.0);
                } else if p.local_pos[1] > area_mm - PS2_FOG_BORDER_FADE_MM {
                    clamped_alpha *=
                        ((area_mm - p.local_pos[1]) * INV_FOG_BORDER_FADE_MM).clamp(0.0, 1.0);
                }
            } else {
                let y_span = (2.0 * area_mm) / ((1u32 << (self.env.subdiv & 0x1f)) as f32);
                if p.local_pos[1] < PS2_FOG_BORDER_FADE_MM - y_span {
                    clamped_alpha *=
                        ((y_span + p.local_pos[1]) * INV_FOG_BORDER_FADE_MM).clamp(0.0, 1.0);
                }
            }

            p.clamped_alpha_raw = clamped_alpha;
            p.alpha = if base_alpha > 0.0 {
                (clamped_alpha / base_alpha).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }
}
