//! Spatial grid ray, move-sector, and neighborhood cell queries (`clGetHitSectList*`).

use super::aabb::segment_intersects_aabb_xz;
use super::{
    SpatialGrid, OUTDOOR_BLOCK_CULL_DIST_SQ, OUTDOOR_CELL_CULL_DIST_SQ, OUTDOOR_CELL_SIZE,
};

impl SpatialGrid {
    /// Zero-allocation stack variant of `clGetHitSectListVECHIT` (`SLUS_202.28` `0x00138170`,
    /// `0x001381e0` OutDoor, `0x001384b0` InDoor) for ray/segment `(x0, z0) -> (x1, z1)`.
    ///
    /// Returns `(cells, count)` with active cell indices in `cells[0..count]`:
    /// - Returns `0` cells if `self.disable != 0` or the segment misses `self.block_aabb_xz`.
    /// - `InDoor` (`!self.is_outdoor`): emits cell `0` iff the segment intersects `block_aabb_xz`.
    /// - `OutDoor` (`self.is_outdoor`): tests each of the 16 cells' tight enclosing XZ AABBs
    ///   (guaranteed to contain all primitives spanning beyond nominal 5000 mm cell edges).
    #[inline]
    pub fn query_ray_cells_array(
        &self,
        x0: f32,
        z0: f32,
        x1: f32,
        z1: f32,
    ) -> ([usize; 16], usize) {
        let mut cells = [0usize; 16];
        if self.disable != 0 {
            return (cells, 0);
        }
        if !segment_intersects_aabb_xz(x0, z0, x1, z1, self.block_aabb_xz) {
            return (cells, 0);
        }
        if !self.is_outdoor {
            cells[0] = 0;
            return (cells, 1);
        }
        let mut count = 0usize;
        for (cell, &aabb) in self.cell_aabb_xz.iter().enumerate() {
            if segment_intersects_aabb_xz(x0, z0, x1, z1, aabb) {
                cells[count] = cell;
                count += 1;
            }
        }
        (cells, count)
    }

    /// Zero-allocation stack variant of `clGetHitSectListMOVE` (`0x00138b60`).
    ///
    /// Returns `(cells, count)` with active cell indices in `cells[0..count]`.
    pub fn query_move_cells_array(&self, x: f32, y: f32, z: f32) -> ([usize; 16], usize) {
        let mut cells = [0usize; 16];
        let mut count = 0usize;
        if self.disable != 0 {
            return (cells, 0);
        }
        if !self.is_outdoor {
            cells[0] = 0;
            return (cells, 1);
        }

        let dx_block = x - self.origin_x;
        let dz_block = z - self.origin_z;
        let block_dist_sq = dx_block * dx_block + y * y + dz_block * dz_block;
        if block_dist_sq > OUTDOOR_BLOCK_CULL_DIST_SQ {
            return (cells, 0);
        }

        for row in 0..4usize {
            let cell_z = self.origin_z + (row as f32) * OUTDOOR_CELL_SIZE;
            let dz = z - cell_z;
            for col in 0..4usize {
                let cell_x = self.origin_x + (col as f32) * OUTDOOR_CELL_SIZE;
                let dx = x - cell_x;
                if dx * dx + dz * dz < OUTDOOR_CELL_CULL_DIST_SQ {
                    cells[count] = row * 4 + col;
                    count += 1;
                }
            }
        }
        (cells, count)
    }

    /// Authentic PS2/PC `clGetHitSectListMOVE` (`SLUS_202.28` `0x00138b60`, `0x00138bc0`,
    /// `0x00138df0` / `sh2pc.exe` `0x00524940`, `0x00524b10`).
    ///
    /// Populates `out_cells` with active sector indices (`0..16`) for movement collision at `(x, y, z)`:
    /// - Returns empty if `self.disable != 0` (`.cld` header `+0x1c`).
    /// - `InDoor` (`!self.is_outdoor`): emits cell `0`.
    /// - `OutDoor` (`self.is_outdoor`): culls block at `(x - sx)^2 + y^2 + (z - sz)^2 <= 30_000^2`,
    ///   then emits every cell `(row, col)` whose corner `(sx + col * 5000, sz + row * 5000)`
    ///   satisfies `(x - cx)^2 + (z - cz)^2 < 8_000^2`.
    pub fn query_move_cells(&self, x: f32, y: f32, z: f32, out_cells: &mut Vec<usize>) {
        out_cells.clear();
        let (cells, count) = self.query_move_cells_array(x, y, z);
        out_cells.extend_from_slice(&cells[..count]);
    }

    /// Map a 2D world coordinate `(x, z)` to a grid cell index `[0..15]`.
    #[inline]
    pub fn point_to_cell(&self, x: f32, z: f32) -> usize {
        if !self.is_outdoor {
            return 0;
        }
        let col = if self.cell_width > 1e-4 {
            ((x - self.origin_x) / self.cell_width).floor() as isize
        } else {
            0
        };
        let row = if self.cell_depth > 1e-4 {
            ((z - self.origin_z) / self.cell_depth).floor() as isize
        } else {
            0
        };

        let clamped_col = col.clamp(0, 3) as usize;
        let clamped_row = row.clamp(0, 3) as usize;
        clamped_row * 4 + clamped_col
    }

    /// Query cell and immediate 8-neighborhood for cylinder radius queries.
    pub fn query_neighborhood_cells(
        &self,
        x: f32,
        z: f32,
        radius: f32,
        out_cells: &mut Vec<usize>,
    ) {
        out_cells.clear();
        if self.disable != 0 {
            return;
        }
        if !self.is_outdoor {
            out_cells.push(0);
            return;
        }
        let min_cell = self.point_to_cell(x - radius, z - radius);
        let max_cell = self.point_to_cell(x + radius, z + radius);

        let min_col = min_cell % 4;
        let max_col = max_cell % 4;
        let min_row = min_cell / 4;
        let max_row = max_cell / 4;

        let (c_start, c_end) = if min_col <= max_col {
            (min_col, max_col)
        } else {
            (max_col, min_col)
        };
        let (r_start, r_end) = if min_row <= max_row {
            (min_row, max_row)
        } else {
            (max_row, min_row)
        };

        for r in r_start..=r_end {
            for c in c_start..=c_end {
                let cell = r * 4 + c;
                if !out_cells.contains(&cell) {
                    out_cells.push(cell);
                }
            }
        }
    }
}
