//! Lazy on-demand cell extraction for full 15,000-cell (`4400x9600`) `font000.png` atlases (`SH2-262`).
//!
//! `sh2e/font/font000.png` (`4400 x 9600`, `100 x 150` cells of `44 x 64`) stores two 7,500-cell
//! font halves (`SH2:EE` `Patches/Fonts.cpp:73`: `charMax = (fontColumnNumber * fontRowNumber) / 2`):
//! - Top half (rows `0..75`, indices `0..7500`): `FONT_NORMAL` (`20x30` virtual px).
//! - Bottom half (rows `75..150`, indices `0..7500`): `FONT_SMALL` (`16x24` virtual px).
//!
//! Eagerly extracting all 15,000 cells into `Vec<Glyph>` at startup would allocate ~42 MB across
//! 15,000 heap buffers and scan 42M pixels even when only Latin text is displayed. Instead,
//! [`AtlasFont`] eagerly extracts only the 224 Latin cells (`0x00..=0xDF`, ~630 KB) and keeps a
//! compact 1-byte alpha strip for the remaining normal-font rows (`2..75`), extracting individual
//! Japanese kana/kanji cells (`>= 0xE0`) lazily on first render into a bounded cache.

use super::{Glyph, CELL_H, CELL_W};
use lru::LruCache;
use std::num::NonZeroUsize;
use std::sync::{Arc, Mutex};

/// Maximum number of lazily extracted Japanese/extended `44x64` glyphs retained in
/// [`LazyGlyphSheet::extracted`] (~1.4 MB cap at `512 * 2,816` bytes, `SH2-297`).
pub(super) const LAZY_GLYPH_CACHE_CAPACITY: usize = 512;

/// Number of eagerly extracted single-byte Latin/Windows-1252 glyphs (`0x00..=0xDF`, `0xE0 = 224`;
/// `SLUS_202.28` `Font/font.c` `fontLoad` `0x001b3bb0:262` and `sh2pc.exe` `0x803920`).
pub(super) const LATIN_GLYPH_COUNT: usize = 224;

/// Full-width advance in 2x atlas pixels for `glyph_id >= 0xE0` and `'\u{3000}'`
/// (`SLUS_202.28` `Font/font.c` `fontPrintStrMain` `0x001b4a10:678-680`: `FontSize[0].w + 2 = 20 + 2 = 22`
/// virtual px, doubled for `44x64` atlas = `44` atlas px).
pub(super) const FULLWIDTH_ADVANCE: usize = 44;

/// Full-width advance in virtual `512x480` pixels for `FONT_SMALL` (`FontSize[1] = 16x24`,
/// `SLUS_202.28` `fontPrintStrMain` `0x001b4a10:678-680`: `16 + 2 = 18` virtual px).
pub(super) const SMALL_FULLWIDTH_ADVANCE_VIRTUAL: f32 = 18.0;

/// Compact 1-channel alpha strip backing lazy extraction for glyph IDs `>= LATIN_GLYPH_COUNT`.
pub(super) struct LazyGlyphSheet {
    cols: usize,
    width: usize,
    first_row: usize,
    total_glyphs: usize,
    /// Single contiguous alpha plane covering rows `first_row..normal_rows`.
    alpha_strip: Vec<u8>,
    /// Bounded LRU cache of on-demand extracted glyphs keyed by `glyph_id` (`SH2-297`).
    extracted: Mutex<LruCache<usize, Arc<Glyph>>>,
}

impl LazyGlyphSheet {
    /// Captures the 1-byte alpha plane for rows `first_row..normal_rows` from an RGBA or Luma buffer.
    pub(super) fn from_image_bytes(
        width: usize,
        cols: usize,
        normal_glyph_count: usize,
        channels: usize,
        data: &[u8],
    ) -> Option<Self> {
        Self::from_image_bytes_with_capacity(
            width,
            cols,
            normal_glyph_count,
            channels,
            data,
            LAZY_GLYPH_CACHE_CAPACITY,
        )
    }

