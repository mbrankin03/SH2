//! 1:1 port of `sh2shd/sh2shd_outdoor.c` parallel-light outdoor `.kg2` shadow pool & renewal
//! (`sh2shd_make_reftag_pool_outdoor_for_parallel` `0x001a11d0` &
//! `sh2shd_renew_outdoor_man_for_parallel` `0x001a1a90`, `SLUS_202.28`).

use glam::{Mat4, Vec3};
use sh2_assets::formats::kg::KgFile;

/// Maximum DMA reftag pool size in 16-byte qwords checked by
/// `sh2shd_make_reftag_pool_outdoor_for_parallel` (`SLUS_202.28` `0x001a11d0:461`, `< 0x1900`).
pub const SH2SHD_OUTDOOR_REFTAG_POOL_MAX_QWORDS: usize = 0x1900;

/// Minimum shadow extrusion distance in PS2 mm for outdoor strip type `3`
/// (`sh2shd_renew_outdoor_man_for_parallel` `0x001a1a90:661-664`, `0x45fa0000` = `8000.0`).
pub const OUTDOOR_STRIP_TYPE3_MIN_EXTRUDE_MM: f32 = 8000.0;

/// Minimum shadow extrusion distance in PS2 mm for outdoor strip type `4`
/// (`sh2shd_renew_outdoor_man_for_parallel` `0x001a1a90:669-672`, `0x461c4000` = `10000.0`).
pub const OUTDOOR_STRIP_TYPE4_MIN_EXTRUDE_MM: f32 = 10000.0;

/// Strip classification emitted by `sh2shd_make_reftag_pool_outdoor_for_parallel` (`0x001a11d0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutdoorParallelStripKind {
    /// Strip types `1 | 2` (`0x001a11d0:394-408`: 3 qwords, planar polygon).
    Planar12,
    /// Strip types `3 | 4` (`0x001a11d0:428-446`: 4 qwords, open wall/extrusion strip).
    Wall34,
    /// Strip types `5 | 6` (`0x001a11d0:409-427`: 4 qwords, closed shadow volume).
    Closed56,
}

/// Active strip reference inside an [`OutdoorParallelPartEntry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OutdoorParallelStripRef {
    /// Index of the strip within `KgPart::strips`.
    pub strip_index: usize,
    /// Original `.kg2` `strip_type` (`1..=6`; point-light-only types `7..=10` are excluded).
    pub strip_type: u16,
    /// Classified DMA packet layout kind.
    pub kind: OutdoorParallelStripKind,
}

/// Per-part entry built by [`sh2shd_make_reftag_pool_outdoor_for_parallel`] (`0x001a11d0`).
#[derive(Debug, Clone, PartialEq)]
pub struct OutdoorParallelPartEntry {
    /// Index of the part within `KgFile::parts`.
    pub part_index: usize,
    /// `.kg2` object ID (`(short)uStack_1c`, `0x001a11d0:364`).
    pub object_id: u16,
    /// Part world matrix copied into the `0x70`-byte outdoor work slot (`0x001a0920:87-91`).
    pub world_matrix: [[f32; 4]; 4],
    /// First strip's `strip_type` (`asStack_10[1]` in `sh2shd_renew_outdoor_man_for_parallel`
    /// `0x001a1a90:661-679`), governing the `8000.0` / `10000.0` minimum extrusion clamp.
    pub primary_strip_type: u16,
    /// Parallel-light-compatible strips (`strip_type` in `1..=6`).
    pub strips: Vec<OutdoorParallelStripRef>,
}

/// Complete outdoor parallel-light reftag pool built by
/// [`sh2shd_make_reftag_pool_outdoor_for_parallel`] (`0x001a11d0`).
#[derive(Debug, Clone, PartialEq)]
pub struct OutdoorParallelRefTagPool {
    /// Per-part outdoor entries in `.kg2` order.
    pub parts: Vec<OutdoorParallelPartEntry>,
    /// Exact PS2 DMA reftag qword count emitted (`0x001a11d0`: 3 header + 3 per type `1|2` +
    /// 4 per type `3|4|5|6` + 1 RET per part).
    pub qword_count: usize,
    /// `true` if `qword_count < SH2SHD_OUTDOOR_REFTAG_POOL_MAX_QWORDS` (`0x1900`, `0x001a11d0:461`).
    pub within_pool_limit: bool,
}

