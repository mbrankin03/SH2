//! On-demand enemy model/animation asset cache with stage-transition eviction (`SH2-181`).
//!
//! Avoids synchronously loading all 12 enemy `.mdl`/`.anm` files at startup before the title
//! screen, lazy-loads only the species spawned in the active room/arena, and evicts unused
//! species on stage transitions.

use crate::async_loader::warm_cache::{WarmAssetLru, WarmCachePolicy};
use sh2_core::ai::creatures::EnemySpecies;
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::RenderContext;

use super::{
    load_character_asset, CharacterAsset, CharacterTextureSource, PreparedCharacterTextureSlot,
};

/// Dense slot identifier for the 12 retail enemy/boss character rigs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub(crate) enum EnemyAssetSlot {
    /// Lying Figure (`scu.mdl` / `scu.anm`, Bestiary ID 1).
    Scu = 0,
    /// Mannequin (`mkn.mdl` / `mkn.anm`, Bestiary ID 2).
    Mkn = 1,
    /// Bubble Head Nurse (`nse.mdl` / `nse.anm`, Bestiary ID 3).
    Nse = 2,
    /// Dark / Variant Bubble Head Nurse (`xoo.mdl` / `xoo.anm`).
    Xoo = 3,
    /// Pyramid Head (`red.mdl` / `red.anm`, Bestiary ID 4).
    Red = 4,
    /// Pyramid Head Spear / Twin (`oni.mdl` / `oni.anm`).
    Oni = 5,
    /// Abstract Daddy (`pap.mdl` / `pap.anm`, Bestiary ID 5).
    Pap = 6,
    /// Flesh Lips (`ike.mdl` / `ike.anm`, Bestiary ID 6).
    Ike = 7,
    /// Mandarin (`arm.mdl` / `arm.anm`, Bestiary ID 7).
    Arm = 8,
    /// Creeper (`tyu.mdl` / `tyu.anm`, Bestiary ID 8).
    Tyu = 9,
    /// Mary Final Boss (`bos.mdl` / `bos.anm`, Bestiary ID 9).
    Bos = 10,
    /// Eddie Boss (`lll_edi.mdl` / `lll_edi.anm`).
    Edi = 11,
}

impl EnemyAssetSlot {
    /// Total number of distinct enemy asset slots.
    pub const COUNT: usize = 12;

    /// Returns the dense array index (`0..Self::COUNT`).
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Maps a Bestiary creature ID (`1..=9`) to its corresponding [`EnemyAssetSlot`].
    #[inline]
    pub const fn from_creature_id(creature_id: u32) -> Option<Self> {
        match creature_id {
            1 => Some(Self::Scu),
            2 => Some(Self::Mkn),
            3 => Some(Self::Nse),
            4 => Some(Self::Red),
            5 => Some(Self::Pap),
            6 => Some(Self::Ike),
            7 => Some(Self::Arm),
            8 => Some(Self::Tyu),
            9 => Some(Self::Bos),
            _ => None,
        }
    }

    /// Maps an [`EnemySpecies`] (`0x200..=0x20b`) and dark-nurse flag to its [`EnemyAssetSlot`].
    #[inline]
    pub const fn from_species(species: EnemySpecies, is_dark_nurse: bool) -> Option<Self> {
        match species {
            EnemySpecies::LyingFigure => Some(Self::Scu),
            EnemySpecies::Mannequin => Some(Self::Mkn),
            EnemySpecies::Nurse if is_dark_nurse => Some(Self::Xoo),
            EnemySpecies::Nurse => Some(Self::Nse),
            EnemySpecies::PyramidHead => Some(Self::Red),
            EnemySpecies::TwinPyramidHead => Some(Self::Oni),
            EnemySpecies::AbstractDaddy => Some(Self::Pap),
            EnemySpecies::FleshLips => Some(Self::Ike),
            EnemySpecies::Mandarin => Some(Self::Arm),
            EnemySpecies::Creeper => Some(Self::Tyu),
            EnemySpecies::MaryBoss => Some(Self::Bos),
            EnemySpecies::Eddie => Some(Self::Edi),
            EnemySpecies::RoomInsect => None,
        }
    }

