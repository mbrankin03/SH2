//! Thin GPU asset cache & skeletal skinning driver for live campaign NPCs (`EvRoomInit`
//! `CharaSet` `0x0048f810`, e.g. Angela `0x0107` in Stage 4 Toluca Graveyard `SH2-198`).
//!
//! Consumes pure [`CampaignNpcSpawn`] descriptors emitted by `sh2-core::campaign` without
//! duplicating any stage/flag domain logic inside `sh2-app` (`AGENTS.md` §1).

use std::collections::HashMap;

use crate::assets::{
    load_character_asset, CharacterAsset, CharacterTextureSource, PreparedCharacterTextureSlot,
};
use sh2_assets::formats::anm::{
    compute_skin_matrices_with_inv_into, evaluate_pose_into, interpolate_frames_into,
};
use sh2_core::campaign::{CampaignNpcKind, CampaignNpcSpawn};
use sh2_core::config::WorldTextureQuality;
use sh2_renderer::RenderContext;

/// Lazy-loaded GPU asset cache & per-frame skeletal pose evaluator for active campaign NPCs.
pub(crate) struct CampaignNpcAssetCache {
    /// Active NPC spawns synchronized from `CampaignEffects::active_npcs`.
    pub active_npcs: Vec<CampaignNpcSpawn>,
    /// Lazy-loaded `.mdl`/`.anm` GPU assets keyed by `(CampaignNpcKind, anm_rel_path)` so
    /// stage-specific `.anm` files (`EvRoomInit` `0x008e77d4` -> `data/demo/haka_agl/agl.anm`)
    /// reload cleanly when transitioning between stages.
    /// `None` caches a missing-file probe so absent optional assets are not re-probed every frame.
    assets: HashMap<(CampaignNpcKind, &'static str), Option<CharacterAsset>>,
    /// Per-NPC `(last_anim_id, elapsed_secs)` animation clock so switching `anim_id` resets to
    /// frame 0 (preventing one-shot clips like `0x0f41` from clamping to their end frame).
    anim_clocks: HashMap<CampaignNpcKind, (u16, f32)>,
}

impl CampaignNpcAssetCache {
    /// Creates an empty campaign NPC cache with no resident GPU assets.
    #[must_use]
    pub fn new() -> Self {
        Self {
            active_npcs: Vec::new(),
            assets: HashMap::new(),
            anim_clocks: HashMap::new(),
        }
    }

    /// Synchronizes active NPC spawns from `sh2-core`, lazy-loading any newly required NPC
    /// `.mdl` + `p_*.anm` asset and evicting unused NPCs when leaving a stage (`SH2-181`).
    ///
    /// Returns `true` iff at least one `Entry::Vacant` synchronously loaded an NPC asset from
    /// disk so the caller can reset `last_frame` (`shSetDFZero`, `SLUS_202.28` `0x00220220`).
    pub fn sync_active_npcs(
        &mut self,
        ctx: &RenderContext,
        spawns: &[CampaignNpcSpawn],
        quality: WorldTextureQuality,
    ) -> bool {
        if self.active_npcs != spawns {
            self.active_npcs.clear();
            self.active_npcs.extend_from_slice(spawns);
        }

        // Evict NPC assets and animation clocks no longer referenced by the active room/stage.
        self.assets.retain(|&(kind, anm_path), _| {
            self.active_npcs
                .iter()
                .any(|n| n.kind == kind && n.anm_rel_path == anm_path)
        });
        self.anim_clocks
            .retain(|kind, _| self.active_npcs.iter().any(|n| n.kind == *kind));

        let mut loaded_any = false;
        for npc in &self.active_npcs {
            if let std::collections::hash_map::Entry::Vacant(vac) =
                self.assets.entry((npc.kind, npc.anm_rel_path))
            {
                let loaded = load_character_asset(
                    ctx,
                    npc.kind.display_name(),
                    &[npc.kind.mdl_rel_path()],
                    &[npc.anm_rel_path],
                    quality,
                );
                if loaded.is_some() {
                    loaded_any = true;
                    tracing::info!(
                        "[Campaign NPC] Loaded {} ({} + {}) at {:?} yaw={:.3} anim={:#06x}",
                        npc.kind.display_name(),
                        npc.kind.mdl_rel_path(),
                        npc.anm_rel_path,
                        npc.position_mm,
                        npc.yaw_rad,
                        npc.anim_id,
                    );
                }
                vac.insert(loaded);
            }
        }
        loaded_any
    }

