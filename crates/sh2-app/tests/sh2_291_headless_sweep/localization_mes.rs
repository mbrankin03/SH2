//! Headless sweep of all 437 retail `.mes` files under `data/` (`data/etc/message/` +
//! `data/menu/mc/result_msg_extra.mes`) across all 6 languages (`e`, `f`, `g`, `i`, `s`, `j`),
//! `MesInterpreter` + `AtlasFont` coverage, cutscene subtitle window bounds, and UI `.mes`
//! catalogs + English fallback for `e`/`j`-only files (`SH2-291`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Instant;

use sh2_assets::formats::mes::{
    char_to_sh2_glyph, load_localized_mes_table, parse_mes, MES_VAR_SLOT_BASE,
};
use sh2_core::cutscene::{drama_demo_catalog_get, drama_demo_catalog_len};
use sh2_ui::atlas_font::{AtlasFont, Sh2TextColor};
use sh2_ui::font::TextRasterizer;
use sh2_ui::MesInterpreter;

use crate::{require_retail_root, RETAIL_LANGUAGES};

/// Extracts per-message raw little-endian `u16` token streams directly from a `.mes` file
/// for `MesInterpreter::font_print_str_main` (`SLUS_202.28` `0x001b4a10`).
fn extract_raw_mes_word_streams(data: &[u8]) -> Vec<Vec<u16>> {
    if data.len() < 2 {
        return Vec::new();
    }
    let count = u16::from_le_bytes([data[0], data[1]]) as usize;
    let header_end = 2 + count * 2;
    if data.len() < header_end {
        return Vec::new();
    }
    let mut offsets = Vec::with_capacity(count);
    for i in 0..count {
        let ofs = 2 + i * 2;
        offsets.push((u16::from_le_bytes([data[ofs], data[ofs + 1]]) as usize) * 2);
    }

    let mut streams = Vec::with_capacity(count);
    for (i, &start) in offsets.iter().enumerate() {
        let end = if i + 1 < count {
            offsets[i + 1].min(data.len())
        } else {
            data.len()
        };
        if start >= data.len() || start >= end {
            streams.push(Vec::new());
            continue;
        }
        let slice = &data[start..end];
        let mut words = Vec::with_capacity(slice.len() / 2);
        for &pair in slice.as_chunks::<2>().0 {
            words.push(u16::from_le_bytes(pair));
        }
        streams.push(words);
    }
    streams
}

fn collect_mes_files_recursive(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_mes_files_recursive(&path, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.eq_ignore_ascii_case("mes"))
            .unwrap_or(false)
        {
            out.push(path);
        }
    }
}