    /// Returns `(display_name, mdl_rel_paths, anm_rel_paths)` for this enemy slot.
    pub const fn asset_spec(
        self,
    ) -> (
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
    ) {
        match self {
            Self::Scu => (
                "Lying Figure (scu)",
                &["data/chr/scu/scu.mdl"],
                &["data/chr/scu/scu.anm"],
            ),
            Self::Mkn => (
                "Mannequin (mkn)",
                &["data/chr/mkn/mkn.mdl"],
                &["data/chr/mkn/mkn.anm"],
            ),
            Self::Nse => (
                "Bubble Head Nurse (nse)",
                &["data/chr/nse/nse.mdl"],
                &["data/chr/nse/nse.anm"],
            ),
            Self::Xoo => (
                "Bubble Head Nurse Variant (xoo)",
                &["data/chr/xoo/xoo.mdl"],
                &["data/chr/xoo/xoo.anm"],
            ),
            Self::Red => (
                "Pyramid Head (red)",
                &["data/chr/red/red.mdl"],
                &["data/chr/red/red.anm"],
            ),
            Self::Oni => (
                "Pyramid Head Spear (oni)",
                &["data/chr/oni/oni.mdl"],
                &["data/chr/oni/oni.anm"],
            ),
            Self::Pap => (
                "Abstract Daddy (pap)",
                &["data/chr/pap/pap.mdl"],
                &["data/chr/pap/pap.anm"],
            ),
            Self::Ike => (
                "Flesh Lips (ike)",
                &["data/chr/ike/ike.mdl"],
                &["data/chr/ike/ike.anm"],
            ),
            Self::Arm => (
                "Mandarin (arm)",
                &["data/chr/arm/arm.mdl"],
                &["data/chr/arm/arm.anm"],
            ),
            Self::Tyu => (
                "Creeper (tyu)",
                &["data/chr/tyu/tyu.mdl"],
                &["data/chr/tyu/tyu.anm"],
            ),
            Self::Bos => (
                "Mary Final Boss (bos)",
                &["data/chr/bos/bos.mdl"],
                &["data/chr/bos/bos.anm"],
            ),
            Self::Edi => (
                "Eddie Boss (lll_edi)",
                &["data/chr/edi/lll_edi.mdl"],
                &["data/chr/edi/lll_edi.anm"],
            ),
        }
    }
}

const ALL_ENEMY_SLOTS: [EnemyAssetSlot; EnemyAssetSlot::COUNT] = [
    EnemyAssetSlot::Scu,
    EnemyAssetSlot::Mkn,
    EnemyAssetSlot::Nse,
    EnemyAssetSlot::Xoo,
    EnemyAssetSlot::Red,
    EnemyAssetSlot::Oni,
    EnemyAssetSlot::Pap,
    EnemyAssetSlot::Ike,
    EnemyAssetSlot::Arm,
    EnemyAssetSlot::Tyu,
    EnemyAssetSlot::Bos,
    EnemyAssetSlot::Edi,
];

/// Fixed-slot cache of lazy-loaded enemy [`CharacterAsset`]s backed by a byte-budgeted warm LRU
/// (`SH2-181`, `SH2-456`).
pub(crate) struct EnemyAssetCache {
    slots: [Option<CharacterAsset>; EnemyAssetSlot::COUNT],
    attempted: [bool; EnemyAssetSlot::COUNT],
    warm_cache: WarmAssetLru<EnemyAssetSlot, CharacterAsset>,
}

impl Default for EnemyAssetCache {
    fn default() -> Self {
        Self::new()
    }
}

