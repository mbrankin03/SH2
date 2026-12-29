//! Non-blocking background room / stage transition asset preparation (`SH2-219`, Bug #10, `SH2-456`).
//!
//! Decomposed into cohesive submodules:
//! - [`prepare`]: pure-CPU bounded worker pool decoding `.map`, `.cld`, enemies, NPCs, props,
//!   animated stage models, pickups, companion Maria, and Stage 38 boat assets.
//! - [`apply`]: fast main-thread GPU upload registering outdoor tiles in `OutdoorTextureCache`,
//!   deduplicating indoor `.map` textures via `IndoorMapTextureCache`, promoting warm-cached
//!   assets, and enforcing the shared 256 MiB / 64 MiB warm-cache byte budget.

mod apply;
mod prepare;

use std::collections::HashSet;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, RwLock};

use sh2_assets::formats::cld::CldFile;
use sh2_assets::formats::texture::TextureLoader;
use sh2_core::campaign::{CampaignNpcKind, RoomLoadManifest};
use sh2_core::config::WorldTextureQuality;
use sh2_core::events::stagemdl::StageModelKind;
use sh2_core::world::{OutdoorArea, OutdoorTileStreamer};
use sh2_renderer::fog::FogUniforms;
use sh2_renderer::IndoorMapTextureKey;

use crate::assets::{EnemyAssetSlot, PreparedCharacterAsset, PreparedMapAssets};

pub(crate) use apply::apply_prepared_room_load;
pub(crate) use prepare::prepare_room_load_cpu;

/// CPU prep specification for a stage-resident NPC (`EvRoomInit` `CharaSet` `0x0048f810`).
#[derive(Debug, Clone)]
pub(crate) struct NpcPrepSpec {
    pub kind: CampaignNpcKind,
    pub anm_rel_path: &'static str,
    pub display_name: &'static str,
    pub mdl_rel_path: &'static str,
}

/// CPU prep specification for a `Model_List` static stage prop (`SH2-456`).
#[derive(Debug, Clone)]
pub(crate) struct PropPrepSpec {
    pub kind: u16,
    pub mdl_rel_path: &'static str,
}

/// CPU prep specification for an animated `stagemdl.c` prop (`SH2-456`).
#[derive(Debug, Clone)]
pub(crate) struct StageModelPrepSpec {
    pub kind: StageModelKind,
    pub asset_rel_path: &'static str,
    pub anm_rel_path: Option<&'static str>,
}

/// CPU prep specification for an `Item_List` 3D overworld pickup (`SH2-456`).
#[derive(Debug, Clone)]
pub(crate) struct PickupPrepSpec {
    pub chr_id: u16,
    pub asset_rel_path: &'static str,
}

/// Optional extra character/prop/pickup/stage-model CPU specs bundled into stage/room loads
/// so frame 1 after fade-in incurs zero synchronous disk stalls (`SH2-456`).
#[derive(Debug, Clone, Default)]
pub(crate) struct RoomExtraPrepSpecs {
    pub missing_npcs: Vec<NpcPrepSpec>,
    pub missing_props: Vec<PropPrepSpec>,
    pub missing_stage_models: Vec<StageModelPrepSpec>,
    pub missing_pickups: Vec<PickupPrepSpec>,
    pub prepare_companion_maria: bool,
    pub prepare_boat: bool,
}

