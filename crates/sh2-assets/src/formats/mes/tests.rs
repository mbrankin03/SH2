use super::*;
use std::path::PathBuf;

#[test]
fn test_parse_mes_byte_packed_control_codes_and_extended_glyphs() {
    // Synthetic 1-message `.mes`:
    // - 0x8000 (byte-packed), layout/kern control codes,
    // - 0xE0 0x82 0x01 (3-byte extended glyph `0x0182` = `'Ｇ'`, SJIS 0x8266 -> dicCode82),
    // - 0xFF 0x03 (green color), "Hi" (0x28, 0x49), 0xFF 0x00 (white),
    // - 0xFF 0xFD (newline), "DUALSHOCK®2" + accented Latin "rêves Träumen città sueños",
    // - 0xFF 0xFF (end page 1), pad 0x00, 0x1000 (wait button, non-final),
    // - 0x8000, "Page 2.", 0xFF 0xFF, pad 0x00, 0x9000 (wait button, final)
    let mut raw = Vec::new();
    raw.extend_from_slice(&1u16.to_le_bytes());
    raw.extend_from_slice(&2u16.to_le_bytes());
    raw.extend_from_slice(&0x8000u16.to_le_bytes());
    raw.extend_from_slice(&[0xF8, 0x20, 0xFA, 0x10, 0xFC, 0x04, 0xFD, 0x02, 0xFE, 0x40]);
    raw.extend_from_slice(&[0xE0, 0x82, 0x01]);
    raw.extend_from_slice(&[0xFF, 0x03, b'H' - 0x20, b'i' - 0x20, 0xFF, 0x00]);
    raw.extend_from_slice(&[0xFF, 0xFD]);
    for &c in b"DUALSHOCK" {
        raw.push(c - 0x20);
    }
    raw.push(0x8E); // ® (Windows-1252 0xAE - 0x20)
    raw.push(b'2' - 0x20);
    raw.push(0x00); // ' '
    raw.push(0xCA); // ê (0xEA - 0x20)
    raw.push(0xC4); // ä (0xE4 - 0x20)
    raw.push(0xC0); // à (0xE0 - 0x20)
    raw.push(0xD1); // ñ (0xF1 - 0x20)
    raw.push(0x7C); // œ (Windows-1252 0x9C - 0x20)
    raw.extend_from_slice(&[0xFF, 0xFF]);
    if raw.len() % 2 != 0 {
        raw.push(0x00);
    }
    raw.extend_from_slice(&0x1000u16.to_le_bytes());
    raw.extend_from_slice(&0x8000u16.to_le_bytes());
    for &c in b"Page 2." {
        raw.push(c - 0x20);
    }
    raw.extend_from_slice(&[0xFF, 0xFF]);
    if raw.len() % 2 != 0 {
        raw.push(0x00);
    }
    raw.extend_from_slice(&0x9000u16.to_le_bytes());

    let tbl = parse_mes(&raw).expect("parse synthetic .mes");
    assert_eq!(tbl.messages.len(), 1);
    let msg = &tbl.messages[0];
    assert_eq!(msg.pages, vec!["ＧHi\nDUALSHOCK®2 êäàñœ", "Page 2."]);
    assert_eq!(
        msg.colored_pages[0],
        vec![
            (0, "Ｇ".to_string()),
            (3, "Hi".to_string()),
            (0, "\nDUALSHOCK®2 êäàñœ".to_string()),
        ]
    );
    assert!(!msg.text.contains('?'));
}

#[test]
fn test_parse_mes_japanese_word_mode_roundtrip() {
    // Word-mode Japanese message ("サイレントヒル\n眠"):
    // `サ` = SJIS 0x8354 -> dicCode83(0x54) = 0x54 + 0x1c3 = 0x0217
    // `あ` = SJIS 0x82A0 -> dicCode82(0xA0) = 0xA0 + 0x111 = 0x01B1
    // `眠` = SJIS 0x96B0 -> (0x96-0x88)*0xbc + (0xb0-1) + 0x2a0 = 0x0D97 (3479)
    let mut raw = Vec::new();
    raw.extend_from_slice(&1u16.to_le_bytes());
    raw.extend_from_slice(&2u16.to_le_bytes());
    for word in [
        0x0217u16, // サ
        0x01B1u16, // あ
        0xFFFEu16, // full-width space '　'
        0x0D97u16, // 眠
        0xFFFFu16, // end page
        0x9000u16, // final page end_ctrl
    ] {
        raw.extend_from_slice(&word.to_le_bytes());
    }
    let tbl = parse_mes(&raw).expect("parse JP word-mode .mes");
    assert_eq!(tbl.get_text(0), Some("サあ\u{3000}眠"));

    // Verify bijective char -> glyph_id -> char roundtrip
    for (gid, ch) in [
        (0x0217, 'サ'),
        (0x01B1, 'あ'),
        (0x0D97, '眠'),
        (0x00C9, 'é'),
    ] {
        assert_eq!(sh2_glyph_to_char(gid), Some(ch));
        assert_eq!(char_to_sh2_glyph(ch), Some(gid));
    }
}

