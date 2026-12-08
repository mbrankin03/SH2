//! Dialogue script table parser and language-aware path resolver for Silent Hill 2 `.mes` files.
//!
//! # Format Architecture (`SLUS_202.28` `Font/font.c` `fontPrintStrMain` `0x001b4a10`)
//! Silent Hill 2 message files (`data/etc/message/*.mes`) contain localized strings, dialogue
//! subtitles, and interactive prompts across all 6 retail languages (`_e`, `_j`, `_f`, `_g`, `_i`, `_s`).
//!
//! ### Binary Layout:
//! - `u16 count`: Total message count.
//! - `[u16; count] offsets`: Offset of each message in 16-bit words (multiply by 2 for byte offset).
//!
//! ### Message Content & Encoding (`0x001b4a10`, lines 745-761):
//! - Each page begins on a 16-bit word boundary.
//!   - **16-bit word mode** (used by `_j.mes` Japanese files and pre-`0x8000` headers):
//!     - `0x0000..=0x7FFE`: Glyph index mapped via `dicTransCode` (`0x00171d90`) / Windows-1252.
//!     - `0x8000`: Switches the reader into byte-packed mode (`0x001b4a10:740-742`).
//!     - `0xFFFD`: Newline `'\n'`.
//!     - `0xFFFE`: Full-width ideographic space `'\u{3000}'` (`dicCode81(0x40)` `0x00172220:528-529`).
//!     - `0xFFFF`: End of page, followed by a 16-bit `end_ctrl` word (`fontNextMessage` `0x001b9cb0`;
//!       bit 15 `0x8000` marks the final page).
//!   - **Byte-packed mode** (entered on `0x8000`, used by `_e`/`_f`/`_g`/`_i`/`_s` files):
//!     - `0x00..=0xDF`: Single-byte Windows-1252 glyph index (`byte + 0x20`, ASCII + FR/DE/IT/ES diacritics).
//!     - `0xE0, lo, hi`: 3-byte extended 16-bit glyph index (`u16::from_le_bytes([lo, hi])`, `0x001b4a10:752-755`).
//!     - `0xE1..=0xFE, arg`: 2-byte layout/kerning control codes (`0xF800..0xF9FF` Y pos,
//!       `0xFA00..0xFBFF` X pos, `0xFC00..0xFCFF` neg X, `0xFD00..0xFDFF` pos X,
//!       `0xFE00..0xFEFF` horizontal rule; `0x001b4a10:756-759`).
//!     - `0xFF, code`: 2-byte control codes (`0xFF` end of page + 16-bit align + `end_ctrl`,
//!       `0xFD` newline, `0xFE` space, `0x00..=0x63` color palette index, `0xE0..=0xE9` variables).

mod charmap;
mod charmap_table;

pub use charmap::{
    char_to_sh2_glyph, sh2_glyph_to_char, SH2_FONT_HALF_GLYPH_COUNT, SH2_LATIN_GLYPH_LIMIT,
};

use crate::error::AssetError;
use std::path::Path;

/// Base Unicode Private Use Area codepoint (`'\u{E000}'..='\u{E009}'`) representing the 10 retail
/// `fontSetMes` dynamic variable slots (`0xFFE0..=0xFFE9` in 16-bit word mode, `0xFF 0xE0..=0xE9`
/// in byte-packed mode; `SLUS_202.28` `Font/font.c` `fontPrintStrMain` `0x001b4a10:692-700,890-894`
/// & `fontSetMes` `0x001b9850`).
pub const MES_VAR_SLOT_BASE: u32 = 0xE000;

/// Returns the placeholder character for `fontSetMes` variable slot `slot` (`0..=9`).
#[must_use]
pub const fn mes_var_slot_char(slot: u8) -> Option<char> {
    if slot < 10 {
        char::from_u32(MES_VAR_SLOT_BASE + slot as u32)
    } else {
        None
    }
}

