//! Proportional renderer for the authentic Silent Hill 2 text font (`font000.png` / embedded fallback).
//!
//! The font atlas is a grid of `44 x 64` cells holding the retail normal font (`type 0`). A glyph's
//! cell index is the message byte code, i.e. `chr - 0x20` for ASCII.
//!
//! # Authentic Character Proportions & Spacing
//! Silent Hill 2's engine (`sh2pc.exe` @ `0x803920` and PS2 prototype `SLUS_202.28` @ `0x002BAF48`)
//! stores a 224-byte proportional width table for the 20x30 Normal font (`FONT_DATA`). In the
//! PC / PS2 engine:
//! - Character advance is `width + 2` (or `spaceSize = 7` for space).
//! - For the 2x resolution font atlas (`44 x 64` cell), widths and letter spacing scale 2x:
//!   `advance_atlas = (RETAIL_FONT0_WIDTHS[id] * 2) + LETTER_SPACING` (with `LETTER_SPACING = 4`, `SPACE = 14`).
//! - The authentic 224-glyph font image is embedded directly in `sh2-ui` so high-fidelity proportional
//!   text renders out-of-the-box regardless of external file layouts or mod configurations.

mod cache;
mod draw;
mod lazy_atlas;
mod vector;

use cache::GlyphMaskCache;
use lazy_atlas::{
    LazyGlyphSheet, FULLWIDTH_ADVANCE, LATIN_GLYPH_COUNT, SMALL_FULLWIDTH_ADVANCE_VIRTUAL,
};
use sh2_assets::formats::mes::{char_to_sh2_glyph, SH2_FONT_HALF_GLYPH_COUNT};
use sh2_core::config::UiFontRenderer;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use vector::AtlasVerticalMetrics;

/// 2x retail normal font atlas cell width (`22 * 2 = 44`; `SLUS_202.28` `Font/font.c` `0x001b3730`
/// `20x30` glyph + 2px padding; `SH2:EE` `Patches/Fonts.cpp` `charW = 22`).
const CELL_W: usize = 44;
/// 2x retail normal font atlas cell height (`32 * 2 = 64`; `SH2:EE` `Patches/Fonts.cpp` `charH = 32`).
const CELL_H: usize = 64;
/// First ASCII printable code point in the 224-glyph font sheet (`0x20`, `SLUS_202.28` `0x002baf48`).
const FIRST_CHAR: u32 = 0x20;

/// Full atlas glyph cell height in virtual `512×480` pixels (`SH2:EE` `Patches/Fonts.cpp`
/// `charH = 32`, `Common/Settings.h` `CustomFontCharHeight = 32`; `2×` = `CELL_H = 64`).
pub const PS2_FONT_ATLAS_CELL_HEIGHT_VIRTUAL: f32 = 32.0;

pub use crate::subtitle::{
    compute_ps2_subtitle_layout, draw_subtitle, draw_subtitle_ps2, draw_subtitle_ps2_with_font,
    ps2_subtitle_top_y_480, Ps2SubtitleLayout, PS2_FONT_GS_Y_ORIGIN, PS2_FONT_PIXEL_ASPECT_4X3,
    PS2_FONT_VIRTUAL_HEIGHT, PS2_FONT_VIRTUAL_WIDTH, PS2_NORMAL_FONT_HEIGHT, PS2_NORMAL_FONT_WIDTH,
    PS2_SUBTITLE_COLOR_WHITE, PS2_SUBTITLE_Y_ANCHOR_GS,
};

/// Converts a PS2 GS `0..=0x80` (`0..=128` unity) color or alpha channel to 8-bit `0..=255`.
///
/// Matches `SLUS_202.28` `Font/font.c` `fontFlush` (`0x001b7530`) where GS texture modulation uses
/// `0x80` as `1.0` (`min(gs * 255 / 128, 255)`).
#[inline]
#[must_use]
pub const fn ps2_gs_channel_to_u8(gs: u8) -> u8 {
    let scaled = (gs as u16 * 255) / 128;
    if scaled > 255 {
        255
    } else {
        scaled as u8
    }
}

