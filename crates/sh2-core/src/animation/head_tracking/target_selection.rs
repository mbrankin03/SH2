//! Look/battle candidate filtering, sorting, and line-of-sight selection (`SLUS_202.28`
//! `shBattleCheckTargetMyArea` `0x00123b20`, `shBattleCheckTargetChara` `0x00123f70`,
//! `shBattleGetTargetChara` `0x00124660`; `sh2pc.exe` `FUN_005424a0` / `FUN_005426b0` /
//! `FUN_00542c10`, and `Patches/TeddyBearLookFix.cpp` `0x00542769`).

use glam::Vec3;

use super::search_area::PlayerSearchArea;
use crate::events::{
    act1_should_james_look_at_prop, Act1VanillaFixesConfig, EventFlags, ACT1_PROP_KIND_TEDDY_BEAR,
};

/// Minimum vertical delta (`-600.0` mm) relative to `player_eye_pos.y` (`*(player + 0xa4)`) for
/// `0x700` item/prop look targets (`SLUS_202.28` `shBattleCheckTargetMyArea` `0x00123b20` /
/// `sh2pc.exe` `FUN_005424a0` `0x005424a0`).
pub const LOOK_ITEM_MIN_DY_MM: f32 = -600.0;
/// Maximum vertical delta (`+1000.0` mm) relative to `player_eye_pos.y` (`*(player + 0xa4)`) for
/// `0x700` item/prop look targets (`SLUS_202.28` `shBattleCheckTargetMyArea` `0x00123b20` /
/// `sh2pc.exe` `FUN_005424a0` `0x005424a0`).
pub const LOOK_ITEM_MAX_DY_MM: f32 = 1000.0;
/// Maximum number of look/battle targets collected per frame (`_rest_tgt = 0x14` = `20`,
/// `SLUS_202.28` `shBattleCheckTargetChara` `0x00123f70` / `sh2pc.exe` `FUN_005426b0` `0x005426b0`).
pub const MAX_LOOK_TARGET_CANDIDATES: usize = 0x14;

/// Bottom vertical offset (`-50.0` mm) of the player hit column relative to feet `*(player + 0x24)`
/// (`SLUS_202.28` `PlayerSetColumn_CloseToTarget` `0x00108010`, `Chacter/m3_play.c:1115`:
/// `_DAT_003c81b4 = *(float *)(_sh2jms + 0x24) + -50.0`; `sh2pc.exe` `0x0052f550`).
pub const PLAYER_HIT_COLUMN_BOTTOM_Y_OFFSET_MM: f32 = -50.0;
/// Top vertical offset (`-850.0` mm) of the player hit column relative to feet `*(player + 0x24)`
/// (`SLUS_202.28` `PlayerSetColumn_CloseToTarget` `0x00108010`, `Chacter/m3_play.c:1121`:
/// `_DAT_003c81c4 = *(float *)(_sh2jms + 0x24) + -850.0`; `sh2pc.exe` `0x0052f550`).
pub const PLAYER_HIT_COLUMN_TOP_Y_OFFSET_MM: f32 = -850.0;
/// Vertical offset (`-450.0` mm) of the player hit-column midpoint `*(player + 0xa8)` (PS2) /
/// `*(player + 0xa4)` (PC) relative to feet Y (`SLUS_202.28` `PlayerSetHitColumn` `0x00108260`,
/// `Chacter/m3_play.c:1173`: `(_DAT_003c81b4 + _DAT_003c81c4) * 0.5`; `sh2pc.exe` `FUN_0052d560`
/// `0x0052d560`).
pub const PLAYER_BODY_CENTER_Y_OFFSET_MM: f32 =
    (PLAYER_HIT_COLUMN_BOTTOM_Y_OFFSET_MM + PLAYER_HIT_COLUMN_TOP_Y_OFFSET_MM) * 0.5;

/// Classification of a candidate look target (`kind >> 8` in `sh2pc.exe` `FUN_005426b0` `0x005426b0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LookTargetKind {
    /// Friendly NPC (e.g., Maria, `kind >> 8 == 1`).
    Npc,
    /// Hostile creature (`kind >> 8 == 2`, requires active/visible flag `0x400`).
    Enemy,
    /// Pickup item or interactive prop (`kind >> 8 == 7`, e.g. `0x0727` `i_bear`).
    ItemOrProp,
    /// Interactive door / passage trigger.
    Door,
}

