//! Kinematic wall pushback and character movement helpers for [`CollisionWorld`]
//! with persistent `post_flag_timer` (`SLUS_202.28` `clMakeWallHitCollectVector` `0x001341a0` /
//! `sh2pc.exe` `0x005254f0`) threading and freefall arming (`SCFreefallSwitch` `0x0011e870` /
//! `0x00538ab0`).

use super::super::types::{CollisionConfig, CollisionWorld};
use crate::collision::character::CollisionColumn;
use crate::collision::probes::{cl_collect_chara_position_y_smooth, PLAYER_HEIGHT_RAY_DOWN_NORMAL};
use crate::collision::raycast::intersect_segment_xz_t;
use crate::collision::solver::{sh_atan2, WallCollectContext, CL_NO_MOVE_ANGLE};
use glam::Vec3;
use sh2_assets::formats::cld::WallSegment;

/// Freefall drop threshold in world mm (`+Y` downward) above which `PlayerSetHeight`
/// (`SLUS_202.28` `0x00107aa0`, `Chacter/m3_play.c:964`; `sh2pc.exe` `sh2pc_00520000.c:8147`) and
/// `MariaSetHeight` (`Chacter/m3_maria_sub.c:1765`; `sh2pc.exe` `sh2pc_00520000.c:6152`) set
/// character bit `0x10000` (`SCFreefallSwitch` `0x0011e870` / `0x00538ab0`), arming
/// `post_flag_timer` to `fps as i32` (`60` at 60 Hz) inside `clMakeWallHitCollectVector`
/// (`0x001341a0` / `0x005254f0`).
const CL_FREEFALL_THRESHOLD_MM: f32 = 100.0;

/// Fixed 60 Hz simulation rate (`fps as i32` written to `chara + 0x104` / `sh2pc +0xf0` when bit
/// `0x10000` is active in `clMakeWallHitCollectVector` `0x001341a0` / `0x005254f0`).
const CL_SIM_FPS_HZ: f32 = 60.0;

impl CollisionWorld {
    /// Resolve lateral wall & static BG column collisions for a vertical cylinder using
    /// `clCheckBg2Chara` (`SpatialGrid` + `clCheckColumn2WallHit` + `clCheckColumn2ColumnHit` +
    /// `clMakeWallHitCollectVector`), assuming `post_flag_timer == 0`.
    pub fn resolve_wall_pushback(&self, pos: &mut Vec3, config: &CollisionConfig) -> bool {
        let mut timer = 0;
        self.resolve_wall_pushback_with_timer(pos, config, &mut timer)
    }

    /// Resolve lateral wall & static BG column collisions while threading and decrementing the
    /// actor's persistent `post_flag_timer` (`chara + 0x104` / `sh2pc +0xf0`) once per multi-hit
    /// `clMakeWallHitCollectVector` (`SLUS_202.28` `0x001341a0` / `sh2pc.exe` `0x005254f0`) call.
    ///
    /// Notes on 1:1 semantics:
    /// - Uses `chara_type = 1`; Pass 4 pinch suppression checks `chara_type == 1 || chara_type == 2`
    ///   so player (`1`) and enemy/NPC (`2`) behave identically.
    /// - Each loop iteration invokes `check_bg_to_chara` once, mirroring `clMakeWallHitCollectVector`
    ///   decrementing `chara + 0x104` on every multi-hit call (zero decrement on 0 or 1 hit). In
    ///   `clCollectCharaALL` (`0x00132e20`), `clCheckBg2Chara` runs twice per outer iteration across
    ///   up to 5 iterations.
    pub fn resolve_wall_pushback_with_timer(
        &self,
        pos: &mut Vec3,
        config: &CollisionConfig,
        post_flag_timer: &mut i32,
    ) -> bool {
        let mut pushed = false;
        let prev_pos = *pos;

        for _iter in 0..config.max_iterations {
            let y_bottom = pos.y + config.y_bottom_offset;
            let y_top = y_bottom - config.height;
            let col = CollisionColumn::new(pos.x, y_bottom, pos.z, y_top, config.radius, 1);

            let mut ctx = WallCollectContext {
                move_angle: CL_NO_MOVE_ANGLE,
                cur_pos: *pos,
                prev_pos,
                chara_type: 1,
                post_flag_timer: *post_flag_timer,
                fps: CL_SIM_FPS_HZ,
            };

            let push = self.check_bg_to_chara(&col, &mut ctx);
            *post_flag_timer = ctx.post_flag_timer;
            if push.x == 0.0 && push.z == 0.0 {
                break;
            }
            pos.x += push.x;
            pos.z += push.z;
            pushed = true;
        }

        pushed
    }