/// Authentic Silent Hill 2 text color palette from `SLUS_202.28` `fontSetColor` (`0x001b73a0`,
/// table `@1369` at `0x002baec0`) and retail PC `sh2pc.exe` `FUN_0047e7f0` (`0x0047e7f0`).
///
/// Each palette entry defines a `(top_color, bottom_color)` RGBA pair for two-tone gradient
/// shading, converted from PS2 GS `0..=128` (`0x80` = unity) via [`ps2_gs_channel_to_u8`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sh2TextColor {
    /// `fontSetColor(0)` (`0x002baec0[0]`): Pure White `(128,128,128)` GS -> `[255,255,255]`.
    White,
    /// `fontSetColor(4)` (`0x002baec0[4]`): Yellow `(128,128,48)` GS -> `[255,255,95]`.
    GoldSelected,
    /// `fontSetColor(10)` (`0x002baec0[10]` / `sh2pc.exe` `0x0047e7f0`): White -> Dark Grey
    /// gradient `(128,128,128) -> (32,32,32)` GS -> `[255,255,255] -> [63,63,63]`.
    SilverUnselected,
    /// `fontSetColor(14)` (`0x002baec0[14]`): Bright Yellow `(248,248,16)` GS -> `[255,255,31]`.
    AmberHeader,
    /// `fontSetColor(1)` (`0x002baec0[1]`): Muted Blue-Grey `(96,96,128)` GS -> `[191,191,255]`.
    MutedFooter,
    /// `fontSetColor(5)` (`0x002baec0[5]`): Cyan `(48,128,128)` GS -> `[95,255,255]`.
    Cyan,
    /// `fontSetColor(3)` (`0x002baec0[3]`): Green `(96,128,96)` GS -> `[191,255,191]`.
    Green,
    /// Custom RGBA pair.
    Custom { top: [u8; 4], bottom: [u8; 4] },
}

impl Sh2TextColor {
    /// Builds a [`Sh2TextColor::Custom`] directly from the exact 17-entry `fontSetColor` table
    /// (`SLUS_202.28` `0x002baec0`, `sh2pc.exe` `0x0047e7f0`) via [`crate::mes::font_set_color`].
    #[must_use]
    pub const fn from_ps2_palette(index: u8, retail_pc_palette: bool) -> Self {
        let (top, bot) = crate::mes::font_set_color(index, retail_pc_palette);
        Self::Custom {
            top: [
                ps2_gs_channel_to_u8(top[0]),
                ps2_gs_channel_to_u8(top[1]),
                ps2_gs_channel_to_u8(top[2]),
                255,
            ],
            bottom: [
                ps2_gs_channel_to_u8(bot[0]),
                ps2_gs_channel_to_u8(bot[1]),
                ps2_gs_channel_to_u8(bot[2]),
                255,
            ],
        }
    }

    /// Returns the `(top_color, bottom_color)` RGBA values for this color style.
    pub const fn to_gradient(self) -> ([u8; 4], [u8; 4]) {
        match self {
            Self::White => Self::from_ps2_palette(0, true).to_gradient(),
            Self::GoldSelected => Self::from_ps2_palette(4, true).to_gradient(),
            Self::SilverUnselected => Self::from_ps2_palette(10, true).to_gradient(),
            Self::AmberHeader => Self::from_ps2_palette(14, true).to_gradient(),
            Self::MutedFooter => Self::from_ps2_palette(1, true).to_gradient(),
            Self::Cyan => Self::from_ps2_palette(5, true).to_gradient(),
            Self::Green => Self::from_ps2_palette(3, true).to_gradient(),
            Self::Custom { top, bottom } => (top, bottom),
        }
    }
}
const LETTER_SPACING: usize = 4;
/// Space advance in atlas pixels (`spaceSize = 7` at the game's cell size, doubled).
const SPACE_ADVANCE: usize = 14;

/// The authentic 224-byte proportional character width table extracted from `sh2pc.exe` at `0x803920`
/// and verified against PS2 prototype `SLUS_202.28` `FontDataTable[0]` at `0x002BAF48`.
pub const RETAIL_FONT0_WIDTHS: [u8; 224] = [
    0, 5, 7, 10, 9, 14, 13, 4, 6, 6, 7, 10, 5, 6, 5, 10, 9, 9, 9, 9, 9, 9, 9, 9, 9, 9, 5, 5, 10,
    10, 10, 8, 13, 13, 11, 12, 13, 11, 10, 13, 14, 6, 6, 12, 11, 16, 14, 13, 10, 13, 11, 9, 11, 13,
    13, 17, 11, 11, 11, 6, 10, 6, 10, 9, 6, 9, 10, 8, 11, 8, 6, 10, 10, 5, 5, 10, 5, 15, 10, 9, 10,
    10, 7, 7, 6, 10, 10, 14, 9, 10, 9, 6, 10, 6, 10, 0, 9, 0, 5, 9, 9, 17, 9, 9, 6, 19, 9, 6, 17,
    0, 0, 0, 0, 5, 5, 9, 9, 10, 9, 17, 6, 17, 7, 6, 14, 0, 0, 11, 0, 5, 9, 9, 10, 9, 10, 9, 6, 13,
    6, 9, 10, 6, 11, 9, 7, 9, 6, 6, 6, 10, 11, 5, 6, 6, 6, 9, 13, 13, 13, 8, 13, 13, 13, 13, 13,
    13, 16, 12, 11, 11, 11, 11, 6, 6, 6, 6, 13, 14, 13, 13, 13, 13, 13, 10, 14, 13, 13, 13, 13, 11,
    10, 10, 9, 9, 9, 9, 9, 9, 13, 8, 8, 8, 8, 8, 5, 5, 5, 6, 9, 10, 9, 9, 9, 9, 9, 9, 10, 10, 10,
    10, 10, 10, 10, 0,
];

