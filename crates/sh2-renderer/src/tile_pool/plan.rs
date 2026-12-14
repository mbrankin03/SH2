//! Plan application and defense-in-depth tile job queueing for [`GpuOutdoorTilePool`].
//!
//! Matches `SLUS_202.28` `loadBg2x2_LoadRequest` (`0x00270530`) and `sh2pc.exe` `FUN_005135c0`
//! (`0x005135c0`), which verify actual slot residency for every desired block rather than relying
//! exclusively on a delta queue (`SH2-314`).

use std::collections::HashSet;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use sh2_core::world::{OutdoorArea, TileStreamingPlan};

use super::loader::LoadJob;
use super::GpuOutdoorTilePool;

impl GpuOutdoorTilePool {
    /// Submits new tile load requests and evicts out-of-range tiles according to `plan`.
    ///
    /// First queues requests from `plan.load_queue` in nearest-first priority order, then runs a
    /// defense-in-depth pass over `plan.desired_blocks` so any desired block missing from both
    /// `resident` (at target policy) and `in_flight` is always re-queued (`SLUS_202.28`
    /// `loadBg2x2_LoadRequest` `0x00270530`, `sh2pc.exe` `FUN_005135c0` `0x005135c0`; `SH2-314`).
    ///
    /// Returns the number of newly queued background load jobs.
    pub fn apply_plan(&mut self, plan: &TileStreamingPlan) -> usize {
        let Some(area) = plan.area else {
            return 0;
        };

        if self.active_area != Some(area) {
            self.bump_generation_and_drain();
            self.active_area = Some(area);
            self.resident.clear();
            self.in_flight.clear();
            self.collision_dirty = false;
            self.tex_cache.prune_dead();
        }

        let desired: HashSet<u16> = plan.desired_blocks.iter().copied().collect();
        let mut evicted_collision = false;
        let prev_resident_len = self.resident.len();
        self.resident.retain(|&block_no, tile| {
            let keep = desired.contains(&block_no) && !plan.evict_blocks.contains(&block_no);
            if !keep && tile.collision.is_some() {
                evicted_collision = true;
            }
            keep
        });
        if self.resident.len() != prev_resident_len {
            self.tex_cache.prune_dead();
        }
        if evicted_collision {
            self.collision_dirty = true;
        }
        self.in_flight.retain(|&(in_area, block_no)| {
            in_area == area && desired.contains(&block_no) && !plan.evict_blocks.contains(&block_no)
        });

        let mut queued = 0usize;
        for req in &plan.load_queue {
            let block_no = req.tile.block_no;
            if !desired.contains(&block_no) || plan.evict_blocks.contains(&block_no) {
                continue;
            }
            if self.enqueue_tile_if_missing(area, block_no, Some(req.map_rel_path.as_str())) {
                queued += 1;
            }
        }
        // Defense-in-depth (`SH2-314`): ensure every desired block not marked for eviction is
        // either resident at the target policy or in-flight, even if a caller's delta `load_queue`
        // omitted it (`SLUS_202.28` `loadBg2x2_LoadRequest` `0x00270530` / `sh2pc.exe`
        // `FUN_005135c0` `0x005135c0`).
        for &block_no in &plan.desired_blocks {
            if plan.evict_blocks.contains(&block_no) {
                continue;
            }
            if self.enqueue_tile_if_missing(area, block_no, None) {
                queued += 1;
            }
        }
        queued
    }

    fn enqueue_tile_if_missing(
        &mut self,
        area: OutdoorArea,
        block_no: u16,
        map_rel_path: Option<&str>,
    ) -> bool {
        let already_at_target_quality = self.resident.get(&block_no).is_some_and(|t| {
            Self::tile_matches_policy(t, self.texture_quality, self.enable_sh2ee_world_fixes)
        });
        if already_at_target_quality || self.in_flight.contains(&(area, block_no)) {
            return false;
        }
        let Some(tx) = &self.job_tx else {
            return false;
        };
        let map_rel_path = map_rel_path
            .map(str::to_owned)
            .unwrap_or_else(|| area.map_rel_path(block_no));
        let cld_rel_path = area.cld_rel_path(block_no);
        let map_name = format!("{}{:02}", area.prefix(), block_no);
        let current_gen = self.generation.load(Ordering::Acquire);
        if tx
            .send(LoadJob {
                generation: current_gen,
                area,
                block_no,
                map_rel_path,
                cld_rel_path,
                map_name,
                data_dir: self.data_dir.clone(),
                texture_loader: Arc::clone(&self.texture_loader),
                resident_tex_keys: self.tex_cache.resident_keys_handle(),
                texture_quality: self.texture_quality,
                enable_sh2ee_world_fixes: self.enable_sh2ee_world_fixes,
                supports_bc: self.supports_bc,
            })
            .is_ok()
        {
            self.in_flight.insert((area, block_no));
            true
        } else {
            false
        }
    }
}
