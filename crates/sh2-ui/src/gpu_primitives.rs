//! Pure POD 2D GPU draw primitives for `sh2-ui` (`SH2-543`).
//!
//! Keeps `sh2-ui` 100% free of `wgpu` dependencies while allowing UI screens (Inventory,
//! Paper Map, Save/Load, Game Over, Credits) to emit deterministic, unit-testable GPU draw
//! lists consumed by `sh2_renderer::Ui2dRenderer`.

#![forbid(unsafe_code)]

/// Axis-aligned 2D quad in destination pixel coordinates (`[x0, y0, x1, y1]`) with normalized
/// texture UVs (`[u0, v0, u1, v1]`) and straight-alpha sRGB tint (`[r, g, b, a]` in `0..=255`).
///
/// For untextured solid-color quads, `uv` is `[0.0, 0.0, 1.0, 1.0]` and the renderer binds its
/// built-in 1x1 opaque white texture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ui2dQuad {
    /// Destination pixel rectangle `[x0, y0, x1, y1]`.
    pub rect: [f32; 4],
    /// Normalized texture UV rectangle `[u0, v0, u1, v1]`.
    pub uv: [f32; 4],
    /// Straight-alpha sRGB RGBA8 color or texture modulation tint `[r, g, b, a]`.
    pub color: [u8; 4],
}

impl Ui2dQuad {
    /// Creates an untextured solid-color quad in destination pixel coordinates.
    #[inline]
    #[must_use]
    pub const fn solid(x0: f32, y0: f32, x1: f32, y1: f32, color: [u8; 4]) -> Self {
        Self {
            rect: [x0, y0, x1, y1],
            uv: [0.0, 0.0, 1.0, 1.0],
            color,
        }
    }

    /// Creates a textured quad with explicit RGBA8 sRGB modulation tint.
    #[inline]
    #[must_use]
    pub const fn textured(rect: [f32; 4], uv: [f32; 4], color: [u8; 4]) -> Self {
        Self { rect, uv, color }
    }

    /// Creates a white-tinted textured quad with the specified alpha (`0..=255`).
    #[inline]
    #[must_use]
    pub const fn textured_alpha(rect: [f32; 4], uv: [f32; 4], alpha: u8) -> Self {
        Self {
            rect,
            uv,
            color: [255, 255, 255, alpha],
        }
    }
}

/// Arbitrary 2D textured or solid-color triangle in destination pixel coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ui2dTri {
    /// Three vertex positions `[[x0, y0], [x1, y1], [x2, y2]]` in destination pixel coordinates.
    pub pos: [[f32; 2]; 3],
    /// Three vertex UVs `[[u0, v0], [u1, v1], [u2, v2]]` in normalized `[0..1]` space.
    pub uv: [[f32; 2]; 3],
    /// Straight-alpha sRGB RGBA8 color or texture modulation tint `[r, g, b, a]`.
    pub color: [u8; 4],
}

impl Ui2dTri {
    /// Creates an untextured solid-color triangle in destination pixel coordinates.
    #[inline]
    #[must_use]
    pub const fn solid(p0: [f32; 2], p1: [f32; 2], p2: [f32; 2], color: [u8; 4]) -> Self {
        Self {
            pos: [p0, p1, p2],
            uv: [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            color,
        }
    }

    /// Creates a textured triangle with explicit RGBA8 sRGB modulation tint.
    #[inline]
    #[must_use]
    pub const fn textured(pos: [[f32; 2]; 3], uv: [[f32; 2]; 3], color: [u8; 4]) -> Self {
        Self { pos, uv, color }
    }
}

/// Emits two solid-color triangles forming a thick line segment from `p0` to `p1` (`SH2-543`).
///
/// Matches `draw_segment` in `inventory/widgets/mod.rs` for GPU-rendered chevron outlines
/// (`item_allay` `0x001d7640`) without per-frame CPU rasterization.
#[must_use]
pub fn ui2d_line_segment_tris(
    p0: (f32, f32),
    p1: (f32, f32),
    thickness: f32,
    color: [u8; 4],
) -> [Ui2dTri; 2] {
    let dx = p1.0 - p0.0;
    let dy = p1.1 - p0.1;
    let len = (dx * dx + dy * dy).sqrt().max(1e-4);
    let half = (thickness.max(1.0)) * 0.5;
    let nx = -dy / len * half;
    let ny = dx / len * half;
    let a = [p0.0 + nx, p0.1 + ny];
    let b = [p0.0 - nx, p0.1 - ny];
    let c = [p1.0 - nx, p1.1 - ny];
    let d = [p1.0 + nx, p1.1 + ny];
    [
        Ui2dTri::solid(a, b, c, color),
        Ui2dTri::solid(a, c, d, color),
    ]
}
