//! [`CollisionWorld`] construction, `.cld` ingestion, room merging, acoustic raycasts, and spawn snapping.

use super::types::{CollisionSector, CollisionWorld};
use crate::collision::dynamic::{DynamicFloor, DynamicWall};
use crate::collision::grid::SpatialGrid;
use crate::collision::raycast::{AcousticOcclusionAccumulator, AcousticOcclusionHit};
use glam::Vec3;
use sh2_assets::formats::cld::{CldFile, FloorTriangle, WallSegment};

impl CollisionWorld {
    /// Create an empty collision world.
    pub fn new() -> Self {
        Self::default()
    }

    /// Load collision geometry from a parsed `.cld` file.
    pub fn from_cld(cld: &CldFile) -> Self {
        let grid = SpatialGrid::from_cld(cld);
        Self {
            origin: cld.origin,
            disable: cld.disable,
            floors: cld.floors.clone(),
            walls: cld.walls.clone(),
            raw_floors: cld.raw_floors.clone(),
            raw_walls: cld.raw_walls.clone(),
            raw_ceilings: cld.raw_ceilings.clone(),
            raw_side_walls: cld.raw_side_walls.clone(),
            columns: cld.columns.clone(),
            extra_walls: Vec::new(),
            dynamic_walls: Vec::new(),
            dynamic_floors: Vec::new(),
            grid,
            sectors: Vec::new(),
        }
    }

    /// Construct a procedural room collision environment matching the fallback boiler room.
    pub fn create_synthetic_room(w: f32, l: f32, h: f32, pw: f32, pl: f32) -> Self {
        let cld = CldFile::create_synthetic_room(w, l, h, pw, pl);
        Self::from_cld(&cld)
    }

    /// Clear extra dynamic wall segments (`col_extra_clear`).
    pub fn clear_extra_walls(&mut self) {
        self.extra_walls.clear();
        self.dynamic_walls.clear();
        self.dynamic_floors.clear();
    }

    /// Add an extra transient wall segment (`col_extra_wall`).
    pub fn add_extra_wall(&mut self, wall: WallSegment) {
        self.extra_walls.push(wall);
    }

    /// Add a dynamic stage wall obstacle (`clAddDynamicWall`).
    pub fn add_dynamic_wall(&mut self, wall: DynamicWall) {
        self.dynamic_walls.push(wall);
    }

    /// Add a dynamic stage floor obstacle (`clAddDynamicFloor`).
    pub fn add_dynamic_floor(&mut self, floor: DynamicFloor) {
        self.dynamic_floors.push(floor);
    }

    /// Iterate over all active walls (static + extra + dynamic).
    pub fn all_walls(&self) -> impl Iterator<Item = &WallSegment> {
        self.walls.iter().chain(self.extra_walls.iter()).chain(
            self.dynamic_walls
                .iter()
                .filter(|dw| dw.active)
                .map(|dw| &dw.segment),
        )
    }

