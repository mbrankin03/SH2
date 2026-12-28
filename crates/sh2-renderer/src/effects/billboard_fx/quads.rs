//! GPU instance quad builders for `SH2-100` / `SH2-102` billboard & oriented-quad effects.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Vec3};
use sh2_core::ai::creatures::insects::{
    insect_uv_quadrant, AmbientFlyController, RoomInsectController, INSECT_BILLBOARD_SIZE_MM,
};
use sh2_core::effects::{
    eval_glass_piece_rgba, BrokenGlassParticle, FlameParticle, GlassPieceShape, GlassShard,
    ImpactSpark, RainDrop, SmokeParticle, WaterPoolRipple, FLAME_UV_QUADRANTS,
    GLASS_PIECE_HALF_SIZE_MM, RAIN_STREAK_LEN_MM, SMOKE_00_UV_RECTS, WATER_POOL_UV_GRID,
};

/// Instanced 3D billboard / oriented-quad record for [`super::BillboardFxPipeline`] (`80` bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct GpuFxQuad {
    /// World-space center `(x, y, z)` in PS2 mm and mode in `w`:
    /// `0.0` = camera-facing billboard (`basis_x.xy` = `[half_w, half_h]`),
    /// `1.0` = explicit 3D oriented quad (`basis_x.xyz` = right * half_w, `basis_y.xyz` = up * half_h).
    pub pos_mode: [f32; 4],
    /// Billboard half-extents `[half_w, half_h, 0, 0]` (mode 0) or world right vector (mode 1).
    pub basis_x: [f32; 4],
    /// Unused (mode 0) or world up vector (mode 1).
    pub basis_y: [f32; 4],
    /// Sub-atlas UV rect `[u_min, v_min, u_max, v_max]`.
    pub uv_rect: [f32; 4],
    /// Linear RGBA color & opacity `[r, g, b, a]` in `[0.0, 1.0]`.
    pub color_alpha: [f32; 4],
}

