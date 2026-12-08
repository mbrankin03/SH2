//! Collision world data structures, surface materials, and player collision configuration.

use crate::collision::character::{
    JAMES_HIT_RADIUS, JAMES_MOVE_RADIUS, PLAYER_BASE_FORWARD_OFFSET, PLAYER_HIT_COL_HEIGHT,
    PLAYER_MOVE_COL_HEIGHT, PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
};
use crate::collision::dynamic::{DynamicFloor, DynamicWall};
use crate::collision::grid::SpatialGrid;
use crate::collision::probes::PLAYER_HEIGHT_RAY_UP_NORMAL;
use crate::collision::solver::CL_COLLECT_CHARA_ITERATIONS;
use sh2_assets::formats::cld::{FloorTriangle, HitPolyColumn, HitPolyPlane, WallSegment};

/// Surface material category extracted from `.cld` / `.sfm` floor collision triangles (`FloorTriangle::material`),
/// driving authentic material-dependent footstep sound selection (`0x54A9A0` / `0x5495C0` -> `0x5147E0` / `sddata.bin`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum SurfaceMaterial {
    /// Asphalt, concrete, and stone surfaces (`.cld` material `0, 12` -> `11001` -> `sddata[147]`).
    #[default]
    Concrete = 0,
    /// Wooden planks, bowling lanes, and floorboards (`.cld` material `7` -> `11005` -> `sddata[151, 95]`).
    Wood = 1,
    /// Metal grating, iron stairs, and boiler plates (`.cld` material `5, 9, 11` -> `11000` / `11006` -> `sddata[146, 143]`).
    Metal = 2,
    /// Carpet, rugs, and padded hotel/apartment hallways (`.cld` material `8` -> `11009` / `11054` -> `sddata[144, 145]`).
    Carpet = 3,
    /// Shallow water puddles, flooded basement, and sewers (`.cld` material `6` -> `11003` -> `sddata[148, 83, 84]`).
    Water = 4,
    /// Forest grass, brush, and foliage trails (`.cld` material `2` -> `11002` -> `sddata[142]`).
    Grass = 5,
    /// Dirt, gravel, loose rubble, and forest/cemetery paths (`.cld` material `1, 3, 4` -> `11004` / `11007` -> `sddata[150, 149]`).
    Gravel = 6,
    /// Viscous blood / broken glass / wet organic surfaces (`.cld` material `10` -> `11008` / `11003` -> `sddata[148, 141]`).
    Blood = 7,
}

impl SurfaceMaterial {
    /// Total number of distinct surface material categories.
    pub const COUNT: usize = 8;

    /// Ordered list of all surface material categories.
    pub const ALL: [Self; Self::COUNT] = [
        Self::Concrete,
        Self::Wood,
        Self::Metal,
        Self::Carpet,
        Self::Water,
        Self::Grass,
        Self::Gravel,
        Self::Blood,
    ];

    /// Maps a [`SurfaceMaterial`] directly from its 0-based index (`0..=7`), used by debug UI and synthetic test pads.
    #[inline]
    pub const fn from_index(idx: u8) -> Self {
        match idx & 0x07 {
            0 => Self::Concrete,
            1 => Self::Wood,
            2 => Self::Metal,
            3 => Self::Carpet,
            4 => Self::Water,
            5 => Self::Grass,
            6 => Self::Gravel,
            _ => Self::Blood,
        }
    }

    /// Maps a raw `.cld` `FloorTriangle::material` attribute (`u32`) to a [`SurfaceMaterial`].
    ///
    /// Matches `sh2pc.exe` `0x54A9A0` / `0x54AFC1` (James) and `0x5495C0` (Maria) switch table (`0..=12`).
    #[inline]
    pub const fn from_cld_material(raw: u32) -> Self {
        if (raw & 0x80) != 0 {
            return Self::from_index((raw & 0x07) as u8);
        }
        match raw & 0x0F {
            0 | 12 => Self::Concrete,
            1 | 3 | 4 => Self::Gravel,
            2 => Self::Grass,
            5 | 9 | 11 => Self::Metal,
            6 => Self::Water,
            7 => Self::Wood,
            8 => Self::Carpet,
            10 => Self::Blood,
            _ => Self::from_index((raw & 0x07) as u8),
        }
    }

    /// Cycles to the next surface material (useful for interactive audio debug testing).
    #[inline]
    pub const fn next(self) -> Self {
        Self::from_index((self as u8).wrapping_add(1))
    }