/// 1:1 port of `sh2shd_make_reftag_pool_outdoor_for_parallel` (`SLUS_202.28` `0x001a11d0`,
/// `sh2shd/sh2shd_outdoor.c:324-468`):
///
/// Unlike `sh2shd_make_reftag_pool_outdoor` (`0x001a0be0`, point/spot light), the parallel-light
/// outdoor pool emits ONLY strip types `1..=6` (`Planar12`, `Wall34`, `Closed56`) and omits
/// point-light-only strip types `7..=10`.
#[must_use]
pub fn sh2shd_make_reftag_pool_outdoor_for_parallel(kg2: &KgFile) -> OutdoorParallelRefTagPool {
    let mut parts = Vec::with_capacity(kg2.parts.len());
    let mut qword_count = 0usize;

    for (part_index, part) in kg2.parts.iter().enumerate() {
        // 3 qwords (`0x0c` u32s) per part header (`0x001a11d0:367-380`).
        qword_count += 3;
        let primary_strip_type = part.strips.first().map_or(0, |s| s.strip_type);
        let mut strips = Vec::new();

        for (strip_index, strip) in part.strips.iter().enumerate() {
            match strip.strip_type {
                1 | 2 => {
                    strips.push(OutdoorParallelStripRef {
                        strip_index,
                        strip_type: strip.strip_type,
                        kind: OutdoorParallelStripKind::Planar12,
                    });
                    // 3 qwords (`0x0c` u32s) including inline MSCNT (`0x001a11d0:395-407`).
                    qword_count += 3;
                }
                5 | 6 => {
                    strips.push(OutdoorParallelStripRef {
                        strip_index,
                        strip_type: strip.strip_type,
                        kind: OutdoorParallelStripKind::Closed56,
                    });
                    // 4 qwords (`0x10` u32s) including inline MSCNT (`0x001a11d0:410-426`).
                    qword_count += 4;
                }
                3 | 4 => {
                    strips.push(OutdoorParallelStripRef {
                        strip_index,
                        strip_type: strip.strip_type,
                        kind: OutdoorParallelStripKind::Wall34,
                    });
                    // 4 qwords (`0x10` u32s) including inline MSCNT (`0x001a11d0:429-445`).
                    qword_count += 4;
                }
                // Point-light-only strip types `7..=10` are intentionally excluded in parallel mode.
                _ => {}
            }
        }
        // 1 qword (`4` u32s) DMA RET terminator per part (`0x001a11d0:450-454`).
        qword_count += 1;

        parts.push(OutdoorParallelPartEntry {
            part_index,
            object_id: part.bone_or_object_id,
            world_matrix: part.world_matrix,
            primary_strip_type,
            strips,
        });
    }

    OutdoorParallelRefTagPool {
        parts,
        qword_count,
        within_pool_limit: qword_count < SH2SHD_OUTDOOR_REFTAG_POOL_MAX_QWORDS,
    }
}

/// Per-part evaluated state written by [`sh2shd_renew_outdoor_man_for_parallel`] (`0x001a1a90`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OutdoorParallelPartRenewal {
    /// `.kg2` object ID of this outdoor shadow caster.
    pub object_id: u16,
    /// Parallel light vector transformed into part-local space via `sceVu0InversMatrix` +
    /// `sceVu0ApplyMatrix` (`work + 0x40`, `0x001a1a90:659-660`).
    pub local_light_dir: Vec3,
    /// Effective shadow extrusion length in PS2 mm (`work + 0x50`, `0x001a1a90:661-679`):
    /// - `primary_strip_type == 3`: `max(base_extrude_mm, 8000.0)`
    /// - `primary_strip_type == 4`: `max(base_extrude_mm, 10000.0)`
    /// - otherwise: `base_extrude_mm`
    pub extrude_length_mm: f32,
    /// Shadow environment flag copied from `ShadowEnvEntry::flag` (`work + 0x54`, `0x001a1a90:680`).
    pub env_flag: i32,
}

/// 1:1 port of `sh2shd_renew_outdoor_man_for_parallel` (`SLUS_202.28` `0x001a1a90`,
/// `sh2shd/sh2shd_outdoor.c:628-683`):
///
/// Transforms `world_light_dir` into each outdoor part's local space using its inverse matrix,
/// applies the exact strip-type minimum extrusion clamps (`8000.0` mm for type 3, `10000.0` mm
/// for type 4), and preserves the parallel light position without the `-300.0` mm point-light
/// offset applied by `sh2shd_renew_outdoor_man` (`0x001a1810:609-623`).
#[must_use]
pub fn sh2shd_renew_outdoor_man_for_parallel(
    pool: &OutdoorParallelRefTagPool,
    world_light_dir: Vec3,
    base_extrude_mm: f32,
    env_flag: i16,
) -> Vec<OutdoorParallelPartRenewal> {
    let mut out = Vec::with_capacity(pool.parts.len());
    for part in &pool.parts {
        let world_mat = Mat4::from_cols_array_2d(&part.world_matrix);
        let inv_mat = if world_mat.determinant().abs() > 1e-6 {
            world_mat.inverse()
        } else {
            Mat4::IDENTITY
        };
        // Directional vector (`w = 0.0`) transformed by inverse matrix (`0x001a1a90:659-660`).
        let local_light_dir = inv_mat.transform_vector3(world_light_dir);
        let extrude_length_mm = match part.primary_strip_type {
            3 if base_extrude_mm < OUTDOOR_STRIP_TYPE3_MIN_EXTRUDE_MM => {
                OUTDOOR_STRIP_TYPE3_MIN_EXTRUDE_MM
            }
            4 if base_extrude_mm < OUTDOOR_STRIP_TYPE4_MIN_EXTRUDE_MM => {
                OUTDOOR_STRIP_TYPE4_MIN_EXTRUDE_MM
            }
            _ => base_extrude_mm,
        };
        out.push(OutdoorParallelPartRenewal {
            object_id: part.object_id,
            local_light_dir,
            extrude_length_mm,
            env_flag: i32::from(env_flag),
        });
    }
    out
}