/// Authentic 224-byte proportional character width table for `FONT_SMALL` (`FontSize[1] = 16x24`,
/// enabled by `fontCrushOn()` `0x001b9f60`), extracted directly from PS2 prototype `SLUS_202.28`
/// `FontDataTable[1]` (`0x002fbf48 + 0x10 = 0x002fbf58`).
///
/// In `SLUS_202.28` `fontPrintStrMain` (`0x001b4a10`, `Font/font.c:668-676`), when `_DAT_01157cb8 == 1`:
/// - Space advance is `5 + 2 = 7` virtual `512x480` pixels.
/// - Non-space glyph advance is `RETAIL_FONT1_WIDTHS[id] + 2 + 1 = RETAIL_FONT1_WIDTHS[id] + 3`
///   virtual `512x480` pixels.
pub const RETAIL_FONT1_WIDTHS: [u8; 224] = [
    0, 4, 5, 8, 6, 10, 10, 3, 4, 4, 5, 8, 3, 4, 3, 8, 6, 6, 6, 6, 6, 6, 6, 6, 6, 6, 3, 3, 8, 8, 8,
    6, 9, 10, 8, 9, 10, 8, 7, 9, 10, 4, 4, 9, 8, 12, 10, 10, 8, 10, 8, 7, 8, 10, 9, 12, 8, 8, 8, 4,
    8, 4, 8, 6, 4, 6, 7, 6, 8, 6, 4, 7, 7, 4, 3, 7, 4, 11, 7, 7, 8, 7, 5, 5, 4, 8, 7, 10, 7, 7, 6,
    4, 8, 4, 8, 0, 0, 0, 4, 6, 6, 12, 6, 6, 4, 14, 7, 4, 12, 0, 0, 0, 0, 4, 4, 6, 6, 8, 6, 12, 4,
    12, 5, 4, 10, 0, 0, 8, 0, 4, 6, 6, 8, 6, 8, 6, 8, 9, 4, 6, 8, 4, 7, 0, 5, 7, 4, 4, 4, 7, 8, 3,
    4, 4, 4, 6, 10, 10, 10, 6, 10, 10, 10, 10, 10, 10, 12, 9, 8, 8, 8, 8, 4, 4, 4, 4, 10, 10, 10,
    10, 10, 10, 10, 8, 10, 10, 10, 10, 10, 8, 8, 7, 6, 6, 6, 6, 6, 6, 9, 6, 6, 6, 6, 6, 4, 4, 4, 4,
    7, 7, 7, 7, 7, 7, 7, 7, 7, 8, 8, 8, 8, 7, 8, 0,
];

/// Embedded grayscale atlas PNG for the 224 glyphs of the normal font (32 KB).
const EMBEDDED_FONT_PNG: &[u8] = include_bytes!("../../assets/font_normal.png");

#[derive(Clone)]
struct Glyph {
    /// Alpha plane, `CELL_W * CELL_H`.
    alpha: Vec<u8>,
    /// First and last opaque column (`min > max` for an empty glyph).
    min_x: usize,
    max_x: usize,
    /// Proportional advance in atlas pixels.
    advance: usize,
}

/// Retail atlas font (normal type 0 glyphs, up to 7,500 cells from `4400x9600` `font000.png`
/// via lazy extraction) with optional 1:1 vector Palatino backend (`SH2-124`, `SH2-262`).
pub struct AtlasFont {
    /// Eagerly extracted Latin/Windows-1252 glyphs (`0..=min(total, 224)`).
    glyphs: Vec<Glyph>,
    /// Lazy alpha-strip sheet for Japanese/JIS X 0208 glyphs (`224..total_glyphs`), `None` for
    /// 224-glyph fallback atlases.
    lazy_sheet: Option<LazyGlyphSheet>,
    /// Total addressable normal-font glyph slots (`7500` for retail `font000.png`, `224` for embedded).
    total_glyphs: usize,
    mask_cache: Mutex<GlyphMaskCache>,
    vertical_metrics: AtlasVerticalMetrics,
    active_renderer: AtomicU8,
}