    #[cfg(test)]
    pub(crate) fn resident_asset_count(&self) -> usize {
        self.assets.len()
    }

    /// Returns `true` if `(kind, anm_rel_path)` is already resident in GPU memory (`SH2-456`).
    #[must_use]
    pub fn has_loaded_npc(&self, kind: CampaignNpcKind, anm_rel_path: &'static str) -> bool {
        self.assets.contains_key(&(kind, anm_rel_path))
    }

    /// Inserts an asynchronously pre-uploaded NPC asset so the first `sync_active_npcs` frame
    /// hits resident GPU memory with zero synchronous disk I/O (`SH2-456`).
    pub fn insert_loaded_npc(
        &mut self,
        kind: CampaignNpcKind,
        anm_rel_path: &'static str,
        asset: CharacterAsset,
    ) {
        self.assets.insert((kind, anm_rel_path), Some(asset));
    }

    #[cfg(test)]
    pub(crate) fn anim_clock(&self, kind: CampaignNpcKind) -> Option<(u16, f32)> {
        self.anim_clocks.get(&kind).copied()
    }

    /// Resets per-NPC animation clocks to frame 0 of their active clip (`shCharacterHumanAGLAnimeSetP`
    /// re-invoked at `sh2pc.exe` `0x005a07d9`, `0x0059f516`, `0x0059f636` on cutscene exit).
    pub fn reset_anim_clocks(&mut self) {
        self.anim_clocks.clear();
    }

    /// Reloads active NPC textures when `WorldTextureQuality` changes in Options (`SH2-181`).
    pub fn reload_textures_for_quality(
        &mut self,
        ctx: &RenderContext,
        quality: WorldTextureQuality,
    ) {
        for asset in self.assets.values_mut().flatten() {
            asset.reload_textures_for_quality(ctx, quality);
        }
    }