    /// Human-readable label for debug HUD display.
    #[inline]
    pub const fn label(&self) -> &'static str {
        match self {
            Self::Concrete => "Concrete / Stone",
            Self::Wood => "Wood / Planks",
            Self::Metal => "Metal Grating",
            Self::Carpet => "Carpet / Rug",
            Self::Water => "Water / Puddle",
            Self::Grass => "Grass / Foliage",
            Self::Gravel => "Dirt / Gravel",
            Self::Blood => "Wet / Glass / Blood",
        }
    }
}

/// Result of sampling the walkable floor beneath a character at `(X, Z)`, including height,
/// surface material, and unit floor normal (`SLUS_202.28` `clCheckHitEyesOnlyFloor` `_DAT_003c8140`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FloorSample {
    /// Walkable floor height `Y` in world units (`+Y` points downward).
    pub height_y: f32,
    /// Raw `.cld` floor triangle material attribute (`FloorTriangle::material`).
    pub raw_material: u32,
    /// Classified acoustic surface material for footstep SFX dispatch.
    pub surface: SurfaceMaterial,
    /// Normalized upward (`ny <= 0` in SH2 `+Y`-down space) unit normal of the sampled floor triangle.
    pub normal: glam::Vec3,
}

/// Configuration constants for character collision and kinematics.
///
/// Defaults match `PlayerSetColumn_SetTarget` (`SLUS_202.28` `0x00107d40` / `sh2pc.exe` `0x0052f110`)
/// and `clCollectCharaALL` (`0x00132e20`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CollisionConfig {
    /// Movement collision cylinder radius in world mm (`175.0` James, `150.0` playable Maria).
    pub radius: f32,
    /// Movement collision cylinder height in world mm (`800.0`: `[-50.0 .. -850.0]`).
    pub height: f32,
    /// Movement cylinder bottom Y offset relative to feet (`-50.0` mm).
    pub y_bottom_offset: f32,
    /// Combat hitbox cylinder radius in world mm (`150.0` James, `125.00001` playable Maria).
    pub hit_radius: f32,
    /// Combat hitbox cylinder height in world mm (`900.0`: `[0.0 .. -900.0]`).
    pub hit_height: f32,
    /// Forward cylinder offset along character yaw in world mm (`+25.0` mm).
    pub forward_offset: f32,
    /// Maximum vertical climb/step-up threshold (`250.0` mm, `PlayerSetHeight` `0x00107aa0`).
    pub max_step_up: f32,
    /// Number of interleaved relaxation iterations (`5`, `clCollectCharaALL` `0x00132e20`).
    pub max_iterations: usize,
}

impl Default for CollisionConfig {
    fn default() -> Self {
        Self {
            radius: JAMES_MOVE_RADIUS,
            height: PLAYER_MOVE_COL_HEIGHT,
            y_bottom_offset: PLAYER_MOVE_COL_Y_BOTTOM_OFFSET,
            hit_radius: JAMES_HIT_RADIUS,
            hit_height: PLAYER_HIT_COL_HEIGHT,
            forward_offset: PLAYER_BASE_FORWARD_OFFSET,
            max_step_up: PLAYER_HEIGHT_RAY_UP_NORMAL,
            max_iterations: CL_COLLECT_CHARA_ITERATIONS,
        }
    }
}

/// Individual `.cld` block preserved inside a merged [`CollisionWorld`] so
/// `clGetHitSectListMOVEOutDoor` (`0x00138bc0`) and `clGetHitSectListMOVEInDoor` (`0x00138df0`)
/// evaluate each block's own `header.disable` (`+0x1c`), `(sx, sz)` origin, and 4x4 `SpatialGrid`.
#[derive(Debug, Clone)]
pub struct CollisionSector {
    /// Block origin coordinates `(sx, sz)` in world mm.
    pub origin: [f32; 2],
    /// Header `disable` flag (`+0x1c`). When non-zero, this `.cld` block is skipped.
    pub disable: i32,
    /// Preserved 4x4 spatial acceleration broadphase grid for this `.cld` block.
    pub grid: SpatialGrid,
    /// Start offset into `CollisionWorld::floors`.
    pub floor_offset: usize,
    /// Number of triangles belonging to this sector in `CollisionWorld::floors`.
    pub floor_len: usize,
    /// Start offset into `CollisionWorld::raw_floors`.
    pub raw_floor_offset: usize,
    /// Number of raw floor planes belonging to this sector in `CollisionWorld::raw_floors`.
    pub raw_floor_len: usize,
    /// Start offset into `CollisionWorld::raw_walls`.
    pub raw_wall_offset: usize,
    /// Number of wall planes belonging to this sector in `CollisionWorld::raw_walls`.
    pub raw_wall_len: usize,
    /// Start offset into `CollisionWorld::raw_ceilings`.
    pub raw_ceiling_offset: usize,
    /// Number of ceiling planes belonging to this sector in `CollisionWorld::raw_ceilings`.
    pub raw_ceiling_len: usize,
    /// Start offset into `CollisionWorld::raw_side_walls`.
    pub raw_side_wall_offset: usize,
    /// Number of side-wall planes belonging to this sector in `CollisionWorld::raw_side_walls`.
    pub raw_side_wall_len: usize,
    /// Start offset into `CollisionWorld::columns`.
    pub column_offset: usize,
    /// Number of static BG columns belonging to this sector in `CollisionWorld::columns`.
    pub column_len: usize,
    /// Start offset into `CollisionWorld::walls`.
    pub wall_offset: usize,
    /// Number of derived 2D wall segments belonging to this sector in `CollisionWorld::walls`.
    pub wall_len: usize,
}