/// Interpolates `0xFFE0..=0xFFE9` (`fontSetMes` `0x001b9850`) slot placeholders in a decoded `.mes`
/// string using `slots`. Unpopulated (`None`) slots are stripped cleanly.
#[must_use]
pub fn interpolate_mes_slots(text: &str, slots: &[Option<String>; 10]) -> String {
    if !text
        .chars()
        .any(|c| (MES_VAR_SLOT_BASE..MES_VAR_SLOT_BASE + 10).contains(&(c as u32)))
    {
        return text.to_owned();
    }
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        let code = ch as u32;
        if (MES_VAR_SLOT_BASE..MES_VAR_SLOT_BASE + 10).contains(&code) {
            if let Some(val) = slots[(code - MES_VAR_SLOT_BASE) as usize].as_deref() {
                out.push_str(val);
            }
        } else {
            out.push(ch);
        }
    }
    out
}

/// Interpolates `0xFFE0..=0xFFE9` (`fontSetMes` `0x001b9850`) slot placeholders across colored spans.
#[must_use]
pub fn interpolate_mes_colored_spans(
    spans: &[(u8, String)],
    slots: &[Option<String>; 10],
) -> Vec<(u8, String)> {
    spans
        .iter()
        .map(|(color, text)| (*color, interpolate_mes_slots(text, slots)))
        .collect()
}

/// A parsed dialogue message consisting of one or more formatted pages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogueMessage {
    /// Zero-based message index in the `.mes` table.
    pub id: usize,
    /// Pages of plain text contained in this message.
    pub pages: Vec<String>,
    /// Pages with inline `fontSetColor` (`0x001b73a0`) palette indices `(color_idx, text)` preserved
    /// (e.g., `0` = white, `3` = green item-of-interest highlight from `0xFF 0x03`).
    pub colored_pages: Vec<Vec<(u8, String)>>,
    /// Full text with pages joined by form-feed (`\x0C`).
    pub text: String,
}

/// Collection of dialogue messages parsed from a `.mes` file.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MessageTable {
    /// Sequential list of dialogue messages.
    pub messages: Vec<DialogueMessage>,
}

impl MessageTable {
    /// Retrieve a message by index.
    pub fn get(&self, index: usize) -> Option<&DialogueMessage> {
        self.messages.get(index)
    }

    /// Retrieve the formatted text for a message by index, if present.
    pub fn get_text(&self, index: usize) -> Option<&str> {
        self.messages.get(index).map(|m| m.text.as_str())
    }
}

/// Maps a canonical English `*_e.mes` path (relative or prefixed with `data/`) to the retail
/// language suffix (`_e`, `_j`, `_f`, `_g`, `_i`, `_s`), matching `SLUS_202.28` `DataLoadMessage`
/// (`0x0022d0e0`, `DAT_0122b396`) and `data/etc/message/*_msg_{e,j,f,g,i,s}.mes` (`SH2-262`).
///
/// Unrecognized language codes default safely to `'e'`.
#[must_use]
pub fn localize_mes_path(en_path: &str, lang_code: char) -> String {
    let suffix = match lang_code.to_ascii_lowercase() {
        'e' | 'j' | 'f' | 'g' | 'i' | 's' => lang_code.to_ascii_lowercase(),
        _ => 'e',
    };
    if let Some(stem) = en_path.strip_suffix("_e.mes") {
        format!("{stem}_{suffix}.mes")
    } else {
        en_path.to_string()
    }
}

/// Loads and parses a localized `.mes` table from `roots` (trying `sh2e/` before `data/` when
/// `prefer_sh2ee` is true, or `data/` first otherwise), falling back cleanly to English (`_e.mes`)
/// if the localized file is absent or unreadable (`SH2-262`).
///
/// `en_rel_path` should be relative to the `data/`/`sh2e/` directory (e.g.
/// `"etc/message/common_msg_e.mes"`), though a leading `"data/"` prefix is stripped automatically.
#[must_use]
pub fn load_localized_mes_table(
    roots: &[&Path],
    en_rel_path: &str,
    lang_code: char,
    prefer_sh2ee: bool,
) -> Option<MessageTable> {
    let rel = en_rel_path.strip_prefix("data/").unwrap_or(en_rel_path);
    let subdirs: [&str; 2] = if prefer_sh2ee {
        ["sh2e", "data"]
    } else {
        ["data", "sh2e"]
    };

    let try_load = |rel_path: &str| -> Option<MessageTable> {
        for root in roots {
            for sub in &subdirs {
                let path = root.join(sub).join(rel_path);
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Ok(table) = parse_mes(&bytes) {
                        return Some(table);
                    }
                }
            }
        }
        None
    };

    let code = lang_code.to_ascii_lowercase();
    if code != 'e' {
        let localized = localize_mes_path(rel, code);
        if let Some(tbl) = try_load(&localized) {
            return Some(tbl);
        }
    }
    try_load(rel)
}

