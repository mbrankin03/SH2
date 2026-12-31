//! Verified retail `.mdl` leg chain specifications for player, companion, and enemy bipeds
//! (`SH2-85`, `SH2-517`, `docs/13_3D_PHYSICS_FOOT_IK_AND_RAGDOLL_SPIKE.md` §4.2).

use crate::ai::creatures::EnemySpecies;

/// Bone index chain for one character leg in `.mdl` skeleton hierarchy.
///
/// Supports 3-bone (`nse.mdl`/`xoo.mdl`), 4-bone (`scu.mdl`), and 5-bone
/// (`hll_jms.mdl`/`lll_mar.mdl`/`mkn.mdl`) chains verified directly from retail `.mdl` headers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LegChainSpec {
    /// Upper-leg hip/thigh bone index (`parent == lower_root`).
    pub hip: usize,
    /// Upper-knee bone index (`parent == hip`).
    pub knee: usize,
    /// Optional lower-knee/shin bone index (`parent == knee`, probed by `PlayerCheckFootLine`).
    pub shin: Option<usize>,
    /// Ankle joint bone index (`parent == shin` if present, else `parent == knee`).
    pub ankle: usize,
    /// Optional toe/sole tip bone index (`parent == ankle`).
    pub toe: Option<usize>,
}

/// Complete two-leg IK rig specification for a character skeleton.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FootIkRigSpec {
    /// Upper-body root bone (`parent == 255`; `0` in `hll_jms`/`lll_mar`/`nse`/`xoo`,
    /// swapped to `1` in `mkn.mdl` & `scu.mdl`).
    pub upper_root: usize,
    /// Lower-body pelvis root bone (`parent == 255`; `1` in `hll_jms`/`lll_mar`/`nse`/`xoo`,
    /// swapped to `0` in `mkn.mdl` & `scu.mdl`).
    pub lower_root: usize,
    /// Left leg bone chain.
    pub left: LegChainSpec,
    /// Right leg bone chain.
    pub right: LegChainSpec,
}

impl FootIkRigSpec {
    /// James Sunderland rig verified from `hll_jms.mdl` (41 bones) & `hhh_jms.mdl` (71 bones),
    /// matching `PlayerCheckFootLine` (`0x001078f0`) and `shGetJamesFootPos` (`0x00110b60`).
    pub const JAMES: Self = Self {
        upper_root: 0,
        lower_root: 1,
        left: LegChainSpec {
            hip: 4,
            knee: 6,
            shin: Some(13),
            ankle: 25,
            toe: Some(29),
        },
        right: LegChainSpec {
            hip: 5,
            knee: 7,
            shin: Some(14),
            ankle: 26,
            toe: Some(30),
        },
    };

    /// Maria rig verified from `lll_mar.mdl` (36 bones), matching `MariaCheckFootLine` (`0x002262f0`).
    pub const MARIA: Self = Self {
        upper_root: 0,
        lower_root: 1,
        left: LegChainSpec {
            hip: 3,
            knee: 7,
            shin: Some(10),
            ankle: 20,
            toe: Some(24),
        },
        right: LegChainSpec {
            hip: 5,
            knee: 8,
            shin: Some(15),
            ankle: 22,
            toe: Some(26),
        },
    };

    /// Bubble Head Nurse (`0x207`) rig verified from retail `data/chr/nse/nse.mdl` (30 bones,
    /// 3-bone legs without separate shin or toe; feet `12`, `13`).
    pub const NSE: Self = Self {
        upper_root: 0,
        lower_root: 1,
        left: LegChainSpec {
            hip: 4,
            knee: 6,
            shin: None,
            ankle: 12,
            toe: None,
        },
        right: LegChainSpec {
            hip: 5,
            knee: 8,
            shin: None,
            ankle: 13,
            toe: None,
        },
    };

    /// Bubble Head Nurse variant (`0x20b`) rig verified from retail `data/chr/xoo/xoo.mdl`
    /// (30 bones, identical hierarchy and bind translations to `nse.mdl`).
    pub const XOO: Self = Self {
        upper_root: 0,
        lower_root: 1,
        left: LegChainSpec {
            hip: 4,
            knee: 6,
            shin: None,
            ankle: 12,
            toe: None,
        },
        right: LegChainSpec {
            hip: 5,
            knee: 8,
            shin: None,
            ankle: 13,
            toe: None,
        },
    };

