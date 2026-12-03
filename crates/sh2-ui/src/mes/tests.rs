use super::*;

#[test]
fn test_font_color_palette_ps2_vs_pc_drift() {
    assert_eq!(font_set_color(0, false), ([128, 128, 128], [128, 128, 128]));
    assert_eq!(font_set_color(7, false), ([80, 80, 160], [80, 160, 80]));
    // Index 10 drift: PS2 (144,144,144) vs Retail PC (128,128,128)
    assert_eq!(font_set_color(10, false), ([144, 144, 144], [32, 32, 32]));
    assert_eq!(font_set_color(10, true), ([128, 128, 128], [32, 32, 32]));
    assert_eq!(font_set_color(16, false), ([32, 32, 32], [32, 32, 32]));
}

#[test]
fn test_dic_set_str_and_dynamic_slot_substitution() {
    let mut interp = MesInterpreter::new();
    interp.font_set_mes(0, MesInterpreter::dic_set_str("42"));
    let tokens = MesInterpreter::dic_set_str("\\c\\2Code: \\v0\\n\\ek");
    let res = interp.font_print_str_main(&tokens, None, None);

    assert!(res.is_final_page);
    assert_eq!(res.wait_mode, MesWaitMode::WaitButton);
    assert_eq!(res.line_count, 2);
    // Verify color 2 was applied to all emitted glyphs and '4','2' were substituted
    let glyphs: Vec<(u16, u8)> = res
        .commands
        .iter()
        .filter_map(|c| match *c {
            MesDrawCmd::Glyph {
                code, color_idx, ..
            } => Some((code, color_idx)),
            _ => None,
        })
        .collect();
    assert!(glyphs.iter().all(|&(_, col)| col == 2));
    assert!(glyphs.iter().any(|&(c, _)| c == (b'4' - 0x20) as u16));
    assert!(glyphs.iter().any(|&(c, _)| c == (b'2' - 0x20) as u16));
}

#[test]
fn test_yes_no_prompt_and_small_type1_font() {
    let mut interp = MesInterpreter::new();
    interp.font_type = MesFontType::Small;
    assert_eq!(interp.font_type.base_dimensions(), (16, 24));

    // 0xFFF5 = Yes/No defaulting to No (1)
    let tokens = [
        (b'O' - 0x20) as u16,
        (b'K' - 0x20) as u16,
        0xFFF5,
        0xFFFF,
        0x8000,
    ];
    let res = interp.font_print_str_main(&tokens, None, Some(100));
    assert_eq!(res.wait_mode, MesWaitMode::InteractiveSelect);
    assert_eq!(res.yes_no, Some((124, 1)));
    assert_eq!(res.default_selection, 1);
    assert_eq!(yes_no_bar_alpha_gs(0.0), 16);
    assert_eq!(yes_no_bar_alpha_gs(0.5), 80);
}

#[test]
fn test_byte_packed_stream_mode_0x8000() {
    let interp = MesInterpreter::new();
    // Enter byte-packed mode (0x8000), emit 'A' (0x21), 'B' (0x22), then 0xFFFF, 0x9000 (final+WaitButton)
    let packed_words = [
        0x8000u16,
        u16::from_le_bytes([0x21, 0x22]),
        u16::from_le_bytes([0xFF, 0xFF]),
        0x9000u16,
    ];
    let res = interp.font_print_str_main(&packed_words, Some(50), Some(100));
    assert!(res.is_final_page);
    assert_eq!(res.wait_mode, MesWaitMode::WaitButton);
    assert_eq!(res.commands.len(), 2);
}
