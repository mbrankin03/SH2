//! Retail `.kg2` background shadow-volume extrusion (`sh2pc.exe` `FUN_00444830` `0x00444830`,
//! `FUN_004448b0` `0x004448b0`, `FUN_00444960` `0x00444960`, `FUN_005aacc0` `0x005aacc0`;
//! `SLUS_202.28` `sh2shd_init_outdoor_man2` `0x001a0920`, `sh2shd_renew_outdoor_man` `0x001a1810`)
//! (`SH2-406`).
//!
//! Handles all `.kg2` strip primitive families:
//! - `strip_type == 3 | 4 | 10`: vertical cylindrical light-facing billboards (`X = normalize(U × L_local)`,
//!   `Z = normalize(X × U)` with `U = (0, 1, 0)` from `FUN_005aacc0:4599-4601`, plus `strip_type == 4`
//!   spotlight Y-clamp in `FUN_00444830` `0x00444830`, `sh2pc_00440000.c:1332-1340`). Used for the
//!   48 3F iron bars in `ap104.kg2` (`kagikeri`) and 17 bars in `hp37.kg2`.
//! - `strip_type == 1 | 2 | 7`: planar wall occluders where stored Q15 normals point INTO the
//!   shadowed side (`(v0_local - L_local) · N_stored >= 0.0`, `FUN_00444830:1203-1205`), plus
//!   `strip_type == 2` spotlight Y-clamp when `env_flag == 888` (`0x378`) or `side_sign >= 0.0`.
//! - `strip_type == 5 | 6 | 8 | 9`: closed triangle strips with polarity (`5 | 8` = `-1` vs
//!   `6 | 9` = `+1`) decoded in `KgStrip::to_triangles()`.

use glam::{Mat4, Vec3, Vec4};
use sh2_assets::formats::kg::{KgBoundingSphere, KgPart, KgStrip, KgStripGeometry};

use super::bg_shadow::bg_kg2_strip_enabled;
use super::volume::{
    bias_front_cap_point, extrude_part_triangles, extrude_point, push_tri, ShadowVolumeScratch,
    ShadowVolumeVertex, FRONT_CAP_RAY_BIAS_MM,
};

/// Default `.kg2` spotlight culling range in PS2 world mm (`5000.0`, `SLUS_202.28`
/// `sh2shd_init_outdoor_man2` `0x001a0920:134`: `0x459c4000`).
pub const BG_SPOT_CULL_RANGE_MM: f32 = 5_000.0;

/// Horizontal spotlight apex pullback distance in PS2 world mm for `.kg2` cone culling (`300.0`,
/// `SLUS_202.28` `sh2shd_renew_outdoor_man` `0x001a1810:610`: `0x43960000`).
pub const BG_SPOT_CULL_PULLBACK_MM: f32 = 300.0;

/// GPU Z-fail numerical-precision bias (no PS2/PC binary counterpart): inward offset along the
/// transformed stored normal (`N_stored`, pointing into the shadowed side) for planar `.kg2` wall
/// strips (`strip_type == 1 | 2 | 7`) in PS2 world mm (`2.0` mm), preventing coplanar wall
/// self-shadowing in both `ClassicPs2Stencil` and Enhanced modes (`ap34`, `ps21`, `SH2-420`).
pub const PLANAR_FRONT_CAP_INWARD_BIAS_MM: f32 = 2.0;

/// `strip_type == 4` spotlight vertical clamp slope factor (`0.75`, `sh2pc.exe` `FUN_00444830`
/// `0x00444830`, `sh2pc_00440000.c:1335` / `.rdata 0x0063b884`: `L_local.y - horiz_part_dist * 0.75`).
pub const BG_STRIP_TYPE4_Y_CLAMP_SLOPE: f32 = 0.75;

/// `ShadowEnvEntry.flag` sentinel suppressing all `.kg2` background shadows (`666` / `0x29a`,
/// `sh2pc.exe` `FUN_00444960:2113`).
pub const SHADOW_ENV_FLAG_SUPPRESS: i16 = 666;

/// `ShadowEnvEntry.flag` sentinel forcing `strip_type == 2` Y-clamp (`888` / `0x378`,
/// `sh2pc.exe` `FUN_00444830:1218`).
pub const SHADOW_ENV_FLAG_FORCE_Y_CLAMP: i16 = 888;

/// `ShadowEnvEntry.flag` sentinel forcing draw / bypassing spotlight cone & range culling
/// (`999`, `sh2pc.exe` `FUN_00444960:2109`).
pub const SHADOW_ENV_FLAG_FORCE_DRAW: i16 = 999;