/// Parses a `.mes` dialogue script file from binary data across all 6 retail languages
/// (`_e`, `_j`, `_f`, `_g`, `_i`, `_s`).
pub fn parse_mes(data: &[u8]) -> Result<MessageTable, AssetError> {
    if data.len() < 2 {
        return Err(AssetError::BufferUnderflow {
            required: 2,
            available: data.len(),
        });
    }

    let count = u16::from_le_bytes([data[0], data[1]]) as usize;
    let table_header_size = 2 + count * 2;
    if data.len() < table_header_size {
        return Err(AssetError::BufferUnderflow {
            required: table_header_size,
            available: data.len(),
        });
    }

    let mut offsets = Vec::with_capacity(count);
    for i in 0..count {
        let ofs = 2 + i * 2;
        let word_offset = u16::from_le_bytes([data[ofs], data[ofs + 1]]) as usize;
        offsets.push(word_offset * 2);
    }

    let mut messages = Vec::with_capacity(count);

    for (i, &start) in offsets.iter().enumerate() {
        let end = if i + 1 < count {
            offsets[i + 1].min(data.len())
        } else {
            data.len()
        };

        if start >= data.len() || start >= end {
            messages.push(DialogueMessage {
                id: i,
                pages: Vec::new(),
                colored_pages: Vec::new(),
                text: String::new(),
            });
            continue;
        }

        let (pages, colored_pages) = decode_message_stream(data, start, end);
        let text = pages.join("\x0C");
        messages.push(DialogueMessage {
            id: i,
            pages,
            colored_pages,
            text,
        });
    }

    Ok(MessageTable { messages })
}

fn push_ch(cur_page: &mut String, cur_spans: &mut Vec<(u8, String)>, color: u8, ch: char) {
    cur_page.push(ch);
    if let Some((last_col, last_str)) = cur_spans.last_mut() {
        if *last_col == color {
            last_str.push(ch);
            return;
        }
    }
    let mut s = String::new();
    s.push(ch);
    cur_spans.push((color, s));
}

fn flush_page(
    pages: &mut Vec<String>,
    colored_pages: &mut Vec<Vec<(u8, String)>>,
    cur_page: &mut String,
    cur_spans: &mut Vec<(u8, String)>,
    cur_color: &mut u8,
) {
    let trimmed = cur_page.trim().to_string();
    if !trimmed.is_empty() {
        pages.push(trimmed);
        colored_pages.push(std::mem::take(cur_spans));
    } else {
        cur_spans.clear();
    }
    cur_page.clear();
    *cur_color = 0;
}