    /// Merge multiple collision worlds into a single combined environment (`col_merge`),
    /// preserving each `.cld` block's independent `origin`, `disable` (`+0x1c`), and 4x4
    /// `SpatialGrid` in [`CollisionWorld::sectors`] (`clGetHitSectListMOVEOutDoor` `0x00138bc0`).
    pub fn merge(parts: &[&CollisionWorld]) -> Self {
        let mut total_sectors = 0usize;
        let mut total_floors = 0usize;
        let mut total_walls = 0usize;
        let mut total_raw_floors = 0usize;
        let mut total_raw_walls = 0usize;
        let mut total_raw_ceilings = 0usize;
        let mut total_raw_side_walls = 0usize;
        let mut total_columns = 0usize;
        let mut total_extra_walls = 0usize;
        let mut total_dynamic_walls = 0usize;
        let mut total_dynamic_floors = 0usize;
        for p in parts {
            total_sectors += p.sectors.len().max(1);
            total_floors += p.floors.len();
            total_walls += p.walls.len();
            total_raw_floors += p.raw_floors.len();
            total_raw_walls += p.raw_walls.len();
            total_raw_ceilings += p.raw_ceilings.len();
            total_raw_side_walls += p.raw_side_walls.len();
            total_columns += p.columns.len();
            total_extra_walls += p.extra_walls.len();
            total_dynamic_walls += p.dynamic_walls.len();
            total_dynamic_floors += p.dynamic_floors.len();
        }

        let mut merged = Self::new();
        merged.sectors.reserve_exact(total_sectors);
        merged.floors.reserve_exact(total_floors);
        merged.walls.reserve_exact(total_walls);
        merged.raw_floors.reserve_exact(total_raw_floors);
        merged.raw_walls.reserve_exact(total_raw_walls);
        merged.raw_ceilings.reserve_exact(total_raw_ceilings);
        merged.raw_side_walls.reserve_exact(total_raw_side_walls);
        merged.columns.reserve_exact(total_columns);
        merged.extra_walls.reserve_exact(total_extra_walls);
        merged.dynamic_walls.reserve_exact(total_dynamic_walls);
        merged.dynamic_floors.reserve_exact(total_dynamic_floors);
        for p in parts {
            let floor_base = merged.floors.len();
            let raw_floor_base = merged.raw_floors.len();
            let raw_wall_base = merged.raw_walls.len();
            let raw_ceiling_base = merged.raw_ceilings.len();
            let raw_side_wall_base = merged.raw_side_walls.len();
            let column_base = merged.columns.len();
            let wall_base = merged.walls.len();

            if p.sectors.is_empty() {
                merged.sectors.push(CollisionSector {
                    origin: p.origin,
                    disable: p.disable,
                    grid: p.grid.clone(),
                    floor_offset: floor_base,
                    floor_len: p.floors.len(),
                    raw_floor_offset: raw_floor_base,
                    raw_floor_len: p.raw_floors.len(),
                    raw_wall_offset: raw_wall_base,
                    raw_wall_len: p.raw_walls.len(),
                    raw_ceiling_offset: raw_ceiling_base,
                    raw_ceiling_len: p.raw_ceilings.len(),
                    raw_side_wall_offset: raw_side_wall_base,
                    raw_side_wall_len: p.raw_side_walls.len(),
                    column_offset: column_base,
                    column_len: p.columns.len(),
                    wall_offset: wall_base,
                    wall_len: p.walls.len(),
                });
            } else {
                for s in &p.sectors {
                    merged.sectors.push(CollisionSector {
                        origin: s.origin,
                        disable: s.disable,
                        grid: s.grid.clone(),
                        floor_offset: floor_base + s.floor_offset,
                        floor_len: s.floor_len,
                        raw_floor_offset: raw_floor_base + s.raw_floor_offset,
                        raw_floor_len: s.raw_floor_len,
                        raw_wall_offset: raw_wall_base + s.raw_wall_offset,
                        raw_wall_len: s.raw_wall_len,
                        raw_ceiling_offset: raw_ceiling_base + s.raw_ceiling_offset,
                        raw_ceiling_len: s.raw_ceiling_len,
                        raw_side_wall_offset: raw_side_wall_base + s.raw_side_wall_offset,
                        raw_side_wall_len: s.raw_side_wall_len,
                        column_offset: column_base + s.column_offset,
                        column_len: s.column_len,
                        wall_offset: wall_base + s.wall_offset,
                        wall_len: s.wall_len,
                    });
                }
            }

            merged.floors.extend_from_slice(&p.floors);
            merged.walls.extend_from_slice(&p.walls);
            merged.raw_floors.extend_from_slice(&p.raw_floors);
            merged.raw_walls.extend_from_slice(&p.raw_walls);
            merged.raw_ceilings.extend_from_slice(&p.raw_ceilings);
            merged.raw_side_walls.extend_from_slice(&p.raw_side_walls);
            merged.columns.extend_from_slice(&p.columns);
            merged.extra_walls.extend_from_slice(&p.extra_walls);
            merged.dynamic_walls.extend_from_slice(&p.dynamic_walls);
            merged.dynamic_floors.extend_from_slice(&p.dynamic_floors);
        }

        if let Some(first) = merged.sectors.first() {
            merged.origin = first.origin;
            merged.grid = first.grid.clone();
        }
        merged
    }

