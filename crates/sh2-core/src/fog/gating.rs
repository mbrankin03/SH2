//! Game-wide 1:1 PS2/PC fog gating (`BgIsOut` `0x001b0cd0`, `FOG_ROOM` `0x001a0760` /
//! `sh2pc.exe` `FUN_004763c0` `0x004763c0`, `Spack_All_Draw` `0x001a0630`) and per-room
//! `DrawEnvData` fog resolution (`SetupDrawEnvData` `0x00251370`) (`SH2-238`).

use crate::lighting::{lookup_draw_env_for_time, DrawEnvData};

use super::constants::{
    PS2_DAYTIME_DEFAULT_FOG_COLOR_F32, R_APT_E_COURTYARD_ID, R_APT_W_RM_208_209_ID,
    R_FOREST_CEMETERY_ID, R_OBSV_DECK_ID, R_RESTROOM_START_ID, R_TOWN_EAST_ID, R_TOWN_WEST_ID,
};
use super::eval::evaluate_room_fog_with_fixes;
use super::types::{RoomFogContext, RoomFogEvaluation};
use crate::cutscene::{R_FINAL_BOSS_RM_ID, R_HTL_RM_312_ID};

/// Exact packed map IDs `(area_id << 16) | room_no` enabled by `FOG_ROOM` in `SLUS_202.28`
/// (`0x001a0760`, `sh2gfw_drawloop_main.c:396-415`) and retail `sh2pc.exe` `FUN_004763c0`
/// (`0x004763c0`, `sh2pc_00470000.c:4891-4967`, which adds the 8 Born from a Wish `0x10xxxx`
/// Baldwin Mansion fog rooms).
pub const FOG_ROOM_PACKED_MAP_IDS: &[u32] = &[
    0x0005_0001, // ob01 — Observation Deck
    0x0009_0048, // ap72 — Wood Side Apartments Courtyard / Fire Escape
    0x000B_00B9, // ps185 — Meat Locker Corridor (`Fog/fog_blow.c`)
    0x000B_00BD, // ps189 — Eddie Boss Room 1 (`Fog/fog_blow.c`)
    0x000B_00C1, // ps193 — Eddie Boss Room 2 (`Fog/fog_blow.c`)
    0x000C_0029, // rr41 — Lakeview Hotel Garden / Exterior
    0x000C_0047, // rr71 — Lakeview Hotel Pier / Lakefront
    0x000C_005B, // rr91 — Lakeview Hotel Room 312
    0x000D_0035, // ru53 — Otherworld Hotel
    0x000D_0049, // ru73 — Final Boss Arena
    0x000E_0005, // qp05 / Last Stage
    // Born from a Wish (`ma` = area 0x10, `sh2pc.exe` `FUN_004763c0` lines 4935-4960)
    0x0010_000D, // ma13
    0x0010_0015, // ma21
    0x0010_001D, // ma29
    0x0010_0031, // ma49
    0x0010_0035, // ma53
    0x0010_003D, // ma61
    0x0010_0051, // ma81
    0x0010_0055, // ma85
];

/// Parses a stage/room code (e.g. `"ap50"`, `"ob01"`, `"ca12"`, `"ma13"`) into its packed PS2
/// `NowMapId` (`(area_id << 16) | room_no`) matching `RoomName` (`SLUS_202.28` `0x001af0f0`,
/// `Event/stg_name.c:44-101`).
#[must_use]
pub fn packed_map_id_from_stage_code(stage_code: &str) -> Option<u32> {
    let trimmed = stage_code.trim();
    if trimmed.len() < 3 {
        return None;
    }
    let prefix = trimmed.get(..2)?;
    let room_str = trimmed.get(2..)?;
    let room_no: u16 = room_str.parse().ok()?;
    let area_id: u32 = match prefix.to_ascii_lowercase().as_str() {
        "ca" => 0x01,
        "cb" => 0x02,
        "cc" => 0x03,
        "cd" => 0x04,
        "ob" => 0x05,
        "er" => 0x06,
        "bw" => 0x07,
        "th" => 0x08,
        "ap" => 0x09,
        "hp" => 0x0A,
        "ps" => 0x0B,
        "rr" => 0x0C,
        "ru" => 0x0D,
        "qp" => 0x0E,
        "ma" => 0x10,
        _ => return None,
    };
    Some((area_id << 16) | u32::from(room_no))
}