    /// Lateral wall & BG column collision update WITHOUT floor snapping (`SLUS_202.28`
    /// `enFlyingFunc` `0x00144a60` + `enSetHitColumn` `0x001440c0` for hovering `MaryBoss`),
    /// assuming `post_flag_timer == 0`.
    pub fn resolve_character_movement_walls_only(
        &self,
        current_pos: Vec3,
        desired_pos: Vec3,
        config: &CollisionConfig,
    ) -> Vec3 {
        let mut timer = 0;
        self.resolve_character_movement_walls_only_with_timer(
            current_pos,
            desired_pos,
            config,
            &mut timer,
        )
    }

    /// Lateral wall & BG column collision update WITHOUT floor snapping while threading and
    /// decrementing `post_flag_timer` (`chara + 0x104` / `sh2pc +0xf0`) through each
    /// `clMakeWallHitCollectVector` (`SLUS_202.28` `0x001341a0` / `sh2pc.exe` `0x005254f0`) call:
    /// 1. Continuous anti-tunneling sweep against walls in active `SpatialGrid` cells.
    /// 2. 1:1 `clCheckBg2Chara` lateral wall & BG column pushback and sliding.
    ///
    /// Preserves `desired_pos.y` unchanged so hovering actors stay aloft while `.cld` perimeter
    /// walls contain them inside the arena. Pass 4 pinch suppression treats `chara_type == 1` and
    /// `chara_type == 2` identically.
    pub fn resolve_character_movement_walls_only_with_timer(
        &self,
        current_pos: Vec3,
        desired_pos: Vec3,
        config: &CollisionConfig,
        post_flag_timer: &mut i32,
    ) -> Vec3 {
        self.resolve_walls_only_inner(current_pos, desired_pos, config, post_flag_timer, 1)
    }

    fn resolve_walls_only_inner(
        &self,
        current_pos: Vec3,
        desired_pos: Vec3,
        config: &CollisionConfig,
        post_flag_timer: &mut i32,
        chara_type: i32,
    ) -> Vec3 {
        let mut pos = desired_pos;

        let move_dx = desired_pos.x - current_pos.x;
        let move_dz = desired_pos.z - current_pos.z;
        let move_dist_sq = move_dx * move_dx + move_dz * move_dz;
        let move_angle = if move_dx == 0.0 && move_dz == 0.0 {
            CL_NO_MOVE_ANGLE
        } else {
            sh_atan2(move_dx, move_dz)
        };

        // 1. Anti-tunneling segment check for large single-step displacements (> radius)
        if move_dist_sq > config.radius * config.radius {
            let y_bottom = current_pos.y + config.y_bottom_offset;
            let y_top = y_bottom - config.height;
            let mut earliest_hit: Option<(f32, f32, f32)> = None;
            let mut test_wall = |w: &WallSegment| {
                if w.group == 2 || w.y_top >= y_bottom || w.y_bottom <= y_top {
                    return;
                }
                if let Some(t) = intersect_segment_xz_t(
                    current_pos.x,
                    current_pos.z,
                    desired_pos.x,
                    desired_pos.z,
                    w,
                ) {
                    if earliest_hit.is_none_or(|(prev_t, _, _)| t < prev_t) {
                        earliest_hit =
                            Some((t, current_pos.x + move_dx * t, current_pos.z + move_dz * t));
                    }
                }
            };
            self.for_each_ray_wall_segment(
                current_pos.x,
                current_pos.z,
                desired_pos.x,
                desired_pos.z,
                &mut test_wall,
            );
            for w in &self.extra_walls {
                test_wall(w);
            }
            for dw in &self.dynamic_walls {
                if dw.active {
                    test_wall(&dw.segment);
                }
            }

            if let Some((_hit_t, hit_x, hit_z)) = earliest_hit {
                let move_len = move_dist_sq.sqrt();
                let dir_x = move_dx / move_len;
                let dir_z = move_dz / move_len;
                pos.x = hit_x - dir_x * config.radius;
                pos.z = hit_z - dir_z * config.radius;
            }
        }

        // 2. 1:1 `clCheckBg2Chara` lateral wall & static BG column pushback
        for _iter in 0..config.max_iterations {
            let y_bottom = pos.y + config.y_bottom_offset;
            let y_top = y_bottom - config.height;
            let col = CollisionColumn::new(pos.x, y_bottom, pos.z, y_top, config.radius, 1);

            let mut ctx = WallCollectContext {
                move_angle,
                cur_pos: pos,
                prev_pos: current_pos,
                chara_type,
                post_flag_timer: *post_flag_timer,
                fps: CL_SIM_FPS_HZ,
            };

            let push = self.check_bg_to_chara(&col, &mut ctx);
            *post_flag_timer = ctx.post_flag_timer;
            if push.x == 0.0 && push.z == 0.0 {
                break;
            }
            pos.x += push.x;
            pos.z += push.z;
        }

        pos
    }

