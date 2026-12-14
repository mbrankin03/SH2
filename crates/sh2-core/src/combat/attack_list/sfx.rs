use super::WeaponGrip;

/// Handgun & Maria Revolver gunshot SFX (`0x2b14` = `11028`, `SLUS_202.28` `0x00120cf0` / `sh2pc.exe` `0x00543b27`).
pub const SE_HANDGUN_SHOT: u32 = 11028;
/// Handgun & Maria Revolver dry-fire click SFX (`0x2b16` = `11030`, `PlayerRequestAttack` `0x00110530` / `0x005343a0`).
pub const SE_HANDGUN_DRY_FIRE: u32 = 11030;
/// Shotgun gunshot SFX (`0x2b2b` = `11051`, `shBattleAttackByHumanGunshotTypeB` `0x00120f30` / `0x00543bc0`).
pub const SE_SHOTGUN_SHOT: u32 = 11051;
/// Shotgun dry-fire click SFX (`0x2b2c` = `11052`, `PlayerRequestAttack` `0x00110530` / `0x005343a0`).
pub const SE_SHOTGUN_DRY_FIRE: u32 = 11052;
/// Hunting Rifle gunshot SFX (`0x2b28` = `11048`, `shBattleAttackByHumanGunshotTypeA` `0x00120cf0` / `0x00543b20`).
pub const SE_RIFLE_SHOT: u32 = 11048;
/// Hunting Rifle dry-fire click SFX (`0x2b29` = `11049`, `PlayerRequestAttack` `0x00110530` / `0x005343a0`).
pub const SE_RIFLE_DRY_FIRE: u32 = 11049;
/// Hyper Spray hiss SFX (`0x2b27` = `11047`, `voice.afs[37]`, `shBattleAttackByHumanFog` `0x00121a40` / `m3_play_efect.c:997-1007`).
pub const SE_HYPER_SPRAY_SHOT: u32 = 11047;
/// Chainsaw start & idle engine loop SFX (`0x2b24` = `11044`, `voice.afs[17]`, `SLUS_202.28` `m3_play.c:2636`, `m3_play_efect.c:979-984`).
pub const SE_CHAINSAW_IDLE_START: u32 = 11044;
/// Chainsaw attack rev loop SFX (`0x2b25` = `11045`, `voice.afs[16]`, `SLUS_202.28` `m3_play.c:2966`, `m3_play_efect.c:980-985`).
pub const SE_CHAINSAW_ATTACK_REV: u32 = 11045;
/// Chainsaw attack SFX (`0x2b26` = `11046`).
pub const SE_CHAINSAW_ATTACK: u32 = 11046;

/// Returns `true` if `se_id` is a continuous tracked `voice.afs` weapon loop managed by
/// `SeCallPos` / `shSdSeStop` (`m3_play_efect.c:976-1009`) rather than an untracked one-shot.
#[inline]
pub const fn is_continuous_weapon_sfx(se_id: u32) -> bool {
    matches!(
        se_id,
        SE_CHAINSAW_IDLE_START | SE_CHAINSAW_ATTACK_REV | SE_HYPER_SPRAY_SHOT
    )
}
/// Wooden Plank impact/swing SFX (`11032`).
pub const SE_PLANK_SWING: u32 = 11032;
/// Steel Pipe / Kick / Stomp SFX (`11040`).
pub const SE_PIPE_OR_FINISH: u32 = 11040;
/// Melee air swish SFX (`11027`).
pub const SE_MELEE_SWISH: u32 = 11027;
/// Firearm reload click SFX (`11029`).
pub const SE_FIREARM_RELOAD: u32 = 11029;
/// Wooden Plank wall-rebound clank SFX (`0x2b18` = `11032`, `m3_play.c:1421`).
pub const SE_PLANK_WALL_HIT: u32 = 11032;
/// Great Knife wall-rebound clank SFX (`0x2b1d` = `11037`, `m3_play.c:1387`).
pub const SE_GREAT_KNIFE_WALL_HIT: u32 = 11037;
/// Steel Pipe wall-rebound clank SFX (`0x2b20` = `11040`, `m3_play.c:1418`).
pub const SE_PIPE_WALL_HIT: u32 = 11040;
/// Chainsaw wall-rebound clank SFX (`0x2b30` = `11056`, `m3_play.c:1383`).
pub const SE_CHAINSAW_WALL_HIT: u32 = 11056;
/// Maria's Chinese Cleaver wall-rebound clank SFX (`0x428b` = `17035`, `sh2pc.exe` `0x005355b6`,
/// `sh2pc_00530000.c:2521`).
pub const SE_CLEAVER_WALL_HIT: u32 = 0x428b;
/// Chainsaw enemy-hit flesh impact SFX (`0x2b26` = `11046`, `shBattleSetSoundDamage` `0x001207c0` L123).
pub const SE_CHAINSAW_ENEMY_HIT: u32 = 0x2b26;
/// Stomp / kick finishing blow enemy-hit impact SFX (`0x2b19` = `11033`, `shBattleSetSoundDamage` `0x001207c0` L130).
pub const SE_STOMP_ENEMY_HIT: u32 = 0x2b19;