impl EnemyAssetCache {
    /// Creates an empty cache with zero models loaded at startup.
    pub fn new() -> Self {
        Self {
            slots: std::array::from_fn(|_| None),
            attempted: [false; EnemyAssetSlot::COUNT],
            warm_cache: WarmAssetLru::default_desktop(),
        }
    }

    /// Updates warm-cache policy and byte budget, purging stale-policy entries immediately (`SH2-456`).
    pub fn set_warm_policy_and_budget(
        &mut self,
        quality: WorldTextureQuality,
        enable_sh2ee_world_fixes: bool,
        budget_bytes: usize,
    ) -> bool {
        let policy = WarmCachePolicy::new(quality, enable_sh2ee_world_fixes);
        self.warm_cache.set_policy_and_budget(policy, budget_bytes)
    }

    #[inline]
    #[must_use]
    pub fn warm_lru_bytes(&self) -> usize {
        self.warm_cache.lru_bytes()
    }

    #[inline]
    #[must_use]
    pub fn oldest_warm_seq(&self) -> Option<u64> {
        self.warm_cache.oldest_unpinned_seq()
    }

    pub fn evict_oldest_warm(&mut self) -> bool {
        self.warm_cache.evict_oldest_unpinned()
    }

    /// Returns `true` if `slot` is active or retained in the warm LRU (`SH2-456`).
    #[must_use]
    pub fn has_loaded_or_warm_slot(&self, slot: EnemyAssetSlot) -> bool {
        self.slots[slot.index()].is_some() || self.warm_cache.contains_key(&slot)
    }

    /// Returns an immutable reference to `slot` if already loaded.
    #[inline]
    pub fn get(&self, slot: EnemyAssetSlot) -> Option<&CharacterAsset> {
        self.slots[slot.index()].as_ref()
    }

    /// Returns a mutable reference to `slot` if already loaded.
    #[inline]
    #[allow(dead_code)]
    pub fn get_mut(&mut self, slot: EnemyAssetSlot) -> Option<&mut CharacterAsset> {
        self.slots[slot.index()].as_mut()
    }

    /// Ensures `slot` is loaded at `quality`, promoting warm-cached assets before hitting disk.
    pub fn ensure_loaded(
        &mut self,
        ctx: &RenderContext,
        slot: EnemyAssetSlot,
        quality: WorldTextureQuality,
    ) -> Option<&mut CharacterAsset> {
        let idx = slot.index();
        if self.warm_cache.policy().quality != quality {
            let fixes = self.warm_cache.policy().enable_sh2ee_world_fixes;
            let budget = self.warm_cache.budget_bytes();
            self.warm_cache
                .set_policy_and_budget(WarmCachePolicy::new(quality, fixes), budget);
        }
        if self.slots[idx].is_none() {
            if let Some(warm_asset) = self.warm_cache.take(&slot) {
                self.slots[idx] = Some(warm_asset);
                self.attempted[idx] = true;
            } else if !self.attempted[idx] {
                self.attempted[idx] = true;
                let (name, mdls, anms) = slot.asset_spec();
                self.slots[idx] = load_character_asset(ctx, name, mdls, anms, quality);
            }
        }
        self.slots[idx].as_mut()
    }

    /// Evicts any currently loaded enemy species not present in `needed`, then lazy-loads any
    /// missing species in `needed` at `quality`.
    #[cfg(test)]
    pub fn preload_for_slots(
        &mut self,
        ctx: &RenderContext,
        needed: &[EnemyAssetSlot],
        quality: WorldTextureQuality,
    ) {
        let mut keep = [false; EnemyAssetSlot::COUNT];
        for &slot in needed {
            keep[slot.index()] = true;
        }

        let mut evicted = 0usize;
        for idx in 0..EnemyAssetSlot::COUNT {
            if !keep[idx] {
                if self.slots[idx].take().is_some() {
                    evicted += 1;
                }
                self.attempted[idx] = false;
            }
        }
        if evicted > 0 {
            tracing::info!(
                "[EnemyAssetCache] Evicted {} unused enemy species on stage transition.",
                evicted
            );
        }

        for &slot in needed {
            let _ = self.ensure_loaded(ctx, slot, quality);
        }
    }