    /// Full kinematic collision update for character position, assuming `post_flag_timer == 0`.
    pub fn resolve_character_movement(
        &self,
        current_pos: Vec3,
        desired_pos: Vec3,
        config: &CollisionConfig,
    ) -> Vec3 {
        let mut timer = 0;
        self.resolve_character_movement_with_timer(current_pos, desired_pos, config, &mut timer)
    }

    /// Full kinematic collision update for playable/companion characters (James & Maria) with
    /// persistent `post_flag_timer`:
    /// 1. Continuous anti-tunneling sweep against walls in active `SpatialGrid` cells.
    /// 2. 1:1 `clCheckBg2Chara` lateral wall & BG column pushback and sliding (clamping to
    ///    `500.0 / fps` while `post_flag_timer != 0` and decrementing once per multi-hit call).
    /// 3. Vertical floor height snapping and step traversal; when dropping by more than
    ///    `CL_FREEFALL_THRESHOLD_MM` (`100.0` mm), arms `*post_flag_timer = 60` (`fps as i32`)
    ///    after pushback (matching `PlayerSetHeight` `0x00107aa0` / `MariaSetHeight` running
    ///    after `clCollectCharaPosition`, so the clamp engages on the next multi-hit contact)
    ///    per `SCFreefallSwitch(chara, 1)` (`SLUS_202.28` `0x0011e870` / `sh2pc.exe` `0x00538ab0`)
    ///    -> `clMakeWallHitCollectVector` (`0x001341a0` / `0x005254f0`).
    pub fn resolve_character_movement_with_timer(
        &self,
        current_pos: Vec3,
        desired_pos: Vec3,
        config: &CollisionConfig,
        post_flag_timer: &mut i32,
    ) -> Vec3 {
        self.resolve_character_movement_inner(
            current_pos,
            desired_pos,
            config,
            post_flag_timer,
            true,
            1,
        )
    }

    /// Full kinematic collision update for grounded **enemies** (`chara_type = 2`).
    ///
    /// Threads and decrements `post_flag_timer` through `clMakeWallHitCollectVector` (`0x001341a0`
    /// / `0x005254f0`) but **never** arms freefall `post_flag_timer = 60`, because zero enemy
    /// functions in `SLUS_202.28`, `SLPM_123.45`, or `sh2pc.exe` call `SCFreefallSwitch`
    /// (`0x0011e870` / `0x00538ab0`; `en_red.c:921` sets `0x10000` on global `_DAT_01126440`).
    pub fn resolve_enemy_movement_with_timer(
        &self,
        current_pos: Vec3,
        desired_pos: Vec3,
        config: &CollisionConfig,
        post_flag_timer: &mut i32,
    ) -> Vec3 {
        self.resolve_character_movement_inner(
            current_pos,
            desired_pos,
            config,
            post_flag_timer,
            false,
            2,
        )
    }

