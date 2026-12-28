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
/// James Quick Kick / Two-Footed Stomp exertion grunt SFX (`0x2b0d` = `11021`,
/// `SLUS_202.28` `PlayerCheckSoundUpper` `0x00284fd0`, `Chacter/m3_play_efect.c:654-658,812-823`
/// / `sh2pc.exe` `FUN_0054a1d0` `0x0054a1d0`, `sh2pc_00540000.c:6461-6465,6635-6644`).
pub const SE_KICK_STOMP_GRUNT: u32 = 0x2b0d;
/// Linear playback volume for [`SE_KICK_STOMP_GRUNT`] (`0x3f666666` = `0.9`,
/// `SLUS_202.28` `0x00284fd0:815,819` / `sh2pc.exe` `0x0054a1d0:6639,6642`).
pub const SE_KICK_STOMP_GRUNT_VOLUME: f32 = 0.9;
/// Clip-local 30 Hz frame triggering [`SE_KICK_STOMP_GRUNT`] on Quick Kick (`DAT_003c840b == 6`,
/// `SLUS_202.28` `0x00284fd0:814` / `sh2pc.exe` `0x0054a1d0:6638`).
pub const QUICK_KICK_SFX_FRAME: f32 = 8.0;
/// Clip-local 30 Hz frame triggering [`SE_KICK_STOMP_GRUNT`] on Two-Footed Stomp (`DAT_003c840b == 7`,
/// `SLUS_202.28` `0x00284fd0:818` / `sh2pc.exe` `0x0054a1d0:6641`).
pub const TWO_FOOTED_STOMP_SFX_FRAME: f32 = 4.0;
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
/// Stage 37 (`ps193`) hanging meat carcass hit impact SFX (`0x4720` = `18208`, `sh2pc.exe`
/// `FUN_005435c0` `0x005435c0`, `sh2pc_00540000.c:2376-2380`, `vol = 1.0`).
pub const SE_EDDIE_MEAT_HIT: u32 = 0x4720;
/// Guard/block recoil vocal grunt SFX (`0x2b0c` = `11020`, `PlayerCheckSoundUpper`
/// `SLUS_202.28` `0x00284fd0:575-577` / `sh2pc.exe` `FUN_0054a1d0` `0x0054a1d0:6378-6380`).
pub const SE_GUARD_RECOIL_VOCAL: u32 = 0x2b0c;
/// Guard/block recoil impact SFX (`0x2b3e` = `11070`, `PlayerCheckSoundUpper`
/// `SLUS_202.28` `0x00284fd0:575-577` / `sh2pc.exe` `FUN_0054a1d0` `0x0054a1d0:6378-6380`).
pub const SE_GUARD_RECOIL_IMPACT: u32 = 0x2b3e;
/// Authentic firearm enemy-hit SFX delay in seconds (`0.1f` = `0x3dcccccd`, `100 ms`), queued via
/// `enSoundSetQueue` (`SLUS_202.28` `0x00146d30` / `sh2pc.exe` `0x004a82b0`) from
/// `shBattleSetSoundDamage` (`0x001207c0` / `0x005435c0:2501-2506`) so gunshots never mask hit SFX.
pub const FIREARM_HIT_SFX_DELAY_SECS: f32 = 0.1;
/// Maximum simultaneous entries in the PS2/PC delayed enemy sound queue (`_DAT_00552448 < 8`,
/// `SLUS_202.28` `enSoundSetQueue` `0x00146d30`, `Enemy/en_common.c:3762`).
pub const ENEMY_HIT_SOUND_QUEUE_CAPACITY: usize = 8;

/// Resolves the exact `SLUS_202.28` `PlayerCheckSoundUpper` (`0x00284fd0`,
/// `Chacter/m3_play_efect.c:578-626`) / retail PC `sh2pc.exe` `FUN_0054a1d0`
/// (`0x0054a1d0`, `sh2pc_00540000.c:6381-6427`) enemy-on-James strike impact SE ID keyed by
/// retail PC `sh2_attack_list` `attack_id` (`+6` over `SLUS_202.28` prototype IDs).
///
/// - **Non-fatal (`!is_fatal`, `DAT_01fb8117 == 0`):**
///   - `44..=49 | 67` (`0x2c..=0x31 | 0x43`, standard monsters): `0x2b3d` (`11069`)
///   - `50` (`0x32`, Pyramid Head Great Knife horizontal): `0x3ef9` (`16121`)
///   - `56` (`0x38`, Twin Pyramid Head spear swing): `0x3efb` (`16123`)
///   - `60` (`0x3c`, Flesh Lips strike): `0x484a` / `0x484b` (`0x484a | ((rand_val ^ 0xff) & 1)`)
///   - `65` (`0x41`, Mary Boss tentacle strike, proto `0x3b`): `0x49a8` / `0x49a9`
///     (`0x49a8 | ((rand_val ^ 0xff) & 1)`)
/// - **Fatal (`is_fatal`, `DAT_01fb8117 != 0`):**
///   - `51` (`0x33`, Pyramid Head Great Knife overhead chop): `0x3ef8` (`16120`)
///   - `55` (`0x37`, Twin Pyramid Head spear thrust): `0x3efa` (`16122`)
#[must_use]
pub const fn resolve_player_damage_impact_sfx(
    attack_id: u32,
    is_fatal: bool,
    rand_val: u32,
) -> Option<u32> {
    if is_fatal {
        match attack_id {
            51 => Some(0x3ef8),
            55 => Some(0x3efa),
            _ => None,
        }
    } else {
        match attack_id {
            44..=49 | 67 => Some(0x2b3d),
            50 => Some(0x3ef9),
            56 => Some(0x3efb),
            60 => Some(0x484a | ((rand_val ^ 0xff) & 1)),
            65 => Some(0x49a8 | ((rand_val ^ 0xff) & 1)),
            _ => None,
        }
    }
}