/// Per-frame light and camera state shared across `.kg2` parts in [`extrude_kg2_part_into`].
#[derive(Debug, Clone, Copy)]
pub struct BgPartExtrudeContext {
    /// Active light world position in PS2 mm (spotlight position or parallel virtual light).
    pub light_pos_mm: Vec3,
    /// Unit light forward direction (spotlight axis or parallel travel direction).
    pub light_dir: Vec3,
    /// Camera eye position in PS2 mm (`vwGetViewPosition`).
    pub view_pos_mm: Vec3,
    /// `true` for spotlight mode (`FUN_00444960` / `FUN_00444830`), `false` for parallel (`FUN_00444e70`).
    pub is_spotlight: bool,
    /// Result of `get_spot_camera_angle(view_pos_mm, light_pos_mm, light_dir)`.
    pub spot_cam_angle: f32,
    /// Spotlight outer cone cosine (`spot_uniforms.color_outer[3]`, clamped to `[0.05, 0.999]`).
    pub spot_outer_cos: f32,
    /// Active `ShadowEnvEntry.flag` (`0`, `666`, `888`, or `999`).
    pub env_flag: i16,
    /// Extrusion distance in PS2 world mm for this part.
    pub extrude_dist_mm: f32,
}

/// Computes the vertical cylindrical billboard rotation matrix matching `sh2pc.exe` `FUN_00444830`
/// (`0x00444830`, `sh2pc_00440000.c:1291-1331`) and `FUN_005aacc0` (`0x005aacc0:4599-4601`,
/// `U = (0, 1, 0)`).
///
/// Maps local `+X` perpendicular to `(U, L_local)` and local `+Z` horizontally toward `L_local`.
/// Falls back to `Mat4::IDENTITY` when `L_local` lies directly on the vertical `Y` axis.
#[must_use]
pub fn compute_kg2_billboard_basis(light_local: Vec3) -> Mat4 {
    let up = Vec3::Y;
    let cross1 = up.cross(light_local);
    let len_sq = cross1.length_squared();
    if len_sq <= 1e-8 {
        return Mat4::IDENTITY;
    }
    let axis_x = cross1 / len_sq.sqrt();
    let axis_z = axis_x.cross(up).normalize_or(Vec3::Z);
    Mat4::from_cols(
        axis_x.extend(0.0),
        up.extend(0.0),
        axis_z.extend(0.0),
        Vec4::W,
    )
}

#[inline]
fn expanded_cone_passes(
    delta: Vec3,
    light_dir: Vec3,
    radius: f32,
    cos_outer: f32,
    sin_outer: f32,
) -> bool {
    let safe_sin = if sin_outer.is_finite() && sin_outer.abs() > 1e-5 {
        sin_outer.abs()
    } else {
        1e-5
    };
    let expanded = delta + light_dir * (radius / safe_sin);
    expanded.normalize_or(light_dir).dot(light_dir) >= cos_outer
}

/// Evaluates the **part-level** bounding-sphere spotlight cull matching `sh2pc.exe` `FUN_00444960`
/// (`0x00444a40..0x00444b08`): uses **2D XZ horizontal distance** (`_DAT_00932afc <= 5000.0 + R`)
/// and the expanded-cone dot check (`>= cos_outer`) with **NO** `proj < 0.0` reject so room-sized
/// parts surrounding the light source stay eligible for per-strip testing (`SH2-420`).
///
/// Returns `true` unconditionally when `sphere.radius <= 0` (synthetic fixtures without bounds).
#[must_use]
pub fn part_passes_bg_spot_cull(
    sphere: KgBoundingSphere,
    world_mat: Mat4,
    cull_light_pos: Vec3,
    light_dir: Vec3,
    cos_outer: f32,
    sin_outer: f32,
) -> bool {
    if sphere.radius <= 0 {
        return true;
    }
    let center_local = Vec3::new(sphere.cx as f32, sphere.cy as f32, sphere.cz as f32);
    let center_world = world_mat.transform_point3(center_local);
    let delta = center_world - cull_light_pos;
    let radius = sphere.radius as f32;
    let horiz_dist = (delta.x * delta.x + delta.z * delta.z).sqrt();
    if horiz_dist > BG_SPOT_CULL_RANGE_MM + radius {
        return false;
    }
    expanded_cone_passes(delta, light_dir, radius, cos_outer, sin_outer)
}

