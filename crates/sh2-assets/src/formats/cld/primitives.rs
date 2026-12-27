/// Exact 80-byte `_CL_HITPOLY_PLANE` record from a `.cld` file (`Collision/cl_main.c`).
///
/// Coordinates are in Silent Hill 2 world mm with `+Y` pointing downward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitPolyPlane {
    /// Entry kind (`0` = empty/sentinel, `1` = active).
    pub kind: u8,
    /// Polygon shape (`0` = triangle using `p[0..3]`, `1` = quad using `p[0..4]`).
    pub shape: u8,
    /// Interactive/event wall identifier (`+0x02`, checked as `*(short *)(hit_plane + 2) != 0` by
    /// `SLUS_202.28` `shBattleGetResult` `0x001233a0` and `sh2pc.exe` `FUN_00544f90` `0x00544f90`
    /// to trigger melee wall-rebound + clank SFX on all action difficulties).
    pub wall_id: u16,
    /// Collision weight (`+0x04`).
    pub weight: u32,
    /// Surface / thru material ID (`+0x08`).
    pub material: u32,
    /// Collision flags (`+0x0c`).
    pub flg: i32,
    /// Four 4-component vertices `(x, y, z, w)` in world mm (`+0x10..+0x50`).
    pub p: [[f32; 4]; 4],
}

impl HitPolyPlane {
    /// Byte size of a single `_CL_HITPOLY_PLANE` record (`0x50` = 80 bytes).
    pub const BYTE_SIZE: usize = 80;

    /// Computes the unnormalized plane equation `(nx, ny, nz, d)` matching
    /// `clCalcPlaneEquation` (`SLUS_202.28` `0x00131590` / `sh2pc.exe` `0x00529ec0`):
    /// - `e1 = p[1] - p[0]`
    /// - `e2 = p[2] - p[1]`
    /// - `n = e2 x e1`
    /// - `d = -(n . p[0])`
    #[inline]
    pub fn plane_equation(&self) -> [f32; 4] {
        let e1x = self.p[1][0] - self.p[0][0];
        let e1y = self.p[1][1] - self.p[0][1];
        let e1z = self.p[1][2] - self.p[0][2];

        let e2x = self.p[2][0] - self.p[1][0];
        let e2y = self.p[2][1] - self.p[1][1];
        let e2z = self.p[2][2] - self.p[1][2];

        // FUN_004d1150(out, e2, e1) = e2 x e1
        let nx = e2y * e1z - e2z * e1y;
        let ny = e2z * e1x - e2x * e1z;
        let nz = e2x * e1y - e2y * e1x;
        let d = -(nx * self.p[0][0] + ny * self.p[0][1] + nz * self.p[0][2]);
        [nx, ny, nz, d]
    }

    /// Converts a 2D [`WallSegment`] into a vertical quad [`HitPolyPlane`] whose
    /// `clCalcPlaneEquation` (`SLUS_202.28` `0x00131590`) normal points to the right of
    /// `start -> end` in XZ (`(+dz, 0, -dx)` in `+Y`-down space), matching retail `.cld` and
    /// `sh2pc.exe` `_CL_HITPOLY_PLANE` static/dynamic wall winding (e.g. `0x008e2228` `ap42`
    /// grandfather clock: `p[0].y = y_bottom`, `p[1].y = y_top`, `p[2].y = y_top`,
    /// `p[3].y = y_bottom`).
    pub const fn from_wall_segment(seg: &WallSegment) -> Self {
        Self {
            kind: 1,
            shape: 1,
            wall_id: 0,
            weight: 0,
            material: seg.material,
            flg: 0,
            p: [
                [seg.start[0], seg.y_bottom, seg.start[1], 1.0],
                [seg.start[0], seg.y_top, seg.start[1], 1.0],
                [seg.end[0], seg.y_top, seg.end[1], 1.0],
                [seg.end[0], seg.y_bottom, seg.end[1], 1.0],
            ],
        }
    }

    /// Constructs a [`HitPolyPlane`] directly from exact PS2/PC `_CL_HITPOLY_PLANE` quad
    /// vertices `p[0..4]`, surface `material` (`+0x08`), and interactive `wall_id` (`+0x02`),
    /// preserving the original vertex winding and 3D slant for `clCalcPlaneEquation`
    /// (`SLUS_202.28` `0x00131590` / `sh2pc.exe` `0x00529ec0`).
    pub const fn from_ps2_quad(p: [[f32; 4]; 4], material: u32, wall_id: u16) -> Self {
        Self {
            kind: 1,
            shape: 1,
            wall_id,
            weight: 0,
            material,
            flg: 0,
            p,
        }
    }
}

