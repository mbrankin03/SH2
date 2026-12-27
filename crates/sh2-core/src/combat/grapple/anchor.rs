//! Pure Spatial Kinematics and Anchor Positioning for Silent Hill 2 Grapples.
//!
//! Ground truth decompiled from `prototype_extracted/SLUS_202.28`:
//! - `PlayerCheckHuggedPos` (`0x0021bdc0`): Evaluates 3D coordinates relative to James's look vector
//!   and character yaw, anchoring the creature to James (or James to the creature).

use super::tables::{get_grapple_spec, BestiaryId, GrappleFacingMode, PS2_HUGGING_POS};
use crate::animation::{AnimationClip, JamesBasicClips};
use crate::collision::{CollisionConfig, CollisionWorld};
use glam::Vec3;

/// Relative 3D anchoring specifications and animation parameters for a creature grappling James.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GrappleAnchor {
    /// Forward distance from James along his look direction (in millimeters).
    pub forward_dist: f32,
    /// Lateral distance perpendicular to James's look direction (+X = to James's right).
    pub lateral_dist: f32,
    /// Vertical world elevation adjustment for creature rendering during grapple (in millimeters).
    pub vertical_offset: f32,
    /// Normal non-grapple vertical world elevation (in millimeters).
    pub default_height_offset: f32,
    /// Authentic animation clip played by James while caught in this grapple.
    pub struggle_clip: AnimationClip,
}

impl GrappleAnchor {
    /// Returns the authentic PS2 grapple anchor for species that possess a Type-6 hugging/grapple
    /// attack in `SLUS_202.28` (`PlayerCheckHuggingAttack` `0x00110070`, `Chacter/m3_play.c:5010-5028`;
    /// `PlayerMove` `0x0021f7a8..0x0021fc18`, `Chacter/m3_play_common.c:1612-1630`; `hugging_pos[5]`
    /// at `0x0034c200`).
    ///
    /// Returns `None` for `LyingFigure`, `Mannequin`, `BubbleHeadNurse`, `Mandarin`, and `Creeper`,
    /// which have no `PlayerCheckHuggedPos` / Type-6 hug attacks in `SLUS_202.28` or `sh2pc.exe`.
    #[must_use]
    pub const fn try_for_species(species: BestiaryId) -> Option<Self> {
        match species {
            BestiaryId::PyramidHead => Some(Self {
                forward_dist: PS2_HUGGING_POS[1][2],
                lateral_dist: PS2_HUGGING_POS[1][0],
                vertical_offset: 0.0,
                default_height_offset: 0.0,
                struggle_clip: JamesBasicClips::STRUGGLE_CHOKE_LIFT,
            }),
            BestiaryId::AbstractDaddy => Some(Self {
                forward_dist: PS2_HUGGING_POS[2][2],
                lateral_dist: PS2_HUGGING_POS[2][0],
                vertical_offset: 0.0,
                default_height_offset: 0.0,
                struggle_clip: JamesBasicClips::STRUGGLE_DADDY,
            }),
            BestiaryId::FleshLips => Some(Self {
                forward_dist: PS2_HUGGING_POS[0][2],
                lateral_dist: PS2_HUGGING_POS[0][0],
                vertical_offset: -PS2_HUGGING_POS[0][1],
                default_height_offset: -PS2_HUGGING_POS[0][1],
                struggle_clip: JamesBasicClips::STRUGGLE_OVERHEAD,
            }),
            BestiaryId::MaryBoss => Some(Self {
                forward_dist: PS2_HUGGING_POS[4][2],
                lateral_dist: PS2_HUGGING_POS[4][0],
                vertical_offset: -PS2_HUGGING_POS[4][1],
                default_height_offset: -PS2_HUGGING_POS[4][1],
                struggle_clip: JamesBasicClips::STRUGGLE_CHOKE_MARY,
            }),
            BestiaryId::LyingFigure
            | BestiaryId::Mannequin
            | BestiaryId::BubbleHeadNurse
            | BestiaryId::Mandarin
            | BestiaryId::Creeper => None,
        }
    }

