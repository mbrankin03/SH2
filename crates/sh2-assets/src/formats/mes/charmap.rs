//! Bijective Silent Hill 2 glyph-index <-> Unicode character mapping (`SH2-262`).
//!
//! Ground truth:
//! - `SLUS_202.28` `Font/dic.c`: `dicSetStr` (`0x00171220`), `dicTransCode` (`0x00171d90`),
//!   `dicCode81` (`0x00172220`), `dicCode82` (`0x001723a0`), `dicCode83` (`0x00172480`),
//!   `dicCode84` (`0x00172550`), `dicCode87` (`0x00172620`).
//! - `SLUS_202.28` `Font/font.c`: `fontPrintStrMain` (`0x001b4a10`, lines 667-680):
//!   - `0x0000`: ASCII space (`' '`, proportional width `5 + 2 = 7` virtual px).
//!   - `0x0001..=0x00DF`: Proportional Latin/Windows-1252 glyphs (`RETAIL_FONT0_WIDTHS[id] + 2`).
//!   - `0x00E0..=0x1D4B`: Full-width Japanese kana/kanji/symbols (`FontSize[0].w + 2 = 22` virtual px).
//! - `SH2:EE` `Patches/Fonts.cpp:73`: `charMax = (fontColumnNumber * fontRowNumber) / 2 = 7500`.

use std::collections::HashMap;
use std::sync::OnceLock;

pub use super::charmap_table::SH2_FONT_HALF_GLYPH_COUNT;
use super::charmap_table::SH2_GLYPH_TO_UNICODE;

/// Boundary between proportional single-byte Latin glyphs (`0x00..=0xDF`) and full-width 16-bit
/// Japanese/JIS X 0208 glyphs (`>= 0xE0`), matching `SLUS_202.28` `fontLoad` (`0x001b3bb0:262`)
/// and `fontPrintStrMain` (`0x001b4a10:671`).
pub const SH2_LATIN_GLYPH_LIMIT: u16 = 0x00E0;

/// Maps a Silent Hill 2 glyph index (`0..7500`) to its exact Unicode character.
///
/// Covers:
/// - `0x0000..=0x005F`: ASCII (`' '..='~'`, `byte + 0x20`).
/// - `0x0060..=0x00DF`: Windows-1252 extended Latin & punctuation (FR/DE/IT/ES diacritics, `®`, `’`, `œ`, `ß`, `¡`, `¿`, etc.).
/// - `0x00E0..=0x1D4B`: CP932 Shift-JIS punctuation, full-width alphanumerics, hiragana, katakana,
///   Greek/Cyrillic, and JIS X 0208 Level 1/2 kanji (`dicTransCode` `0x00171d90`).
///
/// Returns `None` for unassigned slots or indices `>= 7500`.
#[must_use]
#[inline]
pub fn sh2_glyph_to_char(glyph_id: u16) -> Option<char> {
    let code = *SH2_GLYPH_TO_UNICODE.get(glyph_id as usize)?;
    if code == 0 {
        None
    } else {
        char::from_u32(u32::from(code))
    }
}

/// Maps a Unicode character back to its Silent Hill 2 glyph index (`0..7500`) in `font000.png`.
///
/// Uses an O(1) fast path for printable ASCII (`0x20..=0x7E`) and a lazily-initialized reverse
/// lookup table for Windows-1252 extended Latin (`0x60..=0xDF`) and Japanese kana/kanji
/// (`0xE0..=0x1D4B`). When a character exists in both Latin-1 (`< 0xE0`) and JIS X 0208 (`>= 0xE0`)
/// (e.g. `'°'`), the lower Latin-1 index wins so European proportional spacing is preserved.
#[must_use]
pub fn char_to_sh2_glyph(ch: char) -> Option<u16> {
    let cp = ch as u32;
    if (0x20..=0x7E).contains(&cp) {
        return Some((cp - 0x20) as u16);
    }
    static REVERSE_MAP: OnceLock<HashMap<char, u16>> = OnceLock::new();
    let map = REVERSE_MAP.get_or_init(|| {
        let mut m = HashMap::with_capacity(SH2_FONT_HALF_GLYPH_COUNT);
        for (gid, &u16_cp) in SH2_GLYPH_TO_UNICODE.iter().enumerate() {
            if u16_cp != 0 {
                if let Some(c) = char::from_u32(u32::from(u16_cp)) {
                    m.entry(c).or_insert(gid as u16);
                }
            }
        }
        m
    });
    map.get(&ch).copied()
}