    /// Vertical `.cld` floor height snapping for grounded enemies whose wall collision cylinder is
    /// bypassed (`work+0x10 & 0x10` -> `radius = 0.0` in `enSetHitColumn` `SLUS_202.28` `0x001440c0`
    /// / `sh2pc.exe` `0x004a9680`, where `clSetCharaHitColumn` `0x00527c70` sets
    /// `wall_hit_active = 0` while keeping `clCollectCharaHeightNormal` active, e.g. Pyramid Head
    /// `RedState::Leave` `sub_state 6..=8` descending `ap88.cld` stairs).
    ///
    /// Preserves `desired_pos.x` and `desired_pos.z` unchanged (no anti-tunneling sweep or wall
    /// pushback) and snaps `pos.y` via `clCheckHitEyesOnlyFloor` + `clCollectCharaPosition`
    /// vertical smoothing (`arm_freefall = false`).
    pub fn resolve_enemy_floor_only(
        &self,
        current_pos: Vec3,
        desired_pos: Vec3,
        config: &CollisionConfig,
    ) -> Vec3 {
        let mut unused_timer = 0;
        self.apply_floor_snap(current_pos, desired_pos, config, &mut unused_timer, false)
    }

    fn resolve_character_movement_inner(
        &self,
        current_pos: Vec3,
        desired_pos: Vec3,
        config: &CollisionConfig,
        post_flag_timer: &mut i32,
        arm_freefall: bool,
        chara_type: i32,
    ) -> Vec3 {
        let pos = self.resolve_walls_only_inner(
            current_pos,
            desired_pos,
            config,
            post_flag_timer,
            chara_type,
        );
        self.apply_floor_snap(current_pos, pos, config, post_flag_timer, arm_freefall)
    }

    fn apply_floor_snap(
        &self,
        current_pos: Vec3,
        mut pos: Vec3,
        config: &CollisionConfig,
        post_flag_timer: &mut i32,
        arm_freefall: bool,
    ) -> Vec3 {
        // 3. Sample floor height via `clCheckHitEyesOnlyFloor` (`0x00138f10`, `PlayerSetHeight`
        //    `0x00107aa0`: `[-250.0, +1500.0]` mm probe) when `raw_floors` is populated, falling
        //    back to `sample_floor_height` only for synthetic worlds without `raw_floors`, then
        //    apply `clCollectCharaPosition` (`0x001321d0`, `Collision/cl_main.c:152-160`) vertical
        //    step halving (`|prev_y - floor_y| > 600.0 / fps`).
        let sampled_floor_y = if !self.raw_floors.is_empty() {
            let ray_start = Vec3::new(pos.x, current_pos.y - config.max_step_up, pos.z);
            let ray_end = Vec3::new(pos.x, current_pos.y + PLAYER_HEIGHT_RAY_DOWN_NORMAL, pos.z);
            self.check_hit_eyes_only_floor(ray_start, ray_end)
                .map(|hit| hit.point.y)
        } else {
            self.sample_floor_height(
                pos.x,
                pos.z,
                current_pos.y,
                config.max_step_up,
                PLAYER_HEIGHT_RAY_DOWN_NORMAL,
            )
        };

        if let Some(floor_y) = sampled_floor_y {
            let is_freefall = arm_freefall && floor_y > current_pos.y + CL_FREEFALL_THRESHOLD_MM;
            if is_freefall {
                *post_flag_timer = CL_SIM_FPS_HZ as i32;
            }
            pos.y = cl_collect_chara_position_y_smooth(
                current_pos.y,
                floor_y,
                CL_SIM_FPS_HZ,
                is_freefall,
            );
        }

        pos
    }
}
