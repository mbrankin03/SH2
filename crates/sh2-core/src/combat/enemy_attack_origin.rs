//! Bone-driven enemy attack ray/blade origin and direction resolver (`shGetEnemyAttackStartPos`
//! `SLUS_202.28` `0x00122150` + all 11 per-species `shGetEnemy*AttackPos` helpers).
//!
//! # Ground Truth & Binary References
//! All bone indices and local-space direction/offset vectors are extracted directly from
//! `prototype_extracted/SLUS_202.28` (`docs/decomp/slus/Chacter/m3_*.c`) and `.rodata`, with
//! retail PC **+6** enemy attack ID shift (`sh2pc.exe` `0x00629000`):
//! - `shGetEnemyAttackStartPos` (`0x00122150`, `sh_character_battle.c:1008-1049`)
//! - `shGetEnemySCUAttackPos` (`0x0011fbb0`, `m3_scu.c:146-220`)
//! - `shGetEnemyMKNAttackPos` (`0x00105bb0`, `m3_mkn.c:146-220`, `.rodata` `0x002a8a30`)
//! - `shGetEnemyTYUAttackPos` (`0x00220920`, `m3_tyu.c:120-214`, `.rodata` `0x0034c280`)
//! - `shGetEnemyIKEAttackPos` (`0x00105430`, `m3_ike.c:145-239`, `.rodata` `0x002a88a0`)
//! - `shGetEnemyPAPAttackPos` (`0x00106170`, `m3_pap.c:148-257`, `.rodata` `0x002a8a60`/`0x002a8a70`)
//! - `shGetEnemyEDBAttackPos` (`0x00209e90`, `m3_edb.c:144-293`, `.rodata` `0x00347ff0`)
//! - `shGetEnemyBOSAttackPos` (`0x00220df0`, `m3_bos.c:146-250`, `.rodata` `0x0034c2f0`)
//! - `shGetEnemyNSEAttackPos` (`0x0020dd10`, `m3_nse.c:122-214`, `.rodata` `0x00348000`)
//! - `shGetEnemyREDAttackPos` (`0x0011ccd0`, `m3_red.c:166-264`, `.rodata` `0x002a93c0`)
//! - `shGetEnemyONIAttackPos` (`0x00221340`, `m3_oni.c:145-239`, `.rodata` `0x0034c330`)
//! - `shGetEnemyARMAttackPos` (`0x002390f0`, `m3_arm.c:120-218`, `.rodata` `0x0034e900`)

use crate::ai::creatures::EnemySpecies;
use glam::{Mat4, Vec3};

/// Lying Figure acid spray angular spread (`shGetEnemySCUAttackPos` `0x0011fbb0`, `0x3ed67750` =
/// `0.41887903` rad = `24°`).
pub const SCU_FOG_SPREAD_RAD: f32 = 0.418_879_03;

/// Lying Figure acid spray chest Y offset in PS2 mm (`shGetEnemySCUAttackPos` `0x0011fbb0`,
/// `m3_scu.c:163`: `pos.y - 650.0`).
pub const SCU_FOG_ORIGIN_Y_OFFSET_MM: f32 = -650.0;

/// Mary Boss moth swarm overhead spawn Y offset above James in PS2 mm (`shGetEnemyBOSAttackPos`
/// `0x00220df0`, `m3_bos.c:194`: `sh2jms->pos.y - 1000.0`).
pub const BOS_MOTH_SWARM_Y_OFFSET_MM: f32 = -1000.0;

/// World-space attack ray/blade origin (in PS2 mm) and unit direction vector produced by
/// `shGetEnemyAttackStartPos` (`SLUS_202.28` `0x00122150`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemyAttackRayOrigin {
    /// World-space attack start point in PS2 mm (`param_3` out-vector in `shGetEnemyAttackStartPos`).
    pub origin: Vec3,
    /// Unit world-space attack direction (`param_4` out-vector in `shGetEnemyAttackStartPos`).
    pub dir: Vec3,
}

