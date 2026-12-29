//! Thin GPU asset cache & static world-transform driver for live campaign `Item_List`
//! 3D overworld pickups (`SLUS_202.28` `ConnectCharaWorkAdminOut` `0x001cafe0`,
//! `ConnectCharaWorkAdminIn` `0x001cb8c0`, `StayObjectFunction` `0x00102eb0` ->
//! `shCharacterWorldScreenObjectSetNew` `0x00103450`).
//!
//! Consumes pure [`ActiveRoomPickup`] descriptors emitted by `sh2-core::campaign` without
//! duplicating any stage/flag/difficulty domain logic inside `sh2-app` (`AGENTS.md` §1).

use std::collections::HashMap;

use crate::assets::{
    load_character_asset, CharacterAsset, CharacterTextureSource, PreparedCharacterTextureSlot,
};
use crate::async_loader::warm_cache::{
    is_universal_consumable_chr_id, WarmAssetLru, WarmCachePolicy,
};
use sh2_core::campaign::build_prop_world_matrix;
use sh2_core::config::WorldTextureQuality;
use sh2_core::world::ActiveRoomPickup;
use sh2_renderer::RenderContext;

/// Unique per-pickup instance key `(chr_id, flag_id)` for lightweight per-instance bone buffers
/// while heavy `.mdl` geometry and 4K/PBR textures are shared once per `chr_id`.
type PickupInstanceKey = (u16, u16);

/// Lightweight per-instance transform state sharing geometry & textures from `shared_assets`.
struct PickupInstanceState {
    gpu_mesh: sh2_renderer::GpuSkeletalMesh,
    skin_scratch: Vec<[[f32; 4]; 4]>,
}

/// Lazy-loaded GPU asset cache & static world-space transform driver for active `Item_List` pickups.
pub(crate) struct CampaignPickupCache {
    /// Active uncollected pickups synchronized from `CampaignEffects::active_room_pickups`.
    pub active_pickups: Vec<ActiveRoomPickup>,
    /// Shared `.mdl` GPU assets keyed by `chr_id` (`0x0700..=0x0749`).
    shared_assets: HashMap<u16, Option<CharacterAsset>>,
    /// Byte-budgeted warm LRU retaining evicted pickups; the 7 `ITEM_KIND_TABLE` consumables are
    /// pinned for the campaign session outside byte-budget eviction (`SH2-456`).
    warm_cache: WarmAssetLru<u16, CharacterAsset>,
    /// Per-instance lightweight `GpuSkeletalMesh` handles + world-space skin matrices.
    instances: HashMap<PickupInstanceKey, PickupInstanceState>,
}

