//! [`CollisionWorld`] floor surface sampling and 1:1 PS2/PC wall pushback relaxation.

use super::types::{CollisionConfig, CollisionWorld, FloorSample, SurfaceMaterial};
use crate::collision::character::CollisionColumn;
use crate::collision::probes::PLAYER_HEIGHT_RAY_DOWN_NORMAL;
use crate::collision::raycast::intersect_segment_xz_t;
use crate::collision::solver::{
    cl_check_column_to_bg_column_hit, cl_check_column_to_wall_hit, cl_make_wall_hit_collect_vector,
    quantize_collect_vector_1_16, sh_atan2, WallCollectContext, WallHitRecord, CL_MAX_WALL_HITS,
    CL_NO_MOVE_ANGLE,
};
use glam::Vec3;
use sh2_assets::formats::cld::{HitPolyPlane, WallSegment};

impl CollisionWorld {
    /// Sample the walkable floor height and surface material at `(x, z)` closest to `y_ref` within step boundaries.
    ///
    /// Authentic PS2 `clCollectCharaHeightNormal`:
    /// Because world `+Y` points downward:
    /// - `up` is above feet: `y >= y_ref - up`
    /// - `down` is below feet: `y <= y_ref + down`
    ///
    /// Returns the highest floor (minimum numeric `Y`) within range along with its `FloorTriangle::material`.
    pub fn sample_floor_surface(
        &self,
        x: f32,
        z: f32,
        y_ref: f32,
        up: f32,
        down: f32,
    ) -> Option<FloorSample> {
        let mut best: Option<FloorSample> = None;

        // 1. Broadphase: query floor triangles per `.cld` sector (`clGetHitSectListMOVEOutDoor` `0x00138bc0`)
        if !self.sectors.is_empty() {
            for sector in &self.sectors {
                if sector.disable != 0 {
                    continue;
                }
                let sector_floors =
                    &self.floors[sector.floor_offset..(sector.floor_offset + sector.floor_len)];
                let (active_cells, cell_count) = sector.grid.query_move_cells_array(x, y_ref, z);
                let mut queried_any = false;
                for &cell in &active_cells[..cell_count] {
                    let cell_tri_indices = &sector.grid.floor_cells[cell];
                    if !cell_tri_indices.is_empty() {
                        queried_any = true;
                        for &idx in cell_tri_indices {
                            if let Some(tri) = sector_floors.get(idx) {
                                if let Some(y) = tri.sample_height(x, z) {
                                    if y >= y_ref - up
                                        && y <= y_ref + down
                                        && best.is_none_or(|prev| y < prev.height_y)
                                    {
                                        best = Some(FloorSample {
                                            height_y: y,
                                            raw_material: tri.material,
                                            surface: SurfaceMaterial::from_cld_material(
                                                tri.material,
                                            ),
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
                if !queried_any && !sector.grid.is_outdoor {
                    for tri in sector_floors {
                        if let Some(y) = tri.sample_height(x, z) {
                            if y >= y_ref - up
                                && y <= y_ref + down
                                && best.is_none_or(|prev| y < prev.height_y)
                            {
                                best = Some(FloorSample {
                                    height_y: y,
                                    raw_material: tri.material,
                                    surface: SurfaceMaterial::from_cld_material(tri.material),
                                });
                            }
                        }
                    }
                }
            }
        } else if self.disable == 0 {
            let cell = self.grid.point_to_cell(x, z);
            let cell_tri_indices = &self.grid.floor_cells[cell];

            if !cell_tri_indices.is_empty() {
                for &idx in cell_tri_indices {
                    if let Some(tri) = self.floors.get(idx) {
                        if let Some(y) = tri.sample_height(x, z) {
                            if y >= y_ref - up && y <= y_ref + down {
                                match best {
                                    None => {
                                        best = Some(FloorSample {
                                            height_y: y,
                                            raw_material: tri.material,
                                            surface: SurfaceMaterial::from_cld_material(
                                                tri.material,
                                            ),
                                        });
                                    }
                                    Some(prev) if y < prev.height_y => {
                                        best = Some(FloorSample {
                                            height_y: y,
                                            raw_material: tri.material,
                                            surface: SurfaceMaterial::from_cld_material(
                                                tri.material,
                                            ),
                                        });
                                    }
                                    _ => {}
                                }
                            }
                        }
                    }
                }
            } else {
                // Broadphase cell empty or unindexed: fallback to all static floors
                for tri in &self.floors {
                    if let Some(y) = tri.sample_height(x, z) {
                        if y >= y_ref - up && y <= y_ref + down {
                            match best {
                                None => {
                                    best = Some(FloorSample {
                                        height_y: y,
                                        raw_material: tri.material,
                                        surface: SurfaceMaterial::from_cld_material(tri.material),
                                    });
                                }
                                Some(prev) if y < prev.height_y => {
                                    best = Some(FloorSample {
                                        height_y: y,
                                        raw_material: tri.material,
                                        surface: SurfaceMaterial::from_cld_material(tri.material),
                                    });
                                }
                                _ => {}
                            }
                        }
                    }
                }
            }
        }

        // 2. Check dynamic floor obstacles
        for df in &self.dynamic_floors {
            if !df.active {
                continue;
            }
            if let Some(y) = df.triangle.sample_height(x, z) {
                if y >= y_ref - up && y <= y_ref + down {
                    match best {
                        None => {
                            best = Some(FloorSample {
                                height_y: y,
                                raw_material: df.triangle.material,
                                surface: SurfaceMaterial::from_cld_material(df.triangle.material),
                            });
                        }
                        Some(prev) if y < prev.height_y => {
                            best = Some(FloorSample {
                                height_y: y,
                                raw_material: df.triangle.material,
                                surface: SurfaceMaterial::from_cld_material(df.triangle.material),
                            });
                        }
                        _ => {}
                    }
                }
            }
        }

        best
    }

    /// Sample the walkable floor height at `(x, z)` closest to `y_ref` within step boundaries.
    pub fn sample_floor_height(
        &self,
        x: f32,
        z: f32,
        y_ref: f32,
        up: f32,
        down: f32,
    ) -> Option<f32> {
        self.sample_floor_surface(x, z, y_ref, up, down)
            .map(|s| s.height_y)
    }

    /// Exact 1:1 `clCheckBg2Chara` (`SLUS_202.28` `0x00133920` / `sh2pc.exe` `0x00525c90`):
    ///
    /// 1. Checks dynamic & extra walls via `clCheckColumn2WallHit`.
    /// 2. Queries active cells via `SpatialGrid::query_move_cells` (`clGetHitSectListMOVE`).
    /// 3. Checks `raw_walls` (`b1ofs`), `raw_side_walls` (`b3ofs`), and static BG `columns` (`clofs`).
    /// 4. Combines hits via `clMakeWallHitCollectVector` and quantizes to `1/16` mm (`_vftoi4`/`_vitof4`).
    pub fn check_bg_to_chara(&self, col: &CollisionColumn, ctx: &mut WallCollectContext) -> Vec3 {
        if !col.active {
            return Vec3::ZERO;
        }

        let mut hits = [WallHitRecord::EMPTY; CL_MAX_WALL_HITS];
        let mut hit_count = 0usize;

        // 1. Dynamic walls (`clCheckHitDynamicWallCollision` 0x00133fb0) & extra walls
        for dw in &self.dynamic_walls {
            if !dw.active || hit_count >= CL_MAX_WALL_HITS {
                continue;
            }
            let plane = HitPolyPlane::from_wall_segment(&dw.segment);
            if let Some(hit) = cl_check_column_to_wall_hit(&plane, col) {
                hits[hit_count] = hit;
                hit_count += 1;
            }
        }
        for ew in &self.extra_walls {
            if hit_count >= CL_MAX_WALL_HITS {
                break;
            }
            let plane = HitPolyPlane::from_wall_segment(ew);
            if let Some(hit) = cl_check_column_to_wall_hit(&plane, col) {
                hits[hit_count] = hit;
                hit_count += 1;
            }
        }

        // 2. SpatialGrid broadphase (`clGetHitSectListMOVE` 0x00138b60 / `OutDoor` 0x00138bc0)
        if !self.sectors.is_empty() {
            for sector in &self.sectors {
                if sector.disable != 0 || hit_count >= CL_MAX_WALL_HITS {
                    continue;
                }
                let (active_cells, cell_count) =
                    sector
                        .grid
                        .query_move_cells_array(col.center_x, col.y_bottom, col.center_z);
                let active_slice = &active_cells[..cell_count];
                let sector_walls = &self.raw_walls
                    [sector.raw_wall_offset..(sector.raw_wall_offset + sector.raw_wall_len)];
                let sector_side_walls = &self.raw_side_walls[sector.raw_side_wall_offset
                    ..(sector.raw_side_wall_offset + sector.raw_side_wall_len)];
                let sector_cols =
                    &self.columns[sector.column_offset..(sector.column_offset + sector.column_len)];

                for &cell in active_slice {
                    for &idx in &sector.grid.wall_cells[cell] {
                        if hit_count >= CL_MAX_WALL_HITS {
                            break;
                        }
                        if let Some(plane) = sector_walls.get(idx) {
                            if let Some(hit) = cl_check_column_to_wall_hit(plane, col) {
                                hits[hit_count] = hit;
                                hit_count += 1;
                            }
                        }
                    }
                }
                for &cell in active_slice {
                    for &idx in &sector.grid.side_wall_cells[cell] {
                        if hit_count >= CL_MAX_WALL_HITS {
                            break;
                        }
                        if let Some(plane) = sector_side_walls.get(idx) {
                            if let Some(hit) = cl_check_column_to_wall_hit(plane, col) {
                                hits[hit_count] = hit;
                                hit_count += 1;
                            }
                        }
                    }
                }
                for &cell in active_slice {
                    for &idx in &sector.grid.column_cells[cell] {
                        if hit_count >= CL_MAX_WALL_HITS {
                            break;
                        }
                        if let Some(bg_col) = sector_cols.get(idx) {
                            if let Some(hit) = cl_check_column_to_bg_column_hit(bg_col, col) {
                                hits[hit_count] = hit;
                                hit_count += 1;
                            }
                        }
                    }
                }
            }
        } else if self.disable == 0 {
            let (active_cells, cell_count) =
                self.grid
                    .query_move_cells_array(col.center_x, col.y_bottom, col.center_z);
            let active_slice = &active_cells[..cell_count];

            if !self.raw_walls.is_empty()
                || !self.raw_side_walls.is_empty()
                || !self.columns.is_empty()
            {
                // Pass A: group 1 walls (`wldofs` + `b1ofs`)
                for &cell in active_slice {
                    for &idx in &self.grid.wall_cells[cell] {
                        if hit_count >= CL_MAX_WALL_HITS {
                            break;
                        }
                        if let Some(plane) = self.raw_walls.get(idx) {
                            if let Some(hit) = cl_check_column_to_wall_hit(plane, col) {
                                hits[hit_count] = hit;
                                hit_count += 1;
                            }
                        }
                    }
                }
                // Pass B: group 3 side walls (`swdofs` + `b3ofs`)
                for &cell in active_slice {
                    for &idx in &self.grid.side_wall_cells[cell] {
                        if hit_count >= CL_MAX_WALL_HITS {
                            break;
                        }
                        if let Some(plane) = self.raw_side_walls.get(idx) {
                            if let Some(hit) = cl_check_column_to_wall_hit(plane, col) {
                                hits[hit_count] = hit;
                                hit_count += 1;
                            }
                        }
                    }
                }
                // Pass C: static BG columns (`cldofs` + `clofs`, `clCheckColumn2ColumnHit` 0x00134f60)
                for &cell in active_slice {
                    for &idx in &self.grid.column_cells[cell] {
                        if hit_count >= CL_MAX_WALL_HITS {
                            break;
                        }
                        if let Some(bg_col) = self.columns.get(idx) {
                            if let Some(hit) = cl_check_column_to_bg_column_hit(bg_col, col) {
                                hits[hit_count] = hit;
                                hit_count += 1;
                            }
                        }
                    }
                }
            } else if !self.walls.is_empty() {
                // Legacy fallback for worlds constructed manually via `world.walls.push(...)`
                for w in &self.walls {
                    if w.group == 2 || hit_count >= CL_MAX_WALL_HITS {
                        continue;
                    }
                    let plane = HitPolyPlane::from_wall_segment(w);
                    if let Some(hit) = cl_check_column_to_wall_hit(&plane, col) {
                        hits[hit_count] = hit;
                        hit_count += 1;
                    }
                }
            }
        }

        let (collect_vec, applied) = cl_make_wall_hit_collect_vector(&mut hits[..hit_count], ctx);
        if applied == 0 {
            Vec3::ZERO
        } else {
            quantize_collect_vector_1_16(collect_vec)
        }
    }

    /// Resolve lateral wall & static BG column collisions for a vertical cylinder using
    /// `clCheckBg2Chara` (`SpatialGrid` + `clCheckColumn2WallHit` + `clCheckColumn2ColumnHit` +
    /// `clMakeWallHitCollectVector`).
    pub fn resolve_wall_pushback(&self, pos: &mut Vec3, config: &CollisionConfig) -> bool {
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
                post_flag_timer: 0,
                fps: 60.0,
            };

            let push = self.check_bg_to_chara(&col, &mut ctx);
            if push.x == 0.0 && push.z == 0.0 {
                break;
            }
            pos.x += push.x;
            pos.z += push.z;
            pushed = true;
        }

        pushed
    }

    /// Full kinematic collision update for character position:
    /// 1. Continuous anti-tunneling sweep against walls in active `SpatialGrid` cells.
    /// 2. 1:1 `clCheckBg2Chara` lateral wall & BG column pushback and sliding.
    /// 3. Vertical floor height snapping and step traversal.
    pub fn resolve_character_movement(
        &self,
        current_pos: Vec3,
        desired_pos: Vec3,
        config: &CollisionConfig,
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
                chara_type: 1,
                post_flag_timer: 0,
                fps: 60.0,
            };

            let push = self.check_bg_to_chara(&col, &mut ctx);
            if push.x == 0.0 && push.z == 0.0 {
                break;
            }
            pos.x += push.x;
            pos.z += push.z;
        }

        // 3. Sample floor height (`PlayerSetHeight` `0x00107aa0`: `[-250.0, +1500.0]` mm probe)
        if let Some(floor_y) = self.sample_floor_height(
            pos.x,
            pos.z,
            current_pos.y,
            config.max_step_up,
            PLAYER_HEIGHT_RAY_DOWN_NORMAL,
        ) {
            pos.y = floor_y;
        }

        pos
    }
}