    /// Iterate over all active walkable/structural floor triangles (static + active dynamic floors).
    pub fn all_floors(&self) -> impl Iterator<Item = &FloorTriangle> {
        self.floors.iter().chain(
            self.dynamic_floors
                .iter()
                .filter(|df| df.active)
                .map(|df| &df.triangle),
        )
    }

    /// Casts a zero-allocation 3D acoustic line-of-sight ray from `emitter_pos` to
    /// `listener_head_pos` against active `.cld` walls, doors, and multi-story floor slabs (`SH2-84`),
    /// accelerated by per-sector [`SpatialGrid`] traversal (`clGetHitSectListVECHIT` `0x00138170`).
    pub fn raycast_acoustic_occlusion(
        &self,
        emitter_pos: Vec3,
        listener_head_pos: Vec3,
    ) -> AcousticOcclusionHit {
        let Some(mut acc) = AcousticOcclusionAccumulator::new(emitter_pos, listener_head_pos)
        else {
            return AcousticOcclusionHit::clear();
        };

        // 1. Static `.cld` walls via per-sector `SpatialGrid` + extra/dynamic walls
        self.for_each_ray_wall_segment(
            emitter_pos.x,
            emitter_pos.z,
            listener_head_pos.x,
            listener_head_pos.z,
            |w| acc.test_wall(w),
        );
        for w in &self.extra_walls {
            acc.test_wall(w);
        }
        for dw in &self.dynamic_walls {
            if dw.active {
                acc.test_wall(&dw.segment);
            }
        }

        // 2. Multi-story `.cld` floor slabs via per-sector `SpatialGrid` (using padded ray endpoints)
        if acc.checks_slabs() {
            let (p0, p1) = acc.padded_endpoints();
            self.for_each_ray_floor_triangle(p0.x, p0.z, p1.x, p1.z, |tri| acc.test_floor(tri));
            for df in &self.dynamic_floors {
                if df.active {
                    acc.test_floor(&df.triangle);
                }
            }
        }

        acc.finish()
    }

    /// Find safe walkable spawn point closest to `(x, z)` snapped to nearest floor centroid (`col_spawn`).
    pub fn find_safe_spawn_point(&self, x: f32, z: f32) -> Option<Vec3> {
        let mut best_dist_sq = f32::INFINITY;
        let mut best_spawn: Option<Vec3> = None;

        for f in &self.floors {
            let cx = (f.v[0][0] + f.v[1][0] + f.v[2][0]) / 3.0;
            let cy = (f.v[0][1] + f.v[1][1] + f.v[2][1]) / 3.0;
            let cz = (f.v[0][2] + f.v[1][2] + f.v[2][2]) / 3.0;

            let dx = cx - x;
            let dz = cz - z;
            let dist_sq = dx * dx + dz * dz;

            if dist_sq < best_dist_sq {
                best_dist_sq = dist_sq;
                best_spawn = Some(Vec3::new(cx, cy, cz));
            }
        }

        best_spawn
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_preallocates_and_preserves_sectors_and_geometry() {
        let a = CollisionWorld::create_synthetic_room(4000.0, 4000.0, 2000.0, 400.0, 400.0);
        let b = CollisionWorld::create_synthetic_room(6000.0, 6000.0, 2200.0, 500.0, 500.0);

        let merged = CollisionWorld::merge(&[&a, &b]);
        assert_eq!(merged.sectors.len(), 2);
        assert_eq!(merged.floors.len(), a.floors.len() + b.floors.len());
        assert_eq!(merged.walls.len(), a.walls.len() + b.walls.len());
        assert_eq!(merged.sectors[0].floor_offset, 0);
        assert_eq!(merged.sectors[0].floor_len, a.floors.len());
        assert_eq!(merged.sectors[1].floor_offset, a.floors.len());
        assert_eq!(merged.sectors[1].floor_len, b.floors.len());
        assert_eq!(merged.sectors[1].wall_offset, a.walls.len());
        assert_eq!(merged.sectors[1].wall_len, b.walls.len());

        // Merging an already-merged world flattens sectors and preserves offsets.
        let nested = CollisionWorld::merge(&[&merged, &a]);
        assert_eq!(nested.sectors.len(), 3);
        assert_eq!(nested.floors.len(), merged.floors.len() + a.floors.len());
        assert_eq!(nested.sectors[2].floor_offset, merged.floors.len());
    }
}