/// Evaluates the **per-strip** bounding-sphere spotlight cull matching `sh2pc.exe` `FUN_00444960`
/// (`0x00444bc9..0x00444dc1`): rejects strips behind the light plane (`proj < 0.0`), beyond 3D
/// distance `5000.0 + R`, or outside the expanded cone (`dot < cos_outer`) (`SH2-420`).
///
/// Returns `true` unconditionally when `sphere.radius <= 0` (synthetic fixtures without bounds).
#[must_use]
pub fn strip_passes_bg_spot_cull(
    sphere: KgBoundingSphere,
    world_mat: Mat4,
    cull_light_pos: Vec3,
    light_dir: Vec3,
    cos_outer: f32,
    sin_outer: f32,
) -> bool {
    if sphere.radius <= 0 {
        return true;
    }
    let center_local = Vec3::new(sphere.cx as f32, sphere.cy as f32, sphere.cz as f32);
    let center_world = world_mat.transform_point3(center_local);
    let delta = center_world - cull_light_pos;
    let proj = delta.dot(light_dir);
    if proj < 0.0 {
        return false;
    }
    let radius = sphere.radius as f32;
    let dist = delta.length();
    if dist > BG_SPOT_CULL_RANGE_MM + radius {
        return false;
    }
    expanded_cone_passes(delta, light_dir, radius, cos_outer, sin_outer)
}

/// Computes the 2D XZ side-sign (`_DAT_00932b04`) from `sh2pc.exe` `FUN_00444960:2131-2132`.
#[inline]
fn compute_spot_side_sign(
    strip_center_world: Vec3,
    cull_light_pos: Vec3,
    view_pos_mm: Vec3,
    light_dir: Vec3,
) -> f32 {
    let cam_cross = light_dir.z * (view_pos_mm.x - cull_light_pos.x)
        - (view_pos_mm.z - cull_light_pos.z) * light_dir.x;
    let strip_cross = light_dir.z * (strip_center_world.x - cull_light_pos.x)
        - (strip_center_world.z - cull_light_pos.z) * light_dir.x;
    strip_cross * cam_cross
}

/// Extrudes a closed Z-fail stencil shadow volume directly from an ordered planar polygon loop
/// (`p[0..n]`), automatically orienting front/back caps and side quads outward so `FrontFace::Ccw`
/// (`Back: IncrementWrap`, `Front: DecrementWrap`) counts exact interior shadow depth.
fn extrude_planar_polygon_loop(
    poly: &mut [Vec3],
    light_pos: Vec3,
    extrude_dist: f32,
    ray_bias_mm: f32,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    let n = poly.len();
    if n < 3 {
        return;
    }

    // Ensure front-cap winding `(p1 - p0) × (p2 - p0)` points TOWARD `light_pos` (outward).
    let mut face_n = Vec3::ZERO;
    for k in 1..(n - 1) {
        face_n += (poly[k] - poly[0]).cross(poly[k + 1] - poly[0]);
    }
    if face_n.length_squared() <= 1e-6 {
        return;
    }
    let centroid = poly.iter().copied().sum::<Vec3>() * (1.0 / n as f32);
    if face_n.dot(light_pos - centroid) < 0.0 {
        poly.reverse();
    }

    // Front cap fan (facing light), sharing exact ray-biased near vertices with side quads.
    let f0 = bias_front_cap_point(poly[0], light_pos, extrude_dist, ray_bias_mm);
    for k in 1..(n - 1) {
        let fk = bias_front_cap_point(poly[k], light_pos, extrude_dist, ray_bias_mm);
        let fk1 = bias_front_cap_point(poly[k + 1], light_pos, extrude_dist, ray_bias_mm);
        push_tri(out, f0, fk, fk1);
    }
    // Far extruded back cap fan (reversed winding)
    let e0 = extrude_point(poly[0], light_pos, extrude_dist);
    for k in 1..(n - 1) {
        let ek = extrude_point(poly[k], light_pos, extrude_dist);
        let ek1 = extrude_point(poly[k + 1], light_pos, extrude_dist);
        push_tri(out, e0, ek1, ek);
    }

    // Side quads around the polygon perimeter
    for k in 0..n {
        let next = (k + 1) % n;
        let p0 = poly[k];
        let p1 = poly[next];
        let fp0 = bias_front_cap_point(p0, light_pos, extrude_dist, ray_bias_mm);
        let fp1 = bias_front_cap_point(p1, light_pos, extrude_dist, ray_bias_mm);
        let ep0 = extrude_point(p0, light_pos, extrude_dist);
        let ep1 = extrude_point(p1, light_pos, extrude_dist);
        push_tri(out, fp0, ep0, fp1);
        push_tri(out, fp1, ep0, ep1);
    }
}

