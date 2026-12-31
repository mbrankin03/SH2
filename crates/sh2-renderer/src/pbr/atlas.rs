//! Deterministic `.map` UV-island / sub-rect classifier distinguishing true multi-sub-rect
//! packed atlases from single-rect `[0, 1]` surfaces and wrapping surfaces (`SH2-511`, `SH2-361`).
//!
//! ### Parity Ground Truth (`SLUS_202.28` vs `sh2pc.exe`)
//! - `SLUS_202.28` `shGs_InitDefaultRegsEnv` (`0x001909e0`, `shGs/sh2gfw_GsInit.c`):
//!   sets `CLAMP_1 = 0` (`WMS = 0 [REPEAT]`, `WMT = 0 [REPEAT]`, `:658-659`) and `TEX1_1 = 0x60`
//!   (`MXL = 0`, `:664-665`).
//! - Retail PC `sh2pc.exe` `FUN_005b4cc0` (`0x005b4cc0`, `sh2pc_005b0000.c`):
//!   sets `D3DTSS_ADDRESSU (0xd) = 3 (D3DTADDRESS_CLAMP)` (`:2330`),
//!   `D3DTSS_ADDRESSV (0xe) = 3 (D3DTADDRESS_CLAMP)` (`:2331`), and
//!   `D3DTSS_ADDRESSW (0x19) = 3` (`:2332`) globally on `.map` batches, diverging from the PS2
//!   prototype's `CLAMP_1 = 0`.
//!
//! Because `MapFile::texture_uv_wrap_axes` returns `(false, false)` for both single-rect `[0, 1]`
//! surfaces AND multi-sub-rect packed atlases (e.g. `cb05`/`cb52` `tid=2497`, `ap92` `tid=2290`),
//! previous `SH2-361` suppression blocked 98.5% of unique `.map` TIDs from binding 4K PBR normals.
//! Connected-component analysis over actual triangle-index UV vertices cleanly separates
//! single-island `[0, 1]` surfaces (unblocked!) from multi-sub-rect packed atlases (kept safe!).

use std::collections::HashMap;

use sh2_assets::formats::map::MapFile;

/// Quantization factor (`1 / 2048` UV = half-texel at `1024px`) used to merge triangles sharing
/// UV coordinates into contiguous islands without bridging 1-texel atlas gutters (`native-upgrade`,
/// math-derived from retail `.map` max native sheet dimension `512..1024px` where a 1-texel gutter
/// spans `1/1024..1/512`).
pub const UV_CONNECTIVITY_QUANT: f32 = 2048.0;

/// Classification of how `.map` geometry references a texture's UV space (`SH2-511`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MapUvAtlasLayout {
    /// Untextured (`texture_id == 0`), unreferenced, or degenerate/non-finite-UV-only texture;
    /// suppresses whole-atlas 4K normal loading defensively (`SH2-511`).
    Unreferenced,
    /// At least one UV axis extends beyond `[-MAP_UV_CLAMP_EPSILON, 1 + MAP_UV_CLAMP_EPSILON]`
    /// (repeating wall/floor/road tile; `SH2-287`).
    Wrapping,
    /// Non-wrapping `[0, 1]` texture mapped as a single UV-edge-connected triangle island
    /// (`component_count == 1`): zero internal sub-rect gutters or corner-only pinched sub-rects
    /// exist, so whole-surface 4K PBR normal maps are seam-free.
    SingleRect,
    /// Non-wrapping `[0, 1]` texture partitioned into multiple UV-edge-disjoint islands
    /// (`component_count >= 2`, e.g. `cb05`/`cb52` `tid=2497`, `ap92` `tid=2290`, `hp162` `tid=6330`).
    /// Whole-atlas 4K PBR normal maps must remain suppressed (or clamped per sub-rect) to prevent
    /// `SH2-361` bevel seams across zero-gutter sub-rect boundaries.
    MultiSubRectPacked,
}

impl MapUvAtlasLayout {
    /// Returns `true` when whole-atlas 4K PBR normal maps must be suppressed to avoid `SH2-361`
    /// bevel seams across zero-gutter sub-rect borders (or for empty/unreferenced textures).
    #[inline]
    #[must_use]
    pub const fn suppresses_whole_atlas_normal(self) -> bool {
        matches!(self, Self::MultiSubRectPacked | Self::Unreferenced)
    }
}

/// Axis-aligned UV bounding rectangle of a single connected triangle island inside a `.map`
/// texture (`[0.0, 1.0]` normalized UV space).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UvSubRect {
    pub min_u: f32,
    pub min_v: f32,
    pub max_u: f32,
    pub max_v: f32,
    /// Number of non-degenerate triangles belonging to this UV island.
    pub triangle_count: u32,
}