/// One pending delayed hit SFX entry in [`EnemyHitSoundQueue`] (`enSoundSetQueue` `0x00146d30`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DelayedHitSoundEntry {
    /// Retail `sddata.bin` sound effect ID.
    pub se_id: u32,
    /// Linear playback volume (`0.0..=1.0`, `0x3f800000` = `1.0` for PH `0x3eee` & meat `0x4720`).
    pub volume: f32,
    /// Remaining delay in seconds before firing (`<= 0.0` emits and swap-removes).
    pub remaining_secs: f32,
}

/// Fixed 8-slot delayed enemy hit sound queue matching `SLUS_202.28` `enSoundSetQueue`
/// (`0x00146d30`, `Enemy/en_common.c:3757-3771`) and its per-frame drain in `enExecTask`
/// (`0x001413f0`, `Enemy/en_common.c:283-315`) / `sh2pc.exe` `FUN_004a82b0` (`0x004a82b0`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EnemyHitSoundQueue {
    entries: Vec<DelayedHitSoundEntry>,
}

impl EnemyHitSoundQueue {
    /// Creates an empty 8-slot delayed sound queue.
    #[must_use]
    pub fn new() -> Self {
        Self {
            entries: Vec::with_capacity(ENEMY_HIT_SOUND_QUEUE_CAPACITY),
        }
    }

    /// Enqueues `(se_id, volume)` to play after `delay_secs` seconds if fewer than `8` slots are
    /// occupied (`_DAT_00552448 < 8`, `enSoundSetQueue` `0x00146d30:3762`).
    pub fn push(&mut self, se_id: u32, volume: f32, delay_secs: f32) -> bool {
        if self.entries.len() >= ENEMY_HIT_SOUND_QUEUE_CAPACITY {
            return false;
        }
        self.entries.push(DelayedHitSoundEntry {
            se_id,
            volume,
            remaining_secs: delay_secs.max(0.0),
        });
        true
    }

    /// Advances all queued timers by `dt_secs` and drains every entry reaching `remaining_secs <= 0.0`
    /// into `out` (`enExecTask` `0x001413f0`, `Enemy/en_common.c:283-315`).
    pub fn tick_drain(&mut self, dt_secs: f32, out: &mut Vec<(u32, f32)>) {
        let dt = dt_secs.max(0.0);
        let mut i = 0;
        while i < self.entries.len() {
            self.entries[i].remaining_secs -= dt;
            if self.entries[i].remaining_secs <= 0.0 {
                let entry = self.entries.swap_remove(i);
                out.push((entry.se_id, entry.volume));
            } else {
                i += 1;
            }
        }
    }

    /// Clears all pending delayed hit SFX (used on session reset / room transitions).
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Returns the number of queued entries (`0..=8`).
    #[must_use]
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Returns `true` when no delayed hit SFX are queued.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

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
            // `sh2pc.exe` `FUN_005435c0` (`0x005435c0`, `sh2pc_00540000.c:2464-2488`):
            // `case 1, 2, 4, 6` (Handgun / Shotgun / Hunting Rifle) -> `0x3eee` (`16110`, vol `1.0`).
            WeaponGrip::SteelPipe => Some((0x3eef, 1.0)),
            WeaponGrip::WoodenPlank => Some((0x3ef0, 1.0)),
            WeaponGrip::Handgun | WeaponGrip::Shotgun | WeaponGrip::HuntingRifle => {
                Some((0x3eee, 1.0))
            }
            _ => Some((0x3ef2 + (rand_val & 3), 0.8)),
        },
        EnemySpecies::Mandarin => Some((0x2fde + (rand_val & 3), 1.0)),
        EnemySpecies::RoomInsect => None,
    }
}
