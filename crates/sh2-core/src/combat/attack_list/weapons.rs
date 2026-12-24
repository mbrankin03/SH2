use super::sfx::*;
use serde::{Deserialize, Serialize};

/// Weapon grip classification matching PS2/PC `gWeaponHandGrip` (`sh2pc.exe` `0x0088d2f0`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(u8)]
pub enum WeaponGrip {
    #[default]
    None = 0,
    Handgun = 1,
    Shotgun = 2,
    HuntingRifle = 3,
    HyperSpray = 4,
    WoodenPlank = 5,
    SteelPipe = 6,
    Chainsaw = 7,
    GreatKnife = 8,
    MariaRevolver = 9,
    MariaChineseCleaver = 10,
}

impl WeaponGrip {
    /// Return the corresponding authentic item ID (`sh2pc.exe` `0x005345f0` / `PlayerNowItemName`).
    pub const fn item_id(&self) -> Option<u32> {
        match self {
            Self::None => None,
            Self::Handgun => Some(4),
            Self::Shotgun => Some(6),
            Self::HuntingRifle => Some(8),
            Self::HyperSpray => Some(12),
            Self::WoodenPlank => Some(13),
            Self::SteelPipe => Some(14),
            Self::GreatKnife => Some(15),
            Self::Chainsaw => Some(16),
            Self::MariaRevolver => Some(10),
            Self::MariaChineseCleaver => Some(17),
        }
    }

    /// Return the corresponding authentic ammo item ID if firearm.
    pub const fn ammo_item_id(&self) -> Option<u32> {
        match self {
            Self::Handgun => Some(5),        // Handgun bullets
            Self::Shotgun => Some(7),        // Shotgun shells
            Self::HuntingRifle => Some(9),   // Rifle shells
            Self::MariaRevolver => Some(11), // Revolver bullets
            _ => None,
        }
    }

    /// Magazine / cylinder capacity.
    pub const fn magazine_capacity(&self) -> u32 {
        match self {
            Self::Handgun => 10,
            Self::Shotgun => 6,
            Self::HuntingRifle => 4,
            Self::MariaRevolver => 10,
            _ => 0,
        }
    }

    /// Per-gun dry-fire SFX ID (`PlayerRequestAttack`, `SLUS_202.28` `0x00110530` / `sh2pc.exe` `0x005343a0`).
    pub const fn dry_fire_sfx(&self) -> Option<u32> {
        match self {
            Self::Handgun | Self::MariaRevolver => Some(SE_HANDGUN_DRY_FIRE),
            Self::Shotgun => Some(SE_SHOTGUN_DRY_FIRE),
            Self::HuntingRifle => Some(SE_RIFLE_DRY_FIRE),
            _ => None,
        }
    }

    /// Whether this weapon is a firearm.
    pub const fn is_firearm(&self) -> bool {
        matches!(
            self,
            Self::Handgun | Self::Shotgun | Self::HuntingRifle | Self::MariaRevolver
        )
    }

    /// Whether this weapon is a melee weapon.
    pub const fn is_melee(&self) -> bool {
        matches!(
            self,
            Self::WoodenPlank
                | Self::SteelPipe
                | Self::Chainsaw
                | Self::GreatKnife
                | Self::MariaChineseCleaver
        )
    }

    /// Default kick/stomp variation index (`0x53b190`).
    /// 0: bare hands / handgun / spray / maria weapons
    /// 1: long guns (shotgun, rifle)
    /// 2: plank and pipe
    /// 3: great knife
    /// 4: chainsaw
    pub const fn kick_type(&self) -> usize {
        match self {
            Self::None
            | Self::Handgun
            | Self::HyperSpray
            | Self::MariaRevolver
            | Self::MariaChineseCleaver => 0,
            Self::Shotgun | Self::HuntingRifle => 1,
            Self::WoodenPlank | Self::SteelPipe => 2,
            Self::GreatKnife => 3,
            Self::Chainsaw => 4,
        }
    }

    /// Right-hand skeletal pose variation index (`3..=13`) from `PlayerCheckModelParts`
    /// (`SLUS_202.28` `0x001098d0`, `_DAT_003c83bc` passed to `sh2gfw_Set_JMSequip`).
    ///
    /// - `3`: Empty open right hand (`None`)
    /// - `7`: Handgun / Maria Revolver
    /// - `8`: Shotgun / Hunting Rifle
    /// - `9`: Steel Pipe
    /// - `10`: Wooden Plank / Maria Chinese Cleaver
    /// - `11`: Hyper Spray
    /// - `12`: Great Knife
    /// - `13`: Chainsaw
    #[must_use]
    pub const fn right_hand_pose_index(&self) -> u8 {
        match self {
            Self::None => 3,
            Self::Handgun | Self::MariaRevolver => 7,
            Self::Shotgun | Self::HuntingRifle => 8,
            Self::SteelPipe => 9,
            Self::WoodenPlank | Self::MariaChineseCleaver => 10,
            Self::HyperSpray => 11,
            Self::GreatKnife => 12,
            Self::Chainsaw => 13,
        }
    }