/// Candidate world-space look target evaluated by [`select_head_look_target`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LookTargetCandidate {
    /// Target classification (`Npc`, `Enemy`, `ItemOrProp`, `Door`).
    pub kind: LookTargetKind,
    /// Raw 16-bit `kind` ID (`0x0727` for `i_bear` teddy bear in Brookhaven 2F locker room).
    pub prop_kind: i16,
    /// World-space target position in SH2 mm (`+Y` down).
    pub position: Vec3,
    /// Whether this candidate is currently the locked combat/aim target (`_DAT_003c83c4`).
    pub is_combat_target: bool,
    /// Whether this candidate is active/visible (`(flags & 0x400) != 0` for enemies).
    pub is_active: bool,
}

/// Player spatial pose and active search-area spheres for [`select_head_look_target_with_los`]
/// (`SLUS_202.28` `shBattleCheckTargetChara` `0x00123f70`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PlayerLookContext {
    /// Player world feet position in SH2 mm (`*(player + 0x20..0x28)`).
    pub position: Vec3,
    /// Player world eye position in SH2 mm (`*(player + 0xa4)`, used for `look_center.y`,
    /// item `dy` band, and `clCheckHitEyes` ray origin).
    pub eye_position: Vec3,
    /// Player hit-column body midpoint Y in SH2 mm (`*(player + 0xa8)` in `SLUS_202.28`
    /// `PlayerSetHitColumn` `0x00108260` `Chacter/m3_play.c:1173`, used for `feel_center.y` in
    /// `shBattleCheckTargetChara` `0x00123f70` `Chacter/sh_character_status.c:181`).
    pub body_center_y_mm: f32,
    /// Player facing yaw in radians (`*(player + 0x34)`, `0` = `+Z`).
    pub yaw_rad: f32,
    /// Active look & feel sphere parameters (`PlayerSetSearchArea` `0x00108390` / `FUN_0052f670`).
    pub search_area: PlayerSearchArea,
}

impl PlayerLookContext {
    /// Computes the exact PS2/PC player hit-column midpoint `*(player + 0xa8)` from world feet Y
    /// (`SLUS_202.28` `PlayerSetColumn_CloseToTarget` `0x00108010` + `PlayerSetHitColumn`
    /// `0x00108260`, `Chacter/m3_play.c:1115,1121,1173`: `((y - 50.0) + (y - 850.0)) * 0.5`).
    #[must_use]
    pub const fn body_center_y_from_feet(feet_y_mm: f32) -> f32 {
        feet_y_mm + PLAYER_BODY_CENTER_Y_OFFSET_MM
    }
}