/// Resolves the exact `SLUS_202.28` `shBattleSetSoundDamage` (`0x001207c0`,
/// `Chacter/sh_character_battle.c:100-250`) enemy-hit impact `(se_id, volume)` when the player
/// damages or finishes an enemy.
///
/// - Hyper Spray (`cVar1 == 8 || 9`): silent (`None`).
/// - Chainsaw (`cVar1 == 0x17 || 0x18`): `0x2b26` @ `0.8`.
/// - Stomp / Kick (`cVar1 == 0x19..=0x22`): `0x2b19` @ `0.8`.
/// - Otherwise (when `!enemy_was_dead`): per-species impact bank (`0x2eef..` Lying Figure,
///   `0x30d5..` Mannequin, `0x2fb0..` Creeper, `0x4845..` Flesh Lips, `0x477d..` Abstract Daddy,
///   `0x471b..` Eddie, `0x49aa..` Mary Boss, `0x2f51..` Nurse, `0x3eee..` Pyramid Head,
///   `0x2fde..` Mandarin).
#[must_use]
pub const fn resolve_enemy_hit_sfx(
    species: crate::ai::creatures::EnemySpecies,
    weapon: WeaponGrip,
    is_stomp: bool,
    enemy_was_dead: bool,
    rand_val: u32,
) -> Option<(u32, f32)> {
    use crate::ai::creatures::EnemySpecies;

    if matches!(weapon, WeaponGrip::HyperSpray) {
        return None;
    }
    if matches!(weapon, WeaponGrip::Chainsaw) {
        return Some((SE_CHAINSAW_ENEMY_HIT, 0.8));
    }
    if is_stomp {
        return Some((SE_STOMP_ENEMY_HIT, 0.8));
    }
    if enemy_was_dead {
        return None;
    }

    match species {
        EnemySpecies::LyingFigure => Some((0x2eef + (rand_val & 3), 1.0)),
        EnemySpecies::Mannequin => Some((0x30d5 + (rand_val & 3), 1.0)),
        EnemySpecies::Creeper => Some((0x2fb0 + (rand_val % 6), 0.5)),
        EnemySpecies::FleshLips => Some((0x4845 + (rand_val % 3), 1.0)),
        EnemySpecies::AbstractDaddy => Some((0x477d + (rand_val & 3), 0.8)),
        EnemySpecies::Eddie => Some((0x471b + (rand_val & 3), 1.0)),
        EnemySpecies::MaryBoss => Some((0x49aa + (rand_val & 3), 0.8)),
        EnemySpecies::Nurse => Some((0x2f51 + (rand_val & 3), 1.0)),
        EnemySpecies::PyramidHead | EnemySpecies::TwinPyramidHead => match weapon {
            WeaponGrip::SteelPipe => Some((0x3eef, 1.0)),
            WeaponGrip::WoodenPlank => Some((0x3ef0, 1.0)),
            WeaponGrip::Handgun => Some((0x3eee, 1.0)),
            _ => Some((0x3ef2 + (rand_val & 3), 0.8)),
        },
        EnemySpecies::Mandarin => Some((0x2fde + (rand_val & 3), 1.0)),
        EnemySpecies::RoomInsect => None,
    }
}