    /// Captures the 1-byte alpha plane with an explicit bounded LRU cache capacity.
    pub(super) fn from_image_bytes_with_capacity(
        width: usize,
        cols: usize,
        normal_glyph_count: usize,
        channels: usize,
        data: &[u8],
        cache_capacity: usize,
    ) -> Option<Self> {
        if normal_glyph_count <= LATIN_GLYPH_COUNT || cols == 0 {
            return None;
        }
        let first_row = LATIN_GLYPH_COUNT / cols;
        let normal_rows = normal_glyph_count.div_ceil(cols);
        let strip_rows = normal_rows.saturating_sub(first_row);
        if strip_rows == 0 {
            return None;
        }
        let y_start = first_row * CELL_H;
        let strip_h = strip_rows * CELL_H;
        let mut alpha_strip = vec![0u8; width * strip_h];
        for dy in 0..strip_h {
            let src_y = y_start + dy;
            let dst_row = &mut alpha_strip[dy * width..(dy + 1) * width];
            let src_row_base = src_y * width * channels;
            if channels >= 4 {
                for (x, dst_px) in dst_row.iter_mut().enumerate() {
                    *dst_px = data[src_row_base + x * channels + 3];
                }
            } else {
                for (x, dst_px) in dst_row.iter_mut().enumerate() {
                    *dst_px = data[src_row_base + x * channels];
                }
            }
        }
        let cap = NonZeroUsize::new(cache_capacity.max(1))?;
        Some(Self {
            cols,
            width,
            first_row,
            total_glyphs: normal_glyph_count,
            alpha_strip,
            extracted: Mutex::new(LruCache::new(cap)),
        })
    }

    /// Lazily extracts and caches the `44x64` [`Glyph`] for `glyph_id >= LATIN_GLYPH_COUNT`.
    pub(super) fn get_or_extract(&self, glyph_id: usize) -> Option<Arc<Glyph>> {
        if glyph_id < LATIN_GLYPH_COUNT || glyph_id >= self.total_glyphs {
            return None;
        }
        if let Ok(mut cache) = self.extracted.lock() {
            if let Some(hit) = cache.get(&glyph_id) {
                return Some(Arc::clone(hit));
            }
        }

        let col = glyph_id % self.cols;
        let row = glyph_id / self.cols;
        let rel_row = row.checked_sub(self.first_row)?;
        let strip_y0 = rel_row * CELL_H;
        let strip_x0 = col * CELL_W;

        let mut alpha = vec![0u8; CELL_W * CELL_H];
        let (mut min_x, mut max_x) = (usize::MAX, 0usize);
        for y in 0..CELL_H {
            let src_off = (strip_y0 + y) * self.width + strip_x0;
            let dst_off = y * CELL_W;
            let src_slice = &self.alpha_strip[src_off..src_off + CELL_W];
            alpha[dst_off..dst_off + CELL_W].copy_from_slice(src_slice);
            for (x, &a) in src_slice.iter().enumerate() {
                if a > 24 {
                    min_x = min_x.min(x);
                    max_x = max_x.max(x);
                }
            }
        }

        let glyph = Arc::new(Glyph {
            alpha,
            min_x,
            max_x,
            advance: FULLWIDTH_ADVANCE,
        });
        if let Ok(mut cache) = self.extracted.lock() {
            cache.put(glyph_id, Arc::clone(&glyph));
        }
        Some(glyph)
    }

    /// Number of Japanese/extended cells currently extracted into the on-demand cache.
    pub(super) fn extracted_len(&self) -> usize {
        self.extracted.lock().map(|c| c.len()).unwrap_or(0)
    }

    /// Clears the on-demand extracted glyph cache.
    pub(super) fn clear(&self) {
        if let Ok(mut cache) = self.extracted.lock() {
            cache.clear();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_glyph_sheet_enforces_lru_cap_and_promotes_recently_used() {
        let cols = 100usize;
        let width = cols * CELL_W;
        // 4 rows (`0..400`): rows `2..4` cover glyph IDs `224..400` (`>= LATIN_GLYPH_COUNT`).
        let total_rows = 4usize;
        let data = vec![200u8; width * total_rows * CELL_H];
        let sheet = LazyGlyphSheet::from_image_bytes_with_capacity(width, cols, 400, 1, &data, 3)
            .expect("construct bounded LazyGlyphSheet");

        let g224 = sheet.get_or_extract(224).expect("glyph 224");
        let _g225 = sheet.get_or_extract(225).expect("glyph 225");
        let _g226 = sheet.get_or_extract(226).expect("glyph 226");
        assert_eq!(sheet.extracted_len(), 3);

        // Touch 224 so 225 becomes least-recently-used; inserting 227 must evict 225, not 224.
        let g224_hit = sheet.get_or_extract(224).expect("cached glyph 224");
        assert!(Arc::ptr_eq(&g224, &g224_hit));

        let _g227 = sheet.get_or_extract(227).expect("glyph 227");
        assert_eq!(sheet.extracted_len(), 3);

        // 224 is still resident (`Arc::ptr_eq`), while 225 was evicted and must re-extract.
        let g224_still = sheet.get_or_extract(224).expect("224 still cached");
        assert!(Arc::ptr_eq(&g224, &g224_still));

        sheet.clear();
        assert_eq!(sheet.extracted_len(), 0);
    }
}