    /// Snapshots resident NPC texture sources needing reload for `quality` (`SH2-219`).
    pub fn loaded_texture_sources_needing_quality(
        &self,
        quality: WorldTextureQuality,
    ) -> Vec<(
        (CampaignNpcKind, &'static str),
        &'static str,
        CharacterTextureSource,
    )> {
        self.assets
            .iter()
            .filter_map(|(&key, opt)| {
                let asset = opt.as_ref()?;
                if asset.loaded_texture_quality != quality {
                    asset
                        .texture_source
                        .as_ref()
                        .map(|src| (key, asset.name, src.clone()))
                } else {
                    None
                }
            })
            .collect()
    }

    /// Applies CPU-prepared texture slots to a resident NPC on the main thread (`SH2-219`).
    pub fn apply_prepared_texture_reload(
        &mut self,
        ctx: &RenderContext,
        key: (CampaignNpcKind, &'static str),
        quality: WorldTextureQuality,
        slots: &[PreparedCharacterTextureSlot],
    ) {
        if let Some(Some(asset)) = self.assets.get_mut(&key) {
            asset.apply_prepared_textures(ctx, quality, slots);
        }
    }

    /// Clears active NPCs and evicts all resident NPC GPU assets (e.g. returning to Title).
    pub fn clear(&mut self) {
        self.active_npcs.clear();
        self.assets.clear();
        self.anim_clocks.clear();
    }

    /// Advances active NPC animations and writes world-space skinning matrices into each NPC's
    /// `skin_scratch` buffer using the exact PS2 `shAnimeInfo` clip (`pangela_anim` etc.).
    pub fn evaluate_skinning(&mut self, dt_sec: f32, is_paused: bool) {
        if self.active_npcs.is_empty() {
            return;
        }
        for npc in &self.active_npcs {
            let clock = self
                .anim_clocks
                .entry(npc.kind)
                .or_insert((npc.anim_id, 0.0));
            if clock.0 != npc.anim_id {
                *clock = (npc.anim_id, 0.0);
            } else if !is_paused && dt_sec > 0.0 {
                clock.1 += dt_sec;
            }
            let elapsed_secs = clock.1;

            let Some(Some(asset)) = self.assets.get_mut(&(npc.kind, npc.anm_rel_path)) else {
                continue;
            };
            let frame_count = asset.anm.frames.len();
            if frame_count == 0 {
                continue;
            }
            let (f0, f1, frac) = npc.anim_clip.sample_at(elapsed_secs, frame_count);
            interpolate_frames_into(
                &asset.anm.frames[f0],
                &asset.anm.frames[f1],
                frac,
                &mut asset.frame_scratch_a,
            );
            evaluate_pose_into(
                &asset.model.parents,
                &asset.bind_locals,
                &asset.frame_scratch_a,
                &mut asset.pose_scratch,
            );
            compute_skin_matrices_with_inv_into(
                &asset.pose_scratch,
                &asset.model.inv_initial_matrices,
                &mut asset.skin_scratch,
            );

            let (sy, cy) = npc.yaw_rad.sin_cos();
            let [px, py, pz] = npc.position_mm;
            let world_mat = [
                [cy, 0.0, sy, px],
                [0.0, 1.0, 0.0, py],
                [-sy, 0.0, cy, pz],
                [0.0, 0.0, 0.0, 1.0],
            ];
            for m_skin in &mut asset.skin_scratch {
                let orig = *m_skin;
                for r in 0..4 {
                    for col in 0..4 {
                        m_skin[r][col] = world_mat[r][0] * orig[0][col]
                            + world_mat[r][1] * orig[1][col]
                            + world_mat[r][2] * orig[2][col]
                            + world_mat[r][3] * orig[3][col];
                    }
                }
            }
        }
    }

    /// Collects skinned GPU draw items for all currently active campaign NPCs.
    pub fn collect_draw_items<'a>(
        &'a self,
        out: &mut impl Extend<sh2_renderer::SkeletalDrawItem<'a>>,
    ) {
        for npc in &self.active_npcs {
            if let Some(Some(asset)) = self.assets.get(&(npc.kind, npc.anm_rel_path)) {
                if !asset.skin_scratch.is_empty() {
                    out.extend(std::iter::once((
                        &asset.gpu_mesh,
                        asset.skin_scratch.as_slice(),
                        Some(asset.texture_bind_groups.as_slice()),
                    )));
                }
            }
        }
    }

    /// Iterates over active campaign NPCs that have both a loaded `.kg1` shadow model and an
    /// evaluated bone pose for PS2 `sh2shd_add_char` (`0x001a20b0`, `SH2-397`).
    pub fn iter_shadow_casters(
        &self,
    ) -> impl Iterator<
        Item = (
            u16,
            glam::Vec3,
            f32,
            &sh2_assets::formats::kg::KgFile,
            &[[[f32; 4]; 4]],
        ),
    > + '_ {
        self.active_npcs.iter().filter_map(|npc| {
            let asset = self.assets.get(&(npc.kind, npc.anm_rel_path))?.as_ref()?;
            let kg1 = asset.kg1.as_ref()?;
            if asset.pose_scratch.is_empty() {
                return None;
            }
            Some((
                npc.chara_kind,
                glam::Vec3::from_array(npc.position_mm),
                npc.yaw_rad,
                kg1,
                asset.pose_scratch.as_slice(),
            ))
        })
    }
}
