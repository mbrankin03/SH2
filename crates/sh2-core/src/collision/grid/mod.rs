//! Authentic 4x4 spatial grid acceleration partitioning (`clGetHitSectListMOVE`).
//!
//! Ground truth from `SLUS_202.28` (`Collision/cl_main.c`):
//! - `clGetHitSectListMOVE` (`0x00138b60`): dispatches to `InDoor` or `OutDoor`.
//! - `clGetHitSectListMOVEInDoor` (`0x00138df0`): checks `header.disable == 0` (`+0x1c`),
//!   returns cell `0` only.
//! - `clGetHitSectListMOVEOutDoor` (`0x00138bc0` / `sh2pc.exe` `0x00524940`): checks
//!   `header.disable == 0`, then block distance `(x - sx)^2 + y^2 + (z - sz)^2 <= 900_000_000.0`
//!   (`30_000.0^2`), then for each `(row, col)` in `0..4 x 0..4` with cell corner
//!   `(sx + col * 5000.0, sz + row * 5000.0)` checks `(x - cx)^2 + (z - cz)^2 < 64_000_000.0`
//!   (`8_000.0^2`), emitting cell `row * 4 + col`.

mod aabb;
mod query;

pub use aabb::segment_intersects_aabb_xz;
use aabb::{
    column_aabb_xz, floor_tri_aabb_xz, plane_aabb_xz, union_aabb_xz, wall_seg_aabb_xz,
    EMPTY_AABB_XZ,
};
use sh2_assets::formats::cld::CldFile;

/// Outdoor `.cld` block cell pitch in world mm (`clGetHitSectListMOVEOutDoor` `0x00138bc0`).
pub const OUTDOOR_CELL_SIZE: f32 = 5000.0;

/// Outdoor `.cld` block cull radius squared (`30_000.0^2 = 9e8`, `0x00138bc0`).
pub const OUTDOOR_BLOCK_CULL_DIST_SQ: f32 = 900_000_000.0;

/// Outdoor `.cld` cell cull radius squared (`8_000.0^2 = 6.4e7`, `0x00138bc0`).
pub const OUTDOOR_CELL_CULL_DIST_SQ: f32 = 64_000_000.0;

/// 4x4 Spatial acceleration grid matching PS2 `_CL_SELECT_MAP` and `.cld` cell tables.
#[derive(Debug, Clone)]
pub struct SpatialGrid {
    /// Grid origin `(sx, sz)` in world units (mm).
    pub origin_x: f32,
    pub origin_z: f32,
    /// Header `disable` flag (`+0x1c`). When non-zero, `clGetHitSectListMOVE` emits no cells.
    pub disable: i32,
    /// Whether this grid uses `clGetHitSectListMOVEOutDoor` (`true`) or `InDoor` cell 0 (`false`).
    pub is_outdoor: bool,
    /// `true` when constructed from a `.cld` file via [`Self::from_cld`] so raycasts can trust
    /// cell tables instead of scanning raw slices. `false` for `SpatialGrid::default()`.
    pub has_indexed_geometry: bool,
    /// Cell dimensions in world units (mm) for `point_to_cell` queries.
    pub cell_width: f32,
    pub cell_depth: f32,
    /// Tight XZ bounding box `[min_x, min_z, max_x, max_z]` enclosing all geometry in this block.
    pub block_aabb_xz: [f32; 4],
    /// Tight XZ bounding box `[min_x, min_z, max_x, max_z]` enclosing all geometry in each cell.
    pub cell_aabb_xz: [[f32; 4]; 16],
    /// Floor triangle indices per cell `[row * 4 + col]` (mapped from `b0_cells` to `floors`).
    pub floor_cells: [Vec<usize>; 16],
    /// Raw floor (`fld`, group 0) polygon indices per cell (`b0ofs[16]`).
    pub raw_floor_cells: [Vec<usize>; 16],
    /// Raw wall (`wld`, group 1) polygon indices per cell (`b1ofs[16]`).
    pub wall_cells: [Vec<usize>; 16],
    /// Raw ceiling (`ced`, group 2) polygon indices per cell (`b2ofs[16]`).
    pub ceiling_cells: [Vec<usize>; 16],
    /// Raw side wall (`swd`, group 3) polygon indices per cell (`b3ofs[16]`).
    pub side_wall_cells: [Vec<usize>; 16],
    /// Raw static BG column (`cld`) indices per cell (`clofs[16]`).
    pub column_cells: [Vec<usize>; 16],
    /// Derived 2D [`sh2_assets::formats::cld::WallSegment`] indices per cell (`walls`) for AI LOS and acoustic raycasts.
    pub wall_segment_cells: [Vec<usize>; 16],
}

