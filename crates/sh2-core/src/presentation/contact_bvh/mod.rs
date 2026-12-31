//! Pure-Rust static SAH BVH over non-degenerate `BatchGroup::Opaque` non-cutout `.map` geometry
//! with live `MapPartVisibilityFilter` query filtering (`SH2-516`, `SH2-514` follow-up M1).
//!
//! Zero `wgpu` or external physics dependencies (uses `glam = "0.29"` only). Allocates `0 B` and
//! spends `0 ms` when disabled (`Ps2Authentic` / `Sh2ee`).

mod builder;
mod cutout;
mod query;
#[cfg(test)]
mod tests;
mod types;

pub use builder::parse_base_room_id_from_map_name;
pub use query::hybrid_ground_height;
pub use types::{
    Aabb, BvhNode, BvhStats, ContactBvhConfig, ContactHit, TriMeta, BVH_LEAF_MAX_TRIS,
    CONTACT_BVH_SAH_BINS, TRI_FLAG_NONE,
};

use sh2_assets::formats::map::MapFile;

use crate::config::GameOptions;

/// Returns `true` when any opt-in presentation contact/IK feature requiring
/// [`StaticMapContactBvh`] is enabled (`0 B` / `0 ms` when `false`, `native-upgrade`).
#[inline]
#[must_use]
pub const fn needs_static_contact_bvh(game: &GameOptions) -> bool {
    game.enable_foot_ik || game.enable_corpse_ragdoll
}

/// Compact linear SAH BVH built from a single retail `.map` file's non-degenerate
/// `BatchGroup::Opaque` non-cutout triangles (`~0.68 MB` avg / `~1.16 MB` max `ps125.map`).
#[derive(Debug, Clone)]
pub struct StaticMapContactBvh {
    base_room_id: u16,
    positions: Vec<[f32; 3]>,
    indices: Vec<[u32; 3]>,
    tri_meta: Vec<TriMeta>,
    nodes: Vec<BvhNode>,
    cutout_tris_skipped: usize,
    degenerate_tris_skipped: usize,
}

impl StaticMapContactBvh {
    /// Builds a [`StaticMapContactBvh`] from `map` using [`ContactBvhConfig::default`].
    #[must_use]
    pub fn from_map(map: &MapFile) -> Self {
        Self::from_map_with_config(map, ContactBvhConfig::default())
    }

    /// Builds a [`StaticMapContactBvh`] from `map` with explicit SAH parameters.
    #[must_use]
    pub fn from_map_with_config(map: &MapFile, cfg: ContactBvhConfig) -> Self {
        let built = builder::build_bvh_from_map(map, cfg);
        Self {
            base_room_id: parse_base_room_id_from_map_name(&map.name),
            positions: built.positions,
            indices: built.indices,
            tri_meta: built.tri_meta,
            nodes: built.nodes,
            cutout_tris_skipped: built.cutout_tris_skipped,
            degenerate_tris_skipped: built.degenerate_tris_skipped,
        }
    }

    /// Returns the numeric room base ID used to resolve `geo_id >> 8` part-group offsets
    /// against [`crate::events::stageparts::MapPartVisibilityFilter`] (`sh2pc.exe` `0x0047d120`).
    #[inline]
    #[must_use]
    pub const fn base_room_id(&self) -> u16 {
        self.base_room_id
    }

    /// Returns `true` when zero solid triangles were retained.
    #[inline]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }

    /// Returns extraction counts and total resident heap bytes for this BVH.
    #[must_use]
    pub fn stats(&self) -> BvhStats {
        builder::compute_stats(
            &self.positions,
            &self.indices,
            &self.tri_meta,
            &self.nodes,
            self.cutout_tris_skipped,
            self.degenerate_tris_skipped,
        )
    }

    /// Returns the total resident heap bytes held by this BVH.
    #[inline]
    #[must_use]
    pub fn memory_bytes(&self) -> usize {
        self.stats().resident_bytes
    }

    /// Returns the number of solid triangles stored in this BVH.
    #[inline]
    #[must_use]
    pub fn triangle_count(&self) -> usize {
        self.indices.len()
    }

    /// Computes maximum root-to-leaf tree depth (guaranteed `< MAX_BVH_STACK_DEPTH`).
    #[cfg(test)]
    pub(super) fn max_depth(&self) -> usize {
        if self.nodes.is_empty() {
            return 0;
        }
        let mut stack = vec![(0usize, 1usize)];
        let mut max_d = 0usize;
        while let Some((idx, depth)) = stack.pop() {
            max_d = max_d.max(depth);
            let node = &self.nodes[idx];
            if !node.is_leaf() {
                let left = node.left_or_first as usize;
                stack.push((left, depth + 1));
                stack.push((left + 1, depth + 1));
            }
        }
        max_d
    }
}