impl GpuFxQuad {
    /// Converts a [`FlameParticle`] (`hh_class_flame_00..03.c`) into an additive billboard quad.
    #[must_use]
    pub fn from_flame(origin: Vec3, p: &FlameParticle) -> Self {
        let pos = origin + p.local_pos + p.world_offset;
        Self {
            pos_mode: [pos.x, pos.y, pos.z, 0.0],
            basis_x: [p.scale, p.scale, 0.0, 0.0],
            basis_y: [0.0; 4],
            uv_rect: FLAME_UV_QUADRANTS[usize::from(p.quadrant & 3)],
            color_alpha: [
                (p.rgba[0] / 255.0).clamp(0.0, 1.0),
                (p.rgba[1] / 255.0).clamp(0.0, 1.0),
                (p.rgba[2] / 255.0).clamp(0.0, 1.0),
                (p.rgba[3] / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a `HH_Class_Smoke_00` (`SLUS_202.28` `0x00282a20`, `0x00282ca0`: `ALPHA_1 = 0x8000000044`,
    /// `_square_00_vertex = (-1,-1)..(+1,+1)`, 19-tile `SMOKE_00_UV_RECTS` `0x00379790`) particle
    /// into an alpha-blended `playable0.tbn2` billboard quad.
    #[must_use]
    pub fn from_smoke_00(origin: Vec3, p: &FlameParticle) -> Self {
        let pos = origin + p.local_pos + p.world_offset;
        Self {
            pos_mode: [pos.x, pos.y, pos.z, 0.0],
            basis_x: [p.scale, p.scale, 0.0, 0.0],
            basis_y: [0.0; 4],
            uv_rect: SMOKE_00_UV_RECTS[usize::from(p.quadrant) % SMOKE_00_UV_RECTS.len()],
            color_alpha: [
                (p.rgba[0] / 128.0).clamp(0.0, 1.0),
                (p.rgba[1] / 128.0).clamp(0.0, 1.0),
                (p.rgba[2] / 128.0).clamp(0.0, 1.0),
                (p.rgba[3] / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a [`SmokeParticle`] (`ef_smoke.c`) into an alpha-blended billboard quad.
    #[must_use]
    pub fn from_smoke(p: &SmokeParticle) -> Self {
        Self {
            pos_mode: [p.pos.x, p.pos.y, p.pos.z, 0.0],
            basis_x: [p.size_x * 0.5, p.size_y * 0.5, 0.0, 0.0],
            basis_y: [0.0; 4],
            uv_rect: p.uv_rect,
            color_alpha: [
                (p.rgba[0] / 128.0).clamp(0.0, 1.0),
                (p.rgba[1] / 128.0).clamp(0.0, 1.0),
                (p.rgba[2] / 128.0).clamp(0.0, 1.0),
                (p.rgba[3] / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Builds Team Silent's opaque unlit, unfogged black stairwell pit cover quad for Final Boss
    /// `ru73` (`sh2pc.exe` `0x004413ad..0x0044159d`, `0x007b21c4`: `X = [56350..63650]`,
    /// `Z = [54350..65650]`, `diffuse = 0xff000000`, `D3DRS_CULLMODE = NONE`, `ZWRITE = 0`, `FOG = 0`),
    /// rendered via [`super::FxTextureSlot::SolidWhite`] in `pipeline_alpha`.
    #[must_use]
    pub const fn ru73_black_pit_cover(quad_y_mm: f32) -> Self {
        let [cx, cz] = sh2_core::fog::RU73_BLACK_PIT_QUAD_CENTER_XZ_MM;
        let [hx, hz] = sh2_core::fog::RU73_BLACK_PIT_QUAD_HALF_EXTENT_XZ_MM;
        Self {
            pos_mode: [cx, quad_y_mm, cz, 1.0],
            basis_x: [hx, 0.0, 0.0, 0.0],
            basis_y: [0.0, 0.0, hz, 0.0],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color_alpha: [0.0, 0.0, 0.0, 1.0],
        }
    }

    /// Converts a [`WaterPoolRipple`] (`hh_class_water_pool_00.c`) into a horizontal XZ floor quad.
    #[must_use]
    pub fn from_water_ripple(r: &WaterPoolRipple) -> Self {
        let (s, c) = r.yaw_rad.sin_cos();
        let hw = r.scale_mm[0] * 0.5;
        let hd = r.scale_mm[2] * 0.5;
        Self {
            pos_mode: [r.pos.x, r.pos.y - 4.0, r.pos.z, 1.0],
            basis_x: [c * hw, 0.0, s * hw, 0.0],
            basis_y: [-s * hd, 0.0, c * hd, 0.0],
            uv_rect: WATER_POOL_UV_GRID[usize::from(r.quadrant & 15)],
            color_alpha: [
                (r.rgba[0] / 255.0).clamp(0.0, 1.0),
                (r.rgba[1] / 255.0).clamp(0.0, 1.0),
                (r.rgba[2] / 255.0).clamp(0.0, 1.0),
                (r.rgba[3] / 255.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a [`RainDrop`] (`ef_rain.c`) into a thin vertical streak quad.
    #[must_use]
    pub fn from_rain_drop(d: &RainDrop) -> Self {
        Self {
            pos_mode: [d.pos.x, d.pos.y + RAIN_STREAK_LEN_MM * 0.5, d.pos.z, 0.0],
            basis_x: [2.5, RAIN_STREAK_LEN_MM * 0.5, 0.0, 0.0],
            basis_y: [0.0; 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color_alpha: [0.55, 0.62, 0.72, 0.45],
        }
    }

    /// Converts an [`ImpactSpark`] (`ef_sparks.c`) into an additive spark billboard (`spark.tbn2`).
    #[must_use]
    pub fn from_spark(s: &ImpactSpark) -> Self {
        Self {
            pos_mode: [s.pos.x, s.pos.y, s.pos.z, 0.0],
            basis_x: [s.size_w * 0.5, s.size_h * 0.5, 0.0, 0.0],
            basis_y: [0.0; 4],
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            color_alpha: [
                (s.rgba[0] / 128.0).clamp(0.0, 1.0),
                (s.rgba[1] / 128.0).clamp(0.0, 1.0),
                (s.rgba[2] / 128.0).clamp(0.0, 1.0),
                (s.rgba[3] / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a [`GlassShard`] (`hh_class_glass_piece_00.c` `0x00258be0`) into a tumbling
    /// `±20.0 mm` dual-shape (`XY`/`XZ`) quad (`glas03.tbn2`) shaded by `SpecularRGBA_Calculator`
    /// (`0x002591b0`).
    #[must_use]
    pub fn from_glass_shard_lit(g: &GlassShard, light_dir: Vec3, view_dir: Vec3) -> Self {
        let t = g.age + g.total_spin_time;
        let rx = g.spin_x * t;
        let ry = g.spin_y * t;
        let rot = Mat3::from_rotation_y(ry) * Mat3::from_rotation_x(rx);
        let (local_x, local_y) = match g.shape {
            GlassPieceShape::Xy => (
                Vec3::new(GLASS_PIECE_HALF_SIZE_MM, 0.0, 0.0),
                Vec3::new(0.0, GLASS_PIECE_HALF_SIZE_MM, 0.0),
            ),
            GlassPieceShape::Xz => (
                Vec3::new(GLASS_PIECE_HALF_SIZE_MM, 0.0, 0.0),
                Vec3::new(0.0, 0.0, GLASS_PIECE_HALF_SIZE_MM),
            ),
        };
        let right = rot * local_x;
        let up = rot * local_y;
        let world_normal = (rot * g.shape.local_normal()).normalize_or_zero();
        let rgba = eval_glass_piece_rgba(light_dir, view_dir, world_normal);
        // `HH_Class_Prefix_GlassPiece_00` (`0x00259220`) binds `TEX0` via `sh2gfw_Get_RegTEX0(..., 1)`
        // (`0x0026b000`, `TFX=0 MODULATE`, `TCC=1 RGBA`) and `ALPHA_1 = 0x8000000044` (standard alpha).
        // Under PS2 GS `MODULATE` (`(T * F) >> 7`), neutral-white is `128.0` (`0x80`).
        Self {
            pos_mode: [g.pos.x, g.pos.y, g.pos.z, 1.0],
            basis_x: [right.x, right.y, right.z, 0.0],
            basis_y: [up.x, up.y, up.z, 0.0],
            uv_rect: g.uv_rect,
            color_alpha: [
                (rgba[0] / 128.0).clamp(0.0, 1.0),
                (rgba[1] / 128.0).clamp(0.0, 1.0),
                (rgba[2] / 128.0).clamp(0.0, 1.0),
                (rgba[3] / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a [`GlassShard`] (`hh_class_glass_piece_00.c`) using default overhead lighting.
    #[must_use]
    pub fn from_glass_shard(g: &GlassShard) -> Self {
        Self::from_glass_shard_lit(g, Vec3::new(0.0, -1.0, 0.0), Vec3::new(0.0, 0.0, 1.0))
    }

    /// Converts a [`BrokenGlassParticle`] (`Effect/ef_broken_glass.c` `0x0013a8f0..0x0013bc80`)
    /// into a tumbling 3D shard quad (`glas03.tbn2`) shaded by `CalcLightParam` (`0x0013bac0`,
    /// PS2 GS `MODULATE` neutral-white `0x80 = 128.0`).
    #[must_use]
    pub fn from_broken_glass_particle(p: &BrokenGlassParticle, dir_angle: Vec3) -> Self {
        let dir_rot = Mat3::from_rotation_y(dir_angle.y) * Mat3::from_rotation_x(dir_angle.x);
        let shard_rot = Mat3::from_rotation_z(p.rot_rad.z)
            * Mat3::from_rotation_y(p.rot_rad.y)
            * Mat3::from_rotation_x(p.rot_rad.x);
        let rot = dir_rot * shard_rot;
        let half_w = 0.5 * ((p.local_corners[1][0] - p.local_corners[0][0]).abs());
        let half_h = 0.5 * ((p.local_corners[2][1] - p.local_corners[0][1]).abs());
        let right = rot * Vec3::new(half_w, 0.0, 0.0);
        let up = rot * Vec3::new(0.0, half_h, 0.0);
        Self {
            pos_mode: [p.world_pos.x, p.world_pos.y, p.world_pos.z, 1.0],
            basis_x: [right.x, right.y, right.z, 0.0],
            basis_y: [up.x, up.y, up.z, 0.0],
            uv_rect: p.uv_rect,
            color_alpha: [
                (f32::from(p.rgba_u8[0]) / 128.0).clamp(0.0, 1.0),
                (f32::from(p.rgba_u8[1]) / 128.0).clamp(0.0, 1.0),
                (f32::from(p.rgba_u8[2]) / 128.0).clamp(0.0, 1.0),
                (f32::from(p.rgba_u8[3]) / 128.0).clamp(0.0, 1.0),
            ],
        }
    }

    /// Converts a single PS2/PC insect billboard (`enEfctDrawInsect` `SLUS_202.28 0x0014f440` /
    /// retail PC `sh2pc.exe` `FUN_004a4b80` `0x004a4b80:3159-3207`) into an alpha-blended
    /// `fly1.tbn2` camera-facing quad (`half = 25.0` mm = `50.0` mm total width matching PS2
    /// `enEfctDrawInsect` `enSetSize(0x42480000)`, with retail PC's 1:1 square aspect ratio
    /// instead of PS2's `512x448 -> 4:3` non-square pixel-aspect stretch, neutral `0xffffffff`
    /// modulate color, and upright V orientation for `vs_main` `world_up = -Y`, `SH2-375`).
    /// Shared by both `RoomInsectController` (`en_insect.c`) and `AmbientFlyController` (`en_fly.c`).
    #[must_use]
    pub fn from_insect(world_pos: Vec3, anim_frame: u8) -> Self {
        let half = INSECT_BILLBOARD_SIZE_MM * 0.5;
        let [u0, v0, u1, v1] = insect_uv_quadrant(anim_frame);
        Self {
            pos_mode: [world_pos.x, world_pos.y, world_pos.z, 0.0],
            basis_x: [half, half, 0.0, 0.0],
            basis_y: [0.0; 4],
            // `vs_main` maps `c.y = +1.0` (top of billboard along `world_up = (0,-1,0)`) to
            // `uv_rect.w` and `c.y = -1.0` (bottom) to `uv_rect.y`; swap `v0`/`v1` so the
            // moth's wings (`v0`) stay upright at the top of the quad (`SH2-375`).
            uv_rect: [u0, v1, u1, v0],
            color_alpha: [1.0, 1.0, 1.0, 1.0],
        }
    }

    /// Converts a [`RoomInsectController`] (`en_insect.c`) into its 1:1 PS2 dual billboard pair:
    /// primary insect at `ctrl.position` and orbiting companion at `ctrl.companion_position()`
    /// (`enEfctDrawInsect` `SLUS_202.28 0x0014f440`, lines 662–819).
    #[must_use]
    pub fn from_room_insect_pair(ctrl: &RoomInsectController) -> [Self; 2] {
        [
            Self::from_insect(ctrl.position, ctrl.anim_frame),
            Self::from_insect(ctrl.companion_position(), ctrl.anim_frame),
        ]
    }

    /// Converts a [`RoomInsectController`] into its dual billboard pair linearly interpolated
    /// between the previous and current fixed simulation tick by `alpha ∈ [0, 1]` (`SH2-362`).
    #[must_use]
    pub fn from_room_insect_pair_interpolated(
        ctrl: &RoomInsectController,
        alpha: f32,
    ) -> [Self; 2] {
        let (primary, companion) = ctrl.interpolated_positions(alpha);
        [
            Self::from_insect(primary, ctrl.anim_frame),
            Self::from_insect(companion, ctrl.anim_frame),
        ]
    }

    /// Converts an [`AmbientFlyController`] (`en_fly.c`) into a `fly1.tbn2` billboard quad.
    #[must_use]
    pub fn from_ambient_fly(fly: &AmbientFlyController) -> Self {
        Self::from_insect(fly.position, fly.anim_frame)
    }
}