impl AtlasFont {
    /// Builds the font from an RGBA8 or Grayscale atlas of `width x height` pixels.
    ///
    /// For dual-half `SH2:EE` atlases (`cols * rows >= 15_000`, e.g. `4400 x 9600` `font000.png`),
    /// the top half (`(cols * rows) / 2 = 7,500` cells) is addressed for `FONT_NORMAL`
    /// (`SH2:EE` `Patches/Fonts.cpp:73`). Only the first 224 Latin cells are extracted eagerly;
    /// cells `224..7500` are extracted lazily on demand.
    pub fn from_image_bytes(
        width: usize,
        height: usize,
        channels: usize,
        data: &[u8],
    ) -> Option<Self> {
        let cols = width / CELL_W;
        let rows = height / CELL_H;
        if cols == 0 || rows == 0 || channels == 0 || data.len() < width * height * channels {
            return None;
        }
        let raw_cells = cols * rows;
        let total_glyphs = if raw_cells >= SH2_FONT_HALF_GLYPH_COUNT * 2 {
            (raw_cells / 2).min(SH2_FONT_HALF_GLYPH_COUNT)
        } else {
            raw_cells.min(SH2_FONT_HALF_GLYPH_COUNT)
        };
        let eager_count = total_glyphs.min(LATIN_GLYPH_COUNT);
        let mut glyphs = Vec::with_capacity(eager_count);
        #[allow(clippy::needless_range_loop)]
        for id in 0..eager_count {
            let (col, row) = (id % cols, id / cols);
            let mut alpha = vec![0u8; CELL_W * CELL_H];
            let (mut min_x, mut max_x) = (usize::MAX, 0usize);
            for y in 0..CELL_H {
                for x in 0..CELL_W {
                    let src = ((row * CELL_H + y) * width + col * CELL_W + x) * channels;
                    let a = if channels >= 4 {
                        data[src + 3]
                    } else {
                        data[src]
                    };
                    alpha[y * CELL_W + x] = a;
                    if a > 24 {
                        min_x = min_x.min(x);
                        max_x = max_x.max(x);
                    }
                }
            }
            let advance = if id == 0 {
                SPACE_ADVANCE
            } else if id < RETAIL_FONT0_WIDTHS.len() && RETAIL_FONT0_WIDTHS[id] > 0 {
                (RETAIL_FONT0_WIDTHS[id] as usize * 2) + LETTER_SPACING
            } else if min_x <= max_x {
                (max_x - min_x + 1) + LETTER_SPACING
            } else {
                SPACE_ADVANCE
            };

            glyphs.push(Glyph {
                alpha,
                min_x,
                max_x,
                advance,
            });
        }
        let lazy_sheet =
            LazyGlyphSheet::from_image_bytes(width, cols, total_glyphs, channels, data);
        let vertical_metrics = Self::measure_vertical_metrics(&glyphs);
        Some(Self {
            glyphs,
            lazy_sheet,
            total_glyphs,
            mask_cache: Mutex::new(GlyphMaskCache::default()),
            vertical_metrics,
            active_renderer: AtomicU8::new(0),
        })
    }

    /// Extracts `'H'` cap top and vertical ink span from the loaded bitmap atlas so vector
    /// Palatino glyphs lock 1:1 to `font000.png`'s vertical baseline inside `CELL_H`.
    fn measure_vertical_metrics(glyphs: &[Glyph]) -> AtlasVerticalMetrics {
        let h_id = ('H' as u32 - FIRST_CHAR) as usize;
        let Some(g) = glyphs.get(h_id) else {
            return AtlasVerticalMetrics::default();
        };
        let mut min_y = CELL_H;
        let mut max_y = 0usize;
        for y in 0..CELL_H {
            for x in 0..CELL_W {
                if g.alpha[y * CELL_W + x] > 80 {
                    min_y = min_y.min(y);
                    max_y = max_y.max(y);
                }
            }
        }
        if min_y <= max_y {
            AtlasVerticalMetrics {
                cap_top_frac: min_y as f32 / CELL_H as f32,
                cap_height_frac: (max_y - min_y + 1) as f32 / CELL_H as f32,
            }
        } else {
            AtlasVerticalMetrics::default()
        }
    }

