//! Primitive and sector-level eye-ray intersection helpers for [`CollisionWorld`].

use glam::Vec3;
use sh2_assets::formats::cld::{FloorTriangle, HitPolyColumn, HitPolyPlane, WallSegment};

use super::super::controller::CollisionWorld;
use super::super::grid::SpatialGrid;
use super::super::raycast::{
    cl_check_sub_line_to_plane, intersect_ray_triangle_3d, intersect_segment_bg_column,
    should_skip_material_for_mode, EyeHitKind, EyeRayHit, EyeRayMode,
};

impl CollisionWorld {
    /// Internal helper: test a single `_CL_HITPOLY_PLANE` against segment `origin -> target`.
    #[inline]
    pub(super) fn test_eye_plane(
        origin: Vec3,
        target: Vec3,
        plane: &HitPolyPlane,
        mode: EyeRayMode,
        best_dist_sq: &mut f32,
        best_hit: &mut Option<EyeRayHit>,
    ) {
        if should_skip_material_for_mode(plane.material, mode) {
            return;
        }
        if let Some((t, point, normal)) = cl_check_sub_line_to_plane(origin, target, plane) {
            let dist_sq = origin.distance_squared(point);
            if dist_sq < *best_dist_sq {
                *best_dist_sq = dist_sq;
                *best_hit = Some(EyeRayHit {
                    kind: EyeHitKind::Plane,
                    point,
                    normal,
                    t,
                    dist_sq,
                    material: plane.material,
                    wall_id: plane.wall_id,
                    character_id: None,
                });
            }
        }
    }

    /// Internal helper: test a slice of `_CL_HITPOLY_PLANE` against segment `origin -> target`.
    pub(super) fn test_eye_planes(
        origin: Vec3,
        target: Vec3,
        planes: &[HitPolyPlane],
        mode: EyeRayMode,
        best_dist_sq: &mut f32,
        best_hit: &mut Option<EyeRayHit>,
    ) {
        for plane in planes {
            Self::test_eye_plane(origin, target, plane, mode, best_dist_sq, best_hit);
        }
    }

    /// Internal helper: test indexed `_CL_HITPOLY_PLANE`s across active `cells`.
    #[inline]
    #[allow(clippy::too_many_arguments)]
    pub(super) fn test_eye_planes_cells(
        origin: Vec3,
        target: Vec3,
        planes: &[HitPolyPlane],
        cell_lists: &[Vec<usize>; 16],
        active_cells: &[usize],
        mode: EyeRayMode,
        best_dist_sq: &mut f32,
        best_hit: &mut Option<EyeRayHit>,
    ) {
        for &cell in active_cells {
            for &idx in &cell_lists[cell] {
                if let Some(plane) = planes.get(idx) {
                    Self::test_eye_plane(origin, target, plane, mode, best_dist_sq, best_hit);
                }
            }
        }
    }

    /// Internal helper: test a single `FloorTriangle` against segment `origin -> target`.
    #[inline]
    pub(super) fn test_eye_floor_tri(
        origin: Vec3,
        target: Vec3,
        tri: &FloorTriangle,
        mode: EyeRayMode,
        best_dist_sq: &mut f32,
        best_hit: &mut Option<EyeRayHit>,
    ) {
        if should_skip_material_for_mode(tri.material, mode) {
            return;
        }
        if let Some(t) = intersect_ray_triangle_3d(origin, target, tri) {
            let point = origin + (target - origin) * t;
            let dist_sq = origin.distance_squared(point);
            if dist_sq < *best_dist_sq {
                let v0 = Vec3::from_array(tri.v[0]);
                let v1 = Vec3::from_array(tri.v[1]);
                let v2 = Vec3::from_array(tri.v[2]);
                let normal = (v2 - v0).cross(v1 - v0).normalize_or_zero();
                *best_dist_sq = dist_sq;
                *best_hit = Some(EyeRayHit {
                    kind: EyeHitKind::Plane,
                    point,
                    normal,
                    t,
                    dist_sq,
                    material: tri.material,
                    wall_id: 0,
                    character_id: None,
                });
            }
        }
    }