/// Exact 48-byte `_CL_HITPOLY_COLUMN` static BG column record (`cldofs` / `csize`,
/// `SLUS_202.28` `clCheckColumn2ColumnHit` `0x00134f60` / `sh2pc.exe` `0x00523190`).
///
/// Coordinates are in world mm with `+Y` pointing downward (`y_top <= y_bottom`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitPolyColumn {
    /// Entry kind (`0` = empty/sentinel, `1` = active).
    pub kind: u8,
    /// Shape ID (`3` = vertical cylinder).
    pub shape: u8,
    /// Interactive/event column identifier (`+0x02` in `_CL_HITPOLY_COLUMN`).
    pub wall_id: u16,
    /// Collision weight (`+0x04`).
    pub weight: u32,
    /// Surface material ID (`+0x08`).
    pub material: u32,
    /// Collision flags (`+0x0c`).
    pub flg: i32,
    /// Cylinder center X in world mm (`+0x10`).
    pub center_x: f32,
    /// Cylinder bottom Y in world mm (`+0x14`, numerically larger in `+Y`-down).
    pub y_bottom: f32,
    /// Cylinder center Z in world mm (`+0x18`).
    pub center_z: f32,
    /// Cylinder top Y in world mm (`+0x24`, numerically smaller in `+Y`-down).
    pub y_top: f32,
    /// Cylinder radius in world mm (`+0x2c`).
    pub radius: f32,
}

impl HitPolyColumn {
    /// Byte size of a single `_CL_HITPOLY_COLUMN` record (`0x30` = 48 bytes).
    pub const BYTE_SIZE: usize = 48;

    /// Returns true if this column record is active (`kind != 0` and `radius > 0.0`).
    #[inline]
    pub fn is_active(&self) -> bool {
        self.kind != 0 && self.radius > 0.0
    }
}

/// A 3D floor collision triangle extracted from `.cld` group 0 (`fld`).
/// Coordinates are in Silent Hill 2 world units (mm) with `+Y` pointing downward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloorTriangle {
    /// 3 triangle vertices: `[[x0, y0, z0], [x1, y1, z1], [x2, y2, z2]]`.
    pub v: [[f32; 3]; 3],
    /// Floor material index (footstep sound, wetness, blood splash).
    pub material: u32,
}

impl FloorTriangle {
    /// Create a new floor triangle.
    pub const fn new(v: [[f32; 3]; 3], material: u32) -> Self {
        Self { v, material }
    }

    /// Perform a 2D barycentric projection test in XZ plane.
    /// If `(x, z)` lies inside the triangle, returns `Some(y)` interpolated height.
    pub fn sample_height(&self, x: f32, z: f32) -> Option<f32> {
        let ax = self.v[0][0];
        let az = self.v[0][2];
        let bx = self.v[1][0];
        let bz = self.v[1][2];
        let cx = self.v[2][0];
        let cz = self.v[2][2];

        let d = (bz - cz) * (ax - cx) + (cx - bx) * (az - cz);
        if d.abs() < 1e-6 {
            return None;
        }

        let w0 = ((bz - cz) * (x - cx) + (cx - bx) * (z - cz)) / d;
        let w1 = ((cz - az) * (x - cx) + (ax - cx) * (z - cz)) / d;
        let w2 = 1.0 - w0 - w1;

        const EPSILON: f32 = -1e-4;
        if w0 < EPSILON || w1 < EPSILON || w2 < EPSILON {
            return None;
        }

        let y = w0 * self.v[0][1] + w1 * self.v[1][1] + w2 * self.v[2][1];
        Some(y)
    }
}

/// A 2D wall segment in the XZ plane with vertical height span `[y_top, y_bottom]`.
/// Because `+Y` points downward in PS2/PC coordinates, `y_top <= y_bottom`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WallSegment {
    /// Segment start point in XZ coordinates `(x0, z0)`.
    pub start: [f32; 2],
    /// Segment end point in XZ coordinates `(x1, z1)`.
    pub end: [f32; 2],
    /// Top height boundary (lower numeric value because `+Y` is down).
    pub y_top: f32,
    /// Bottom height boundary (higher numeric value because `+Y` is down).
    pub y_bottom: f32,
    /// Collision group (`0` = floor, `1` = wall, `2` = ceiling, `3` = side wall).
    pub group: u32,
    /// Surface material.
    pub material: u32,
}

impl WallSegment {
    /// Constructs a new wall segment.
    pub const fn new(
        start: [f32; 2],
        end: [f32; 2],
        y_top: f32,
        y_bottom: f32,
        group: u32,
        material: u32,
    ) -> Self {
        Self {
            start,
            end,
            y_top,
            y_bottom,
            group,
            material,
        }
    }

    /// Derives a 2D XZ wall segment from exact PS2/PC `_CL_HITPOLY_PLANE` quad vertices
    /// (`p[0]` and `p[2]` are the diagonally opposite XZ endpoints tested by
    /// `clCheckSubWallToColumn` `SLUS_202.28` `0x00131d70` / `sh2pc.exe` `0x00529830`).
    /// `y_top <= y_bottom` in `+Y`-down world space.
    pub fn from_ps2_quad(p: [[f32; 4]; 4], material: u32) -> Self {
        let y_top = p[0][1].min(p[1][1]).min(p[2][1]).min(p[3][1]);
        let y_bottom = p[0][1].max(p[1][1]).max(p[2][1]).max(p[3][1]);
        Self {
            start: [p[0][0], p[0][2]],
            end: [p[2][0], p[2][2]],
            y_top,
            y_bottom,
            group: 1,
            material,
        }
    }

    /// Check if a vertical cylinder of height `h` with feet at `y` overlaps this wall vertically.
    /// Character body spans `y - h` (head) to `y` (feet).
    pub fn overlaps_vertical(&self, y: f32, h: f32) -> bool {
        self.y_top < (y - 10.0) && self.y_bottom > (y - h)
    }
}
