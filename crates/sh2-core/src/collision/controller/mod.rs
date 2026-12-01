//! Centralized CollisionController and CollisionWorld subsystem (`cl_main.c` / `cl_calc2.c`).
//!
//! Provides the primary simulation interface for:
//! - Static `.cld` background geometry (`raw_walls`, `raw_side_walls`, `columns`) and
//!   authentic `clGetHitSectListMOVE` broadphase (`SpatialGrid`).
//! - Dynamic extra walls/floors (`clAddDynamicWall`, `clAddDynamicFloor`).
//! - Character cylinder management and 5-iteration interleaved separation (`clCollectCharaALL`).
//! - 1:1 PS2/PC wall pushback relaxation (`clCheckBg2Chara` -> `clCheckColumn2WallHit` ->
//!   `clCheckColumn2ColumnHit` -> `clMakeWallHitCollectVector`).
//! - Floor height sampling and stair climbing (`clCollectCharaHeightNormal`).
//! - Camera ray clamping against room barriers (`clCheckHitEyes`).
//! - Safe spawn snapping (`col_spawn`) and room/block collision merging (`col_merge`).

mod types;
mod world_build;
mod world_query;

#[cfg(test)]
mod tests;

pub use types::{CollisionConfig, CollisionSector, CollisionWorld, FloorSample, SurfaceMaterial};

use super::character::{CharacterCylinder, CharacterId};
use super::probes::PLAYER_HEIGHT_RAY_DOWN_NORMAL;
use super::raycast::{AcousticOcclusionHit, EyeRayHit, EyeRayMode};
use super::solver::{
    cl_collect_chara_all, sh_atan2, CharaCollectEntry, WallCollectContext, CL_NO_MOVE_ANGLE,
};
use glam::Vec3;

/// Unified CollisionController subsystem managing frame lifecycle and multi-actor separation (`cl_main.c`).
#[derive(Debug, Clone, Default)]
pub struct CollisionController {
    /// Active collision environment.
    pub world: CollisionWorld,
    /// Registered character collision cylinders (James, Maria, enemies).
    pub characters: Vec<CharacterCylinder>,
    /// Global collision config.
    pub config: CollisionConfig,
}

impl CollisionController {
    /// Initialize collision controller (`clAllInitCollisionData`).
    pub fn new(world: CollisionWorld, config: CollisionConfig) -> Self {
        Self {
            world,
            characters: Vec::new(),
            config,
        }
    }

    /// Per-frame lifecycle initialization (`clFrameInitCollisionData` `0x00132120`, `cl_main.c:96-107`):
    /// resets all per-frame dynamic wall, dynamic floor, extra wall, and registered character lists.
    pub fn frame_init(&mut self) {
        self.world.extra_walls.clear();
        self.world.dynamic_walls.clear();
        self.world.dynamic_floors.clear();
        self.characters.clear();
    }

    /// Register or update a character cylinder (`clSetCharaHitColumn`).
    pub fn register_character(&mut self, chara: CharacterCylinder) {
        if let Some(existing) = self.characters.iter_mut().find(|c| c.id == chara.id) {
            *existing = chara;
        } else {
            self.characters.push(chara);
        }
    }

    /// Remove a character cylinder.
    pub fn unregister_character(&mut self, id: CharacterId) {
        self.characters.retain(|c| c.id != id);
    }

    /// Casts a zero-allocation 3D acoustic line-of-sight ray from `emitter_pos` to
    /// `listener_head_pos` against the controller's active `.cld` collision world (`SH2-84`).
    pub fn raycast_acoustic_occlusion(
        &self,
        emitter_pos: Vec3,
        listener_head_pos: Vec3,
    ) -> AcousticOcclusionHit {
        self.world
            .raycast_acoustic_occlusion(emitter_pos, listener_head_pos)
    }

    /// Exact 1:1 `clCheckHitEyesOnlyFloor` (`SLUS_202.28` `0x00138f10`):
    /// casts a segment against dynamic floors and static `.cld` floors, skipping `material == 12`.
    pub fn check_hit_eyes_only_floor(&self, origin: Vec3, target: Vec3) -> Option<EyeRayHit> {
        self.world.check_hit_eyes_only_floor(origin, target)
    }

    /// Exact 1:1 `clCheckHitEyes` (`SLUS_202.28` `0x00138ea0`):
    /// casts a line-of-sight segment from `origin` to `target` against BG/dynamic walls & floors.
    pub fn check_hit_eyes(
        &self,
        origin: Vec3,
        target: Vec3,
        mode: EyeRayMode,
    ) -> Option<EyeRayHit> {
        self.world.check_hit_eyes(origin, target, mode, None, &[])
    }

