//! Deterministic zero-dependency power-of-two quadtree allocator for the `4096x4096`
//! `Depth32Float` multi-light shadow atlas (`SH2-11`).
//!
//! Because lights are allocated in a fixed top-left -> top-right -> bottom-left -> bottom-right
//! quadtree order each frame (hero flashlight `2048x2048` first, followed by secondary spotlights
//! at `1024x1024` or `512x512`), identical light priority lists map to identical atlas texels
//! without temporal repacking flicker.

/// Unified multi-light shadow atlas resolution in texels (`4096x4096` `Depth32Float` = 64 MB VRAM).
pub const SHADOW_ATLAS_SIZE: u32 = 4096;

/// Maximum number of concurrent shadow-casting light tiles in the atlas (`SH2-11`).
pub const MAX_SHADOW_ATLAS_SLOTS: usize = 16;

/// Minimum supported shadow tile dimension in texels (`512x512`).
pub const SHADOW_ATLAS_MIN_TILE: u32 = 512;

/// Power-of-two shadow tile size tiers inside the `4096x4096` atlas.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u32)]
pub enum ShadowTileSize {
    /// Compact `512x512` tile for secondary room/point spotlights (up to 12 alongside hero).
    Small512 = 512,
    /// Medium `1024x1024` tile for prominent BG / cutscene spotlights (up to 3 alongside hero).
    Medium1024 = 1024,
    /// Hero `2048x2048` tile dedicated to James's flashlight (matching `SH2-81` PCSS fidelity).
    Hero2048 = 2048,
}

impl ShadowTileSize {
    /// Returns the tile edge length in texels.
    #[inline]
    #[must_use]
    pub const fn texels(self) -> u32 {
        self as u32
    }
}

/// Allocated square texel rectangle inside the `4096x4096` shadow atlas.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShadowAtlasRect {
    /// Left origin in texels (`0..SHADOW_ATLAS_SIZE`).
    pub x: u32,
    /// Top origin in texels (`0..SHADOW_ATLAS_SIZE`).
    pub y: u32,
    /// Width and height in texels (power of two in `512..=2048`).
    pub size: u32,
}

impl ShadowAtlasRect {
    /// Normalized `[u_min, v_min, u_scale, v_scale]` rectangle inside `atlas_size`.
    #[inline]
    #[must_use]
    pub fn uv_rect(self, atlas_size: u32) -> [f32; 4] {
        let inv = 1.0 / (atlas_size.max(1) as f32);
        [
            self.x as f32 * inv,
            self.y as f32 * inv,
            self.size as f32 * inv,
            self.size as f32 * inv,
        ]
    }
}

/// Quadtree node state for deterministic power-of-two tile packing.
#[derive(Debug, Clone)]
enum QuadNode {
    Free,
    Occupied,
    Split(Box<[QuadNode; 4]>),
}

impl QuadNode {
    fn allocate(
        &mut self,
        node_x: u32,
        node_y: u32,
        node_size: u32,
        req_size: u32,
    ) -> Option<ShadowAtlasRect> {
        if req_size > node_size {
            return None;
        }
        match self {
            Self::Occupied => None,
            Self::Free => {
                if node_size == req_size {
                    *self = Self::Occupied;
                    Some(ShadowAtlasRect {
                        x: node_x,
                        y: node_y,
                        size: node_size,
                    })
                } else {
                    let half = node_size / 2;
                    let mut children = Box::new([Self::Free, Self::Free, Self::Free, Self::Free]);
                    let rect = children[0].allocate(node_x, node_y, half, req_size);
                    *self = Self::Split(children);
                    rect
                }
            }
            Self::Split(children) => {
                if node_size == req_size {
                    return None;
                }
                let half = node_size / 2;
                let offsets = [(0, 0), (half, 0), (0, half), (half, half)];
                for (child, (ox, oy)) in children.iter_mut().zip(offsets) {
                    if let Some(rect) = child.allocate(node_x + ox, node_y + oy, half, req_size) {
                        return Some(rect);
                    }
                }
                None
            }
        }
    }
}

/// Deterministic power-of-two quadtree allocator for `4096x4096` shadow atlas tiles (`SH2-11`).
#[derive(Debug, Clone)]
pub struct ShadowAtlasAllocator {
    atlas_size: u32,
    root: QuadNode,
    allocated_count: usize,
}

impl Default for ShadowAtlasAllocator {
    fn default() -> Self {
        Self::new(SHADOW_ATLAS_SIZE)
    }
}

