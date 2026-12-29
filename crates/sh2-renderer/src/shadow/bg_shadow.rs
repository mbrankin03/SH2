//! Static room & outdoor `.kg2` stencil shadow volume builder (`SH2-397`).
//!
//! Ported 1:1 from `SLUS_202.28`:
//! - `sh2shd/sh2shd_shadow_model.c`: `sh2shd_add_map` (`0x001a2990`),
//!   `sh2shd_exe_shadow` (`0x001a2c10`), `sh2shd_renew_shadow_man` (`0x001a3020`),
//!   `make_bg_reftag_pool_and_kick_packet_for_spot` (`0x001a4270`),
//!   `make_bg_reftag_pool_and_kick_packet_for_parallel` (`0x001a4670`),
//!   `get_spot_camera_angle` (`0x001a4710`).
//! - `sh2shd/sh2shd_outdoor.c`: `sh2shd_make_reftag_pool_outdoor` (`0x001a0be0`),
//!   `sh2shd_make_reftag_pool_outdoor_for_parallel` (`0x001a11d0`),
//!   `sh2shd_add_outdoor_to_kick_packet` (`0x001a1610`),
//!   `sh2shd_renew_outdoor_man` (`0x001a1810`),
//!   `sh2shd_renew_outdoor_man_for_parallel` (`0x001a1a90`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::{KgFile, KgPart};

use super::bg_extrude::{extrude_kg2_part_into, BgPartExtrudeContext, SHADOW_ENV_FLAG_SUPPRESS};
use super::draw_order::{map_shadow_light_override, ShadowLightOverride};
use super::outdoor_parallel::{
    OUTDOOR_STRIP_TYPE3_MIN_EXTRUDE_MM, OUTDOOR_STRIP_TYPE4_MIN_EXTRUDE_MM,
};
use super::shadow_env::{
    sh2shd_get_demo_shadow_env_for_bg_full, sh2shd_get_shadow_env_bg_full_with_flags,
    BgShadowLightOverride, ShadowEnvEntry,
};
use super::shadow_off::ShadowOffWork;
use super::volume::{ShadowVolumeScratch, ShadowVolumeVertex};

/// Maximum simultaneous `.kg2` background shadow maps registered per frame
/// (`SLUS_202.28` `sh2shd_add_map` `0x001a2990:453`: `if (_DAT_011254c0 < 4)`).
pub const MAX_BG_KG2_MAPS: usize = 4;

/// `.kg2` header `header_type` (`sStack_e`) skipped by `sh2shd_add_map`
/// (`SLUS_202.28` `0x001a2990:466`: `if (sStack_e != 7)`).
pub const BG_KG2_SKIP_HEADER_TYPE: u16 = 7;

/// Parallel-light virtual light offset distance in PS2 world mm
/// (`SLUS_202.28` `sh2shd_renew_shadow_man` `0x001a3020:917`: `0x461c4000` = `10000.0`).
pub const BG_PARALLEL_VIRTUAL_LIGHT_DIST_MM: f32 = 10_000.0;

/// Evaluates `get_spot_camera_angle` (`SLUS_202.28` `0x001a4710`, `sh2shd_shadow_model.c:1148-1180`):
/// computes the dot product between the XZ-normalized `(view_pos - light_pos)` vector and
/// `light_dir`.
///
/// In `sh2shd_make_reftag_pool_outdoor` (`0x001a0be0:252`), strip types `7..=10` are included only
/// when `get_spot_camera_angle < 0.0`.
#[must_use]
pub fn get_spot_camera_angle(view_pos_mm: Vec3, light_pos_mm: Vec3, light_dir: Vec3) -> f32 {
    let diff_xz = Vec3::new(
        view_pos_mm.x - light_pos_mm.x,
        0.0,
        view_pos_mm.z - light_pos_mm.z,
    );
    let len = diff_xz.length();
    if len <= 1e-6 {
        return 0.0;
    }
    let norm = diff_xz / len;
    norm.x * light_dir.x + norm.z * light_dir.z
}

