//! Cutscene & gameplay drop-shadow overrides (`sh2pc.exe` `FUN_005adbc0` `0x005adbc0` and
//! `FUN_005ab660` `0x005ab660`) plus per-character stencil shadow light resolution
//! (`SLUS_202.28` `sh2gfw_Store_ShadowLight` `0x0012f7f0`, `sh2gfw_Get_ShadowLight` `0x0012f980`,
//! `Draw_Jms_Shadow` `0x0012fd00`; `sh2pc.exe` `FUN_00509820` `0x00509820`, `FUN_00509c20`
//! `0x00509c20`) (`SH2-406`).

use glam::Vec3;
use sh2_core::lighting::DrawEnvData;

use super::draw_order::{map_shadow_light_override, ShadowLightOverride};

/// Point-light & BG-spotlight shadow-casting far radius multiplier (`1.2`, `SLUS_202.28`
/// `sh2gfw_Get_ShadowLight` `0x0012f980:379,393`; `sh2pc.exe` `FUN_00509820` `0x00509820:6337,6351`).
pub const SHADOW_LIGHT_FAR_MULTIPLIER: f32 = 1.2;

/// Resolved floor height and overhead light travel direction returned by
/// [`resolve_cutscene_drop_shadow_override`] (`FUN_005adbc0`) and
/// [`resolve_gameplay_drop_shadow_override`] (`FUN_005ab660`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DropShadowOverride {
    /// Overridden floor plane Y in PS2 world mm (Y-down), before subtracting
    /// `PC_DROP_SHADOW_FLOOR_BIAS_MM` (`16.0`) / `DROP_SHADOW_FLOOR_BIAS_MM` (`10.0`).
    pub ground_y_mm: f32,
    /// Normalized light travel direction pointing from overhead light toward the floor (`y > 0`
    /// in PS2 Y-down space; negated from `FUN_005adbc0`/`FUN_005ab660`'s floor-to-light vector).
    pub light_dir: Vec3,
}

/// Evaluates `sh2pc.exe` `FUN_005adbc0` (`0x005adbc0`, `sh2pc_005a0000.c:6361-6458`) cutscene
/// drop-shadow `ground_y` and `light_dir` overrides.
///
/// Notable cases:
/// - `0x58` (`88`, `mry_yarinaoshi_a` in `ru73`), `0x5e` (`94`), `0x60` (`96`): forces
///   `ground_y = -15995.0` and straight-down `light_dir = (0, 1, 0)` (negated `(0, -10000, 0)`),
///   yielding `target_y = -15995.0 - 16.0 = -16011.0` (`FUN_005a7560:2193`) on the rooftop floor
///   instead of floating around Mary's waist.
/// - `3` / `4` (Angela graveyard), `0x15` / `0x16` (Maria `0x106`), `0x48..=0x4b`, `0x5a`,
///   `0x5b` (Mary `0x109`), `0x5c`, `0x69`.
#[must_use]
pub fn resolve_cutscene_drop_shadow_override(
    demo_id: u32,
    chara_id: u16,
    chara_pos_y_mm: f32,
    demo_frame: f32,
    base_ground_y_mm: f32,
    base_light_dir: Vec3,
) -> DropShadowOverride {
    let mut ground_y = base_ground_y_mm;
    let mut light_dir = base_light_dir;

    match demo_id {
        3 => {
            if chara_id == 0x107 {
                ground_y = 2500.0;
            } else if chara_id == 0x103 {
                ground_y = 2480.0;
            }
            // `0x44fa0000 = 2000.0`, `0xc61c4000 = -10000.0` -> negated travel dir `(-2000, 10000, -2000)`
            light_dir = Vec3::new(-2_000.0, 10_000.0, -2_000.0).normalize();
            if demo_frame > 2500.0 {
                if chara_id == 0x107 {
                    ground_y += 20.0;
                } else {
                    ground_y += 10.0;
                }
            }
        }
        4 => {
            if chara_id == 0x107 {
                ground_y = 2480.0;
            } else if chara_id == 0x103 {
                ground_y = 2450.0;
            }
            light_dir = Vec3::new(-2_000.0, 10_000.0, -2_000.0).normalize();
        }
        0x15 | 0x16 => {
            if chara_id == 0x106 {
                ground_y = 2990.0;
            }
        }
        0x48..=0x4b => {
            // `param_3[0] = 0; param_3[2] = 0;` -> straight downward projection
            light_dir = Vec3::Y;
        }
        0x58 | 0x5e | 0x60 => {
            // `mry_yarinaoshi_a` (`0x58`) & rooftop finale cutscenes:
            // `param_3 = (0, -10000, 0)`, `*param_4 = -15995.0`
            ground_y = -15_995.0;
            light_dir = Vec3::Y;
        }
        0x5a => {
            ground_y = if chara_id == 0x104 {
                chara_pos_y_mm + 320.0
            } else {
                chara_pos_y_mm + 520.0
            };
            light_dir = Vec3::Y;
        }
        0x5b => {
            if chara_id == 0x109 {
                // `param_3 = (0, -20000, 0)` (`0xc69c4000`), `*param_4 = -16295.0`
                ground_y = -16_295.0;
                light_dir = Vec3::Y;
            }
        }
        0x5c => {
            // `*param_4 = 3009.0`, `param_3 = (0, -10000, 1000)` (`0x447a0000`) -> travel `(0, 10000, -1000)`
            ground_y = 3009.0;
            light_dir = Vec3::new(0.0, 10_000.0, -1_000.0).normalize();
        }
        0x69 => {
            // `*param_4 = 2005.0`, `param_3 = (0, -10000, 0)` -> travel `(0, 1, 0)`
            ground_y = 2005.0;
            light_dir = Vec3::Y;
        }
        _ => {}
    }

    DropShadowOverride {
        ground_y_mm: ground_y,
        light_dir,
    }
}