impl UvSubRect {
    /// Bounding-box area in UV^2 units.
    #[inline]
    #[must_use]
    pub fn area(self) -> f32 {
        (self.max_u - self.min_u).max(0.0) * (self.max_v - self.min_v).max(0.0)
    }
}

/// Full UV connectivity analysis result for one `(MapFile, texture_id)` pair (`SH2-511`).
#[derive(Debug, Clone, PartialEq)]
pub struct MapTextureUvAnalysis {
    /// `true` when U coordinates exceed `[-MAP_UV_CLAMP_EPSILON, 1 + MAP_UV_CLAMP_EPSILON]`.
    pub wrap_u: bool,
    /// `true` when V coordinates exceed `[-MAP_UV_CLAMP_EPSILON, 1 + MAP_UV_CLAMP_EPSILON]`.
    pub wrap_v: bool,
    /// Classified UV layout governing 4K PBR normal eligibility.
    pub layout: MapUvAtlasLayout,
    /// Total count of connected UV triangle islands (`0` when untextured/unreferenced).
    pub component_count: usize,
    /// Deterministic list of UV sub-rect bounds sorted by descending area, then `(min_v, min_u)`.
    pub sub_rects: Vec<UvSubRect>,
}

/// Simple path-compressed disjoint-set (union-find) over triangles sharing quantized UV edges.
struct TriUnionFind {
    parent: Vec<usize>,
}

impl TriUnionFind {
    fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
        }
    }

    fn find(&mut self, mut x: usize) -> usize {
        while self.parent[x] != x {
            let p = self.parent[x];
            self.parent[x] = self.parent[p];
            x = self.parent[x];
        }
        x
    }

    fn union(&mut self, a: usize, b: usize) {
        let ra = self.find(a);
        let rb = self.find(b);
        if ra != rb {
            self.parent[rb] = ra;
        }
    }
}

type QuantizedUv = (i32, i32);
type UvEdgeKey = (QuantizedUv, QuantizedUv);
type IndexedUvTri = ([[f32; 2]; 3], [QuantizedUv; 3]);

#[inline]
fn try_quantize_uv(uv: [f32; 2]) -> Option<QuantizedUv> {
    if !uv[0].is_finite() || !uv[1].is_finite() {
        return None;
    }
    let u = uv[0] * UV_CONNECTIVITY_QUANT;
    let v = uv[1] * UV_CONNECTIVITY_QUANT;
    if !u.is_finite() || !v.is_finite() {
        return None;
    }
    Some((
        u.round().clamp(i32::MIN as f32, i32::MAX as f32) as i32,
        v.round().clamp(i32::MIN as f32, i32::MAX as f32) as i32,
    ))
}

#[inline]
fn canonical_edge_key(a: QuantizedUv, b: QuantizedUv) -> UvEdgeKey {
    if a <= b {
        (a, b)
    } else {
        (b, a)
    }
}