/// Skeletal bone index and bone-local origin/tip offsets for a single enemy attack
/// (`shGetEnemy*AttackPos`, `SLUS_202.28` `Chacter/m3_*.c`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnemyAttackBoneSpec {
    /// Zero-based bone index walked along `chara->bone_list` (`*(chara + 0xa0)`).
    pub bone_index: usize,
    /// Bone-local start point in PS2 mm (zero for all species except Eddie's revolver `0x34`).
    pub local_origin: Vec3,
    /// Bone-local tip point in PS2 mm (`dir = normalize(world(local_tip) - world(local_origin))`).
    pub local_tip: Vec3,
}

/// Look up the exact `SLUS_202.28` bone index and local-space origin/tip offsets for a bone-driven
/// enemy attack (`shGetEnemy*AttackPos`).
///
/// Returns `None` for non-bone-driven attacks (`LyingFigure` 5-ray cone, `MaryBoss` moth swarm
/// `68 | 69`, `RoomInsect`) or unrecognized attack IDs for `Mannequin`/`Eddie`/`PyramidHead`.
///
/// `sub_index` selects Mandarin's left (`0` -> bone `13`) vs. right (`1` -> bone `14`) arm
/// (`shGetEnemyARMAttackPos` `0x002390f0`, `m3_arm.c:166-171`).
pub fn enemy_attack_bone_spec(
    species: EnemySpecies,
    retail_attack_id: u32,
    sub_index: u16,
) -> Option<EnemyAttackBoneSpec> {
    match species {
        EnemySpecies::Mannequin => {
            // `shGetEnemyMKNAttackPos` (`0x00105bb0`, `.rodata` `0x002a8a30`):
            // proto `0x27` (retail `45` kick) -> bone 5; proto `0x26` (retail `44` arm) -> bone 7.
            let bone_index = match retail_attack_id {
                45 => 5,
                44 => 7,
                _ => return None,
            };
            Some(EnemyAttackBoneSpec {
                bone_index,
                local_origin: Vec3::ZERO,
                local_tip: Vec3::new(500.0, 0.0, 0.0),
            })
        }
        EnemySpecies::Creeper => {
            // `shGetEnemyTYUAttackPos` (`0x00220920`, `.rodata` `0x0034c280`):
            // bone 0, local tip `(-500.0, 200.0, 0.0)`.
            Some(EnemyAttackBoneSpec {
                bone_index: 0,
                local_origin: Vec3::ZERO,
                local_tip: Vec3::new(-500.0, 200.0, 0.0),
            })
        }
        EnemySpecies::FleshLips => {
            // `shGetEnemyIKEAttackPos` (`0x00105430`, `.rodata` `0x002a88a0`):
            // bone 5, local tip `(93.0, 237.0, 0.0)`.
            Some(EnemyAttackBoneSpec {
                bone_index: 5,
                local_origin: Vec3::ZERO,
                local_tip: Vec3::new(93.0, 237.0, 0.0),
            })
        }
        EnemySpecies::AbstractDaddy => {
            // `shGetEnemyPAPAttackPos` (`0x00106170`, `.rodata` `0x002a8a60` / `0x002a8a70`):
            // bone 14 (`0x0e`); proto `0x39` (retail `63`) -> `(293, 226, 0)`,
            // else (proto `0x3a` / retail `64`) -> `(-293, 226, 0)`.
            let local_tip = if retail_attack_id == 63 {
                Vec3::new(293.0, 226.0, 0.0)
            } else {
                Vec3::new(-293.0, 226.0, 0.0)
            };
            Some(EnemyAttackBoneSpec {
                bone_index: 0x0e,
                local_origin: Vec3::ZERO,
                local_tip,
            })
        }
        EnemySpecies::Eddie => {
            // `shGetEnemyEDBAttackPos` (`0x00209e90`, `.rodata` `0x00347ff0`):
            // proto `0x35` (retail `59`, punch) -> bone 27 (`0x1b`), `(500, 0, 0)`;
            // proto `0x34` (retail `58`, revolver) -> bone 31 (`0x1f`),
            // origin `(208, -26, -68)`, tip `(511, -64, -88)`.
            match retail_attack_id {
                59 => Some(EnemyAttackBoneSpec {
                    bone_index: 0x1b,
                    local_origin: Vec3::ZERO,
                    local_tip: Vec3::new(500.0, 0.0, 0.0),
                }),
                58 => Some(EnemyAttackBoneSpec {
                    bone_index: 0x1f,
                    local_origin: Vec3::new(208.0, -26.0, -68.0),
                    local_tip: Vec3::new(511.0, -64.0, -88.0),
                }),
                _ => None,
            }
        }
        EnemySpecies::MaryBoss => {
            // `shGetEnemyBOSAttackPos` (`0x00220df0`, `.rodata` `0x0034c2f0`):
            // proto `0x3e | 0x3f` (retail `68 | 69`) is non-bone overhead moth swarm;
            // all other attacks (retail `65 | 66 | 67`) use bone 44 (`0x2c`), `(500, 0, 0)`.
            if matches!(retail_attack_id, 68 | 69) {
                None
            } else {
                Some(EnemyAttackBoneSpec {
                    bone_index: 0x2c,
                    local_origin: Vec3::ZERO,
                    local_tip: Vec3::new(500.0, 0.0, 0.0),
                })
            }
        }
        EnemySpecies::Nurse => {
            // `shGetEnemyNSEAttackPos` (`0x0020dd10`, `.rodata` `0x00348000`):
            // bone 24 (`0x18`), local tip `(500, 0, 0)`.
            Some(EnemyAttackBoneSpec {
                bone_index: 0x18,
                local_origin: Vec3::ZERO,
                local_tip: Vec3::new(500.0, 0.0, 0.0),
            })
        }
        EnemySpecies::PyramidHead => {
            // `shGetEnemyREDAttackPos` (`0x0011ccd0`, `.rodata` `0x002a93c0`):
            // proto `0x2e..=0x30` (retail `52..=54`, punch/grab/hug) -> bone 25 (`0x19`);
            // proto `0x2c..=0x2d` (retail `50..=51`, Great Knife) -> bone 36 (`0x24`).
            let bone_index = match retail_attack_id {
                52..=54 => 0x19,
                50..=51 => 0x24,
                _ => return None,
            };
            Some(EnemyAttackBoneSpec {
                bone_index,
                local_origin: Vec3::ZERO,
                local_tip: Vec3::new(500.0, 0.0, 0.0),
            })
        }
        EnemySpecies::TwinPyramidHead => {
            // `shGetEnemyONIAttackPos` (`0x00221340`, `.rodata` `0x0034c330`):
            // bone 36 (`0x24`), local tip `(500, 0, 0)`.
            Some(EnemyAttackBoneSpec {
                bone_index: 0x24,
                local_origin: Vec3::ZERO,
                local_tip: Vec3::new(500.0, 0.0, 0.0),
            })
        }
        EnemySpecies::Mandarin => {
            // `shGetEnemyARMAttackPos` (`0x002390f0`, `.rodata` `0x0034e900`):
            // `param_4 == 0` -> bone 13 (`0x0d`); `param_4 == 1` -> bone 14 (`0x0e`).
            let bone_index = if sub_index == 1 { 0x0e } else { 0x0d };
            Some(EnemyAttackBoneSpec {
                bone_index,
                local_origin: Vec3::ZERO,
                local_tip: Vec3::new(500.0, 0.0, 0.0),
            })
        }
        EnemySpecies::LyingFigure | EnemySpecies::RoomInsect => None,
    }
}