/// Pure-CPU prepared stage/room transition bundle ready for fast main-thread GPU upload (`SH2-219`, `SH2-456`).
pub(crate) struct PreparedRoomLoad {
    pub manifest: RoomLoadManifest,
    pub quality: WorldTextureQuality,
    pub prefer_sh2ee: bool,
    pub enable_sh2ee_world_fixes: bool,
    pub prepared_map: Option<PreparedMapAssets>,
    pub companion_maps: Vec<PreparedMapAssets>,
    /// Preloaded neighbor outdoor `.map` + `.cld` tiles from the initial PS2 `2×2` quadrant
    /// (`SLUS_202.28` `loadBgAll_PrepareAround` `0x002715d0` / `loadBgAll_ExecLoadRequestOutdoor2x2`
    /// `0x00271310`, `SH2-429`).
    pub neighbor_outdoor_tiles: Vec<(u16, PreparedMapAssets, Option<CldFile>)>,
    pub fallback_map: Option<(PreparedMapAssets, FogUniforms)>,
    pub parsed_cld: Option<CldFile>,
    pub needed_enemy_slots: Vec<EnemyAssetSlot>,
    pub prepared_enemies: Vec<(EnemyAssetSlot, PreparedCharacterAsset)>,
    pub prepared_npcs: Vec<(CampaignNpcKind, &'static str, PreparedCharacterAsset)>,
    pub prepared_props: Vec<(u16, PreparedCharacterAsset)>,
    pub prepared_stage_models: Vec<(StageModelKind, PreparedCharacterAsset)>,
    pub prepared_pickups: Vec<(u16, PreparedCharacterAsset)>,
    pub prepared_companion_maria: Option<PreparedCharacterAsset>,
    pub prepared_boat: Option<PreparedCharacterAsset>,
}

impl PreparedRoomLoad {
    /// Estimates total CPU/VRAM footprint of prepared textures and character assets in bytes (`SH2-456`).
    #[must_use]
    pub fn estimated_bytes(&self) -> usize {
        let map_bytes = |pm: &PreparedMapAssets| -> usize {
            pm.prepared_textures
                .iter()
                .map(|t| {
                    t.diffuse
                        .estimated_bytes()
                        .saturating_add(t.normal.as_ref().map_or(0, |n| n.estimated_bytes()))
                })
                .sum()
        };
        let mut total = 0usize;
        if let Some(ref m) = self.prepared_map {
            total = total.saturating_add(map_bytes(m));
        }
        for c in &self.companion_maps {
            total = total.saturating_add(map_bytes(c));
        }
        for (_, t, _) in &self.neighbor_outdoor_tiles {
            total = total.saturating_add(map_bytes(t));
        }
        if let Some((ref fb, _)) = self.fallback_map {
            total = total.saturating_add(map_bytes(fb));
        }
        for (_, a) in &self.prepared_enemies {
            total = total.saturating_add(a.estimated_vram_bytes());
        }
        for (_, _, a) in &self.prepared_npcs {
            total = total.saturating_add(a.estimated_vram_bytes());
        }
        for (_, a) in &self.prepared_props {
            total = total.saturating_add(a.estimated_vram_bytes());
        }
        for (_, a) in &self.prepared_stage_models {
            total = total.saturating_add(a.estimated_vram_bytes());
        }
        for (_, a) in &self.prepared_pickups {
            total = total.saturating_add(a.estimated_vram_bytes());
        }
        if let Some(ref a) = self.prepared_companion_maria {
            total = total.saturating_add(a.estimated_vram_bytes());
        }
        if let Some(ref a) = self.prepared_boat {
            total = total.saturating_add(a.estimated_vram_bytes());
        }
        total
    }
}

/// Handle to an in-flight background room/stage load job.
pub(crate) struct PendingRoomLoad {
    pub generation: u64,
    pub rx: Receiver<PreparedRoomLoad>,
}

/// Builds a [`PendingRoomLoad`] already resolved from a warm preloaded room (`SH2-456`).
pub(crate) fn ready_pending_room_load(
    generation: u64,
    prepared: PreparedRoomLoad,
) -> PendingRoomLoad {
    let (tx, rx) = mpsc::channel();
    let _ = tx.send(prepared);
    PendingRoomLoad { generation, rx }
}

/// Spawns a background worker thread for a room/stage transition with default empty extras
/// (kept for New Game 2.0s fade prewarm compatibility).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_room_load(
    generation: u64,
    manifest: RoomLoadManifest,
    quality: WorldTextureQuality,
    prefer_sh2ee: bool,
    enable_sh2ee_world_fixes: bool,
    supports_bc: bool,
    needed_enemy_slots: Vec<EnemyAssetSlot>,
    missing_enemy_slots: Vec<EnemyAssetSlot>,
    player_pos_mm: [f32; 3],
) -> PendingRoomLoad {
    spawn_room_load_with_extras(
        generation,
        manifest,
        quality,
        prefer_sh2ee,
        enable_sh2ee_world_fixes,
        supports_bc,
        needed_enemy_slots,
        missing_enemy_slots,
        RoomExtraPrepSpecs::default(),
        player_pos_mm,
        None,
        None,
    )
}

