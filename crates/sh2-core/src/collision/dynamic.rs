//! Transient dynamic stage obstacles (`clAddDynamicWall` / `clAddDynamicFloor`).
//!
//! Stages in Silent Hill 2 register transient dynamic collision polygons:
//! - Moving doors that swing or slide.
//! - Elevators and rising/lowering platforms.
//! - Falling cages and puzzle blocks.
//!
//! These are registered per-stage or per-frame and checked during character movement,
//! weapon hit scans, and camera raycasting.

use sh2_assets::formats::cld::{FloorTriangle, HitPolyPlane, WallSegment};

/// Dynamic stage wall obstacle added by gameplay triggers or puzzle scripts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicWall {
    pub segment: WallSegment,
    /// Exact `_CL_HITPOLY_PLANE` quad preserving original PS2/PC vertex winding, 3D slant,
    /// `material`, and `wall_id` (`clCalcPlaneEquation` `SLUS_202.28` `0x00131590`).
    pub plane: HitPolyPlane,
    pub active: bool,
}

impl DynamicWall {
    /// Construct a dynamic wall segment between two 2D endpoints in world $XZ$.
    ///
    /// Synthesizes a `BTTB`-wound [`HitPolyPlane`] whose normal points right of
    /// `(x0, z0) -> (x1, z1)` in `+Y`-down space. Prefer [`Self::from_ps2_quad`] for
    /// retail `sh2pc.exe` / `SLUS_202.28` `_CL_HITPOLY_PLANE` records.
    pub const fn new(
        x0: f32,
        z0: f32,
        x1: f32,
        z1: f32,
        y_top: f32,
        y_bottom: f32,
        material: u32,
    ) -> Self {
        let segment = WallSegment::new([x0, z0], [x1, z1], y_top, y_bottom, 1, material);
        Self {
            segment,
            plane: HitPolyPlane::from_wall_segment(&segment),
            active: true,
        }
    }

    /// Construct a dynamic wall directly from exact PS2/PC `_CL_HITPOLY_PLANE` quad vertices,
    /// surface `material` (`+0x08`), and interactive `wall_id` (`+0x02`).
    pub fn from_ps2_quad(p: [[f32; 4]; 4], material: u32, wall_id: u16) -> Self {
        Self {
            segment: WallSegment::from_ps2_quad(p, material),
            plane: HitPolyPlane::from_ps2_quad(p, material, wall_id),
            active: true,
        }
    }
}

/// Dynamic stage floor obstacle (e.g. elevator platform, trap door).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicFloor {
    pub triangle: FloorTriangle,
    pub active: bool,
}

impl DynamicFloor {
    /// Construct a dynamic floor triangle.
    pub const fn new(v: [[f32; 3]; 3], material: u32) -> Self {
        Self {
            triangle: FloorTriangle::new(v, material),
            active: true,
        }
    }

    /// Construct a horizontal rectangular dynamic floor quad at height `y`.
    pub fn new_quad(
        x_min: f32,
        x_max: f32,
        z_min: f32,
        z_max: f32,
        y: f32,
        material: u32,
    ) -> (Self, Self) {
        let t1 = FloorTriangle::new(
            [[x_min, y, z_min], [x_max, y, z_min], [x_max, y, z_max]],
            material,
        );
        let t2 = FloorTriangle::new(
            [[x_min, y, z_min], [x_max, y, z_max], [x_min, y, z_max]],
            material,
        );
        (
            Self {
                triangle: t1,
                active: true,
            },
            Self {
                triangle: t2,
                active: true,
            },
        )
    }
}