    /// Retrieve the authentic PS2 grapple anchor configuration for a creature species.
    ///
    /// Species with Type-6 hug attacks (`PyramidHead`, `AbstractDaddy`, `FleshLips`, `MaryBoss`)
    /// use exact `SLUS_202.28` `hugging_pos[5]` (`0x0034c200`) vectors. Non-grappling species
    /// (`LyingFigure`, `Mannequin`, `BubbleHeadNurse`, `Mandarin`, `Creeper`) have no hug attack in
    /// `PlayerCheckHuggingAttack` (`0x00110070`) and therefore report zero grapple offset
    /// (`forward_dist = 0.0`, `lateral_dist = 0.0`), preserving only baseline render elevation.
    pub const fn for_species(species: BestiaryId) -> Self {
        if let Some(anchor) = Self::try_for_species(species) {
            return anchor;
        }
        match species {
            BestiaryId::Mandarin => Self {
                forward_dist: 0.0,
                lateral_dist: 0.0,
                vertical_offset: 0.0,
                default_height_offset: 0.0,
                struggle_clip: JamesBasicClips::STRUGGLE_TORSO,
            },
            BestiaryId::Creeper => Self {
                forward_dist: 0.0,
                lateral_dist: 0.0,
                vertical_offset: 0.0,
                default_height_offset: 0.0,
                struggle_clip: JamesBasicClips::STRUGGLE_LEG,
            },
            _ => Self::default_fallback(),
        }
    }

    /// Zero-offset fallback anchor for non-grappling or unspecified creature IDs
    /// (`SLUS_202.28` `PlayerCheckHuggingAttack` `0x00110070` returns immediately for non-hug IDs).
    pub const fn default_fallback() -> Self {
        Self {
            forward_dist: 0.0,
            lateral_dist: 0.0,
            vertical_offset: 0.0,
            default_height_offset: 0.0,
            struggle_clip: JamesBasicClips::STRUGGLE_TORSO,
        }
    }

    /// Compute the world-space target position for the creature relative to James (1:1 `PlayerCheckHuggedPos`).
    #[inline]
    pub fn compute_world_anchor(&self, player_pos: Vec3, player_yaw: f32) -> Vec3 {
        let forward = Vec3::new(player_yaw.sin(), 0.0, player_yaw.cos());
        let right = Vec3::new(player_yaw.cos(), 0.0, -player_yaw.sin());
        player_pos + forward * self.forward_dist + right * self.lateral_dist
    }
}

/// Compute creature world-space position and yaw coupling relative to James.
///
/// Implements 1:1 `PlayerCheckHuggedPos` (`0x0021bdc0`):
/// - Rotates lateral ($X$) and forward ($Z$) offsets by James's current yaw angle.
/// - Adjusts vertical ($Y$) position in world space.
/// - Determines creature yaw alignment based on facing mode.
#[inline]
pub fn compute_grapple_coupling(
    player_pos: Vec3,
    player_yaw: f32,
    offset: Vec3,
    facing: GrappleFacingMode,
) -> (Vec3, f32) {
    let sin = player_yaw.sin();
    let cos = player_yaw.cos();

    // SH2 coordinate frame: local X is lateral (+right), Z is forward
    let world_x = player_pos.x + (offset.x * cos + offset.z * sin);
    let world_y = player_pos.y + offset.y;
    let world_z = player_pos.z + (-offset.x * sin + offset.z * cos);

    let creature_yaw = match facing {
        GrappleFacingMode::FaceTarget => player_yaw + std::f32::consts::PI,
        GrappleFacingMode::SameDirection => player_yaw,
    };

    (Vec3::new(world_x, world_y, world_z), creature_yaw)
}

/// Helper to compute creature transform directly from its `BestiaryId`.
#[inline]
pub fn compute_creature_grapple_transform(
    species: BestiaryId,
    player_pos: Vec3,
    player_yaw: f32,
) -> (Vec3, f32) {
    compute_creature_grapple_transform_ex(species, false, player_pos, player_yaw)
}