/// Static and dynamic collision state representing an active map room or combined streaming sectors.
#[derive(Debug, Clone, Default)]
pub struct CollisionWorld {
    /// Room/block origin coordinates `(sx, sz)` in world mm.
    pub origin: [f32; 2],
    /// Header `disable` flag (`+0x1c`). When non-zero, `clGetHitSectListMOVE` skips this `.cld`.
    pub disable: i32,
    /// Floor triangles for height sampling and stepping.
    pub floors: Vec<FloorTriangle>,
    /// Derived 2D wall segments (for legacy raycast/audio consumers).
    pub walls: Vec<WallSegment>,
    /// Raw `_CL_HITPOLY_PLANE` floors (`fld`, group 0), indexed 1:1 by `grid.floor_cells`.
    pub raw_floors: Vec<HitPolyPlane>,
    /// Raw `_CL_HITPOLY_PLANE` walls (`wld`, group 1), indexed 1:1 by `grid.wall_cells`.
    pub raw_walls: Vec<HitPolyPlane>,
    /// Raw `_CL_HITPOLY_PLANE` ceilings (`ced`, group 2), indexed 1:1 by `grid.ceiling_cells`.
    pub raw_ceilings: Vec<HitPolyPlane>,
    /// Raw `_CL_HITPOLY_PLANE` side walls (`swd`, group 3), indexed 1:1 by `grid.side_wall_cells`.
    pub raw_side_walls: Vec<HitPolyPlane>,
    /// Raw `_CL_HITPOLY_COLUMN` static BG columns (`cld`), indexed 1:1 by `grid.column_cells`.
    pub columns: Vec<HitPolyColumn>,
    /// Extra transient or stage-added wall segments (`s_extra`).
    pub extra_walls: Vec<WallSegment>,
    /// Dynamic stage wall obstacles (`clAddDynamicWall`).
    pub dynamic_walls: Vec<DynamicWall>,
    /// Dynamic stage floor obstacles (`clAddDynamicFloor`).
    pub dynamic_floors: Vec<DynamicFloor>,
    /// Authentic 4x4 spatial acceleration broadphase grid (`clGetHitSectListMOVE`).
    pub grid: SpatialGrid,
    /// Per-`.cld` blocks preserved by [`CollisionWorld::merge`] (`loadBgCLD_GetLoadedDataAddrList`
    /// in `clGetHitSectListMOVEOutDoor` `0x00138bc0`). Empty for single-`.cld` worlds.
    pub sectors: Vec<CollisionSector>,
}

impl CollisionWorld {
    /// Computes the axis-aligned 3D bounding box `(min, max)` in PS2 world mm across all loaded
    /// `.cld` floor, wall, side-wall, and ceiling collision geometry (`SH2-89` optional Photo Mode
    /// room clamp). Returns `None` when no collision geometry is loaded.
    #[must_use]
    pub fn room_bounds_aabb(&self) -> Option<(glam::Vec3, glam::Vec3)> {
        let mut min = glam::Vec3::splat(f32::INFINITY);
        let mut max = glam::Vec3::splat(f32::NEG_INFINITY);
        let mut any = false;

        let mut expand = |p: [f32; 3]| {
            if p[0].is_finite() && p[1].is_finite() && p[2].is_finite() {
                let v = glam::Vec3::from_array(p);
                min = min.min(v);
                max = max.max(v);
                any = true;
            }
        };

        for tri in &self.floors {
            for &v in &tri.v {
                expand(v);
            }
        }
        for plane in self
            .raw_floors
            .iter()
            .chain(self.raw_walls.iter())
            .chain(self.raw_ceilings.iter())
            .chain(self.raw_side_walls.iter())
        {
            for &pt in &plane.p {
                expand([pt[0], pt[1], pt[2]]);
            }
        }

        if any {
            Some((min, max))
        } else {
            None
        }
    }
}