fn decode_message_stream(
    data: &[u8],
    start: usize,
    end: usize,
) -> (Vec<String>, Vec<Vec<(u8, String)>>) {
    let mut p = start;
    let mut pages = Vec::new();
    let mut colored_pages: Vec<Vec<(u8, String)>> = Vec::new();
    let mut cur_page = String::new();
    let mut cur_spans: Vec<(u8, String)> = Vec::new();
    let mut cur_color: u8 = 0;
    let mut byte_packed = false;
    let mut at_page_start = true;

    while p < end {
        if at_page_start {
            // Align to 16-bit word boundary at the start of every page (`fontPrintStrMain` `0x001b4a10`).
            if !p.is_multiple_of(2) {
                p += 1;
            }
            if p + 1 >= end {
                break;
            }
            byte_packed = false;
            at_page_start = false;
        }

        if !byte_packed {
            if p + 1 >= end {
                break;
            }
            let word = u16::from_le_bytes([data[p], data[p + 1]]);
            p += 2;
            if word == 0x8000 {
                // Enter byte-packed stream mode (`fontPrintStrMain` `0x001b4a10:740-742`).
                byte_packed = true;
                continue;
            }
            if word == 0xFFFF {
                flush_page(
                    &mut pages,
                    &mut colored_pages,
                    &mut cur_page,
                    &mut cur_spans,
                    &mut cur_color,
                );
                at_page_start = true;
                // Consume trailing 16-bit `end_ctrl` word (`fontNextMessage` `0x001b9cb0`).
                if p + 1 < end {
                    let end_ctrl = u16::from_le_bytes([data[p], data[p + 1]]);
                    p += 2;
                    if (end_ctrl & 0x8000) != 0 {
                        break;
                    }
                } else {
                    break;
                }
                continue;
            }
            match word {
                0xFFFD => push_ch(&mut cur_page, &mut cur_spans, cur_color, '\n'),
                0xFFFE => push_ch(&mut cur_page, &mut cur_spans, cur_color, '\u{3000}'),
                0xFFE0..=0xFFE9 => {
                    if let Some(ch) = mes_var_slot_char((word - 0xFFE0) as u8) {
                        push_ch(&mut cur_page, &mut cur_spans, cur_color, ch);
                    }
                }
                0xFF00..=0xFF63 => cur_color = (word & 0xFF) as u8,
                0x0000..=0x7FFE => {
                    if let Some(ch) = sh2_glyph_to_char(word) {
                        push_ch(&mut cur_page, &mut cur_spans, cur_color, ch);
                    }
                }
                // Layout/position control words (`0xF800..=0xFFFC` excluding `0xFFE0..=0xFFE9`): omit cleanly.
                _ => {}
            }
            continue;
        }

        // Byte-packed stream mode (`fontPrintStrMain` `0x001b4a10:749-761`).
        let b = data[p];
        p += 1;
        if b == 0xE0 {
            // 3-byte extended 16-bit glyph code (`0xE0, lo, hi`; `0x001b4a10:752-755`).
            if p + 1 < end {
                let word = u16::from_le_bytes([data[p], data[p + 1]]);
                p += 2;
                if let Some(ch) = sh2_glyph_to_char(word) {
                    push_ch(&mut cur_page, &mut cur_spans, cur_color, ch);
                }
            } else {
                break;
            }
            continue;
        }
        if b > 0xE0 {
            // 2-byte control code `((b << 8) | arg)` (`0x001b4a10:756-759`).
            if p >= end {
                break;
            }
            let arg = data[p];
            p += 1;
            if b == 0xFF {
                match arg {
                    0xFF => {
                        flush_page(
                            &mut pages,
                            &mut colored_pages,
                            &mut cur_page,
                            &mut cur_spans,
                            &mut cur_color,
                        );
                        // Align to 16-bit boundary and consume `end_ctrl` (`0x001b9cb0`).
                        if !p.is_multiple_of(2) {
                            p += 1;
                        }
                        at_page_start = true;
                        if p + 1 < end {
                            let end_ctrl = u16::from_le_bytes([data[p], data[p + 1]]);
                            p += 2;
                            if (end_ctrl & 0x8000) != 0 {
                                break;
                            }
                        } else {
                            break;
                        }
                    }
                    0xFD => push_ch(&mut cur_page, &mut cur_spans, cur_color, '\n'),
                    // Byte-packed European `.mes` files (e.g. `m_card_x_msg_e.mes`) use `0xFF 0xFE`
                    // as a regular space, whereas word-mode `_j.mes` uses `0xFFFE` for ideographic
                    // full-width space `'\u{3000}'` (`dicCode81(0x40)` `0x00172220:528-529`).
                    0xFE => push_ch(&mut cur_page, &mut cur_spans, cur_color, ' '),
                    0xE0..=0xE9 => {
                        if let Some(ch) = mes_var_slot_char(arg - 0xE0) {
                            push_ch(&mut cur_page, &mut cur_spans, cur_color, ch);
                        }
                    }
                    0x00..=0x63 => cur_color = arg,
                    // Yes/No & layout tags (`0xF5..=0xFC`).
                    _ => {}
                }
            }
            // `0xE1..=0xFE` (`0xF8xx` Y pos, `0xFAxx` X pos, `0xFCxx`/`0xFDxx` kern, `0xFExx` rule): drop cleanly.
            continue;
        }

        // Single-byte glyph code `0x00..=0xDF` (ASCII + Windows-1252 Latin).
        if let Some(ch) = sh2_glyph_to_char(u16::from(b)) {
            push_ch(&mut cur_page, &mut cur_spans, cur_color, ch);
        }
    }

    flush_page(
        &mut pages,
        &mut colored_pages,
        &mut cur_page,
        &mut cur_spans,
        &mut cur_color,
    );

    (pages, colored_pages)
}

#[cfg(test)]
mod tests;
