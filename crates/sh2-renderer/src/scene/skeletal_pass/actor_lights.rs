//! Per-actor night-mode `Other` / `OtherOther` lighting helpers extracted from `helpers.rs`
//! (`SLUS_202.28` `sh2gfw_set_OtherLIGHT` `0x00130710`, `sh2gfw_set_OtherOtherLIGHT` `0x001303b0`,
//! `Programed_Light_Set` `0x0028eaf0:465-481`; `sh2pc.exe` `FUN_00508a40` `0x00508a40`,
//! `FUN_005087a0` `0x005087a0`).

use crate::light::character_pool::CharacterLightFrameContext;
use crate::light::jms_spot::{ITEM_0516_PARALLEL_COLOR, ITEM_0516_PARALLEL_DIR};
use crate::light::{
    CharacterLightPool, SpotlightUniforms, PS2_DEFAULT_FLASHLIGHT_FAR_MM,
    PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
};

use super::helpers::CharacterLightActorKind;

/// Applies 1:1 night-mode lighting (`DAT_002ada80 == 2`) for non-James actors (`0x0516` `mne.mdl`
/// and all `Other` / `OtherOther` NPCs, enemies, and props).
///
/// Exact decomp rules (`SLUS_202.28` `0x00130710:793-851` / `0x001303b0:671-730`, `sh2pc.exe`
/// `FUN_00508a40:5768-5843` / `FUN_005087a0:5647-5705`):
/// - `0x0516` (`mne.mdl`) with `!has_flashlight` controls **only** `LightSetParallel(1)`
///   (`ITEM_0516_PARALLEL_DIR` `(0, -0.1788, -0.9839)` color `(1, 1, 1)`).
/// - Slot 0 spotlight is shared identically by **all** `Other` / `OtherOther` actors (including
///   `0x0516`): `LightSetSpot(0, ...)` runs iff `gun_active || (spot_on && fake_spot_num >= 0)`
///   or `demo_spot.is_some()`; otherwise `LightDelete(0)`.
/// - When `ctx.bg_spot.is_some()` at night (`sh2gde_CheckSpot_JmsOrBG() == 0`), `Programed_Light_Set`
///   (`SLUS_202.28` `0x0028eaf0:465-481`, `sh2_JmsSpot_Man.c`) forces `DAT_0037b512 = 1`
///   (`spot_on = true`), so `bg_spot` fills Slot 0 iff `ctx.fake_spot_num >= 0`.
pub(super) fn apply_night_other_actor_lights(
    scratch_pool: &mut CharacterLightPool,
    ctx: &CharacterLightFrameContext,
    base_uniforms: &SpotlightUniforms,
    actor_kind: CharacterLightActorKind,
    gun_active: bool,
    gun_rgb: glam::Vec3,
) {
    let is_uncollected_0516 =
        actor_kind == CharacterLightActorKind::UncollectedFlashlightProp && !ctx.has_flashlight;
    if is_uncollected_0516 {
        scratch_pool.set_parallel(
            1,
            glam::Vec3::from_array(ITEM_0516_PARALLEL_DIR),
            glam::Vec3::from_array(ITEM_0516_PARALLEL_COLOR),
        );
    } else {
        scratch_pool.delete(1);
    }

    if let Some(bg) = ctx.bg_spot {
        // `Programed_Light_Set` (`0x0028eaf0:465-481`) forces `spot_on = 1` for night BG-spot
        // rooms, so `sh2gfw_set_OtherLIGHT` (`0x00130710:837-851`) sets Slot 0 from `bg_spot`
        // iff `fake_spot_num >= 0` (`Check_NowSpotFakeOrJms() >= 0`), else `demo_spot` or delete.
        if ctx.fake_spot_num >= 0 {
            scratch_pool.set_spot(
                0,
                bg.position,
                bg.direction,
                bg.color,
                bg.outer_cos,
                (bg.near_mm, bg.far_mm),
            );
        } else if let Some(demo) = ctx.demo_spot {
            scratch_pool.set_spot(
                0,
                demo.position,
                demo.direction,
                demo.color,
                demo.outer_cos,
                (demo.near_mm, demo.far_mm),
            );
        } else {
            scratch_pool.delete(0);
        }
    } else if let Some(fl) = ctx.james_flashlight {
        if gun_active || ctx.fake_spot_num >= 0 {
            let col = fl.color
                + if gun_active {
                    gun_rgb
                } else {
                    glam::Vec3::ZERO
                };
            scratch_pool.set_spot(
                0,
                fl.position,
                fl.direction,
                col,
                fl.outer_cos,
                (fl.near_mm, fl.far_mm),
            );
        } else if let Some(demo) = ctx.demo_spot {
            scratch_pool.set_spot(
                0,
                demo.position,
                demo.direction,
                demo.color,
                demo.outer_cos,
                (demo.near_mm, demo.far_mm),
            );
        } else {
            scratch_pool.delete(0);
        }
    } else if gun_active {
        let pos = glam::Vec3::new(
            base_uniforms.position[0],
            base_uniforms.position[1],
            base_uniforms.position[2],
        );
        let dir = glam::Vec3::new(
            base_uniforms.direction_inner[0],
            base_uniforms.direction_inner[1],
            base_uniforms.direction_inner[2],
        )
        .normalize_or(glam::Vec3::Z);
        scratch_pool.set_spot(
            0,
            pos,
            dir,
            gun_rgb,
            base_uniforms.color_outer[3],
            (
                PS2_DEFAULT_FLASHLIGHT_NEAR_MM,
                base_uniforms.fill_and_range[1].max(PS2_DEFAULT_FLASHLIGHT_FAR_MM),
            ),
        );
    } else if let Some(demo) = ctx.demo_spot {
        scratch_pool.set_spot(
            0,
            demo.position,
            demo.direction,
            demo.color,
            demo.outer_cos,
            (demo.near_mm, demo.far_mm),
        );
    } else {
        scratch_pool.delete(0);
    }
}