/// Evaluates the per-part `.kg2` extrusion distance clamp from `sh2shd_renew_outdoor_man`
/// (`0x001a1810:575-594`) and `sh2shd_renew_outdoor_man_for_parallel` (`0x001a1a90:661-679`).
#[inline]
#[must_use]
pub fn bg_kg2_part_extrude_dist_mm(part: &KgPart, base_dist_mm: f32) -> f32 {
    let primary_strip_type = part.strips.first().map_or(0, |s| s.strip_type);
    match primary_strip_type {
        3 => base_dist_mm.max(OUTDOOR_STRIP_TYPE3_MIN_EXTRUDE_MM),
        4 => base_dist_mm.max(OUTDOOR_STRIP_TYPE4_MIN_EXTRUDE_MM),
        _ => base_dist_mm,
    }
}

/// Returns `true` if a `.kg2` strip with `strip_type` is active for the given light mode and
/// `spot_camera_angle` (`sh2shd_make_reftag_pool_outdoor` `0x001a0be0:211-294` vs
/// `sh2shd_make_reftag_pool_outdoor_for_parallel` `0x001a11d0:394-446`).
#[inline]
#[must_use]
pub fn bg_kg2_strip_enabled(strip_type: u16, is_spot: bool, spot_camera_angle: f32) -> bool {
    match strip_type {
        1..=6 => true,
        7..=10 => is_spot && spot_camera_angle < 0.0,
        _ => false,
    }
}

/// Inputs for building static room / outdoor `.kg2` stencil shadow volumes (`SH2-397`).
pub struct BgShadowBuildInput<'a> {
    /// Active `.kg2` shadow models for the current room or resident outdoor tiles (capped at 4).
    pub kg2_maps: &'a [&'a KgFile],
    /// PS2 stage ID (`packed_map_id >> 16`).
    pub stage_id: i16,
    /// PS2 room ID (`packed_map_id & 0xFFFF`).
    pub room_id: i16,
    /// Active cutscene `DramaDemoNumber` (`0` = gameplay).
    pub drama_demo_number: u32,
    /// Live cutscene frame (for `sh2shd_get_demo_shadow_env_for_bg`).
    pub demo_frame: f32,
    /// Live `EventProgressCheck()` value (`0..=10`).
    pub event_progress: i32,
    /// Whether James's chest flashlight is switched on (`sh2gfw_Check_JmsSpotOnOff`).
    pub jms_spot_on: bool,
    /// `true` for spotlight mode (`mode == 0`, `make_bg_reftag_pool_and_kick_packet_for_spot`);
    /// `false` for parallel directional light (`mode == 4`, `make_bg_reftag_pool_and_kick_packet_for_parallel`).
    pub is_spotlight: bool,
    /// Player X coordinate in PS2 mm (for `FUN_005abed0` stage `3` room `0x35` & stage `0xc` room `0x11`).
    pub jms_x_mm: f32,
    /// Player Z coordinate in PS2 mm (for `sh2shd_get_shadow_env_bg` room `0x96` & stage `0xc` room `0x11`).
    pub jms_z_mm: f32,
    /// Player Y-rotation yaw in radians (for `FUN_005abed0:5471-5480` stage `0xc` room `0x11`).
    pub jms_yaw: f32,
    /// Camera eye position in PS2 mm (`vwGetViewPosition`).
    pub view_pos_mm: Vec3,
    /// Active spotlight world position in PS2 mm (used when `is_spotlight == true`).
    pub light_pos_mm: Vec3,
    /// Active light forward direction (unit vector pointing away from the light source).
    pub light_dir: Vec3,
    /// Spotlight outer cone cosine (`spot_uniforms.color_outer[3]`, used by `FUN_00444960`
    /// cone culling when `is_spotlight == true` and `bg_env.flag != 999`).
    pub spot_outer_cos: f32,
}