    /// Drops all active and warm-cached enemy models/textures (Title Menu / Options apply).
    pub fn evict_all(&mut self) {
        let mut evicted = 0usize;
        for idx in 0..EnemyAssetSlot::COUNT {
            if self.slots[idx].take().is_some() {
                evicted += 1;
            }
            self.attempted[idx] = false;
        }
        self.warm_cache.clear();
        if evicted > 0 {
            tracing::info!(
                "[EnemyAssetCache] Evicted {} resident enemy species.",
                evicted
            );
        }
    }

    /// Reloads GPU textures for all currently resident enemy slots when `WorldTextureQuality`
    /// changes in Options.
    pub fn reload_textures(&mut self, ctx: &RenderContext, quality: WorldTextureQuality) {
        for slot in &mut self.slots {
            if let Some(asset) = slot.as_mut() {
                asset.reload_textures_for_quality(ctx, quality);
            }
        }
    }

    /// Moves unused active enemy slots into the bounded warm LRU and promotes any `needed` slots
    /// already present in the warm LRU without loading missing ones from disk (`SH2-219`, `SH2-456`).
    pub fn retain_only_slots(&mut self, needed: &[EnemyAssetSlot]) {
        let mut keep = [false; EnemyAssetSlot::COUNT];
        for &slot in needed {
            keep[slot.index()] = true;
        }
        let policy_quality = self.warm_cache.policy().quality;
        for idx in 0..EnemyAssetSlot::COUNT {
            if !keep[idx] {
                if let Some(asset) = self.slots[idx].take() {
                    if asset.loaded_texture_quality == policy_quality {
                        let slot = ALL_ENEMY_SLOTS[idx];
                        let bytes = asset.estimated_vram_bytes;
                        self.warm_cache.insert(slot, asset, bytes, false);
                    }
                }
                self.attempted[idx] = false;
            }
        }
        for &slot in needed {
            let idx = slot.index();
            if self.slots[idx].is_none() {
                if let Some(warm_asset) = self.warm_cache.take(&slot) {
                    self.slots[idx] = Some(warm_asset);
                    self.attempted[idx] = true;
                }
            }
        }
    }

    /// Inserts an already-uploaded enemy [`CharacterAsset`] into `slot` (`SH2-219`).
    pub fn insert_loaded_slot(&mut self, slot: EnemyAssetSlot, asset: CharacterAsset) {
        self.slots[slot.index()] = Some(asset);
        self.attempted[slot.index()] = true;
    }

    /// Snapshots `(slot, name, source)` for resident enemy slots whose loaded tier differs from
    /// `quality` so background workers can prepare texture reloads without touching `wgpu` (`SH2-219`).
    pub fn loaded_texture_sources_needing_quality(
        &self,
        quality: WorldTextureQuality,
    ) -> Vec<(EnemyAssetSlot, &'static str, CharacterTextureSource)> {
        let mut out = Vec::new();
        for slot in ALL_ENEMY_SLOTS {
            if let Some(ref asset) = self.slots[slot.index()] {
                if asset.loaded_texture_quality != quality {
                    if let Some(ref src) = asset.texture_source {
                        out.push((slot, asset.name, src.clone()));
                    }
                }
            }
        }
        out
    }

    /// Applies CPU-prepared texture slots to a resident enemy slot on the main thread (`SH2-219`).
    pub fn apply_prepared_texture_reload(
        &mut self,
        ctx: &RenderContext,
        slot: EnemyAssetSlot,
        quality: WorldTextureQuality,
        slots: &[PreparedCharacterTextureSlot],
    ) {
        if let Some(ref mut asset) = self.slots[slot.index()] {
            asset.apply_prepared_textures(ctx, quality, slots);
        }
    }
}