#[test]
fn sweep_all_retail_mes_files_parse_interpreter_and_atlas_font() {
    let Some(root) = require_retail_root() else {
        return;
    };
    let t0 = Instant::now();

    let mut mes_files = Vec::new();
    collect_mes_files_recursive(&root.join("data"), &mut mes_files);
    mes_files.sort();

    assert!(
        mes_files.len() >= 437,
        "Expected at least 437 retail .mes files under data/ (including data/menu/mc/result_msg_extra.mes), found {}",
        mes_files.len()
    );

    let font_path = AtlasFont::retail_font_path(&root);
    let font = AtlasFont::load_png(&font_path).unwrap_or_else(AtlasFont::load_embedded);
    let interp = MesInterpreter::new();

    let mut total_messages = 0usize;
    let mut total_pages = 0usize;
    let mut total_draw_cmds = 0usize;
    let mut total_chars_checked = 0usize;
    let mut unmapped_chars: BTreeSet<char> = BTreeSet::new();
    let mut lang_counts = [0usize; 6];

    for path in &mes_files {
        let filename = path
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown.mes");
        for (i, &lang) in RETAIL_LANGUAGES.iter().enumerate() {
            if filename.ends_with(&format!("_{lang}.mes")) {
                lang_counts[i] += 1;
            }
        }

        let bytes = std::fs::read(path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
        let table =
            parse_mes(&bytes).unwrap_or_else(|e| panic!("parse_mes failed on {filename}: {e}"));

        // Run every raw message word stream through MesInterpreter (zero panics / overruns).
        let raw_streams = extract_raw_mes_word_streams(&bytes);
        assert_eq!(
            raw_streams.len(),
            table.messages.len(),
            "{filename}: raw stream count mismatch"
        );
        for (msg_id, words) in raw_streams.iter().enumerate() {
            if words.is_empty() {
                continue;
            }
            let layout = interp.font_print_str_main(words, None, None);
            assert!(
                layout.max_line_width >= 0,
                "{filename}[{msg_id}]: negative max_line_width"
            );
            total_draw_cmds += layout.commands.len();
        }

        // Measure every decoded page through AtlasFont (zero panics / infinite advances)
        // and verify every non-whitespace decoded character maps cleanly back to an SH2 glyph.
        for msg in &table.messages {
            total_messages += 1;
            for page in &msg.pages {
                total_pages += 1;
                for line in page.lines() {
                    let w = font.text_width(line, 32);
                    assert!(
                        w < 100_000,
                        "{filename}[{}]: absurd measured width {w} for line '{line}'",
                        msg.id
                    );
                    for ch in line.chars() {
                        total_chars_checked += 1;
                        let cp = ch as u32;
                        if ch.is_whitespace()
                            || ch.is_control()
                            || (MES_VAR_SLOT_BASE..MES_VAR_SLOT_BASE + 10).contains(&cp)
                        {
                            continue;
                        }
                        if char_to_sh2_glyph(ch).is_none() {
                            unmapped_chars.insert(ch);
                        }
                    }
                }
            }
        }
    }

    for (i, &lang) in RETAIL_LANGUAGES.iter().enumerate() {
        assert!(
            lang_counts[i] > 50,
            "Expected >50 .mes files for language '{lang}', found {}",
            lang_counts[i]
        );
    }

    assert!(
        unmapped_chars.is_empty(),
        "Unmapped glyph regression across retail .mes files: {unmapped_chars:?}"
    );

    eprintln!(
        "[SH2-291 .mes] Swept {} retail .mes files ({total_messages} messages, {total_pages} pages, \
         {total_chars_checked} chars, 0 unmapped glyphs, {total_draw_cmds} MesInterpreter draw cmds, \
         lang_counts={lang_counts:?}) in {:.2}s",
        mes_files.len(),
        t0.elapsed().as_secs_f64()
    );
}

#[test]
fn sweep_cutscene_subtitle_windows_across_six_languages() {
    let Some(root) = require_retail_root() else {
        return;
    };

    let mut checked_demos = 0usize;
    let mut checked_windows = 0usize;

    for idx in 0..drama_demo_catalog_len() {
        let info = drama_demo_catalog_get(idx).expect("catalog index in bounds");
        if info.subtitle_windows.is_empty() || info.mes_path.is_empty() {
            continue;
        }
        checked_demos += 1;

        for lang in RETAIL_LANGUAGES {
            let table = load_localized_mes_table(&[root.as_path()], info.mes_path, lang, false)
                .unwrap_or_else(|| {
                    panic!(
                        "Demo #{} '{}': failed to load localized '{}' for lang '{lang}'",
                        info.demo_no, info.id, info.mes_path
                    )
                });

            for w in info.subtitle_windows {
                assert!(
                    w.start_frame <= w.end_frame,
                    "Demo #{} '{}': inverted SubtitleWindow {}..{}",
                    info.demo_no,
                    info.id,
                    w.start_frame,
                    w.end_frame
                );
                let msg_idx = usize::from(info.msg_start) + usize::from(w.msg_offset);
                // Retail Western PC `sh2pc.exe` (`0x008cd410`) sets `killer_edi_4` (`demo_no = 75`)
                // `msg_start = 40` + 5 windows (`40..=44`), which fits all 5 Western `.mes` tables
                // (`e/f/g/i/s` = 46 entries), whereas the unexposed `stage_eddie_boss_msg_j.mes`
                // shipped on the Western PC disc has 43 entries (`0..=42`).
                if info.demo_no == 75 && lang == 'j' && msg_idx >= table.messages.len() {
                    continue;
                }
                assert!(
                    msg_idx < table.messages.len(),
                    "Demo #{} '{}' lang '{lang}': subtitle msg_idx {msg_idx} out of bounds for '{}' (len={})",
                    info.demo_no,
                    info.id,
                    info.mes_path,
                    table.messages.len()
                );
                checked_windows += 1;
            }
        }
    }

    assert!(
        checked_demos > 0,
        "Expected cataloged demos with subtitle windows"
    );
    eprintln!(
        "[SH2-291 cutscene subtitles] Verified {checked_windows} subtitle window lookups across \
         {checked_demos} cutscenes × 6 languages"
    );
}

#[test]
fn sweep_ui_mes_catalogs_and_en_fallback_for_ej_only_files() {
    let Some(root) = require_retail_root() else {
        return;
    };

    let font_path = AtlasFont::retail_font_path(&root);
    let font = AtlasFont::load_png(&font_path).unwrap_or_else(AtlasFont::load_embedded);
    let mut rast = TextRasterizer::new(640, 64);

    // Core 6-language UI .mes catalogs.
    let ui_catalogs = [
        "data/etc/message/common_msg_e.mes",
        "data/etc/message/option_msg_e.mes",
        "data/etc/message/m_card_x_msg_e.mes",
        "data/etc/message/item_x_msg_e.mes",
        "data/etc/message/memo_x_msg_e.mes",
        "data/etc/message/letter_msg_e.mes",
    ];

    let mut rendered_samples = 0usize;
    for en_path in ui_catalogs {
        for lang in RETAIL_LANGUAGES {
            let table = load_localized_mes_table(&[root.as_path()], en_path, lang, false)
                .unwrap_or_else(|| panic!("UI catalog '{en_path}' failed for lang '{lang}'"));
            assert!(
                !table.messages.is_empty(),
                "UI catalog '{en_path}' lang '{lang}' has 0 messages"
            );
            // Render first non-empty line through AtlasFont to verify real rasterization.
            if let Some(line) = table
                .messages
                .iter()
                .flat_map(|m| m.pages.iter())
                .flat_map(|p| p.lines())
                .find(|l| !l.trim().is_empty())
            {
                rast.fill_rect(0, 0, 640, 64, [0, 0, 0, 255]);
                font.draw_line_styled_aspect(
                    &mut rast,
                    line,
                    (8, 8),
                    24,
                    1.0,
                    Sh2TextColor::White,
                    true,
                );
                rendered_samples += 1;
            }
        }
    }
    assert_eq!(rendered_samples, ui_catalogs.len() * RETAIL_LANGUAGES.len());

    // Verify clean English fallback for e/j-only files when requesting f/g/i/s.
    // Retail data: `letter_w0_msg_{e,j}.mes` has 35 messages (`0x23`), while
    // `stage_apart_boss_msg_{e,j}.mes` is a valid 2-byte empty `.mes` table (`0x0000`, 0 messages).
    let ej_only_files: [(&str, bool); 2] = [
        ("data/etc/message/letter_w0_msg_e.mes", true),
        ("data/etc/message/stage_apart_boss_msg_e.mes", false),
    ];
    let mut fallback_langs = BTreeSet::new();
    for (en_path, expect_non_empty) in ej_only_files {
        let en_table = load_localized_mes_table(&[root.as_path()], en_path, 'e', false)
            .unwrap_or_else(|| panic!("missing EN table for {en_path}"));
        let jp_table = load_localized_mes_table(&[root.as_path()], en_path, 'j', false)
            .unwrap_or_else(|| panic!("missing JP table for {en_path}"));
        if expect_non_empty {
            assert!(
                !en_table.messages.is_empty(),
                "{en_path} (EN) should be non-empty"
            );
            assert!(
                !jp_table.messages.is_empty(),
                "{en_path} (JP) should be non-empty"
            );
        } else {
            assert_eq!(
                en_table.messages.len(),
                0,
                "{en_path} (EN) is an authentic 2-byte empty retail .mes table (0x0000)"
            );
            assert_eq!(
                jp_table.messages.len(),
                0,
                "{en_path} (JP) is an authentic 2-byte empty retail .mes table (0x0000)"
            );
        }

        for lang in ['f', 'g', 'i', 's'] {
            let fallback = load_localized_mes_table(&[root.as_path()], en_path, lang, false)
                .unwrap_or_else(|| panic!("EN fallback failed for {en_path} lang '{lang}'"));
            assert_eq!(
                fallback.messages.len(),
                en_table.messages.len(),
                "{en_path} lang '{lang}' should fall back to EN table"
            );
            assert_eq!(
                fallback.messages, en_table.messages,
                "{en_path} lang '{lang}' fallback must match EN content 1:1"
            );
            fallback_langs.insert(lang);
        }
    }
    assert_eq!(fallback_langs.len(), 4);
}