    /// Left-hand skeletal pose variation index (`14..=20` / `0x0e..=0x14`) from
    /// `PlayerCheckModelParts` (`SLUS_202.28` `0x001098d0`, `Chacter/m3_play.c:1846-1922`;
    /// retail PC `sh2pc.exe` `FUN_0052fa50` `0x0052fa50:8433-8519`, `_DAT_003c83c0` /
    /// `DAT_01fb80c0` passed as the left-hand slot to `sh2gfw_Set_JMSequip`).
    ///
    /// - `14` (`0x0e`): Relaxed open left hand (`None`, `Handgun`, `HyperSpray`, `Chainsaw`, or
    ///   stagger/damage `iVar4 == 2`)
    /// - `17` (`0x11`): Curled rifle/shotgun forestock grip (`Shotgun`, `HuntingRifle`)
    /// - `18` (`0x12`): Two-handed ready/swing grip (`SteelPipe` when `is_combat_ready_or_attacking`)
    /// - `19` (`0x13`): Carry grip (`WoodenPlank` idle/walk, `SteelPipe` idle/walk)
    /// - `20` (`0x14`): Great Knife two-handed grip (`GreatKnife`)
    #[must_use]
    pub const fn left_hand_pose_index(
        &self,
        is_combat_ready_or_attacking: bool,
        is_stagger_or_event: bool,
    ) -> u8 {
        match self {
            Self::None
            | Self::Handgun
            | Self::HyperSpray
            | Self::Chainsaw
            | Self::MariaRevolver
            | Self::MariaChineseCleaver => 0x0e,
            Self::Shotgun | Self::HuntingRifle => {
                if is_stagger_or_event {
                    0x0e
                } else {
                    0x11
                }
            }
            Self::WoodenPlank => {
                if is_stagger_or_event || is_combat_ready_or_attacking {
                    0x0e
                } else {
                    0x13
                }
            }
            Self::SteelPipe => {
                if is_stagger_or_event {
                    0x0e
                } else if is_combat_ready_or_attacking {
                    0x12
                } else {
                    0x13
                }
            }
            Self::GreatKnife => {
                if is_stagger_or_event {
                    0x0e
                } else {
                    0x14
                }
            }
        }
    }
}

/// Hyper Spray color/power tier (`DAT_0122b319` in `GameSaveSprayPower` `SLUS_202.28` `0x00290c20`).
///
/// Controls both particle tint (`shBattleAttackByHumanFog` `0x00121a40`) and enemy stun/kill
/// eligibility (`enCheckDamage` `SLUS_202.28` `0x001424dc` lines 814–822).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[repr(i8)]
pub enum HyperSprayColor {
    /// Rank `< 6` (`-1` / `0xff`): Purple spray (`0xff400040`), lowest stun power.
    Purple = -1,
    /// Rank `6..80` (`0`): White spray (`0xffc0c0c0`), standard stun.
    #[default]
    White = 0,
    /// Rank `80..100` (`1`): Yellow spray (`0xff40c0c0`), extended stun.
    Yellow = 1,
    /// Rank `>= 100` (`2`): Green spray (`0xff40ff40`), lethal to regular enemies and stuns bosses.
    Green = 2,
}

impl HyperSprayColor {
    /// Derive Hyper Spray tier from total ranking score (`GameSaveSprayPower`, `SLUS_202.28` `0x00290c20`).
    pub const fn from_rank_score(rank_total: u32) -> Self {
        if rank_total < 6 {
            Self::Purple
        } else if rank_total < 80 {
            Self::White
        } else if rank_total < 100 {
            Self::Yellow
        } else {
            Self::Green
        }
    }

    /// Authentic PS2/PC ABGR particle color (`shBattleAttackByHumanFog`, `SLUS_202.28` `0x00121a40`).
    pub const fn particle_abgr(&self) -> u32 {
        match self {
            Self::Purple => 0xff40_0040,
            Self::White => 0xffc0_c0c0,
            Self::Yellow => 0xff40_c0c0,
            Self::Green => 0xff40_ff40,
        }
    }

    /// Whether this spray color bypasses the boss/special-enemy filter in `enCheckDamage`
    /// (`SLUS_202.28` `0x001424dc` line 818: `enGetSprayPower() >= 2` or `< 0`).
    pub const fn affects_bosses(&self) -> bool {
        matches!(self, Self::Green | Self::Purple)
    }

    /// Whether this spray color is lethal to regular non-boss enemies (`Green` = `2`).
    pub const fn is_lethal_to_regular_enemies(&self) -> bool {
        matches!(self, Self::Green)
    }

    /// Numeric power value matching `DAT_0122b319` (`-1`, `0`, `1`, `2`).
    pub const fn raw_power(&self) -> i8 {
        *self as i8
    }
}