/// Computes creature transform relative to James with rear-grab support for Abstract Daddy
/// (`PS2_HUGGING_POS[3]` `[0.0, 0.0, 176.7915]`, same facing, `SLUS 0x0021fb80`).
#[inline]
pub fn compute_creature_grapple_transform_ex(
    species: BestiaryId,
    is_rear: bool,
    player_pos: Vec3,
    player_yaw: f32,
) -> (Vec3, f32) {
    if species == BestiaryId::AbstractDaddy && is_rear {
        let offset = Vec3::new(
            PS2_HUGGING_POS[3][0],
            PS2_HUGGING_POS[3][1],
            PS2_HUGGING_POS[3][2],
        );
        return compute_grapple_coupling(
            player_pos,
            player_yaw,
            offset,
            GrappleFacingMode::SameDirection,
        );
    }
    if let Some(spec) = get_grapple_spec(species) {
        compute_grapple_coupling(player_pos, player_yaw, spec.anchor_offset, spec.facing_mode)
    } else {
        let anchor = GrappleAnchor::for_species(species);
        let pos = anchor.compute_world_anchor(player_pos, player_yaw);
        (pos, player_yaw + std::f32::consts::PI)
    }
}

/// Determines whether an Abstract Daddy (`kind == 0x204`) grapple is a rear grab
/// (`DAT_003c8414` / `DAT_01fb811b`).
///
/// Verified 1:1 against `SLUS_202.28` `Chacter/m3_play.c:785-802` and retail PC `sh2pc.exe`
/// `docs/decomp/sh2pc/sh2pc_00530000.c:2208-2232`:
/// - `diff = wrap_pi(enemy_yaw - player_yaw)`.
/// - Returns `true` when `-FRAC_PI_2 <= diff && diff < FRAC_PI_2` (same hemisphere as James,
///   i.e. grabbing from behind), and `false` otherwise (`diff < -FRAC_PI_2 || diff >= FRAC_PI_2`).
/// - Always returns `false` for non-Abstract Daddy species.
#[inline]
pub fn compute_grapple_is_rear(species: BestiaryId, enemy_yaw: f32, player_yaw: f32) -> bool {
    if species != BestiaryId::AbstractDaddy {
        return false;
    }
    let mut diff = enemy_yaw - player_yaw;
    while diff > std::f32::consts::PI {
        diff -= std::f32::consts::TAU;
    }
    while diff < -std::f32::consts::PI {
        diff += std::f32::consts::TAU;
    }
    (-std::f32::consts::FRAC_PI_2..std::f32::consts::FRAC_PI_2).contains(&diff)
}

/// Retail PC `PlayerCheckHuggedPos` slew rate (mm/s) and facing inversion flag
/// (`sh2pc.exe` `sh2pc_00550000.c:5004-5033`).
///
/// **Prototype vs. Retail PC Drift:** `SLUS_202.28` `m3_play_common.c:1612-1630` used a uniform
/// `500.0 mm/s` across all 5 boss grab entries and included `0x4e57` (`DEATH`) on Mary Tentacle;
/// retail PC `sh2pc.exe` tuned per-boss speeds (`100`/`500`/`250`/`750` mm/s) and omitted
/// `0x4e57` and all breakout release clips (`0x4e40`, `0x4e49`, `0x4e4c`, `0x4e50`, `0x4e59`)
/// and Mary moth swarm (`0x4e52..=0x4e55`), leaving slew at `0.0 mm/s` for those clips.
#[inline]
pub const fn hugged_slew_spec_pc(
    species: BestiaryId,
    hug_id: u32,
    is_rear: bool,
) -> Option<([f32; 4], f32, bool)> {
    match species {
        BestiaryId::FleshLips => Some((PS2_HUGGING_POS[0], 500.0, true)),
        BestiaryId::PyramidHead => Some((PS2_HUGGING_POS[1], 100.0, true)),
        BestiaryId::AbstractDaddy => {
            if is_rear {
                Some((PS2_HUGGING_POS[3], 250.0, false))
            } else {
                Some((PS2_HUGGING_POS[2], 250.0, true))
            }
        }
        BestiaryId::MaryBoss if hug_id != 69 => Some((PS2_HUGGING_POS[4], 750.0, true)),
        _ => None,
    }
}