impl ShadowAtlasAllocator {
    /// Creates a fresh empty quadtree allocator for a square power-of-two atlas of `atlas_size`.
    #[must_use]
    pub fn new(atlas_size: u32) -> Self {
        debug_assert!(atlas_size.is_power_of_two() && atlas_size >= SHADOW_ATLAS_MIN_TILE);
        Self {
            atlas_size,
            root: QuadNode::Free,
            allocated_count: 0,
        }
    }

    /// Resets all allocations for a new frame.
    pub fn clear(&mut self) {
        self.root = QuadNode::Free;
        self.allocated_count = 0;
    }

    /// Returns the atlas edge length in texels.
    #[inline]
    #[must_use]
    pub const fn atlas_size(&self) -> u32 {
        self.atlas_size
    }

    /// Returns the number of currently allocated tiles.
    #[inline]
    #[must_use]
    pub const fn allocated_count(&self) -> usize {
        self.allocated_count
    }

    /// Allocates a tile of `tier` if space and slot capacity (`MAX_SHADOW_ATLAS_SLOTS`) remain.
    pub fn allocate(&mut self, tier: ShadowTileSize) -> Option<ShadowAtlasRect> {
        if self.allocated_count >= MAX_SHADOW_ATLAS_SLOTS {
            return None;
        }
        let rect = self.root.allocate(0, 0, self.atlas_size, tier.texels())?;
        self.allocated_count += 1;
        Some(rect)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rects_overlap(a: ShadowAtlasRect, b: ShadowAtlasRect) -> bool {
        let a_x2 = a.x + a.size;
        let a_y2 = a.y + a.size;
        let b_x2 = b.x + b.size;
        let b_y2 = b.y + b.size;
        a.x < b_x2 && b.x < a_x2 && a.y < b_y2 && b.y < a_y2
    }

    #[test]
    fn hero_plus_secondary_tiles_pack_without_overlap() {
        let mut alloc = ShadowAtlasAllocator::default();
        let mut rects = Vec::new();

        // 1x 2048 hero flashlight + 3x 1024 + 12x 512 = 16 slots (fills 2048^2 + 3*1024^2 + 12*512^2 = 10M / 16M texels)
        let hero = alloc
            .allocate(ShadowTileSize::Hero2048)
            .expect("hero 2048 tile");
        assert_eq!(
            hero,
            ShadowAtlasRect {
                x: 0,
                y: 0,
                size: 2048
            }
        );
        assert_eq!(hero.uv_rect(SHADOW_ATLAS_SIZE), [0.0, 0.0, 0.5, 0.5]);
        rects.push(hero);

        for _ in 0..3 {
            rects.push(
                alloc
                    .allocate(ShadowTileSize::Medium1024)
                    .expect("medium 1024 tile"),
            );
        }
        for _ in 0..12 {
            rects.push(
                alloc
                    .allocate(ShadowTileSize::Small512)
                    .expect("small 512 tile"),
            );
        }

        assert_eq!(alloc.allocated_count(), MAX_SHADOW_ATLAS_SLOTS);
        assert!(
            alloc.allocate(ShadowTileSize::Small512).is_none(),
            "17th allocation must respect MAX_SHADOW_ATLAS_SLOTS"
        );

        for i in 0..rects.len() {
            assert!(rects[i].x + rects[i].size <= SHADOW_ATLAS_SIZE);
            assert!(rects[i].y + rects[i].size <= SHADOW_ATLAS_SIZE);
            for j in (i + 1)..rects.len() {
                assert!(
                    !rects_overlap(rects[i], rects[j]),
                    "tiles {i} ({:?}) and {j} ({:?}) overlap",
                    rects[i],
                    rects[j]
                );
            }
        }
    }

    #[test]
    fn clear_and_reallocate_is_strictly_deterministic() {
        let mut alloc = ShadowAtlasAllocator::default();
        let first: Vec<_> = [
            ShadowTileSize::Hero2048,
            ShadowTileSize::Medium1024,
            ShadowTileSize::Small512,
            ShadowTileSize::Small512,
        ]
        .into_iter()
        .map(|t| alloc.allocate(t).unwrap())
        .collect();

        alloc.clear();
        let second: Vec<_> = [
            ShadowTileSize::Hero2048,
            ShadowTileSize::Medium1024,
            ShadowTileSize::Small512,
            ShadowTileSize::Small512,
        ]
        .into_iter()
        .map(|t| alloc.allocate(t).unwrap())
        .collect();

        assert_eq!(first, second);
    }
}