/// Analyses actual `.map` triangle UV-edge connectivity for `texture_id` and classifies it as
/// [`MapUvAtlasLayout::Wrapping`], [`MapUvAtlasLayout::SingleRect`],
/// [`MapUvAtlasLayout::MultiSubRectPacked`], or [`MapUvAtlasLayout::Unreferenced`] (`SH2-511`).
///
/// Triangles are merged into the same island **only** when they share a quantized undirected UV
/// edge (catching corner-only-pinch / T-junction packed sheets such as `hp162` `tid=6330`,
/// `hp178` `tid=3700`, and `ca10` `tid=2386`). Non-finite UVs and degenerate triangles are skipped.
///
/// Uses `MapFile::texture_uv_wrap_axes` (`MAP_UV_CLAMP_EPSILON = 0.005`, `SH2-287`) for wrapping
/// detection so existing repeat/clamp semantics remain 100% consistent.
#[must_use]
pub fn classify_map_texture_uv_layout(map: &MapFile, texture_id: u32) -> MapTextureUvAnalysis {
    if texture_id == 0 {
        return MapTextureUvAnalysis {
            wrap_u: false,
            wrap_v: false,
            layout: MapUvAtlasLayout::Unreferenced,
            component_count: 0,
            sub_rects: Vec::new(),
        };
    }

    let (wrap_u, wrap_v) = map.texture_uv_wrap_axes(texture_id);
    let mut tris: Vec<IndexedUvTri> = Vec::new();

    for batch in &map.batches {
        let Some(mat) = map.materials.get(batch.material_index) else {
            continue;
        };
        if u32::from(mat.texture_id) != texture_id {
            continue;
        }
        let (tri_chunks, _) = batch.indices.as_chunks::<3>();
        for &[ia, ib, ic] in tri_chunks {
            if ia == ib || ib == ic || ia == ic {
                continue;
            }
            let (Some(&ua), Some(&ub), Some(&uc)) = (
                batch.uvs.get(ia as usize),
                batch.uvs.get(ib as usize),
                batch.uvs.get(ic as usize),
            ) else {
                continue;
            };
            let (Some(qa), Some(qb), Some(qc)) = (
                try_quantize_uv(ua),
                try_quantize_uv(ub),
                try_quantize_uv(uc),
            ) else {
                continue;
            };
            tris.push(([ua, ub, uc], [qa, qb, qc]));
        }
    }

    let mut uf = TriUnionFind::new(tris.len());
    let mut edge_owner: HashMap<UvEdgeKey, usize> = HashMap::new();
    for (ti, (_, [qa, qb, qc])) in tris.iter().enumerate() {
        for (ea, eb) in [(*qa, *qb), (*qb, *qc), (*qc, *qa)] {
            if ea == eb {
                continue;
            }
            let key = canonical_edge_key(ea, eb);
            if let Some(&prev_ti) = edge_owner.get(&key) {
                uf.union(ti, prev_ti);
            } else {
                edge_owner.insert(key, ti);
            }
        }
    }

    let mut comps: HashMap<usize, UvSubRect> = HashMap::new();
    for (ti, (tri_uvs, _)) in tris.iter().enumerate() {
        let root = uf.find(ti);
        let entry = comps.entry(root).or_insert(UvSubRect {
            min_u: f32::INFINITY,
            min_v: f32::INFINITY,
            max_u: f32::NEG_INFINITY,
            max_v: f32::NEG_INFINITY,
            triangle_count: 0,
        });
        entry.triangle_count = entry.triangle_count.saturating_add(1);
        for &[u, v] in tri_uvs {
            entry.min_u = entry.min_u.min(u);
            entry.min_v = entry.min_v.min(v);
            entry.max_u = entry.max_u.max(u);
            entry.max_v = entry.max_v.max(v);
        }
    }

    let mut sub_rects: Vec<UvSubRect> = comps.into_values().collect();
    sub_rects.sort_by(|a, b| {
        b.area()
            .total_cmp(&a.area())
            .then_with(|| a.min_v.total_cmp(&b.min_v))
            .then_with(|| a.min_u.total_cmp(&b.min_u))
    });

    let component_count = sub_rects.len();
    let layout = if component_count == 0 {
        MapUvAtlasLayout::Unreferenced
    } else if wrap_u || wrap_v {
        MapUvAtlasLayout::Wrapping
    } else if component_count == 1 {
        MapUvAtlasLayout::SingleRect
    } else {
        MapUvAtlasLayout::MultiSubRectPacked
    };

    MapTextureUvAnalysis {
        wrap_u,
        wrap_v,
        layout,
        component_count,
        sub_rects,
    }
}

/// `SH2-231` Native Path Tracing foundation API: clamps `uv` inside `rect` shrunk inward by half a
/// texel (`0.5 / tex_width`, `0.5 / tex_height`) so bilinear filtering on a packed atlas sub-rect
/// cannot sample across a zero-gutter border (`SH2-511`, math-derived half-texel footprint).
///
/// If a sub-rect spans less than one texel on an axis, clamps that axis to the sub-rect midpoint.
#[must_use]
#[inline]
pub fn clamp_uv_to_subrect_inset(
    uv: [f32; 2],
    rect: UvSubRect,
    tex_width: u32,
    tex_height: u32,
) -> [f32; 2] {
    let half_u = 0.5 / tex_width.max(1) as f32;
    let half_v = 0.5 / tex_height.max(1) as f32;

    let (lo_u, hi_u) = if rect.max_u - rect.min_u > 2.0 * half_u {
        (rect.min_u + half_u, rect.max_u - half_u)
    } else {
        let mid = 0.5 * (rect.min_u + rect.max_u);
        (mid, mid)
    };
    let (lo_v, hi_v) = if rect.max_v - rect.min_v > 2.0 * half_v {
        (rect.min_v + half_v, rect.max_v - half_v)
    } else {
        let mid = 0.5 * (rect.min_v + rect.max_v);
        (mid, mid)
    };

    [uv[0].clamp(lo_u, hi_u), uv[1].clamp(lo_v, hi_v)]
}