/// Slews James toward the active boss `PlayerCheckHuggedPos` (`SLUS_202.28` `0x0021bdc0` /
/// `sh2pc.exe` `0x005565d0`, `sh2pc_00550000.c:5004-5033`) anchor and clamps horizontal XZ
/// motion against `.cld` walls via [`CollisionWorld::resolve_character_movement_walls_only`]
/// so boss grabs never drag James outside room boundaries.
#[allow(clippy::too_many_arguments)]
pub fn apply_player_hugged_slew(
    species: BestiaryId,
    hug_id: u32,
    is_rear: bool,
    enemy_pos: Vec3,
    enemy_yaw: f32,
    player_pos: &mut Vec3,
    player_yaw: &mut f32,
    collision: Option<&CollisionWorld>,
    dt: f32,
) {
    let Some((h, slew_mm_s, face_opposite)) = hugged_slew_spec_pc(species, hug_id, is_rear) else {
        return;
    };
    let prev_pos = *player_pos;
    let (sin_e, cos_e) = enemy_yaw.sin_cos();
    let target_x = enemy_pos.x + h[0] * cos_e + h[2] * sin_e;
    let target_y = enemy_pos.y + h[1];
    let target_z = enemy_pos.z - h[0] * sin_e + h[2] * cos_e;
    let step = slew_mm_s * dt;
    let close = |target: f32, cur: f32| -> f32 {
        let d = target - cur;
        if d.abs() <= step {
            target
        } else {
            cur + d.signum() * step
        }
    };
    player_pos.x = close(target_x, player_pos.x);
    player_pos.y = close(target_y, player_pos.y);
    player_pos.z = close(target_z, player_pos.z);

    if let Some(world) = collision {
        let cfg = CollisionConfig::default();
        let clamped = world.resolve_character_movement_walls_only(prev_pos, *player_pos, &cfg);
        player_pos.x = clamped.x;
        player_pos.z = clamped.z;
    }

    let mut target_yaw = if face_opposite {
        enemy_yaw + std::f32::consts::PI
    } else {
        enemy_yaw
    };
    while target_yaw > std::f32::consts::PI {
        target_yaw -= std::f32::consts::TAU;
    }
    while target_yaw < -std::f32::consts::PI {
        target_yaw += std::f32::consts::TAU;
    }
    let mut dyaw = target_yaw - *player_yaw;
    while dyaw > std::f32::consts::PI {
        dyaw -= std::f32::consts::TAU;
    }
    while dyaw < -std::f32::consts::PI {
        dyaw += std::f32::consts::TAU;
    }
    let yaw_step = std::f32::consts::TAU * dt;
    *player_yaw += dyaw.clamp(-yaw_step, yaw_step);
}

/// Immediately grounds James on `BreakingOut` entry via `PlayerSetHeight`
/// (`SLUS_202.28` `0x00107aa0`, invoked by `PlayerSetHitColumn` `0x00108260:1160` when
/// `lower_step == 3` / breakout release), falling back to `fallback_y` when no `.cld` floor
/// world is loaded (e.g. headless unit tests).
pub fn ground_player_on_breakout(
    player_pos: &mut Vec3,
    fallback_y: f32,
    collision: Option<&CollisionWorld>,
) {
    if let Some(world) = collision {
        if let Some(floor_y) =
            world.sample_floor_height(player_pos.x, player_pos.z, player_pos.y, 250.0, 3000.0)
        {
            player_pos.y = floor_y;
            return;
        }
    }
    player_pos.y = fallback_y;
}