/// Evaluates `sh2pc.exe` `FUN_005ab660` (`0x005ab660`, `sh2pc_005a0000.c:4993-5016`) gameplay
/// drop-shadow `ground_y` and `light_dir` overrides.
///
/// - Stage `1`, Rooms `10..=14`, Angela (`0x107`): `ground_y = 2290.0` (`0x450f2000`) when
///   `chara_pos_x > 2000.0`, else `2480.0` (`0x451b0000`).
/// - Stage `3`, Room `7`: `ground_y = 2990.0` (`0x453ae000`).
/// - Stage `0xb` (Prison/Labyrinth), Rooms `0xbd` (`ps189`) / `0xc1` (`ps193`): zeroes light
///   X/Z so drop shadows project straight downward (`(0, 1, 0)`).
#[must_use]
pub fn resolve_gameplay_drop_shadow_override(
    stage_id: i16,
    room_id: i16,
    chara_id: u16,
    chara_pos_x_mm: f32,
    base_ground_y_mm: f32,
    base_light_dir: Vec3,
) -> DropShadowOverride {
    let mut ground_y = base_ground_y_mm;
    let mut light_dir = base_light_dir;

    if stage_id == 1 && matches!(room_id, 10..=14) && chara_id == 0x107 {
        ground_y = if chara_pos_x_mm > 2000.0 {
            f32::from_bits(0x450f_2000) // 2290.0
        } else {
            f32::from_bits(0x451b_0000) // 2480.0
        };
    } else if stage_id == 3 && room_id == 7 {
        ground_y = f32::from_bits(0x453a_e000); // 2990.0
    } else if stage_id == 0xb && matches!(room_id, 0xbd | 0xc1) {
        light_dir = Vec3::Y;
    }

    DropShadowOverride {
        ground_y_mm: ground_y,
        light_dir,
    }
}

