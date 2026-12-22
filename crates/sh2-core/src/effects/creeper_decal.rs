//! Squashed Creeper (`en_tyu.c`) 2D floor decal (`SLUS_202.28` `Enemy/en_effect.c`:
//! `enEfctSetTYU2D` `0x00150590`, `enEfctMoveTYU2D` `0x00150620`, `enEfctDrawTYU2D` `0x00150630`,
//! `enEfctSetTYU2DTex` `0x00150b10`) (`SH2-398`).
//!
//! When a Creeper dies (`enTYUCtrlDead` `0x00166870`, `en_tyu.c:948-952`), the engine spawns a
//! persistent room-scoped 2D quad at `(pos.x, pos.y - 10.0, pos.z)` mm with half-extent `±75.0` mm
//! in local XZ, rotated by `Z -> X -> Y` (`shRotMatrixZ`, `shRotMatrixX`, `shRotMatrixY`), textured
//! with `_TextureInfomeation_Table[0x13]` (`data/pic/effect/msi00.tbn2`, `sh2pc.exe` `0x00690d88`).

use glam::Vec3;

/// Vertical lift in PS2 mm applied by `enEfctSetTYU2D` (`SLUS_202.28` `0x00150590:1199`:
/// `*(float *)(iVar1 + 0x24) = *(float *)(iVar1 + 0x24) - 10.0`) to prevent floor Z-fighting
/// in PS2 `-Y`-up world space.
pub const SQUASHED_CREEPER_Y_OFFSET_MM: f32 = -10.0;

/// Half-extent in PS2 mm for the squashed Creeper XZ quad (`enEfctDrawTYU2D` `SLUS_202.28`
/// `0x00150630:1299-1300`: `fStack_100 = -75.0; fStack_f8 = 75.0;`).
pub const SQUASHED_CREEPER_HALF_EXTENT_MM: f32 = 75.0;

/// `_TextureInfomeation_Table` index passed to `HH_Effect_Object_Texture_GS_Register_Tex0_Get(0x13, 0)`
/// by `enEfctSetTYU2DTex` (`SLUS_202.28` `0x00150b10:1484`).
pub const SQUASHED_CREEPER_TEX_INDEX: u32 = 0x13;

/// Retail texture path for squashed Creeper 2D decals (`sh2pc.exe` `0x00690d88`).
pub const SQUASHED_CREEPER_TEX_PATH: &str = "pic/effect/msi00.tbn2";

/// Fallback retail texture path (`sh2pc.exe` `0x00693014`).
pub const SQUASHED_CREEPER_TEX_FALLBACK_PATH: &str = "etc/effect/msi00.tbn2";

/// Maximum simultaneous squashed Creeper decals retained per room (cleared on room transition
/// by `enEfctClear` `SLUS_202.28` `0x0014e6c0`).
pub const MAX_SQUASHED_CREEPER_DECALS: usize = 64;

/// A single persistent squashed Creeper 2D floor decal (`enEfctSetTYU2D` `0x00150590`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SquashedCreeperDecal {
    /// World-space center `(x, y, z)` in PS2 mm (already offset by [`SQUASHED_CREEPER_Y_OFFSET_MM`]).
    pub pos_mm: Vec3,
    /// Euler rotation `(rx, ry, rz)` in radians (`param_2[0..3]` at `0x00150590:1200-1206`).
    pub rot_rad: Vec3,
}

impl SquashedCreeperDecal {
    /// Evaluates the PS2 vertex RGBA color in `[0.0, 1.0]` matching `enEfctDrawTYU2D`
    /// (`SLUS_202.28` `0x00150630:1321-1346`):
    /// `rgb_u8 = clamp((ambient * 2.0 + spotlight_rgb * spotlight_ratio) * 64.0, 0.0, 255.0)`,
    /// alpha = `0x80` (`1.0`).
    #[must_use]
    pub fn eval_lit_rgba(
        ambient_rgb: [f32; 3],
        spotlight_rgb: [f32; 3],
        spotlight_ratio: f32,
    ) -> [f32; 4] {
        let ratio = spotlight_ratio.clamp(0.0, 1.0);
        let r =
            ((ambient_rgb[0] * 2.0 + spotlight_rgb[0] * ratio) * 64.0).clamp(0.0, 255.0) / 255.0;
        let g =
            ((ambient_rgb[1] * 2.0 + spotlight_rgb[1] * ratio) * 64.0).clamp(0.0, 255.0) / 255.0;
        let b =
            ((ambient_rgb[2] * 2.0 + spotlight_rgb[2] * ratio) * 64.0).clamp(0.0, 255.0) / 255.0;
        [r, g, b, 1.0]
    }
}

/// Room-scoped container for squashed Creeper 2D decals (`enEfctSetTYU2D` `0x00150590`,
/// `enEfctClear` `0x0014e6c0`).
#[derive(Debug, Clone, Default)]
pub struct SquashedCreeperDecalSystem {
    pub decals: Vec<SquashedCreeperDecal>,
}

impl SquashedCreeperDecalSystem {
    /// Spawns a squashed Creeper 2D decal (`enEfctSetTYU2D` `0x00150590`), applying the exact
    /// `-10.0` mm vertical floor-clearance offset.
    pub fn spawn(&mut self, world_pos_mm: Vec3, rot_rad: Vec3) {
        if self.decals.len() >= MAX_SQUASHED_CREEPER_DECALS {
            self.decals.remove(0);
        }
        self.decals.push(SquashedCreeperDecal {
            pos_mm: Vec3::new(
                world_pos_mm.x,
                world_pos_mm.y + SQUASHED_CREEPER_Y_OFFSET_MM,
                world_pos_mm.z,
            ),
            rot_rad,
        });
    }

    /// Clears all decals on room transition (`enEfctClear` `0x0014e6c0`).
    pub fn clear(&mut self) {
        self.decals.clear();
    }

    /// Returns `true` when no squashed Creeper decals are active.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.decals.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spawn_applies_ps2_10mm_floor_offset_and_clears() {
        let mut sys = SquashedCreeperDecalSystem::default();
        assert!(sys.is_empty());
        sys.spawn(Vec3::new(1000.0, 0.0, -500.0), Vec3::new(0.0, 1.25, 0.0));
        assert_eq!(sys.decals.len(), 1);
        assert_eq!(sys.decals[0].pos_mm, Vec3::new(1000.0, -10.0, -500.0));
        assert_eq!(sys.decals[0].rot_rad, Vec3::new(0.0, 1.25, 0.0));
        sys.clear();
        assert!(sys.is_empty());
    }

    #[test]
    fn lit_rgba_matches_en_efct_draw_tyu2d_formula() {
        // ambient = 0.5 -> 0.5 * 2.0 * 64.0 = 64.0 -> 64/255
        let rgba = SquashedCreeperDecal::eval_lit_rgba([0.5, 0.5, 0.5], [1.0, 1.0, 1.0], 0.0);
        assert!((rgba[0] - 64.0 / 255.0).abs() < 1e-6);
        assert!((rgba[3] - 1.0).abs() < 1e-6);
        // With full spotlight (1.0): (1.0 + 1.0) * 64.0 = 128.0 -> 128/255
        let lit = SquashedCreeperDecal::eval_lit_rgba([0.5, 0.5, 0.5], [1.0, 1.0, 1.0], 1.0);
        assert!((lit[0] - 128.0 / 255.0).abs() < 1e-6);
    }
}