impl CampaignPickupCache {
    /// Creates an empty campaign pickup cache with no resident GPU assets.
    #[must_use]
    pub fn new() -> Self {
        Self {
            active_pickups: Vec::new(),
            shared_assets: HashMap::new(),
            warm_cache: WarmAssetLru::default_desktop(),
            instances: HashMap::new(),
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

    /// Returns `true` if `chr_id` is currently active or warm-cached at the active policy (`SH2-456`).
    #[must_use]
    pub fn has_loaded_or_warm(&self, chr_id: u16) -> bool {
        self.shared_assets.contains_key(&chr_id) || self.warm_cache.contains_key(&chr_id)
    }

    /// Inserts an asynchronously pre-uploaded pickup into active `shared_assets` so frame 1 hits
    /// resident GPU memory even under a tight low-RAM warm budget (`SH2-456`). Any asset unused on
    /// frame 1 is subsequently moved into `warm_cache` by `sync_active_pickups`.
    pub fn insert_active_preloaded_asset(&mut self, chr_id: u16, asset: CharacterAsset) {
        self.shared_assets.insert(chr_id, Some(asset));
    }

    /// Inserts an asynchronously pre-uploaded pickup into warm storage (pinned if universal consumable).
    pub fn insert_warm_asset(&mut self, chr_id: u16, asset: CharacterAsset) {
        let bytes = asset.estimated_vram_bytes;
        let pinned = is_universal_consumable_chr_id(chr_id);
        self.warm_cache.insert(chr_id, asset, bytes, pinned);
    }

    /// Global cross-cache LRU helpers (`SH2-456`).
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

    #[cfg(test)]
    pub(crate) fn warm_pinned_count(&self) -> usize {
        self.warm_cache.pinned_len()
    }

    #[cfg(test)]
    pub(crate) fn warm_lru_count(&self) -> usize {
        self.warm_cache.lru_len()
    }

    /// Synchronizes active uncollected pickups from `sh2-core`, promoting warm-cached entries or
    /// lazy-loading any newly required `chr_id` `.mdl` asset once and moving unused pickups into
    /// the bounded warm cache (with the 7 universal consumables pinned per session).
    ///
    /// Returns `true` iff at least one `chr_id` synchronously loaded an item `.mdl` from disk.
    pub fn sync_active_pickups(
        &mut self,
        ctx: &RenderContext,
        pickups: &[ActiveRoomPickup],
        quality: WorldTextureQuality,
    ) -> bool {
        if self.active_pickups != pickups {
            self.active_pickups.clear();
            self.active_pickups.extend_from_slice(pickups);
        }

        // Purge warm cache if `quality` changed directly without going through Options apply.
        if self.warm_cache.policy().quality != quality {
            let fixes = self.warm_cache.policy().enable_sh2ee_world_fixes;
            let budget = self.warm_cache.budget_bytes();
            self.warm_cache
                .set_policy_and_budget(WarmCachePolicy::new(quality, fixes), budget);
        }

        self.instances.retain(|&(chr_id, flag_id), _| {
            self.active_pickups
                .iter()
                .any(|p| p.chr_id == chr_id && p.flag_id == flag_id)
        });
        let evicted_keys: Vec<u16> = self
            .shared_assets
            .keys()
            .copied()
            .filter(|&chr_id| !self.active_pickups.iter().any(|p| p.chr_id == chr_id))
            .collect();
        for chr_id in evicted_keys {
            if let Some(Some(asset)) = self.shared_assets.remove(&chr_id) {
                if asset.loaded_texture_quality == quality {
                    self.insert_warm_asset(chr_id, asset);
                }
            }
        }

        let mut loaded_any = false;
        for pickup in &self.active_pickups {
            if let std::collections::hash_map::Entry::Vacant(vac) =
                self.shared_assets.entry(pickup.chr_id)
            {
                if let Some(warm_asset) = self.warm_cache.take(&pickup.chr_id) {
                    vac.insert(Some(warm_asset));
                } else {
                    // `pickup_model_rel_path` (`sh2-core::types::event::tables`) returns paths relative
                    // to `data/` (e.g. `"chr/item/x_drink.mdl"`), whereas `load_character_asset` joins
                    // against `game_root` (`Silent Hill 2/`). Prepend `"data/"` when absent (`SH2-228`).
                    let data_prefixed = if pickup.asset_rel_path.starts_with("data/") {
                        pickup.asset_rel_path.to_string()
                    } else {
                        format!("data/{}", pickup.asset_rel_path)
                    };
                    let loaded = load_character_asset(
                        ctx,
                        pickup.asset_rel_path,
                        &[data_prefixed.as_str(), pickup.asset_rel_path],
                        &[],
                        quality,
                    );
                    if loaded.is_some() {
                        loaded_any = true;
                        tracing::info!(
                            "[Campaign Pickup] Loaded shared chr_id={:#06x} ({})",
                            pickup.chr_id,
                            data_prefixed,
                        );
                    } else {
                        tracing::warn!(
                            "[Campaign Pickup] Failed to load chr_id={:#06x} ({})",
                            pickup.chr_id,
                            data_prefixed,
                        );
                    }
                    vac.insert(loaded);
                }
            }

            let inst_key = (pickup.chr_id, pickup.flag_id);
            if let std::collections::hash_map::Entry::Vacant(vac) = self.instances.entry(inst_key) {
                if let Some(Some(shared)) = self.shared_assets.get(&pickup.chr_id) {
                    let gpu_mesh = shared
                        .gpu_mesh
                        .clone_instance(&ctx.device, &ctx.skeletal_pipeline.bone_bind_group_layout);
                    vac.insert(PickupInstanceState {
                        gpu_mesh,
                        skin_scratch: Vec::new(),
                    });
                }
            }
        }
        loaded_any
    }

    /// Number of unique shared `chr_id` pickup assets resident in VRAM (deduplicated across instances).
    #[cfg(test)]
    pub(crate) fn resident_asset_count(&self) -> usize {
        self.shared_assets.len()
    }

    /// Number of active per-instance lightweight bone-buffer handles resident.
    #[cfg(test)]
    pub(crate) fn resident_instance_count(&self) -> usize {
        self.instances.len()
    }

    /// Reloads active pickup textures when `WorldTextureQuality` changes in Options.
    pub fn reload_textures_for_quality(
        &mut self,
        ctx: &RenderContext,
        quality: WorldTextureQuality,
    ) {
        for asset in self.shared_assets.values_mut().flatten() {
            asset.reload_textures_for_quality(ctx, quality);
        }
    }

    /// Snapshots resident pickup texture sources needing reload for `quality` (`SH2-219`, `SH2-220`).
    pub fn loaded_texture_sources_needing_quality(
        &self,
        quality: WorldTextureQuality,
    ) -> Vec<(u16, &'static str, CharacterTextureSource)> {
        self.shared_assets
            .iter()
            .filter_map(|(&chr_id, opt)| {
                let asset = opt.as_ref()?;
                if asset.loaded_texture_quality != quality {
                    asset
                        .texture_source
                        .as_ref()
                        .map(|src| (chr_id, asset.name, src.clone()))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Applies CPU-prepared texture slots to a resident shared pickup on the main thread (`SH2-219`, `SH2-220`).
    pub fn apply_prepared_texture_reload(
        &mut self,
        ctx: &RenderContext,
        chr_id: u16,
        quality: WorldTextureQuality,
        slots: &[PreparedCharacterTextureSlot],
    ) {
        if let Some(Some(asset)) = self.shared_assets.get_mut(&chr_id) {
            asset.apply_prepared_textures(ctx, quality, slots);
        }
    }

    /// Clears active pickups and evicts all resident + warm-cached pickup GPU assets (including
    /// session-pinned consumables on Title return or session reset; `SH2-456`).
    pub fn clear(&mut self) {
        self.active_pickups.clear();
        self.instances.clear();
        self.shared_assets.clear();
        self.warm_cache.clear();
    }

    /// Writes world-space bind-pose skinning matrices into each active pickup's `skin_scratch`
    /// buffer (`StayObjectFunction` `0x00102eb0` -> `shCharacterWorldScreenObjectSetNew` `0x00103450`).
    ///
    /// Reuses [`build_prop_world_matrix`] (`getRmat` `0x00103350`, `Chacter/item_screen_obj.c:170-189`)
    /// so `Item_List` pickups stay automatically aligned with `Model_List` props when `SH2-221`
    /// adds the `Ry(PI)` base rotation (`DAT_002a7b54 = PI`) to `build_prop_world_matrix`.
    pub fn evaluate_transforms(&mut self) {
        if self.active_pickups.is_empty() {
            return;
        }
        for pickup in &self.active_pickups {
            let Some(Some(shared)) = self.shared_assets.get(&pickup.chr_id) else {
                continue;
            };
            let Some(inst) = self.instances.get_mut(&(pickup.chr_id, pickup.flag_id)) else {
                continue;
            };
            let bone_count = shared.model.bone_count.max(1);
            let world_mat = build_prop_world_matrix(
                pickup.chr_id,
                pickup.position_mm,
                [0.0, pickup.rot_y_rad, 0.0],
            );
            inst.skin_scratch.clear();
            inst.skin_scratch.resize(bone_count, world_mat);
        }
    }

    /// Collects static-skinned GPU draw items for all currently active overworld pickups.
    pub fn collect_draw_items<'a>(
        &'a self,
        out: &mut impl Extend<sh2_renderer::SkeletalDrawItem<'a>>,
    ) {
        for pickup in &self.active_pickups {
            if let (Some(Some(shared)), Some(inst)) = (
                self.shared_assets.get(&pickup.chr_id),
                self.instances.get(&(pickup.chr_id, pickup.flag_id)),
            ) {
                if !inst.skin_scratch.is_empty() {
                    out.extend(std::iter::once((
                        &inst.gpu_mesh,
                        inst.skin_scratch.as_slice(),
                        Some(shared.texture_bind_groups.as_slice()),
                    )));
                }
            }
        }
    }
}