/// Spawns a background worker thread preparing `.map`, 4K textures, `.cld`, missing enemies,
/// NPCs, props, animated stage models, pickups, optional companion Maria, and boat (`SH2-456`).
#[allow(clippy::too_many_arguments)]
pub(crate) fn spawn_room_load_with_extras(
    generation: u64,
    manifest: RoomLoadManifest,
    quality: WorldTextureQuality,
    prefer_sh2ee: bool,
    enable_sh2ee_world_fixes: bool,
    supports_bc: bool,
    needed_enemy_slots: Vec<EnemyAssetSlot>,
    missing_enemy_slots: Vec<EnemyAssetSlot>,
    extras: RoomExtraPrepSpecs,
    player_pos_mm: [f32; 3],
    texture_loader: Option<Arc<TextureLoader>>,
    indoor_tex_keys: Option<Arc<RwLock<HashSet<IndoorMapTextureKey>>>>,
) -> PendingRoomLoad {
    let (tx, rx) = mpsc::channel();
    let room_name = manifest.room_id.clone();
    let _ = std::thread::Builder::new()
        .name(format!("sh2-room-load-{room_name}"))
        .spawn(move || {
            let Some(prepared) = prepare_room_load_cpu(
                manifest,
                quality,
                prefer_sh2ee,
                enable_sh2ee_world_fixes,
                supports_bc,
                needed_enemy_slots,
                missing_enemy_slots,
                extras,
                player_pos_mm,
                texture_loader,
                indoor_tex_keys,
                None,
            ) else {
                return;
            };
            let _ = tx.send(prepared);
        });
    PendingRoomLoad { generation, rx }
}

/// Computes the initial PS2 `2×2` outdoor neighbor block requests excluding `primary_block_no`
/// (`SLUS_202.28` `loadBgAll_PrepareAround` `0x002715d0` / `loadBgAll_ExecLoadRequestOutdoor2x2`
/// `0x00271310`, `SH2-429`). Always returns `0..=3` neighbor tiles.
pub(crate) fn initial_outdoor_neighbor_tiles(
    stage_id: u16,
    primary_block_no: u16,
    player_pos_mm: [f32; 3],
) -> Vec<(u16, String, String, String)> {
    let Some(area) = OutdoorArea::from_stage_id(stage_id) else {
        return Vec::new();
    };
    let mut streamer =
        OutdoorTileStreamer::new(sh2_core::config::OutdoorStreamingMode::ClassicPs2LoadBg2x2);
    let plan = streamer.plan(stage_id, player_pos_mm[0], player_pos_mm[2]);
    plan.desired_blocks
        .into_iter()
        .filter(|&block_no| block_no != primary_block_no)
        .map(|block_no| {
            let tile_name = format!("{}{:02}", area.prefix(), block_no);
            let map_rel = area.map_rel_path(block_no);
            let cld_rel = area.cld_rel_path(block_no);
            (block_no, tile_name, map_rel, cld_rel)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::initial_outdoor_neighbor_tiles;

    #[test]
    fn sh2_429_cc76_preloads_cc77_neighbor_during_async_stage_entry() {
        let neighbors = initial_outdoor_neighbor_tiles(14, 76, [79_550.05, 0.0, -60_002.504]);
        assert!(
            neighbors.iter().any(|(b, ..)| *b == 77),
            "expected cc77 to preload with cc76 at spawn (2.5 mm from border), got {neighbors:?}"
        );
        assert!(!neighbors.iter().any(|(b, ..)| *b == 76));
    }

    #[test]
    fn sh2_429_indoor_stage_returns_no_outdoor_neighbors() {
        assert!(initial_outdoor_neighbor_tiles(10, 92, [100_243.3, -10.0, -58_899.3]).is_empty());
    }
}