/// Exact 1:1 port of `BgIsOut` (`SLUS_202.28` `0x001b0cd0`, `Event/stg_name.c:1041-1054`):
/// returns `true` only for outdoor streamed map areas `1..=4` (`ca*`, `cb*`, `cc*`, `cd*`, plus
/// legacy checkpoint aliases `wp01`, `tw01`, `tw02`, `tw11`, `tw12`).
#[must_use]
pub fn is_bg_out_stage_code(stage_code: &str) -> bool {
    let lower = stage_code.trim().to_ascii_lowercase();
    if matches!(lower.as_str(), "wp01" | "tw01" | "tw02" | "tw11" | "tw12") {
        return true;
    }
    if let Some(packed) = packed_map_id_from_stage_code(&lower) {
        let area_id = packed >> 16;
        return (1..=4).contains(&area_id);
    }
    lower.starts_with("ca")
        || lower.starts_with("cb")
        || lower.starts_with("cc")
        || lower.starts_with("cd")
}

/// Returns `true` if `packed_map_id` is in the exact `FOG_ROOM` allowlist (`SLUS_202.28`
/// `0x001a0760` + `sh2pc.exe` `FUN_004763c0` `0x004763c0`).
#[must_use]
pub fn is_fog_room_packed_map_id(packed_map_id: u32) -> bool {
    FOG_ROOM_PACKED_MAP_IDS.contains(&packed_map_id)
}

/// Returns `true` if `stage_code` is a `FOG_ROOM` (`SLUS_202.28` `0x001a0760` + `sh2pc.exe`
/// `FUN_004763c0` `0x004763c0`), including the Wood Side Courtyard alias `"ap07"`.
#[must_use]
pub fn is_fog_room_stage_code(stage_code: &str) -> bool {
    let lower = stage_code.trim().to_ascii_lowercase();
    if lower == "ap07" {
        return true;
    }
    packed_map_id_from_stage_code(&lower).is_some_and(is_fog_room_packed_map_id)
}

/// Returns `true` if `stage_code` should render outdoor 3D `.fcl` mist particles and the 2D
/// `fog_view_screen_fog` (`0x0016c1c0`) fullscreen overlay, matching `Spack_All_Draw`
/// (`SLUS_202.28` `0x001a0630`, `sh2gfw_drawloop_main.c:367-381`):
///
/// - Daytime (`!is_dark_room`, `DAT_002ada80 == 1`): `BgIsOut() || FOG_ROOM()`.
/// - Nighttime (`is_dark_room`, `DAT_002ada80 != 1`): `FOG_ROOM()` only.
/// - Excludes Eddie meat-locker rooms (`ps185`, `ps189`, `ps193`, `ed01`, `ed02`), which use
///   `Fog/fog_blow.c` (`FogBlowSystem`) rather than outdoor `.fcl`/`fog_view_screen_fog` mist,
///   and `rr91`/`hp99` (Hotel Room 312 cutscene room, `density == 0.0`).
#[must_use]
pub fn should_enable_outdoor_fog_layers(stage_code: &str, is_dark_room: bool) -> bool {
    let lower = stage_code.trim().to_ascii_lowercase();
    if lower.is_empty()
        || matches!(
            lower.as_str(),
            "ps185" | "ps189" | "ps193" | "ed01" | "ed02" | "rr91" | "hp99"
        )
    {
        return false;
    }
    if is_dark_room {
        is_fog_room_stage_code(&lower)
    } else {
        is_bg_out_stage_code(&lower) || is_fog_room_stage_code(&lower)
    }
}