    /// Mannequin (`0x201`) rig verified from retail `data/chr/mkn/mkn.mdl` (17 bones, 5-bone legs,
    /// **swapped root polarity**: `b00` = `lower_root`, `b01` = `upper_root`; feet `15`, `16`).
    pub const MKN: Self = Self {
        upper_root: 1,
        lower_root: 0,
        left: LegChainSpec {
            hip: 3,
            knee: 6,
            shin: Some(10),
            ankle: 13,
            toe: Some(15),
        },
        right: LegChainSpec {
            hip: 4,
            knee: 8,
            shin: Some(12),
            ankle: 14,
            toe: Some(16),
        },
    };

    /// Lying Figure (`0x200`) rig verified from retail `data/chr/scu/scu.mdl` (30 bones, 4-bone
    /// legs without separate toe, **swapped root polarity**: `b00` = `lower_root`,
    /// `b01` = `upper_root`; `shEnemySCU_EffectFoot` `0x0011ff30` bones `20`, `21`).
    ///
    /// Excluded from runtime upright Foot IK (`scu` crawls / writhes); retained for hierarchy
    /// verification and M5 ragdoll tooling.
    pub const SCU: Self = Self {
        upper_root: 1,
        lower_root: 0,
        left: LegChainSpec {
            hip: 7,
            knee: 10,
            shin: Some(13),
            ankle: 21,
            toe: None,
        },
        right: LegChainSpec {
            hip: 6,
            knee: 9,
            shin: Some(12),
            ankle: 20,
            toe: None,
        },
    };

    /// Returns the upright biped Foot IK rig for `species` (`nse`/`xoo`/`mkn` only; `scu`,
    /// bosses, `tyu`, and `arm` return `None` per `SH2-514` §1 & §5.1).
    #[inline]
    #[must_use]
    pub const fn for_enemy_species(species: EnemySpecies) -> Option<Self> {
        match species {
            EnemySpecies::Nurse => Some(Self::NSE),
            EnemySpecies::Mannequin => Some(Self::MKN),
            _ => None,
        }
    }

    /// Returns `true` if `parents` matches both root polarity and left/right leg chains.
    #[must_use]
    pub fn matches_parents(&self, parents: &[u8]) -> bool {
        let chain_ok = |c: LegChainSpec| {
            let max_b = c
                .hip
                .max(c.knee)
                .max(c.shin.unwrap_or(c.knee))
                .max(c.ankle)
                .max(c.toe.unwrap_or(c.ankle));
            if max_b >= parents.len() {
                return false;
            }
            if parents[c.hip] as usize != self.lower_root || parents[c.knee] as usize != c.hip {
                return false;
            }
            let ankle_parent_expected = match c.shin {
                Some(s) => {
                    if parents[s] as usize != c.knee {
                        return false;
                    }
                    s
                }
                None => c.knee,
            };
            if parents[c.ankle] as usize != ankle_parent_expected {
                return false;
            }
            c.toe.is_none_or(|t| parents[t] as usize == c.ankle)
        };
        self.upper_root < parents.len()
            && self.lower_root < parents.len()
            && parents[self.upper_root] == 255
            && parents[self.lower_root] == 255
            && chain_ok(self.left)
            && chain_ok(self.right)
    }
}

/// Returns `true` when upright biped creature Foot IK (`native-upgrade`) should execute on an
/// enemy's presentation pose buffer strictly after hitbox writeback (`actors.rs:274`).
///
/// Strictly disabled for `Ps2Authentic`/`Sh2ee` (`!enabled`), non-biped/crawl species (`scu`,
/// bosses, `tyu`, `arm`), and `Down`/`Dying`/`Grapple`/`Crawl` states.
#[inline]
#[must_use]
pub const fn is_enemy_foot_ik_active(
    enabled: bool,
    species: EnemySpecies,
    is_dead: bool,
    is_downed: bool,
    is_grappling: bool,
    is_crawling: bool,
) -> bool {
    enabled
        && FootIkRigSpec::for_enemy_species(species).is_some()
        && !is_dead
        && !is_downed
        && !is_grappling
        && !is_crawling
}