/// Evaluate `shGetEnemySCUAttackPos` (`SLUS_202.28` `0x0011fbb0`, `Chacter/m3_scu.c:146-220`)
/// for Lying Figure acid spray ray `ray_idx` in `0..=4`.
pub fn compute_scu_fog_ray_origin(
    enemy_pos: Vec3,
    enemy_yaw: f32,
    ray_idx: u16,
) -> Option<EnemyAttackRayOrigin> {
    let origin = Vec3::new(
        enemy_pos.x,
        enemy_pos.y + SCU_FOG_ORIGIN_Y_OFFSET_MM,
        enemy_pos.z,
    );
    let raw = match ray_idx {
        0 => Vec3::new(enemy_yaw.sin() * 900.0, 0.0, enemy_yaw.cos() * 1000.0),
        1 => Vec3::new(
            enemy_yaw.sin() * 900.0,
            -SCU_FOG_SPREAD_RAD.cos() * 900.0,
            enemy_yaw.cos() * 1000.0,
        ),
        2 => Vec3::new(
            (enemy_yaw + SCU_FOG_SPREAD_RAD).sin() * 900.0,
            0.0,
            (enemy_yaw + SCU_FOG_SPREAD_RAD).cos() * 1000.0,
        ),
        3 => Vec3::new(
            enemy_yaw.sin() * 900.0,
            SCU_FOG_SPREAD_RAD.cos() * 900.0,
            enemy_yaw.cos() * 1000.0,
        ),
        4 => Vec3::new(
            (enemy_yaw - SCU_FOG_SPREAD_RAD).sin() * 900.0,
            0.0,
            (enemy_yaw - SCU_FOG_SPREAD_RAD).cos() * 1000.0,
        ),
        _ => return None,
    };
    let dir = raw.normalize_or_zero();
    (dir.length_squared() > 0.0).then_some(EnemyAttackRayOrigin { origin, dir })
}