/// Inputs to [`resolve_character_shadow_light`].
pub struct CharacterShadowLightInput<'a> {
    /// PS2 stage ID (`packed_map_id >> 16`).
    pub stage_id: i16,
    /// PS2 room ID (`packed_map_id & 0xFFFF`).
    pub room_id: i16,
    /// Character kind ID (`0x100..=0x103` = James, `0x200..=0x2ff` = enemies, etc.).
    pub chara_id: u16,
    /// Character world position in PS2 mm (Y-down).
    pub chara_pos_mm: Vec3,
    /// Active cutscene `DramaDemoNumber` (`0` = gameplay).
    pub demo_id: u32,
    /// Whether `sh2gfw_ShadowControl_Main` selected stencil shadow volumes (`is_dark_room && shadow_dense != 0`).
    pub use_stencil_shadow: bool,
    /// Active room `DrawEnvData` (for `+0x0C` forced light, BG spotlight, and room point lights).
    pub draw_env: Option<&'a DrawEnvData>,
    /// Whether James's chest flashlight (or cutscene spotlight) is switched on.
    pub jms_spot_on: bool,
    /// Whether any spotlight cone (James's flashlight or `.dds` cutscene spotlight) is active.
    pub has_active_spotlight_cone: bool,
    /// Whether the room's `DrawEnvData` BG spotlight (`+0x08 != 0xff`) is currently active.
    pub bg_spot_active: bool,
    /// Active spotlight origin in PS2 mm (valid ONLY when `has_active_spotlight_cone == true`).
    pub spot_light_pos_mm: Vec3,
}

/// Resolved per-character stencil shadow light matching `SLUS_202.28` `sh2gfw_Get_ShadowLight`
/// (`0x0012f980`) + `Draw_Jms_Shadow` (`0x0012fd00`) and `sh2pc.exe` `FUN_00509820` (`0x00509820`)
/// + `FUN_00509c20` (`0x00509c20`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResolvedCharacterShadowLight {
    /// PS2 `sh2shd_Draw_ShadowChar` light type:
    /// - `0`: spotlight (extrude from `light_pos_mm`)
    /// - `3`: James self-parallel shadow (`Draw_Jms_Shadow` `0x0012fd00` when flashlight is on)
    /// - `4`: parallel directional light (extrude along `parallel_light_dir`)
    /// - `5`: room point light / BG spotlight (extrude from `light_pos_mm`)
    /// - `9`: disabled (no active shadow-casting light -> suppress character stencil volume)
    pub caller_shadow_type: i16,
    /// Resolved point/spot light world position in PS2 mm (for types `0` and `5`).
    pub light_pos_mm: Vec3,
    /// Resolved unit parallel light travel direction in PS2 world space (for type `4`).
    pub parallel_light_dir: Option<Vec3>,
    /// Point-light / BG-spotlight far radius in PS2 mm (`param_2[0xe]` in `FUN_005a69f0:1927`),
    /// multiplied by `1.2` (`SHADOW_LIGHT_FAR_MULTIPLIER`) during gameplay point-light extrusion.
    pub point_light_far_mm: Option<f32>,
    /// `true` when `light_pos_mm` originated from a genuine room point light, BG spotlight, or
    /// map-level spotlight override (never James's own chest pocket), matching `SLUS_202.28`
    /// `sh2gfw_set_JmsLIGHT` (`0x00130050:572`) calling `LightDelete(0)` before `Store_ShadowLight`.
    pub has_valid_point_light: bool,
}

