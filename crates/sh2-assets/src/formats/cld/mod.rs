//! Parser and data structures for Silent Hill 2 `.cld` collision files.
//!
//! # Ground Truth & Format Specification
//! Layout confirmed from PS2 `SLUS_202.28` (`Collision/cl_main.c`: `clCheckBg2Chara` `0x00133920`,
//! `clGetHitSectListMOVEOutDoor` `0x00138bc0`, `clGetHitSectListMOVEInDoor` `0x00138df0`,
//! `clCheckColumn2ColumnHit` `0x00134f60`) and retail PC `sh2pc.exe` `.cld` binaries:
//!
//! - **Header (`_CL_CLDHEADER`, 372 bytes):**
//!   - `+0x00` `sx`, `sz` (`f32`): World block origin coordinates (mm).
//!   - `+0x08` `b0size`, `b1size`, `b2size`, `b3size`, `csize` (`i32`): Byte lengths for
//!     floor (`fld`), wall (`wld`), ceiling (`ced`), side wall (`swd`), and static BG column (`cld`) arrays.
//!   - `+0x1c` `disable` (`i32`): When non-zero, `clGetHitSectListMOVE*` and `clGetHitSectListVECHIT*`
//!     skip this `.cld` block completely.
//!   - `+0x20` `b0ofs[16]` (`i32`): 4x4 grid cell index lists for floors (`fld`, `-1` terminated).
//!   - `+0x60` `b1ofs[16]` (`i32`): 4x4 grid cell index lists for walls (`wld`, `-1` terminated).
//!   - `+0xa0` `b2ofs[16]` (`i32`): 4x4 grid cell index lists for ceilings (`ced`, `-1` terminated).
//!   - `+0xe0` `b3ofs[16]` (`i32`): 4x4 grid cell index lists for side walls (`swd`, `-1` terminated).
//!   - `+0x120` `clofs[16]` (`i32`): 4x4 grid cell index lists for static BG columns (`cld`, `-1` terminated).
//!   - `+0x160` `fldofs`, `wldofs`, `cedofs`, `swdofs`, `cldofs` (`u32`): Byte offsets to arrays.
//! - **Hitpoly Plane (`_CL_HITPOLY_PLANE`, 80 bytes):**
//!   - `+0x00` `kind` (`u8`), `+0x01` `shape` (`u8`: `0` = tri, `1` = quad), `+0x02` `pad` (`u16`),
//!     `+0x04` `weight` (`u32`), `+0x08` `material` (`u32`), `+0x0c` `flg` (`i32`).
//!   - `+0x10..+0x50` `p[4][4]` (`f32`): 4 vertices `(X, Y, Z, W)` in world mm (`+Y` down).
//! - **Hitpoly Column (`_CL_HITPOLY_COLUMN`, 48 bytes):**
//!   - `+0x00` `kind` (`u8`), `+0x01` `shape` (`u8`: `3` = cylinder), `+0x02` `pad` (`u16`),
//!     `+0x04` `weight` (`u32`), `+0x08` `material` (`u32`), `+0x0c` `flg` (`i32`).
//!   - `+0x10` `p[0]` (`[f32; 4]`): `(center_x, y_bottom, center_z, 1.0)`.
//!   - `+0x20` `p[1]` (`[f32; 4]`): `(0.0, y_top, 0.0, radius)`.

mod parser;
mod primitives;

pub use parser::parse_cld;
pub use primitives::{FloorTriangle, HitPolyColumn, HitPolyPlane, WallSegment};

/// Parsed `.cld` collision file matching `_CL_CLDHEADER` (`Collision/cl_main.c`).
#[derive(Debug, Clone, Default)]
pub struct CldFile {
    /// Room/block origin coordinates `(sx, sz)` in world mm (`+0x00`).
    pub origin: [f32; 2],
    /// Header disable flag (`+0x1c`). When non-zero, `clGetHitSectListMOVE*` skips this `.cld`.
    pub disable: i32,
    /// Triangulated walkable floor triangles (derived from `raw_floors`).
    pub floors: Vec<FloorTriangle>,
    /// Derived 2D obstacle wall segments (for legacy raycast/audio consumers).
    pub walls: Vec<WallSegment>,
    /// Raw `_CL_HITPOLY_PLANE` floor array (`fldofs`/`b0size`), indexed 1:1 by `b0_cells`.
    pub raw_floors: Vec<HitPolyPlane>,
    /// Raw `_CL_HITPOLY_PLANE` wall array (`wldofs`/`b1size`), indexed 1:1 by `b1_cells`.
    pub raw_walls: Vec<HitPolyPlane>,
    /// Raw `_CL_HITPOLY_PLANE` ceiling array (`cedofs`/`b2size`), indexed 1:1 by `b2_cells`.
    pub raw_ceilings: Vec<HitPolyPlane>,
    /// Raw `_CL_HITPOLY_PLANE` side-wall array (`swdofs`/`b3size`), indexed 1:1 by `b3_cells`.
    pub raw_side_walls: Vec<HitPolyPlane>,
    /// Raw `_CL_HITPOLY_COLUMN` static BG column array (`cldofs`/`csize`), indexed 1:1 by `cl_cells`.
    pub columns: Vec<HitPolyColumn>,
    /// Authentic 4x4 spatial grid polygon indices for floors (`b0ofs[16]` at `+0x20`).
    pub b0_cells: [Vec<usize>; 16],
    /// Authentic 4x4 spatial grid polygon indices for walls (`b1ofs[16]` at `+0x60`).
    pub b1_cells: [Vec<usize>; 16],
    /// Authentic 4x4 spatial grid polygon indices for ceilings (`b2ofs[16]` at `+0xa0`).
    pub b2_cells: [Vec<usize>; 16],
    /// Authentic 4x4 spatial grid polygon indices for side walls (`b3ofs[16]` at `+0xe0`).
    pub b3_cells: [Vec<usize>; 16],
    /// Authentic 4x4 spatial grid column indices for static BG columns (`clofs[16]` at `+0x120`).
    pub cl_cells: [Vec<usize>; 16],
}