/// Compute the authentic world-space attack origin and unit direction vector
/// (`shGetEnemyAttackStartPos` `SLUS_202.28` `0x00122150`).
///
/// - For `LyingFigure`, evaluates `shGetEnemySCUAttackPos` (`0x0011fbb0`) for ray `sub_index` (`0..=4`).
/// - For `MaryBoss` moth swarm (`68 | 69`), evaluates `shGetEnemyBOSAttackPos` (`0x00220df0`
///   lines 192–201): overhead at `(player_pos.x, player_pos.y - 1000.0, player_pos.z)` pointing `+Y`.
/// - For all other species, looks up the bone world matrix via `bone_world_matrix(bone_index)` and
///   transforms `local_origin` / `local_tip` identically to `sceVu0ApplyMatrix` in `m3_*.c`.
///   Returns `None` if no bone matrix is available so callers can fall back to `enSetSize`.
pub fn compute_enemy_attack_start_pos<F>(
    species: EnemySpecies,
    retail_attack_id: u32,
    sub_index: u16,
    enemy_pos: Vec3,
    enemy_yaw: f32,
    player_pos: Vec3,
    mut bone_world_matrix: F,
) -> Option<EnemyAttackRayOrigin>
where
    F: FnMut(usize) -> Option<Mat4>,
{
    if species == EnemySpecies::LyingFigure {
        return compute_scu_fog_ray_origin(enemy_pos, enemy_yaw, sub_index);
    }
    if species == EnemySpecies::MaryBoss && matches!(retail_attack_id, 68 | 69) {
        return Some(EnemyAttackRayOrigin {
            origin: Vec3::new(
                player_pos.x,
                player_pos.y + BOS_MOTH_SWARM_Y_OFFSET_MM,
                player_pos.z,
            ),
            dir: Vec3::Y,
        });
    }

    let spec = enemy_attack_bone_spec(species, retail_attack_id, sub_index)?;
    let bone_world = bone_world_matrix(spec.bone_index)?;
    let origin = bone_world.transform_point3(spec.local_origin);
    let tip = bone_world.transform_point3(spec.local_tip);
    let dir = (tip - origin).normalize_or_zero();
    (dir.length_squared() > 0.0).then_some(EnemyAttackRayOrigin { origin, dir })
}