    /// Returns the currently active font rendering backend (`AuthenticBitmap` or `HdVectorPalatino`).
    #[must_use]
    pub fn renderer(&self) -> UiFontRenderer {
        if self.active_renderer.load(Ordering::Relaxed) != 0 {
            UiFontRenderer::HdVectorPalatino
        } else {
            UiFontRenderer::AuthenticBitmap
        }
    }

    /// Switches the active font rendering backend live (`SH2-124`).
    pub fn set_renderer(&self, mode: UiFontRenderer) {
        self.active_renderer
            .store(u8::from(mode.is_vector()), Ordering::Relaxed);
    }

    /// Loads and decodes an external PNG atlas such as `font000.png`.
    pub fn load_png(path: &Path) -> Option<Self> {
        let img = image::open(path).ok()?.to_rgba8();
        Self::from_image_bytes(img.width() as usize, img.height() as usize, 4, img.as_raw())
    }

    /// Loads the built-in embedded font atlas.
    pub fn load_embedded() -> Self {
        let img = image::load_from_memory(EMBEDDED_FONT_PNG)
            .expect("embedded font_normal.png must be valid")
            .to_luma8();
        Self::from_image_bytes(img.width() as usize, img.height() as usize, 1, img.as_raw())
            .expect("embedded font atlas should parse")
    }

    /// `<root>/sh2e/font/font000.png` inside the retail rip.
    pub fn retail_font_path(root: &Path) -> PathBuf {
        root.join("sh2e/font/font000.png")
    }

    /// Process-wide font loaded from candidate game roots or falling back to the embedded authentic atlas.
    pub fn shared(game_root: Option<&Path>) -> &'static AtlasFont {
        static FONT: OnceLock<AtlasFont> = OnceLock::new();
        FONT.get_or_init(|| {
            // 1. Try provided game_root
            if let Some(root) = game_root {
                let p = Self::retail_font_path(root);
                if p.is_file() {
                    if let Some(f) = Self::load_png(&p) {
                        return f;
                    }
                }
            }
            // 2. Try known workspace candidate paths
            let candidates = [
                PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
                PathBuf::from("../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
                PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
            ];
            for c in &candidates {
                let p = Self::retail_font_path(c);
                if p.is_file() {
                    if let Some(f) = Self::load_png(&p) {
                        return f;
                    }
                }
            }
            // 3. Fallback to authentic embedded font atlas
            Self::load_embedded()
        })
    }

    /// Total addressable normal-font glyph slots (`7500` for retail `font000.png`, `224` for embedded).
    #[must_use]
    pub fn glyph_count(&self) -> usize {
        self.total_glyphs
    }

    /// Number of Japanese/extended glyphs (`>= 224`) currently extracted into the lazy cell cache.
    #[must_use]
    pub fn lazy_glyph_cache_len(&self) -> usize {
        self.lazy_sheet
            .as_ref()
            .map_or(0, LazyGlyphSheet::extracted_len)
    }

    fn glyph_index(&self, ch: char) -> Option<usize> {
        if let Some(id) = char_to_sh2_glyph(ch).map(usize::from) {
            if id < self.total_glyphs {
                return Some(id);
            }
        }
        let q = ('?' as u32).saturating_sub(FIRST_CHAR) as usize;
        (q < self.glyphs.len()).then_some(q)
    }

    #[cfg(test)]
    fn glyph(&self, ch: char) -> Option<&Glyph> {
        self.glyph_index(ch).and_then(|id| self.glyphs.get(id))
    }

    /// Resolves a glyph by index (`< 224` from eager Latin slice, `>= 224` lazily from `lazy_sheet`).
    fn lazy_glyph_by_id(&self, glyph_id: usize) -> Option<Arc<Glyph>> {
        self.lazy_sheet
            .as_ref()
            .and_then(|s| s.get_or_extract(glyph_id))
    }

    /// Returns the number of currently cached resampled glyph coverage masks.
    #[must_use]
    pub fn glyph_cache_len(&self) -> usize {
        self.mask_cache.lock().map(|c| c.len()).unwrap_or(0)
    }

    /// Clears all cached resampled glyph coverage masks and lazily extracted cells.
    pub fn clear_glyph_cache(&self) {
        if let Ok(mut c) = self.mask_cache.lock() {
            c.clear();
        }
        if let Some(ref s) = self.lazy_sheet {
            s.clear();
        }
    }
}

#[cfg(test)]
mod tests;