impl CldFile {
    /// Returns `true` if this `.cld` file is disabled (`disable != 0`, header `+0x1c`).
    #[inline]
    pub const fn is_disabled(&self) -> bool {
        self.disable != 0
    }

    /// Returns `true` if any cell `1..16` across `b0..cl` contains indices,
    /// indicating an outdoor 4x4 sector block (`clGetHitSectListMOVEOutDoor`)
    /// rather than an indoor room (`clGetHitSectListMOVEInDoor`, cell 0 only).
    pub fn has_outdoor_grid(&self) -> bool {
        (1..16).any(|c| {
            !self.b0_cells[c].is_empty()
                || !self.b1_cells[c].is_empty()
                || !self.b2_cells[c].is_empty()
                || !self.b3_cells[c].is_empty()
                || !self.cl_cells[c].is_empty()
        })
    }

    /// Creates synthetic collision geometry matching the procedural fallback room
    /// (e.g. boiler room perimeter walls and center pillar quad).
    ///
    /// - Dimensions: width `w`, length `l`, ceiling height `h` (downwards `Y in [-h, 0]`).
    /// - Center pillar: width `pw`, length `pl`.
    pub fn create_synthetic_room(w: f32, l: f32, h: f32, pw: f32, pl: f32) -> Self {
        let half_w = w * 0.5;
        let half_l = l * 0.5;
        let half_pw = pw * 0.5;
        let half_pl = pl * 0.5;

        // Floor quad at Y = 0.0, split into 2 triangles
        let floors = vec![
            FloorTriangle::new(
                [
                    [-half_w, 0.0, -half_l],
                    [half_w, 0.0, -half_l],
                    [half_w, 0.0, half_l],
                ],
                0,
            ),
            FloorTriangle::new(
                [
                    [-half_w, 0.0, -half_l],
                    [half_w, 0.0, half_l],
                    [-half_w, 0.0, half_l],
                ],
                0,
            ),
        ];

        let mut walls = Vec::new();
        let y_top = -h;
        let y_bottom = 100.0; // Extend slightly below floor for solid containment

        // 4 Outer perimeter walls (normals point inward into the room; `(+dz, 0, -dx)`)
        // North wall (normal +Z)
        walls.push(WallSegment::new(
            [half_w, -half_l],
            [-half_w, -half_l],
            y_top,
            y_bottom,
            1,
            0,
        ));
        // East wall (normal -X)
        walls.push(WallSegment::new(
            [half_w, half_l],
            [half_w, -half_l],
            y_top,
            y_bottom,
            1,
            0,
        ));
        // South wall (normal -Z)
        walls.push(WallSegment::new(
            [-half_w, half_l],
            [half_w, half_l],
            y_top,
            y_bottom,
            1,
            0,
        ));
        // West wall (normal +X)
        walls.push(WallSegment::new(
            [-half_w, -half_l],
            [-half_w, half_l],
            y_top,
            y_bottom,
            1,
            0,
        ));

        // Center pillar walls (normals point outward into the room; `(+dz, 0, -dx)`)
        if pw > 0.0 && pl > 0.0 {
            // North face of pillar (normal -Z)
            walls.push(WallSegment::new(
                [-half_pw, -half_pl],
                [half_pw, -half_pl],
                y_top,
                y_bottom,
                1,
                0,
            ));
            // East face of pillar (normal +X)
            walls.push(WallSegment::new(
                [half_pw, -half_pl],
                [half_pw, half_pl],
                y_top,
                y_bottom,
                1,
                0,
            ));
            // South face of pillar (normal +Z)
            walls.push(WallSegment::new(
                [half_pw, half_pl],
                [-half_pw, half_pl],
                y_top,
                y_bottom,
                1,
                0,
            ));
            // West face of pillar (normal -X)
            walls.push(WallSegment::new(
                [-half_pw, half_pl],
                [-half_pw, -half_pl],
                y_top,
                y_bottom,
                1,
                0,
            ));
        }

        let raw_walls: Vec<HitPolyPlane> =
            walls.iter().map(HitPolyPlane::from_wall_segment).collect();

        let mut b0_cells: [Vec<usize>; 16] = Default::default();
        let mut b1_cells: [Vec<usize>; 16] = Default::default();
        for i in 0..floors.len() {
            b0_cells[0].push(i);
        }
        for i in 0..raw_walls.len() {
            b1_cells[0].push(i);
        }

        Self {
            origin: [0.0, 0.0],
            disable: 0,
            floors,
            walls,
            raw_floors: Vec::new(),
            raw_walls,
            raw_ceilings: Vec::new(),
            raw_side_walls: Vec::new(),
            columns: Vec::new(),
            b0_cells,
            b1_cells,
            b2_cells: Default::default(),
            b3_cells: Default::default(),
            cl_cells: Default::default(),
        }
    }
}

#[cfg(test)]
mod tests;