    /// Exact 1:1 `clCollectCharaALL` (`SLUS_202.28` `0x00132e20` / `sh2pc.exe` `0x00526280`):
    /// runs up to 5 interleaved BG + character-to-character relaxation iterations using the
    /// discrete weight-diff table `[1.0, 0.98, 0.94, 0.90, 0.86]`.
    ///
    /// Returns the number of iterations executed (`1..=5`).
    pub fn resolve_character_separations(&mut self) -> usize {
        if self.characters.is_empty() {
            return 0;
        }

        // Exact PS2 `clCharaList[32]` fixed-capacity stack buffer (strictly zero-allocation).
        // Per `clSetCharaHitColumn` (`0x001325e0`, `cl_main.c:226-260`), each entry starts at
        // `prev_position` with `move_vec = position - prev_position`, per-actor `chara_type`, and
        // `post_flag_timer` so `clCollectCharaALL` (`0x00132e20`) integrates `move_vec` inside
        // the 5-iteration interleaved BG + actor separation loop.
        const MAX_CL_CHARA: usize = 32;
        let entry_count = self.characters.len().min(MAX_CL_CHARA);
        let mut entries = [CharaCollectEntry::EMPTY; MAX_CL_CHARA];
        for (slot, c) in entries[..entry_count]
            .iter_mut()
            .zip(self.characters.iter())
        {
            let move_vec = Vec3::new(
                c.position.x - c.prev_position.x,
                0.0,
                c.position.z - c.prev_position.z,
            );
            let mut start_col = c.move_column();
            start_col.center_x = c.prev_position.x;
            start_col.center_z = c.prev_position.z;
            *slot = CharaCollectEntry {
                col: start_col,
                move_vec,
                push_vec: Vec3::ZERO,
                prev_pos: c.prev_position,
                chara_type: c.chara_type,
                post_flag_timer: c.post_flag_timer,
            };
        }

        let world = &self.world;
        let iterations = cl_collect_chara_all(&mut entries[..entry_count], |entry| {
            let move_angle = if entry.move_vec.x == 0.0 && entry.move_vec.z == 0.0 {
                CL_NO_MOVE_ANGLE
            } else {
                sh_atan2(entry.move_vec.x, entry.move_vec.z)
            };
            let mut ctx = WallCollectContext {
                move_angle,
                cur_pos: Vec3::new(entry.col.center_x, entry.prev_pos.y, entry.col.center_z),
                prev_pos: entry.prev_pos,
                chara_type: entry.chara_type,
                post_flag_timer: entry.post_flag_timer,
                fps: 60.0,
            };
            let push = world.check_bg_to_chara(&entry.col, &mut ctx);
            entry.post_flag_timer = ctx.post_flag_timer;
            push
        });

        for (chara, entry) in self
            .characters
            .iter_mut()
            .zip(entries[..entry_count].iter())
        {
            chara.position.x = entry.col.center_x;
            chara.position.z = entry.col.center_z;
            chara.prev_position = chara.position;
            chara.post_flag_timer = entry.post_flag_timer;
        }

        iterations
    }

    /// Update a character's position through unified `clCollectCharaALL` (`0x00132e20`)
    /// 5-iteration interleaved `move_vec` + BG + actor separation, followed by floor height sampling.
    pub fn update_character_kinematics(&mut self, id: CharacterId, desired_pos: Vec3) -> Vec3 {
        if let Some(c) = self.characters.iter_mut().find(|c| c.id == id) {
            let current_pos = c.position;
            c.prev_position = current_pos;
            c.position = desired_pos;

            // Run unified 5-iteration `clCollectCharaALL` integrating `move_vec = desired_pos - current_pos`
            // together with BG wall/column pushback and character-to-character separation.
            self.resolve_character_separations();

            if let Some(c) = self.characters.iter_mut().find(|c| c.id == id) {
                if let Some(floor_y) = self.world.sample_floor_height(
                    c.position.x,
                    c.position.z,
                    current_pos.y,
                    self.config.max_step_up,
                    PLAYER_HEIGHT_RAY_DOWN_NORMAL,
                ) {
                    c.position.y = floor_y;
                }
                c.prev_position = c.position;
                return c.position;
            }
        }

        self.world
            .resolve_character_movement(desired_pos, desired_pos, &self.config)
    }
}