/// Extrudes all active strips of a static room/outdoor `.kg2` [`KgPart`] following `sh2pc.exe`
/// `FUN_00444830` (`0x00444830`), `FUN_004448b0` (`0x004448b0`), and `FUN_00444960` (`0x00444960`).
pub fn extrude_kg2_part_into(
    part: &KgPart,
    world_mat: Mat4,
    ctx: &BgPartExtrudeContext,
    scratch: &mut ShadowVolumeScratch,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    if ctx.env_flag == SHADOW_ENV_FLAG_SUPPRESS
        || !ctx.extrude_dist_mm.is_finite()
        || ctx.extrude_dist_mm <= 0.0
    {
        return;
    }

    let light_dir = ctx.light_dir.normalize_or(Vec3::Z);
    let pullback_xz = Vec3::new(light_dir.x, 0.0, light_dir.z).normalize_or_zero();
    let cull_light_pos = if ctx.is_spotlight {
        ctx.light_pos_mm - pullback_xz * BG_SPOT_CULL_PULLBACK_MM
    } else {
        ctx.light_pos_mm
    };
    let cos_outer = ctx.spot_outer_cos.clamp(0.05, 0.999);
    let sin_outer = (1.0 - cos_outer * cos_outer).max(1e-4).sqrt();
    let force_draw = ctx.env_flag == SHADOW_ENV_FLAG_FORCE_DRAW;
    let cam_in_front = ctx.is_spotlight && ctx.spot_cam_angle > 0.0;

    // Part-level spotlight cull (`FUN_00444960` `0x00444a40..0x00444b08`) when not forced by `flag == 999`.
    if ctx.is_spotlight
        && !force_draw
        && !part_passes_bg_spot_cull(
            part.bounding_sphere,
            world_mat,
            cull_light_pos,
            light_dir,
            cos_outer,
            sin_outer,
        )
    {
        return;
    }

    let inv_mat = world_mat.inverse();
    let light_local = inv_mat.transform_point3(ctx.light_pos_mm);
    let part_center_world = world_mat.transform_point3(Vec3::new(
        part.bounding_sphere.cx as f32,
        part.bounding_sphere.cy as f32,
        part.bounding_sphere.cz as f32,
    ));
    let horiz_part_dist = Vec3::new(
        part_center_world.x - cull_light_pos.x,
        0.0,
        part_center_world.z - cull_light_pos.z,
    )
    .length();

    let mut has_closed_tri_strips = false;
    let mut poly_scratch: Vec<Vec3> = Vec::with_capacity(8);

    for strip in &part.strips {
        if !bg_kg2_strip_enabled(strip.strip_type, ctx.is_spotlight, ctx.spot_cam_angle) {
            continue;
        }
        if ctx.is_spotlight
            && !force_draw
            && !strip_passes_bg_spot_cull(
                strip.bounding_sphere,
                world_mat,
                cull_light_pos,
                light_dir,
                cos_outer,
                sin_outer,
            )
        {
            continue;
        }

        match strip.strip_type {
            1 | 2 | 7 => {
                extrude_planar_wall_strip(
                    strip,
                    world_mat,
                    light_local,
                    cull_light_pos,
                    light_dir,
                    cam_in_front,
                    ctx,
                    &mut poly_scratch,
                    out,
                );
            }
            3 | 4 | 10 => {
                extrude_billboard_strip(
                    strip,
                    world_mat,
                    light_local,
                    cull_light_pos,
                    light_dir,
                    cam_in_front,
                    horiz_part_dist,
                    ctx,
                    &mut poly_scratch,
                    out,
                );
            }
            5 | 6 | 8 | 9 => {
                has_closed_tri_strips = true;
            }
            _ => {}
        }
    }

    if has_closed_tri_strips {
        extrude_part_triangles(
            part,
            world_mat,
            ctx.light_pos_mm,
            ctx.extrude_dist_mm,
            |strip| {
                matches!(strip.strip_type, 5 | 6 | 8 | 9)
                    && bg_kg2_strip_enabled(strip.strip_type, ctx.is_spotlight, ctx.spot_cam_angle)
                    && (!ctx.is_spotlight
                        || force_draw
                        || strip_passes_bg_spot_cull(
                            strip.bounding_sphere,
                            world_mat,
                            cull_light_pos,
                            light_dir,
                            cos_outer,
                            sin_outer,
                        ))
            },
            scratch,
            out,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn extrude_planar_wall_strip(
    strip: &KgStrip,
    world_mat: Mat4,
    light_local: Vec3,
    cull_light_pos: Vec3,
    light_dir: Vec3,
    cam_in_front: bool,
    ctx: &BgPartExtrudeContext,
    poly_scratch: &mut Vec<Vec3>,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    let KgStripGeometry::PlanarPolygon { normal, vertices } = &strip.geometry else {
        return;
    };
    if vertices.len() < 3 {
        return;
    }

    // `FUN_00444830:1203-1205`: stored normal points INTO the shadowed side (away from light).
    // Cast shadow only when `(v0_local - L_local) · N_stored >= 0.0`.
    let v0_local = Vec3::new(
        vertices[0][0] as f32,
        vertices[0][1] as f32,
        vertices[0][2] as f32,
    );
    let stored_n = Vec3::from_array(*normal);
    if stored_n.length_squared() > 1e-8 && (v0_local - light_local).dot(stored_n) < 0.0 {
        return;
    }

    let strip_center_world = world_mat.transform_point3(Vec3::new(
        strip.bounding_sphere.cx as f32,
        strip.bounding_sphere.cy as f32,
        strip.bounding_sphere.cz as f32,
    ));
    let side_sign = compute_spot_side_sign(
        strip_center_world,
        cull_light_pos,
        ctx.view_pos_mm,
        light_dir,
    );
    let apply_y_clamp = ctx.is_spotlight
        && strip.strip_type == 2
        && cam_in_front
        && (ctx.env_flag == SHADOW_ENV_FLAG_FORCE_Y_CLAMP || side_sign >= 0.0);

    let world_n_inward = if stored_n.length_squared() > 1e-8 {
        world_mat.transform_vector3(stored_n).normalize_or_zero() * PLANAR_FRONT_CAP_INWARD_BIAS_MM
    } else {
        Vec3::ZERO
    };
    poly_scratch.clear();
    for v in vertices {
        let mut local = Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
        if apply_y_clamp && local.y < light_local.y {
            local.y = light_local.y;
        }
        poly_scratch.push(world_mat.transform_point3(local) + world_n_inward);
    }

    extrude_planar_polygon_loop(
        poly_scratch,
        ctx.light_pos_mm,
        ctx.extrude_dist_mm,
        0.0,
        out,
    );
}

#[allow(clippy::too_many_arguments)]
fn extrude_billboard_strip(
    strip: &KgStrip,
    world_mat: Mat4,
    light_local: Vec3,
    cull_light_pos: Vec3,
    light_dir: Vec3,
    cam_in_front: bool,
    horiz_part_dist: f32,
    ctx: &BgPartExtrudeContext,
    poly_scratch: &mut Vec<Vec3>,
    out: &mut Vec<ShadowVolumeVertex>,
) {
    let KgStripGeometry::PlanarPolygon { vertices, .. } = &strip.geometry else {
        return;
    };
    if vertices.len() < 3 {
        return;
    }

    let billboard_mat = compute_kg2_billboard_basis(light_local);
    let combined = world_mat * billboard_mat;

    let y_clamp = if ctx.is_spotlight && strip.strip_type == 4 {
        let strip_center_world = world_mat.transform_point3(Vec3::new(
            strip.bounding_sphere.cx as f32,
            strip.bounding_sphere.cy as f32,
            strip.bounding_sphere.cz as f32,
        ));
        let side_sign = compute_spot_side_sign(
            strip_center_world,
            cull_light_pos,
            ctx.view_pos_mm,
            light_dir,
        );
        if cam_in_front && side_sign >= 0.0 {
            Some(light_local.y)
        } else {
            Some(light_local.y - horiz_part_dist * BG_STRIP_TYPE4_Y_CLAMP_SLOPE)
        }
    } else {
        None
    };

    poly_scratch.clear();
    for v in vertices {
        let mut local = Vec3::new(v[0] as f32, v[1] as f32, v[2] as f32);
        if let Some(min_y) = y_clamp {
            if local.y < min_y {
                local.y = min_y;
            }
        }
        poly_scratch.push(combined.transform_point3(local));
    }

    extrude_planar_polygon_loop(
        poly_scratch,
        ctx.light_pos_mm,
        ctx.extrude_dist_mm,
        FRONT_CAP_RAY_BIAS_MM,
        out,
    );
}

#[cfg(test)]
#[path = "bg_extrude_tests.rs"]
mod tests;