#[test]
fn test_localize_mes_path_all_languages() {
    assert_eq!(
        localize_mes_path("etc/message/common_msg_e.mes", 'e'),
        "etc/message/common_msg_e.mes"
    );
    assert_eq!(
        localize_mes_path("etc/message/common_msg_e.mes", 'j'),
        "etc/message/common_msg_j.mes"
    );
    assert_eq!(
        localize_mes_path("data/etc/message/letter_msg_e.mes", 'f'),
        "data/etc/message/letter_msg_f.mes"
    );
    assert_eq!(
        localize_mes_path("etc/message/memo_x_msg_e.mes", 'g'),
        "etc/message/memo_x_msg_g.mes"
    );
    assert_eq!(
        localize_mes_path("etc/message/m_card_x_msg_e.mes", 'i'),
        "etc/message/m_card_x_msg_i.mes"
    );
    assert_eq!(
        localize_mes_path("etc/message/stage_forest_msg_e.mes", 's'),
        "etc/message/stage_forest_msg_s.mes"
    );
    // Unknown code defaults safely to English.
    assert_eq!(
        localize_mes_path("etc/message/common_msg_e.mes", 'z'),
        "etc/message/common_msg_e.mes"
    );
}

#[test]
fn test_retail_letter_mes_all_six_languages() {
    let candidates = [
        PathBuf::from("Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
        PathBuf::from("../../Silent-Hill-2-Restless-Dreams_Win_EN_Full-Rip/Silent Hill 2"),
    ];
    let Some(root) = candidates
        .iter()
        .find(|p| p.join("data/etc/message").is_dir())
    else {
        return;
    };

    let expected = [
        ('e', "In my restless dreams,"),
        ('f', "Cette ville apparaît dans mes"),
        ('g', "In meinen rastlosen Träumen"),
        ('i', "Nei miei sogni tormentati,"),
        ('s', "En mis sueños más inquietos"),
        ('j', "あいまいな眠りの中で"),
    ];
    for (code, needle) in expected {
        let tbl = load_localized_mes_table(
            &[root.as_path()],
            "etc/message/letter_msg_e.mes",
            code,
            false,
        )
        .unwrap_or_else(|| panic!("expected retail letter_msg_{code}.mes to load"));
        let first = tbl.get_text(0).unwrap_or("");
        assert!(
            first.contains(needle),
            "letter_msg_{code}.mes[0] expected substring {needle:?}, got {first:?}"
        );
    }
}

fn build_synthetic_mes(ascii: &str) -> Vec<u8> {
    // Minimal 1-message byte-packed `.mes` table (`0x8000`, ASCII-0x20 bytes, `0xFF 0xFF 0x8000`).
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&1u16.to_le_bytes()); // count = 1
    bytes.extend_from_slice(&2u16.to_le_bytes()); // offset = 2 words (byte 4)
    bytes.extend_from_slice(&0x8000u16.to_le_bytes()); // enter byte-packed mode
    for b in ascii.bytes() {
        bytes.push(b.saturating_sub(0x20));
    }
    bytes.push(0xFF);
    bytes.push(0xFF);
    if bytes.len() % 2 != 0 {
        bytes.push(0x00);
    }
    bytes.extend_from_slice(&0x8000u16.to_le_bytes());
    bytes
}

#[test]
fn sh2_301_load_localized_mes_strictly_isolates_data_when_sh2ee_disabled() {
    let dir = std::env::temp_dir().join(format!("sh2_301_mes_isolation_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let data_msg = dir.join("data/etc/message");
    let sh2e_msg = dir.join("sh2e/etc/message");
    std::fs::create_dir_all(&data_msg).unwrap();
    std::fs::create_dir_all(&sh2e_msg).unwrap();

    // Write distinct retail vs SH2:EE `.mes` payloads.
    std::fs::write(
        data_msg.join("test_msg_e.mes"),
        build_synthetic_mes("RETAIL"),
    )
    .unwrap();
    std::fs::write(
        sh2e_msg.join("test_msg_e.mes"),
        build_synthetic_mes("SH2EE"),
    )
    .unwrap();
    // Write a sh2e-only file that does not exist in data/.
    std::fs::write(
        sh2e_msg.join("only_sh2e_msg_e.mes"),
        build_synthetic_mes("SH2EE_ONLY"),
    )
    .unwrap();

    // 1. Strict PS2 1:1 mode (`prefer_sh2ee == false`): reads retail data/ and ignores sh2e/.
    let retail =
        load_localized_mes_table(&[dir.as_path()], "etc/message/test_msg_e.mes", 'e', false)
            .expect("load retail test_msg_e.mes");
    assert_eq!(retail.get_text(0), Some("RETAIL"));
    assert!(
        load_localized_mes_table(
            &[dir.as_path()],
            "etc/message/only_sh2e_msg_e.mes",
            'e',
            false,
        )
        .is_none(),
        "prefer_sh2ee=false must never read from sh2e/ even when missing from data/"
    );

    // 2. Opt-in SH2:EE mode (`prefer_sh2ee == true`): prefers sh2e/.
    let ee = load_localized_mes_table(&[dir.as_path()], "etc/message/test_msg_e.mes", 'e', true)
        .expect("load sh2e test_msg_e.mes");
    assert_eq!(ee.get_text(0), Some("SH2EE"));

    // 3. Corrupt sh2e/ `.mes` falls back cleanly to retail data/ without failing.
    std::fs::write(sh2e_msg.join("test_msg_e.mes"), [0xFFu8]).unwrap();
    let fallback =
        load_localized_mes_table(&[dir.as_path()], "etc/message/test_msg_e.mes", 'e', true)
            .expect("fallback to retail data/ on corrupt sh2e .mes");
    assert_eq!(fallback.get_text(0), Some("RETAIL"));

    let _ = std::fs::remove_dir_all(&dir);
}