    /// Internal helper: test a single static BG `HitPolyColumn` against segment `origin -> target`.
    #[inline]
    pub(super) fn test_eye_bg_column(
        origin: Vec3,
        target: Vec3,
        col: &HitPolyColumn,
        best_dist_sq: &mut f32,
        best_hit: &mut Option<EyeRayHit>,
    ) {
        if let Some((t, point)) = intersect_segment_bg_column(origin, target, col) {
            let dist_sq = origin.distance_squared(point);
            if dist_sq < *best_dist_sq {
                *best_dist_sq = dist_sq;
                *best_hit = Some(EyeRayHit {
                    kind: EyeHitKind::BgColumn,
                    point,
                    normal: Vec3::ZERO,
                    t,
                    dist_sq,
                    material: 0,
                    wall_id: col.wall_id,
                    character_id: None,
                });
            }
        }
    }

    /// Internal helper: test a sector's static floors (preferring `raw_floors`, falling back to `floors`).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn test_sector_static_floors(
        origin: Vec3,
        target: Vec3,
        grid: &SpatialGrid,
        active_cells: Option<&[usize]>,
        raw_floors: &[HitPolyPlane],
        floors: &[FloorTriangle],
        mode: EyeRayMode,
        best_dist_sq: &mut f32,
        best_hit: &mut Option<EyeRayHit>,
    ) {
        if !raw_floors.is_empty() {
            if let Some(cells) = active_cells {
                Self::test_eye_planes_cells(
                    origin,
                    target,
                    raw_floors,
                    &grid.raw_floor_cells,
                    cells,
                    mode,
                    best_dist_sq,
                    best_hit,
                );
            } else {
                Self::test_eye_planes(origin, target, raw_floors, mode, best_dist_sq, best_hit);
            }
        } else if let Some(cells) = active_cells {
            for &cell in cells {
                for &idx in &grid.floor_cells[cell] {
                    if let Some(tri) = floors.get(idx) {
                        Self::test_eye_floor_tri(origin, target, tri, mode, best_dist_sq, best_hit);
                    }
                }
            }
        } else {
            for tri in floors {
                Self::test_eye_floor_tri(origin, target, tri, mode, best_dist_sq, best_hit);
            }
        }
    }

    /// Internal helper: test a sector's static walls, optional side walls, ceilings, and BG columns.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn test_sector_static_walls_and_columns(
        origin: Vec3,
        target: Vec3,
        grid: &SpatialGrid,
        active_cells: Option<&[usize]>,
        raw_walls: &[HitPolyPlane],
        raw_side_walls: &[HitPolyPlane],
        raw_ceilings: &[HitPolyPlane],
        columns: &[HitPolyColumn],
        walls: &[WallSegment],
        wall_mode: EyeRayMode,
        ceiling_mode: EyeRayMode,
        include_side_walls: bool,
        best_dist_sq: &mut f32,
        best_hit: &mut Option<EyeRayHit>,
    ) {
        if !raw_walls.is_empty() || !raw_ceilings.is_empty() || !raw_side_walls.is_empty() {
            if let Some(cells) = active_cells {
                Self::test_eye_planes_cells(
                    origin,
                    target,
                    raw_walls,
                    &grid.wall_cells,
                    cells,
                    wall_mode,
                    best_dist_sq,
                    best_hit,
                );
                if include_side_walls {
                    Self::test_eye_planes_cells(
                        origin,
                        target,
                        raw_side_walls,
                        &grid.side_wall_cells,
                        cells,
                        wall_mode,
                        best_dist_sq,
                        best_hit,
                    );
                }
                Self::test_eye_planes_cells(
                    origin,
                    target,
                    raw_ceilings,
                    &grid.ceiling_cells,
                    cells,
                    ceiling_mode,
                    best_dist_sq,
                    best_hit,
                );
            } else {
                Self::test_eye_planes(origin, target, raw_walls, wall_mode, best_dist_sq, best_hit);
                if include_side_walls {
                    Self::test_eye_planes(
                        origin,
                        target,
                        raw_side_walls,
                        wall_mode,
                        best_dist_sq,
                        best_hit,
                    );
                }
                Self::test_eye_planes(
                    origin,
                    target,
                    raw_ceilings,
                    ceiling_mode,
                    best_dist_sq,
                    best_hit,
                );
            }
        } else {
            // Fallback for worlds constructed directly via `world.walls`
            let mut test_wall_seg = |w: &WallSegment| {
                if w.group == 3 && !include_side_walls {
                    return;
                }
                if should_skip_material_for_mode(w.material, wall_mode) {
                    return;
                }
                let plane = HitPolyPlane::from_wall_segment(w);
                if let Some((t, point, normal)) = cl_check_sub_line_to_plane(origin, target, &plane)
                {
                    let dist_sq = origin.distance_squared(point);
                    if dist_sq < *best_dist_sq {
                        *best_dist_sq = dist_sq;
                        *best_hit = Some(EyeRayHit {
                            kind: EyeHitKind::Plane,
                            point,
                            normal,
                            t,
                            dist_sq,
                            material: w.material,
                            wall_id: 0,
                            character_id: None,
                        });
                    }
                }
            };
            if let Some(cells) = active_cells {
                for &cell in cells {
                    for &idx in &grid.wall_segment_cells[cell] {
                        if let Some(w) = walls.get(idx) {
                            test_wall_seg(w);
                        }
                    }
                }
            } else {
                for w in walls {
                    test_wall_seg(w);
                }
            }
        }

        if let Some(cells) = active_cells {
            for &cell in cells {
                for &idx in &grid.column_cells[cell] {
                    if let Some(col) = columns.get(idx) {
                        Self::test_eye_bg_column(origin, target, col, best_dist_sq, best_hit);
                    }
                }
            }
        } else {
            for col in columns {
                Self::test_eye_bg_column(origin, target, col, best_dist_sq, best_hit);
            }
        }
    }

    /// Internal helper: test dynamic floors (`clCheckHitEyeVectorDynamicFloor` `0x0013a200`).
    pub(super) fn test_eye_dynamic_floors(
        &self,
        origin: Vec3,
        target: Vec3,
        mode: EyeRayMode,
        best_dist_sq: &mut f32,
        best_hit: &mut Option<EyeRayHit>,
    ) {
        for df in &self.dynamic_floors {
            if !df.active {
                continue;
            }
            Self::test_eye_floor_tri(origin, target, &df.triangle, mode, best_dist_sq, best_hit);
        }
    }

    /// Internal helper: test dynamic & extra walls (`clCheckHitEyeVectorDynamicWall` `0x00139e70`).
    pub(super) fn test_eye_dynamic_walls(
        &self,
        origin: Vec3,
        target: Vec3,
        mode: EyeRayMode,
        best_dist_sq: &mut f32,
        best_hit: &mut Option<EyeRayHit>,
    ) {
        for dw in &self.dynamic_walls {
            if !dw.active || should_skip_material_for_mode(dw.segment.material, mode) {
                continue;
            }
            let plane = HitPolyPlane::from_wall_segment(&dw.segment);
            if let Some((t, point, normal)) = cl_check_sub_line_to_plane(origin, target, &plane) {
                let dist_sq = origin.distance_squared(point);
                if dist_sq < *best_dist_sq {
                    *best_dist_sq = dist_sq;
                    *best_hit = Some(EyeRayHit {
                        kind: EyeHitKind::Plane,
                        point,
                        normal,
                        t,
                        dist_sq,
                        material: dw.segment.material,
                        wall_id: 0,
                        character_id: None,
                    });
                }
            }
        }
        for ew in &self.extra_walls {
            if should_skip_material_for_mode(ew.material, mode) {
                continue;
            }
            let plane = HitPolyPlane::from_wall_segment(ew);
            if let Some((t, point, normal)) = cl_check_sub_line_to_plane(origin, target, &plane) {
                let dist_sq = origin.distance_squared(point);
                if dist_sq < *best_dist_sq {
                    *best_dist_sq = dist_sq;
                    *best_hit = Some(EyeRayHit {
                        kind: EyeHitKind::Plane,
                        point,
                        normal,
                        t,
                        dist_sq,
                        material: ew.material,
                        wall_id: 0,
                        character_id: None,
                    });
                }
            }
        }
    }

    /// Internal helper: test static `.cld` floors across all active sectors via `SpatialGrid`.
    pub(super) fn test_eye_static_floors(
        &self,
        origin: Vec3,
        target: Vec3,
        mode: EyeRayMode,
        best_dist_sq: &mut f32,
        best_hit: &mut Option<EyeRayHit>,
    ) {
        self.for_each_active_ray_sector(origin.x, origin.z, target.x, target.z, |sector| {
            Self::test_sector_static_floors(
                origin,
                target,
                sector.grid,
                sector.active_cells,
                sector.raw_floors,
                sector.floors,
                mode,
                best_dist_sq,
                best_hit,
            );
        });
    }
}