impl Default for SpatialGrid {
    fn default() -> Self {
        Self {
            origin_x: 0.0,
            origin_z: 0.0,
            disable: 0,
            is_outdoor: false,
            has_indexed_geometry: false,
            cell_width: 0.0,
            cell_depth: 0.0,
            block_aabb_xz: EMPTY_AABB_XZ,
            cell_aabb_xz: [EMPTY_AABB_XZ; 16],
            floor_cells: Default::default(),
            raw_floor_cells: Default::default(),
            wall_cells: Default::default(),
            ceiling_cells: Default::default(),
            side_wall_cells: Default::default(),
            column_cells: Default::default(),
            wall_segment_cells: Default::default(),
        }
    }
}

#[derive(Clone, Copy)]
struct GridLayout {
    is_outdoor: bool,
    origin_x: f32,
    origin_z: f32,
    cell_width: f32,
    cell_depth: f32,
}

/// Maps an XZ AABB `[min_x, min_z, max_x, max_z]` to inclusive `(col_start..=col_end, row_start..=row_end)`
/// in `0..=3` for outdoor grids, or `(0..=0, 0..=0)` for indoor grids.
#[inline]
fn aabb_to_cell_range(layout: GridLayout, aabb: [f32; 4]) -> (usize, usize, usize, usize) {
    if !layout.is_outdoor || layout.cell_width <= 1e-4 || layout.cell_depth <= 1e-4 {
        return (0, 0, 0, 0);
    }
    let c0 = ((aabb[0] - layout.origin_x) / layout.cell_width).floor() as isize;
    let c1 = ((aabb[2] - layout.origin_x) / layout.cell_width).floor() as isize;
    let r0 = ((aabb[1] - layout.origin_z) / layout.cell_depth).floor() as isize;
    let r1 = ((aabb[3] - layout.origin_z) / layout.cell_depth).floor() as isize;
    (
        c0.clamp(0, 3) as usize,
        c1.clamp(0, 3) as usize,
        r0.clamp(0, 3) as usize,
        r1.clamp(0, 3) as usize,
    )
}

/// Ensures every element `0..len` appears in at least one cell of `cells`, inserting any
/// unindexed element into the cell(s) overlapped by its XZ AABB.
fn ensure_all_indexed<F>(cells: &mut [Vec<usize>; 16], len: usize, layout: GridLayout, aabb_of: F)
where
    F: Fn(usize) -> [f32; 4],
{
    if len == 0 {
        return;
    }
    let mut seen = vec![false; len];
    for cell in cells.iter() {
        for &idx in cell {
            if idx < len {
                seen[idx] = true;
            }
        }
    }
    for (idx, was_seen) in seen.into_iter().enumerate() {
        if !was_seen {
            let aabb = aabb_of(idx);
            let (c0, c1, r0, r1) = aabb_to_cell_range(layout, aabb);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    cells[r * 4 + c].push(idx);
                }
            }
        }
    }
}