/// Resolves the active stencil shadow-casting light for a character, enforcing `SLUS_202.28`
/// `sh2gfw_Exec_Character_Draw` (`0x0012e800:362-369`), `sh2gfw_Get_ShadowLight` (`0x0012f980`),
/// `Draw_Jms_Shadow` (`0x0012fd00:464-496`), and `sh2pc.exe` `FUN_00509820` (`0x00509820`) /
/// `FUN_00509c20` (`0x00509c20`).
///
/// Guarantees that when James's flashlight is OFF in a dark room with no forced `+0x0C` light,
/// no BG spotlight, no map override, and no in-range room point light (e.g. `hp37`), characters
/// resolve to `caller_shadow_type = 9` (disabled) rather than extruding bogus shadows from an
/// OFF `spot_uniforms.position`.
#[must_use]
pub fn resolve_character_shadow_light(
    input: &CharacterShadowLightInput<'_>,
) -> ResolvedCharacterShadowLight {
    let disabled = ResolvedCharacterShadowLight {
        caller_shadow_type: 9,
        light_pos_mm: Vec3::ZERO,
        parallel_light_dir: None,
        point_light_far_mm: None,
        has_valid_point_light: false,
    };

    // Daytime rooms (`!is_dark_room`) or `shadow_dense == 0` rooms (`ps189`/`ps193`) use
    // `drop_shadow_main` only (`sh2gfw_ShadowControl_Main` `0x00176ac0:19-35`); never stencil.
    if !input.use_stencil_shadow {
        return disabled;
    }

    let is_james = (0x100..=0x103).contains(&input.chara_id);

    // 1. Hardcoded map-level shadow light overrides (`stencil_shadow_main` `0x001a6600`):
    //    Stage 0x0c Room 0x5b (parallel type 4) and Stage 9 Room 0x2a w/ flashlight off (spot type 0).
    if let Some(ov) = map_shadow_light_override(
        input.stage_id as u32,
        input.room_id as u32,
        input.jms_spot_on,
    ) {
        return match ov {
            ShadowLightOverride::Parallel {
                light_type,
                direction,
            } => ResolvedCharacterShadowLight {
                caller_shadow_type: light_type as i16,
                light_pos_mm: Vec3::ZERO,
                parallel_light_dir: Some(direction.normalize_or(Vec3::Y)),
                point_light_far_mm: None,
                has_valid_point_light: false,
            },
            ShadowLightOverride::Spotlight {
                light_type,
                position,
                ..
            } => ResolvedCharacterShadowLight {
                caller_shadow_type: if is_james { 5 } else { light_type as i16 },
                light_pos_mm: position,
                parallel_light_dir: None,
                point_light_far_mm: None,
                has_valid_point_light: true,
            },
        };
    }

    // 2. Forced room shadow light (`DrawEnvData +0x0C`, `Get_NowRoomShadowForceLight` `0x00250f40`,
    //    `Check_IgnoreJmsSpot_for_Shadow` `0x00250fc0`, `sh2pc.exe` `FUN_0047b680` / `FUN_0047b6e0`).
    let mut ignore_jms_spot = false;
    if let Some(env) = input.draw_env {
        match env.shadow_force_light_kind() {
            1 => {
                // Forced directional light (`0x01xx`, e.g. `rr71` `0x0101` -> `dir[0] = [0, 0.6, 0.8]`)
                if let Some(idx) = env.shadow_force_light_index() {
                    if let Some(dl) = env.directional_lights.get(idx) {
                        let dir = Vec3::from_array(dl.direction);
                        if dir.length_squared() > 1e-6 {
                            return ResolvedCharacterShadowLight {
                                caller_shadow_type: 4,
                                light_pos_mm: Vec3::ZERO,
                                parallel_light_dir: Some(dir.normalize()),
                                point_light_far_mm: None,
                                has_valid_point_light: false,
                            };
                        }
                    }
                }
            }
            2 => {
                // Forced point light (`0x02xx`, e.g. `hp61` `0x0201` -> `pt[0]`)
                if let Some(idx) = env.shadow_force_light_index() {
                    if let Some(pt) = env.point_lights.get(idx) {
                        if pt.is_active() {
                            return ResolvedCharacterShadowLight {
                                caller_shadow_type: 5,
                                light_pos_mm: Vec3::from_array(pt.position),
                                parallel_light_dir: None,
                                point_light_far_mm: Some(pt.far_dist),
                                has_valid_point_light: true,
                            };
                        }
                    }
                }
            }
            4 => {
                // `Check_IgnoreJmsSpot_for_Shadow` (`0x00250fc0`, e.g. `bw01` `0x0400`)
                ignore_jms_spot = true;
            }
            _ => {}
        }
    }

    // 3. Active BG spotlight (`sh2gde_CheckSpot_JmsOrBG() == 0`, `FUN_00509820:6302-6315`,
    //    `Draw_Jms_Shadow` `0x0012fd00:468-475`: e.g. `ap30` mannequin flashlight, `ru05`, `ru09`).
    if input.bg_spot_active {
        if let Some(bg_spot) = input.draw_env.and_then(|e| e.bg_spotlight) {
            let bg_pos = Vec3::from_array(bg_spot.position);
            let max_dist = bg_spot.far_dist * SHADOW_LIGHT_FAR_MULTIPLIER;
            if max_dist <= 1.0 || (input.chara_pos_mm - bg_pos).length() <= max_dist {
                return ResolvedCharacterShadowLight {
                    caller_shadow_type: 5,
                    light_pos_mm: bg_pos,
                    parallel_light_dir: None,
                    point_light_far_mm: (bg_spot.far_dist > 1.0).then_some(bg_spot.far_dist),
                    has_valid_point_light: true,
                };
            }
        }
    }

    // 4. Cutscene `.dds` spotlight (`demo_id > 0` with active spotlight cone).
    if input.demo_id > 0 && input.has_active_spotlight_cone {
        return ResolvedCharacterShadowLight {
            caller_shadow_type: 0,
            light_pos_mm: input.spot_light_pos_mm,
            parallel_light_dir: None,
            point_light_far_mm: None,
            has_valid_point_light: false,
        };
    }

    // 5. In-range room point lights (`DrawEnvData.active_point_lights()`, `sh2gfw_Store_ShadowLight`
    //    `sVar1 == 2`, `sh2gfw_Get_ShadowLight` `0x0012f980:384-396` `far_dist * 1.2`, e.g. `ru25`
    //    `pt[0] = (-20000, -4000, 22000), far = 6500`).
    let nearest_point_light = input.draw_env.and_then(|env| {
        let mut best: Option<(f32, Vec3, f32)> = None;
        for pt in env.active_point_lights() {
            if !pt.is_active() {
                continue;
            }
            let pos = Vec3::from_array(pt.position);
            let dist = (input.chara_pos_mm - pos).length();
            if dist <= pt.far_dist * SHADOW_LIGHT_FAR_MULTIPLIER
                && best.is_none_or(|(best_d, _, _)| dist < best_d)
            {
                best = Some((dist, pos, pt.far_dist));
            }
        }
        best.map(|(_, pos, far)| (pos, far))
    });

    // 6. Active James flashlight (`jms_spot_on && has_active_spotlight_cone && !ignore_jms_spot`).
    //    - Non-James characters cast from James's flashlight (`type = 0`).
    //    - James casts self-parallel shadow (`Draw_Jms_Shadow` `0x0012fd00:464-485` `uVar6 = 3`).
    //    - `SLUS_202.28` `sh2gfw_set_JmsLIGHT` (`0x00130050:572`) calls `LightDelete(0)` (removing
    //      James's own flashlight) before `Store_ShadowLight` -> `Get_ShadowLight` (`0x0012f980`)
    //      / `sh2pc.exe` `FUN_00509820` (`0x00509820`). Therefore James MUST preserve the nearest
    //      room point light (never `input.spot_light_pos_mm` in his chest pocket!) so room rules
    //      that switch him to `type = 5` (e.g. `ru25` `FUN_005ad010`, `ps01` `FUN_005ac920`)
    //      extrude James and his held rifle (`0x806`) from the room point light (`SH2-445`).
    if input.has_active_spotlight_cone && !ignore_jms_spot {
        if is_james {
            return match nearest_point_light {
                Some((pt_pos, pt_far)) => ResolvedCharacterShadowLight {
                    caller_shadow_type: 3,
                    light_pos_mm: pt_pos,
                    parallel_light_dir: None,
                    point_light_far_mm: Some(pt_far),
                    has_valid_point_light: true,
                },
                None => ResolvedCharacterShadowLight {
                    caller_shadow_type: 3,
                    light_pos_mm: Vec3::ZERO,
                    parallel_light_dir: None,
                    point_light_far_mm: None,
                    has_valid_point_light: false,
                },
            };
        }
        return ResolvedCharacterShadowLight {
            caller_shadow_type: 0,
            light_pos_mm: input.spot_light_pos_mm,
            parallel_light_dir: None,
            point_light_far_mm: None,
            has_valid_point_light: false,
        };
    }

    // 7. Flashlight OFF (or ignored via `+0x0C == 0x0400`): fall back to nearest in-range room
    //    point light (`type = 5`), matching `Draw_Jms_Shadow` `0x0012fd00:481-485` & `FUN_00509820:6320`.
    if let Some((pt_pos, pt_far)) = nearest_point_light {
        return ResolvedCharacterShadowLight {
            caller_shadow_type: 5,
            light_pos_mm: pt_pos,
            parallel_light_dir: None,
            point_light_far_mm: Some(pt_far),
            has_valid_point_light: true,
        };
    }

    // 8. No active shadow light (`sh2gfw_Get_ShadowLight` returns `-1`, `Draw_Jms_Shadow` `uVar6 = 9`).
    disabled
}