/// Selects the highest-priority visible look target from `candidates` using exact PS2/PC
/// forward-offset look & feel spheres (`SLUS_202.28` `PlayerSetSearchArea` `0x00108390`,
/// `shBattleCheckTargetMyArea` `0x00123b20`, `shBattleCheckTargetChara` `0x00123f70`,
/// `shBattleGetTargetChara` `0x00124660`; `sh2pc.exe` `FUN_005424a0` / `FUN_005426b0` /
/// `FUN_00542c10` + `Patches/TeddyBearLookFix.cpp` `0x00542769`).
///
/// - Look sphere center: `ctx.position.xz + forward * look_offset_mm`, `y = ctx.eye_position.y`
///   (`*(player + 0xa4)`, `sh_character_status.c:175-178`).
/// - Feel sphere center: `ctx.position.xz + forward * feel_offset_mm`, `y = ctx.body_center_y_mm`
///   (`*(player + 0xa8)`, `sh_character_status.c:180-183`).
/// - `ItemOrProp` / `Door` targets require `ctx.search_area.light_on` (`(*(player + 4) & 0x200) != 0`)
///   and `cand.position.y - ctx.eye_position.y` within `[-600.0, +1000.0]` mm.
/// - `Npc` targets (`kind >> 8 == 1`) only accept the forward look sphere (`feel` cleared).
/// - Up to [`MAX_LOOK_TARGET_CANDIDATES`] (`0x14`) accepted candidates are sorted by Euclidean
///   distance from `ctx.position` (with `is_combat_target` prioritized first per `_DAT_003c83c4`),
///   then filtered by `has_line_of_sight(ctx.eye_position, cand.position)` (`clCheckHitEyes`
///   `0x00138ea0`, `EyeRayMode::Thru`) so occluded targets behind walls/fences are skipped.
#[must_use]
pub fn select_head_look_target_with_los<F>(
    ctx: PlayerLookContext,
    candidates: &[LookTargetCandidate],
    flags: &EventFlags,
    enable_sh2ee_world_fixes: bool,
    mut has_line_of_sight: F,
) -> Option<LookTargetCandidate>
where
    F: FnMut(Vec3, Vec3) -> bool,
{
    let fixes = if enable_sh2ee_world_fixes {
        Act1VanillaFixesConfig::enhanced()
    } else {
        Act1VanillaFixesConfig::vanilla_ps2()
    };

    let (sin_y, cos_y) = ctx.yaw_rad.sin_cos();
    let look_center = Vec3::new(
        ctx.position.x + ctx.search_area.look_offset_mm * sin_y,
        ctx.eye_position.y,
        ctx.position.z + ctx.search_area.look_offset_mm * cos_y,
    );
    let feel_center = Vec3::new(
        ctx.position.x + ctx.search_area.feel_offset_mm * sin_y,
        ctx.body_center_y_mm,
        ctx.position.z + ctx.search_area.feel_offset_mm * cos_y,
    );
    let look_r_sq = ctx.search_area.look_radius_mm * ctx.search_area.look_radius_mm;
    let feel_r_sq = ctx.search_area.feel_radius_mm * ctx.search_area.feel_radius_mm;

    let mut accepted: [(f32, LookTargetCandidate); MAX_LOOK_TARGET_CANDIDATES] = [(
        f32::INFINITY,
        LookTargetCandidate {
            kind: LookTargetKind::ItemOrProp,
            prop_kind: 0,
            position: Vec3::ZERO,
            is_combat_target: false,
            is_active: false,
        },
    );
        MAX_LOOK_TARGET_CANDIDATES];
    let mut count = 0usize;

    for &cand in candidates {
        if count >= MAX_LOOK_TARGET_CANDIDATES {
            break;
        }
        if !cand.is_active {
            continue;
        }
        if cand.prop_kind == ACT1_PROP_KIND_TEDDY_BEAR
            && !act1_should_james_look_at_prop(cand.prop_kind, flags, fixes)
        {
            continue;
        }

        let in_look = look_center.distance_squared(cand.position) <= look_r_sq;
        let in_feel = feel_center.distance_squared(cand.position) <= feel_r_sq;

        let in_area = match cand.kind {
            LookTargetKind::Npc => in_look,
            LookTargetKind::Enemy => in_look || in_feel,
            LookTargetKind::ItemOrProp | LookTargetKind::Door => {
                if !ctx.search_area.light_on {
                    false
                } else {
                    let dy = cand.position.y - ctx.eye_position.y;
                    (LOOK_ITEM_MIN_DY_MM..=LOOK_ITEM_MAX_DY_MM).contains(&dy)
                        && (in_look || in_feel)
                }
            }
        };
        if !in_area {
            continue;
        }

        let dist_sq = cand.position.distance_squared(ctx.position);
        accepted[count] = (dist_sq, cand);
        count += 1;
    }

    let slice = &mut accepted[..count];
    slice.sort_by(|(da, ca), (db, cb)| {
        cb.is_combat_target
            .cmp(&ca.is_combat_target)
            .then_with(|| da.total_cmp(db))
    });

    slice
        .iter()
        .map(|&(_, cand)| cand)
        .find(|&cand| has_line_of_sight(ctx.eye_position, cand.position))
}

/// Convenience wrapper over [`select_head_look_target_with_los`] with a symmetric `max_radius_mm`
/// search sphere and unconstrained line of sight (for unit tests and callers without a collision
/// world).
#[must_use]
pub fn select_head_look_target(
    player_pos: Vec3,
    candidates: &[LookTargetCandidate],
    max_radius_mm: f32,
    flags: &EventFlags,
    enable_sh2ee_world_fixes: bool,
) -> Option<LookTargetCandidate> {
    let ctx = PlayerLookContext {
        position: player_pos,
        eye_position: player_pos,
        body_center_y_mm: player_pos.y,
        yaw_rad: 0.0,
        search_area: PlayerSearchArea {
            look_offset_mm: 0.0,
            look_radius_mm: max_radius_mm,
            feel_offset_mm: 0.0,
            feel_radius_mm: max_radius_mm,
            light_on: true,
        },
    };
    select_head_look_target_with_los(ctx, candidates, flags, enable_sh2ee_world_fixes, |_, _| {
        true
    })
}