impl SpatialGrid {
    /// Build spatial grid from an authentic parsed `.cld` file.
    pub fn from_cld(cld: &CldFile) -> Self {
        let (origin_x, origin_z) = (cld.origin[0], cld.origin[1]);
        let is_outdoor = cld.has_outdoor_grid();

        let mut min_x = origin_x;
        let mut max_x = origin_x + OUTDOOR_CELL_SIZE * 4.0;
        let mut min_z = origin_z;
        let mut max_z = origin_z + OUTDOOR_CELL_SIZE * 4.0;

        if !is_outdoor && !cld.floors.is_empty() {
            let mut f_min_x = f32::INFINITY;
            let mut f_max_x = f32::NEG_INFINITY;
            let mut f_min_z = f32::INFINITY;
            let mut f_max_z = f32::NEG_INFINITY;

            for f in &cld.floors {
                for pt in &f.v {
                    f_min_x = f_min_x.min(pt[0]);
                    f_max_x = f_max_x.max(pt[0]);
                    f_min_z = f_min_z.min(pt[2]);
                    f_max_z = f_max_z.max(pt[2]);
                }
            }

            if f_max_x > f_min_x && f_max_z > f_min_z {
                min_x = min_x.min(f_min_x);
                max_x = max_x.max(f_max_x);
                min_z = min_z.min(f_min_z);
                max_z = max_z.max(f_max_z);
            }
        }

        // Geometric invariant: guard synthetic 4x4 spatial hash cell size against degenerate
        // zero-area rooms when a `.cld` lacks pre-bucketed `b0..b3`/`cl` cells.
        let cell_width = if is_outdoor {
            OUTDOOR_CELL_SIZE
        } else {
            (max_x - min_x).max(1000.0) / 4.0
        };
        let cell_depth = if is_outdoor {
            OUTDOOR_CELL_SIZE
        } else {
            (max_z - min_z).max(1000.0) / 4.0
        };

        let has_cld_cells = cld.b0_cells.iter().any(|c| !c.is_empty())
            || cld.b1_cells.iter().any(|c| !c.is_empty())
            || cld.b2_cells.iter().any(|c| !c.is_empty())
            || cld.b3_cells.iter().any(|c| !c.is_empty())
            || cld.cl_cells.iter().any(|c| !c.is_empty());

        let (
            eff_origin_x,
            eff_origin_z,
            eff_is_outdoor,
            mut floor_cells,
            mut raw_floor_cells,
            mut wall_cells,
            mut ceiling_cells,
            mut side_wall_cells,
            mut column_cells,
        ) = if has_cld_cells {
            // Build exact raw_floor_idx -> FloorTriangle index span map
            let mut floor_cells: [Vec<usize>; 16] = Default::default();
            if !cld.raw_floors.is_empty() {
                let mut raw_to_tri: Vec<(usize, usize)> = Vec::with_capacity(cld.raw_floors.len());
                let mut tri_cursor = 0usize;
                for plane in &cld.raw_floors {
                    if plane.kind == 0 {
                        raw_to_tri.push((tri_cursor, 0));
                    } else {
                        let count = if plane.shape != 0 { 2 } else { 1 };
                        raw_to_tri.push((tri_cursor, count));
                        tri_cursor += count;
                    }
                }
                for (cell_idx, indices) in cld.b0_cells.iter().enumerate() {
                    for &raw_idx in indices {
                        if let Some(&(start, count)) = raw_to_tri.get(raw_idx) {
                            for tri_idx in start..(start + count) {
                                if tri_idx < cld.floors.len() {
                                    floor_cells[cell_idx].push(tri_idx);
                                }
                            }
                        }
                    }
                }
            } else {
                for (cell_idx, indices) in cld.b0_cells.iter().enumerate() {
                    for &idx in indices {
                        if idx < cld.floors.len() {
                            floor_cells[cell_idx].push(idx);
                        }
                    }
                }
            }

            (
                origin_x,
                origin_z,
                is_outdoor,
                floor_cells,
                cld.b0_cells.clone(),
                cld.b1_cells.clone(),
                cld.b2_cells.clone(),
                cld.b3_cells.clone(),
                cld.cl_cells.clone(),
            )
        } else {
            // Fallback for synthetic worlds without explicit cell tables: place all in cell 0 (InDoor)
            let mut floor_cells: [Vec<usize>; 16] = Default::default();
            let mut raw_floor_cells: [Vec<usize>; 16] = Default::default();
            let mut wall_cells: [Vec<usize>; 16] = Default::default();
            let mut ceiling_cells: [Vec<usize>; 16] = Default::default();
            let mut side_wall_cells: [Vec<usize>; 16] = Default::default();
            let mut column_cells: [Vec<usize>; 16] = Default::default();

            floor_cells[0].extend(0..cld.floors.len());
            raw_floor_cells[0].extend(0..cld.raw_floors.len());
            wall_cells[0].extend(0..cld.raw_walls.len());
            ceiling_cells[0].extend(0..cld.raw_ceilings.len());
            side_wall_cells[0].extend(0..cld.raw_side_walls.len());
            column_cells[0].extend(0..cld.columns.len());

            (
                min_x,
                min_z,
                false,
                floor_cells,
                raw_floor_cells,
                wall_cells,
                ceiling_cells,
                side_wall_cells,
                column_cells,
            )
        };

        let layout = GridLayout {
            is_outdoor: eff_is_outdoor,
            origin_x: eff_origin_x,
            origin_z: eff_origin_z,
            cell_width,
            cell_depth,
        };

        // Guarantee 100% coverage of all primitives (even if a `.cld` omits an index from `b*ofs`).
        ensure_all_indexed(&mut floor_cells, cld.floors.len(), layout, |i| {
            floor_tri_aabb_xz(&cld.floors[i])
        });
        ensure_all_indexed(&mut raw_floor_cells, cld.raw_floors.len(), layout, |i| {
            plane_aabb_xz(&cld.raw_floors[i])
        });
        ensure_all_indexed(&mut wall_cells, cld.raw_walls.len(), layout, |i| {
            plane_aabb_xz(&cld.raw_walls[i])
        });
        ensure_all_indexed(&mut ceiling_cells, cld.raw_ceilings.len(), layout, |i| {
            plane_aabb_xz(&cld.raw_ceilings[i])
        });
        ensure_all_indexed(
            &mut side_wall_cells,
            cld.raw_side_walls.len(),
            layout,
            |i| plane_aabb_xz(&cld.raw_side_walls[i]),
        );
        ensure_all_indexed(&mut column_cells, cld.columns.len(), layout, |i| {
            column_aabb_xz(&cld.columns[i])
        });

        // Index derived 2D `WallSegment`s (`cld.walls`) into `wall_segment_cells`.
        let mut wall_segment_cells: [Vec<usize>; 16] = Default::default();
        for (idx, w) in cld.walls.iter().enumerate() {
            let aabb = wall_seg_aabb_xz(w);
            let (c0, c1, r0, r1) = aabb_to_cell_range(layout, aabb);
            for r in r0..=r1 {
                for c in c0..=c1 {
                    wall_segment_cells[r * 4 + c].push(idx);
                }
            }
        }

        // Compute tight per-cell and block XZ AABBs enclosing every primitive indexed in each cell.
        let mut cell_aabb_xz = [EMPTY_AABB_XZ; 16];
        for cell in 0..16 {
            let aabb = &mut cell_aabb_xz[cell];
            for &i in &floor_cells[cell] {
                if let Some(tri) = cld.floors.get(i) {
                    union_aabb_xz(aabb, floor_tri_aabb_xz(tri));
                }
            }
            for &i in &raw_floor_cells[cell] {
                if let Some(p) = cld.raw_floors.get(i) {
                    union_aabb_xz(aabb, plane_aabb_xz(p));
                }
            }
            for &i in &wall_cells[cell] {
                if let Some(p) = cld.raw_walls.get(i) {
                    union_aabb_xz(aabb, plane_aabb_xz(p));
                }
            }
            for &i in &ceiling_cells[cell] {
                if let Some(p) = cld.raw_ceilings.get(i) {
                    union_aabb_xz(aabb, plane_aabb_xz(p));
                }
            }
            for &i in &side_wall_cells[cell] {
                if let Some(p) = cld.raw_side_walls.get(i) {
                    union_aabb_xz(aabb, plane_aabb_xz(p));
                }
            }
            for &i in &column_cells[cell] {
                if let Some(col) = cld.columns.get(i) {
                    union_aabb_xz(aabb, column_aabb_xz(col));
                }
            }
            for &i in &wall_segment_cells[cell] {
                if let Some(w) = cld.walls.get(i) {
                    union_aabb_xz(aabb, wall_seg_aabb_xz(w));
                }
            }
        }

        let mut block_aabb_xz = EMPTY_AABB_XZ;
        for &c_aabb in &cell_aabb_xz {
            union_aabb_xz(&mut block_aabb_xz, c_aabb);
        }

        Self {
            origin_x: eff_origin_x,
            origin_z: eff_origin_z,
            disable: cld.disable,
            is_outdoor: eff_is_outdoor,
            has_indexed_geometry: true,
            cell_width,
            cell_depth,
            block_aabb_xz,
            cell_aabb_xz,
            floor_cells,
            raw_floor_cells,
            wall_cells,
            ceiling_cells,
            side_wall_cells,
            column_cells,
            wall_segment_cells,
        }
    }
}