/// Applies `SLUS_202.28` `sh2shd_renew_shadow_man` (`0x001a3020:680-780`) / `get_distance_from_light_to_chara`
/// (`0x001a4780`) and retail PC `sh2pc.exe` `FUN_005a69f0` (`0x005a69f0:1835-1960`) per-character
/// spotlight & point-light adjustments in place:
/// - **Spotlight (`shadow_type == 0`)**:
///   - Camera-angle Y-lift: when `spot_cam_angle > 0.0` (and `chara_id != 0x203`), raises light
///     `y -= spot_cam_angle * 400.0` (`0x001a3020:698-700`).
///   - Near-character pullback (`0x001a4780`): during gameplay (`demo_id == 0`) for non-James,
///     non-weapon characters, if horizontal XZ distance `< 250.0` mm, pulls light away by
///     `(250.0 - d)` along normalized XZ `(light - chara)`.
///   - Extrusion clamp (`0x001a3020:712-716`): during gameplay when `spot_cam_angle > 0.5`, clamps
///     `extrude_dist <= cam_to_light_dist * 1.5`.
/// - **Point light (`shadow_type == 5`)**:
///   - During gameplay (`demo_id == 0`): sets `extrude_dist = point_far * 1.2` (when `point_far`
///     is known) and lifts `y -= dist(chara, light) * 0.3`, exempting `ap30` (`stage == 9 && room == 0x1e`)
///     and stage `0x10` (`FUN_005a69f0:1940-1953`).
#[allow(clippy::too_many_arguments)]
pub fn apply_renew_shadow_man_light_adjustments(
    shadow_type: i16,
    chara_id: u16,
    stage_id: i16,
    room_id: i16,
    demo_id: u32,
    chara_pos_mm: Vec3,
    view_pos_mm: Vec3,
    spot_light_dir: Vec3,
    point_light_far_mm: Option<f32>,
    light_pos_mm: &mut Vec3,
    extrude_dist_mm: &mut f32,
) {
    if shadow_type == 0 {
        let spot_cam_angle =
            super::bg_shadow::get_spot_camera_angle(view_pos_mm, *light_pos_mm, spot_light_dir);
        let cam_to_light_dist = (*light_pos_mm - view_pos_mm).length();
        if chara_id != 0x203 && spot_cam_angle > 0.0 && (demo_id == 0 || demo_id == 0x27) {
            light_pos_mm.y -= spot_cam_angle * 400.0;
        }
        let is_james_or_weapon =
            (0x100..=0x103).contains(&chara_id) || (0x800..=0x80a).contains(&chara_id);
        if demo_id == 0 && !is_james_or_weapon {
            let diff_xz = Vec3::new(
                light_pos_mm.x - chara_pos_mm.x,
                0.0,
                light_pos_mm.z - chara_pos_mm.z,
            );
            let dist_xz = diff_xz.length();
            if dist_xz > 1e-4 && dist_xz < 250.0 {
                let pullback = (diff_xz / dist_xz) * (250.0 - dist_xz);
                light_pos_mm.x += pullback.x;
                light_pos_mm.z += pullback.z;
            }
        }
        if demo_id == 0 && spot_cam_angle > 0.5 {
            let max_dist = cam_to_light_dist * 1.5;
            if max_dist < *extrude_dist_mm {
                *extrude_dist_mm = max_dist;
            }
        }
    } else if shadow_type == 5 && demo_id == 0 {
        if let Some(far) = point_light_far_mm.filter(|&f| f > 1.0) {
            *extrude_dist_mm = far * SHADOW_LIGHT_FAR_MULTIPLIER;
        }
        let exempt_y_lift = (stage_id == 9 && room_id == 0x1e) || stage_id == 0x10;
        if !exempt_y_lift {
            let dist = (chara_pos_mm - *light_pos_mm).length();
            light_pos_mm.y -= dist * 0.3;
        }
    }
}

#[cfg(test)]
#[path = "drop_override_tests.rs"]
mod tests;