/// Summary returned by [`build_bg_kg2_shadow_volumes`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BgShadowBuildResult {
    /// Evaluated [`ShadowEnvEntry`] (`sh2shd_get_shadow_env_bg` / `sh2shd_get_demo_shadow_env_for_bg`).
    pub bg_env: ShadowEnvEntry,
    /// Number of `.kg2` maps processed (capped at [`MAX_BG_KG2_MAPS`] = 4).
    pub maps_processed: usize,
    /// Number of `.kg2` parts extruded into `stencil_out`.
    pub parts_extruded: usize,
    /// Number of `.kg2` parts skipped by `shadow_off` (`sh2shd_off_obj`).
    pub parts_suppressed: usize,
}

/// Builds static room & outdoor `.kg2` stencil shadow volumes following the exact PS2 `sh2shd`
/// pipeline (`sh2shd_add_map` `0x001a2990`, `make_bg_reftag_pool_and_kick_packet_for_{spot,parallel}`
/// `0x001a4270`/`0x001a4670`, `sh2shd_renew_outdoor_man(_for_parallel)` `0x001a1810`/`0x001a1a90`).
pub fn build_bg_kg2_shadow_volumes(
    input: &BgShadowBuildInput<'_>,
    shadow_off: &ShadowOffWork,
    scratch: &mut ShadowVolumeScratch,
    stencil_out: &mut Vec<ShadowVolumeVertex>,
) -> BgShadowBuildResult {
    build_bg_kg2_shadow_volumes_with_flags(input, false, shadow_off, scratch, stencil_out)
}