/// Applies game-wide 1:1 `SetupDrawEnvData` (`SLUS_202.28` `0x00251370`,
/// `GFW/sh2_DrawEnvData.c:344-390`) depth-fog bounds, Day/Night `FOGCOL`, and `Spack_All_Draw`
/// (`0x001a0630`) outdoor-layer gating for any stage/room code across all 58 stages (`SH2-238`).
///
/// When `stage_code` is non-empty:
/// - Always gates `eval.outdoor_layers_enabled` via [`should_enable_outdoor_fog_layers`] (and
///   zeros `eval.particle_count` when disabled) so indoor stages like `ap22`, `ap50`, `hp*`,
///   `ps*`, `rr*`, `ru*`, `bw*`, `th*` never leak 2D/3D outdoor mist.
/// - When `is_generic_room` is `true` (room has no bespoke override in `evaluate_room_fog_with_fixes`)
///   and a retail `draw_env` is available, populates `fog_near_mm`, `fog_far_mm`, `fog_min`,
///   `fog_max`, and Day (`0x46`) vs. Night (`0x00`) `fog_color` directly from
///   [`DrawEnvData::effective_fog_bounds`].
pub fn apply_stage_draw_env_fog(
    eval: &mut RoomFogEvaluation,
    stage_code: &str,
    draw_env: Option<&DrawEnvData>,
    is_dark_room: bool,
    is_generic_room: bool,
) {
    if stage_code.trim().is_empty() {
        return;
    }

    let outdoor_allowed = should_enable_outdoor_fog_layers(stage_code, is_dark_room);
    eval.outdoor_layers_enabled = outdoor_allowed;
    if !outdoor_allowed {
        eval.particle_count = 0;
    }

    if is_generic_room {
        if let Some(env) = draw_env {
            let (fog_far, fog_near, fog_max_u8, fog_min_u8) =
                env.effective_fog_bounds(is_dark_room);
            eval.fog_near_mm = fog_near;
            eval.fog_far_mm = fog_far;
            eval.fog_min = ((255.0 - fog_min_u8) / 255.0).clamp(0.0, 1.0);
            eval.fog_max = ((255.0 - fog_max_u8) / 255.0).clamp(0.0, 1.0);
        }
        eval.fog_color = if is_dark_room {
            [0.0, 0.0, 0.0, 1.0]
        } else {
            [
                PS2_DAYTIME_DEFAULT_FOG_COLOR_F32,
                PS2_DAYTIME_DEFAULT_FOG_COLOR_F32,
                PS2_DAYTIME_DEFAULT_FOG_COLOR_F32,
                1.0,
            ]
        };
    }
}

/// Evaluates game-wide 1:1 PS2/PC room fog for `stage_code` across all 58 stages (`SH2-238`),
/// combining [`evaluate_room_fog_with_fixes`] with retail [`DrawEnvData`] lookup
/// (`SetupDrawEnvData` `0x00251370`) and exact `Spack_All_Draw` (`0x001a0630`) `BgIsOut` /
/// `FOG_ROOM` outdoor-layer gating.
#[must_use]
pub fn evaluate_stage_fog_with_fixes(
    stage_code: &str,
    ctx: &RoomFogContext,
    enable_sh2ee_world_fixes: bool,
) -> RoomFogEvaluation {
    let mut eval = evaluate_room_fog_with_fixes(ctx, enable_sh2ee_world_fixes);
    let trimmed = stage_code.trim();
    if trimmed.is_empty() {
        return eval;
    }

    let draw_env = trimmed
        .get(..2)
        .zip(trimmed.get(2..).and_then(|s| s.parse::<u16>().ok()))
        .and_then(|(prefix, room_no)| {
            lookup_draw_env_for_time(prefix, room_no, ctx.is_night_time_of_day)
        });

    let is_dark_room = if let Some(env) = draw_env {
        env.ambient[0].max(env.ambient[1]).max(env.ambient[2]) < 0.45
    } else if ctx.is_night_time_of_day {
        true
    } else {
        !is_bg_out_stage_code(trimmed)
            && !trimmed.eq_ignore_ascii_case("ob01")
            && !trimmed.eq_ignore_ascii_case("er01")
    };

    let is_nighttime_outdoor = ctx.is_night_time_of_day && is_bg_out_stage_code(trimmed);
    let is_generic_room = is_nighttime_outdoor
        || !matches!(
            ctx.room_id,
            R_OBSV_DECK_ID
                | R_FOREST_CEMETERY_ID
                | R_TOWN_EAST_ID
                | R_TOWN_WEST_ID
                | R_APT_E_COURTYARD_ID
                | R_APT_W_RM_208_209_ID
                | R_FINAL_BOSS_RM_ID
                | R_RESTROOM_START_ID
                | R_HTL_RM_312_ID
        );

    apply_stage_draw_env_fog(&mut eval, trimmed, draw_env, is_dark_room, is_generic_room);
    eval
}