/// Flag-aware variant of [`build_bg_kg2_shadow_volumes`] propagating Event Flag `710`
/// (`DAT_01f7aa38 & 0x40`, Born From a Wish `0x10:0x45` attic candlestick lit; `sh2pc.exe`
/// `FUN_005abed0:5501-5504`).
pub fn build_bg_kg2_shadow_volumes_with_flags(
    input: &BgShadowBuildInput<'_>,
    bfw_attic_candle_lit: bool,
    shadow_off: &ShadowOffWork,
    scratch: &mut ShadowVolumeScratch,
    stencil_out: &mut Vec<ShadowVolumeVertex>,
) -> BgShadowBuildResult {
    let (bg_env, env_light_override) = if input.drama_demo_number > 0 {
        sh2shd_get_demo_shadow_env_for_bg_full(input.drama_demo_number as i32, input.demo_frame)
    } else {
        sh2shd_get_shadow_env_bg_full_with_flags(
            input.stage_id,
            input.room_id,
            input.event_progress,
            input.jms_spot_on,
            input.jms_x_mm,
            input.jms_z_mm,
            input.jms_yaw,
            input.view_pos_mm.y,
            bfw_attic_candle_lit,
        )
    };

    if !shadow_off.bg_shadow_enabled
        || bg_env.flag == SHADOW_ENV_FLAG_SUPPRESS
        || input.kg2_maps.is_empty()
    {
        return BgShadowBuildResult {
            bg_env,
            maps_processed: 0,
            parts_extruded: 0,
            parts_suppressed: 0,
        };
    }

    // Apply `stencil_shadow_main` (`0x001a6600` / `FUN_005aaba0`) map-level BG light overrides
    // (`0x0c:0x5b` parallel type 4, `9:0x2a` spot type 0 when flashlight off) and retail
    // `FUN_005abed0` / `FUN_005ac400` BG light overrides (`SH2-440`).
    let mut is_spotlight = input.is_spotlight;
    let mut light_pos_mm = input.light_pos_mm;
    let mut parallel_dir = input.light_dir.normalize_or(Vec3::Y);
    let mut spot_outer_cos = input.spot_outer_cos;

    if let Some(map_ov) = map_shadow_light_override(
        input.stage_id as u32,
        input.room_id as u32,
        input.jms_spot_on,
    ) {
        match map_ov {
            ShadowLightOverride::Parallel { direction, .. } => {
                is_spotlight = false;
                parallel_dir = direction.normalize_or(Vec3::Y);
            }
            ShadowLightOverride::Spotlight {
                position,
                direction,
                ..
            } => {
                is_spotlight = true;
                light_pos_mm = position;
                parallel_dir = direction.normalize_or(Vec3::Y);
            }
        }
    }
    if let Some(bg_ov) = env_light_override {
        match bg_ov {
            BgShadowLightOverride::OffsetLightY(dy) => {
                light_pos_mm.y += dy;
            }
            BgShadowLightOverride::SpotOverride {
                position_mm,
                direction,
                outer_cos,
            } => {
                is_spotlight = true;
                light_pos_mm = position_mm;
                parallel_dir = direction.normalize_or(Vec3::Y);
                if let Some(c) = outer_cos {
                    spot_outer_cos = c;
                }
            }
        }
    }

    let spot_cam_angle = if is_spotlight {
        get_spot_camera_angle(input.view_pos_mm, light_pos_mm, parallel_dir)
    } else {
        0.0
    };

    let mut maps_processed = 0usize;
    let mut parts_extruded = 0usize;
    let mut parts_suppressed = 0usize;

    for &kg2 in input.kg2_maps.iter().take(MAX_BG_KG2_MAPS) {
        // `sh2shd_add_map` (`0x001a2990:466`): `if (sStack_e != 7)`
        if kg2.header_type == BG_KG2_SKIP_HEADER_TYPE || kg2.parts.is_empty() {
            continue;
        }
        maps_processed += 1;

        // `sh2shd_renew_shadow_man` (`0x001a3020:912-926`): for parallel mode (`mode == 4`),
        // virtual light position is `-light_dir * 10000.0 + part0_world_origin`.
        let effective_light_pos = if is_spotlight {
            light_pos_mm
        } else {
            let anchor = kg2
                .parts
                .first()
                .filter(|p| p.has_embedded_matrix())
                .map_or(Vec3::ZERO, |p| {
                    Vec3::new(
                        p.world_matrix[3][0],
                        p.world_matrix[3][1],
                        p.world_matrix[3][2],
                    )
                });
            anchor - parallel_dir * BG_PARALLEL_VIRTUAL_LIGHT_DIST_MM
        };

        let kg2_room_id = kg2.header_type as i16;
        for part in &kg2.parts {
            let obj_id = part.bone_or_object_id as i16;
            if shadow_off.is_map_obj_off(kg2_room_id, obj_id)
                || shadow_off.is_map_obj_off(input.room_id, obj_id)
            {
                parts_suppressed += 1;
                continue;
            }
            let extrude_dist = bg_kg2_part_extrude_dist_mm(part, bg_env.dist_mm);
            if !extrude_dist.is_finite() || extrude_dist <= 0.0 {
                continue;
            }
            let mat = if part.has_embedded_matrix() {
                Mat4::from_cols_array_2d(&part.world_matrix)
            } else {
                Mat4::IDENTITY
            };
            let before = stencil_out.len();
            let part_ctx = BgPartExtrudeContext {
                light_pos_mm: effective_light_pos,
                light_dir: parallel_dir,
                view_pos_mm: input.view_pos_mm,
                is_spotlight,
                spot_cam_angle,
                spot_outer_cos,
                env_flag: bg_env.flag,
                extrude_dist_mm: extrude_dist,
            };
            extrude_kg2_part_into(part, mat, &part_ctx, scratch, stencil_out);
            if stencil_out.len() > before {
                parts_extruded += 1;
            }
        }
    }

    BgShadowBuildResult {
        bg_env,
        maps_processed,
        parts_extruded,
        parts_suppressed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sh2_assets::formats::kg::{KgBoundingSphere, KgStrip, KgStripGeometry};

    fn synthetic_kg2(header_type: u16, strip_type: u16, obj_id: u16) -> KgFile {
        KgFile {
            header_flags: 9,
            header_type,
            parts: vec![KgPart {
                bone_or_object_id: obj_id,
                bounding_sphere: KgBoundingSphere::default(),
                world_matrix: Mat4::IDENTITY.to_cols_array_2d(),
                strips: vec![KgStrip {
                    vertex_count: 4,
                    strip_type,
                    bounding_sphere: KgBoundingSphere::default(),
                    geometry: KgStripGeometry::PlanarPolygon {
                        normal: [0.0, -1.0, 0.0],
                        vertices: vec![
                            [-200, -500, -200],
                            [200, -500, -200],
                            [200, -500, 200],
                            [-200, -500, 200],
                        ],
                    },
                }],
            }],
        }
    }

    #[test]
    fn bg_kg2_respects_header_type_7_skip_and_shadow_off_suppression() {
        let skipped_kg2 = synthetic_kg2(BG_KG2_SKIP_HEADER_TYPE, 4, 0);
        let active_kg2 = synthetic_kg2(0x96, 3, 8);
        let maps = [&skipped_kg2, &active_kg2];
        let mut scratch = ShadowVolumeScratch::default();
        let mut out = Vec::new();

        // Unsuppressed: `header_type == 7` is skipped, `0x96` obj 8 extrudes.
        let shadow_off = ShadowOffWork::default();
        let res = build_bg_kg2_shadow_volumes(
            &BgShadowBuildInput {
                kg2_maps: &maps,
                stage_id: 10,
                room_id: 0x96,
                drama_demo_number: 0,
                demo_frame: 0.0,
                event_progress: 0,
                jms_spot_on: true,
                is_spotlight: true,
                jms_x_mm: 0.0,
                jms_z_mm: -230_000.0,
                jms_yaw: 0.0,
                view_pos_mm: Vec3::new(0.0, -1500.0, 1000.0),
                light_pos_mm: Vec3::new(0.0, -2000.0, 0.0),
                light_dir: Vec3::new(0.0, 0.0, 1.0),
                spot_outer_cos: 0.707,
            },
            &shadow_off,
            &mut scratch,
            &mut out,
        );
        assert_eq!(res.maps_processed, 1);
        assert_eq!(res.parts_extruded, 1);
        assert_eq!(res.parts_suppressed, 0);
        assert!(!out.is_empty());

        // Suppressed via `sh2shd_shadow_off` (`0x002808f0`): stage 10 room 0x96 obj 8 disabled.
        let mut shadow_off_suppressed = ShadowOffWork::default();
        shadow_off_suppressed.apply_gameplay_rules(10, 0x96, Vec3::ZERO, -220_000.0);
        out.clear();
        let res2 = build_bg_kg2_shadow_volumes(
            &BgShadowBuildInput {
                kg2_maps: &maps,
                stage_id: 10,
                room_id: 0x96,
                drama_demo_number: 0,
                demo_frame: 0.0,
                event_progress: 0,
                jms_spot_on: true,
                is_spotlight: true,
                jms_x_mm: 0.0,
                jms_z_mm: -220_000.0,
                jms_yaw: 0.0,
                view_pos_mm: Vec3::new(0.0, -1500.0, 1000.0),
                light_pos_mm: Vec3::new(0.0, -2000.0, 0.0),
                light_dir: Vec3::new(0.0, 0.0, 1.0),
                spot_outer_cos: 0.707,
            },
            &shadow_off_suppressed,
            &mut scratch,
            &mut out,
        );
        assert_eq!(res2.parts_extruded, 0);
        assert_eq!(res2.parts_suppressed, 1);
        assert!(out.is_empty());
    }

    #[test]
    fn bg_kg2_strip_type_filter_matches_spot_and_parallel_rules() {
        // Strip types 1..=6 active in both spot and parallel modes.
        for t in 1..=6 {
            assert!(bg_kg2_strip_enabled(t, true, 0.5));
            assert!(bg_kg2_strip_enabled(t, true, -0.5));
            assert!(bg_kg2_strip_enabled(t, false, -0.5));
        }
        // Strip types 7..=10 active ONLY in spot mode when `get_spot_camera_angle < 0.0`.
        for t in 7..=10 {
            assert!(bg_kg2_strip_enabled(t, true, -0.1));
            assert!(!bg_kg2_strip_enabled(t, true, 0.1));
            assert!(!bg_kg2_strip_enabled(t, false, -0.5));
        }
        // Extrusion distance clamps (`0x001a1810` / `0x001a1a90`).
        let p3 = &synthetic_kg2(1, 3, 0).parts[0];
        let p4 = &synthetic_kg2(1, 4, 0).parts[0];
        let p5 = &synthetic_kg2(1, 5, 0).parts[0];
        assert_eq!(bg_kg2_part_extrude_dist_mm(p3, 6000.0), 8000.0);
        assert_eq!(bg_kg2_part_extrude_dist_mm(p4, 6000.0), 10000.0);
        assert_eq!(bg_kg2_part_extrude_dist_mm(p5, 6000.0), 6000.0);
        assert_eq!(bg_kg2_part_extrude_dist_mm(p3, 12000.0), 12000.0);
    }

    #[test]
    fn bg_kg2_suppresses_stage3_room35_and_stage0c_room11_via_jms_pos_and_yaw() {
        let kg2 = synthetic_kg2(0x35, 3, 0);
        let maps = [&kg2];
        let shadow_off = ShadowOffWork::default();
        let mut scratch = ShadowVolumeScratch::default();
        let mut out = Vec::new();

        // Retail `FUN_005abed0:5338`: Stage 3 Room 0x35 suppresses BG shadows when
        // `jms_pos_x_mm < -84_320.0`.
        let res_suppressed = build_bg_kg2_shadow_volumes(
            &BgShadowBuildInput {
                kg2_maps: &maps,
                stage_id: 3,
                room_id: 0x35,
                drama_demo_number: 0,
                demo_frame: 0.0,
                event_progress: 0,
                jms_spot_on: true,
                is_spotlight: true,
                jms_x_mm: -85_000.0,
                jms_z_mm: 0.0,
                jms_yaw: 0.0,
                view_pos_mm: Vec3::new(0.0, -1500.0, 1000.0),
                light_pos_mm: Vec3::new(0.0, -2000.0, 0.0),
                light_dir: Vec3::new(0.0, 0.0, 1.0),
                spot_outer_cos: 0.707,
            },
            &shadow_off,
            &mut scratch,
            &mut out,
        );
        assert_eq!(res_suppressed.bg_env.flag, SHADOW_ENV_FLAG_SUPPRESS);
        assert_eq!(res_suppressed.parts_extruded, 0);
        assert!(out.is_empty());

        // Retail `FUN_005abed0:5471-5480`: Stage 0xc Room 0x11 suppresses BG shadows inside
        // the doorway box when `jms_yaw < 0.0`.
        let res_yaw = build_bg_kg2_shadow_volumes(
            &BgShadowBuildInput {
                kg2_maps: &maps,
                stage_id: 0x0c,
                room_id: 0x11,
                drama_demo_number: 0,
                demo_frame: 0.0,
                event_progress: 0,
                jms_spot_on: true,
                is_spotlight: true,
                jms_x_mm: -62_000.0,
                jms_z_mm: -64_000.0,
                jms_yaw: -0.5,
                view_pos_mm: Vec3::new(0.0, -1500.0, 1000.0),
                light_pos_mm: Vec3::new(0.0, -2000.0, 0.0),
                light_dir: Vec3::new(0.0, 0.0, 1.0),
                spot_outer_cos: 0.707,
            },
            &shadow_off,
            &mut scratch,
            &mut out,
        );
        assert_eq!(res_yaw.bg_env.flag, SHADOW_ENV_FLAG_SUPPRESS);
        assert_eq!(res_yaw.parts_extruded, 0);
        assert!(out.is_empty());
    }
}
